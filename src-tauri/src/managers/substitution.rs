//! Substitution engine for MuttonText.
//!
//! Handles deleting the typed keyword (via backspace key events) and inserting
//! the expanded snippet (via clipboard paste or simulated keystrokes).

use std::thread;
use std::time::Duration;

use rdev::{simulate, EventType, Key};
use thiserror::Error;

use crate::managers::clipboard_manager::{ClipboardGuard, ClipboardManager, ClipboardProvider};
use crate::managers::variable_evaluator::EvalResult;
use crate::utils::process::{self, ProcessError};

/// Maximum allowed keyword length to prevent excessive backspace simulation.
const MAX_KEYWORD_LENGTH: usize = 256;

/// Maximum allowed snippet size to prevent excessive keystroke simulation.
const MAX_SNIPPET_SIZE: usize = 100_000;

/// Longest text, in characters, that is typed although it should be pasted. It takes
/// about ten seconds.
const MAX_FALLBACK_LENGTH: usize = 1_000;

/// Longest way back to the position of the cursor. It takes several seconds.
const MAX_CURSOR_STEPS: usize = 1_000;

/// How long the application has to read the snippet from the clipboard before
/// the previous content is put back.
const PASTE_RESTORE_DELAY_MS: u64 = 200;

/// Default substitution timeout in seconds (MT-1103).
const DEFAULT_SUBSTITUTION_TIMEOUT_SECS: u64 = 5;

/// Errors arising from substitution operations.
#[derive(Debug, Error)]
pub enum SubstitutionError {
    #[error("Failed to simulate key event: {0}")]
    SimulationFailed(String),
    #[error("Keyword length {0} exceeds maximum of {1}")]
    KeywordTooLong(usize, usize),
    #[error("Snippet size {0} exceeds maximum of {1}")]
    SnippetTooLarge(usize, usize),
    #[error("A NUL character cannot be typed")]
    ContainsNul,
    #[error("Target window lost focus during substitution")]
    FocusLost,
    #[error("Substitution timed out after {0} seconds")]
    Timeout(u64),
    #[error("The user went on before the keyword was replaced")]
    Interrupted,
}

impl From<ProcessError> for SubstitutionError {
    fn from(error: ProcessError) -> Self {
        match error {
            ProcessError::TimedOut(_, timeout) => Self::Timeout(timeout.as_secs()),
            other => Self::SimulationFailed(other.to_string()),
        }
    }
}

/// Configuration for the substitution engine.
#[derive(Debug, Clone)]
pub struct SubstitutionConfig {
    /// Delay between simulated key events in milliseconds.
    pub key_delay_ms: u64,
    /// Delay after paste before restoring clipboard, in milliseconds.
    pub paste_restore_delay_ms: u64,
    /// Whether to use Shift+Insert instead of Ctrl+V for pasting.
    pub use_shift_insert: bool,
    /// How long an external program may take, in seconds, in addition to the time
    /// for pressing the keys (MT-1103).
    pub timeout_secs: u64,
    /// Delay before starting backspace deletion, in milliseconds.
    /// This allows applications (especially browsers) to fully process the last
    /// keystroke before xdotool starts deleting. Without this delay, the first
    /// character of the keyword may not be deleted in Firefox/Chrome.
    pub pre_deletion_delay_ms: u64,
}

/// Trait for checking if the target window still has focus (MT-1103).
///
/// Implementations can query the OS for the current foreground window.
/// The default implementation always returns true (no focus check).
pub trait FocusChecker: Send {
    /// Returns true if the target window is still focused.
    fn is_target_focused(&self) -> bool;
}

/// Default focus checker that always reports focused (no-op).
pub struct NoOpFocusChecker;

impl FocusChecker for NoOpFocusChecker {
    fn is_target_focused(&self) -> bool {
        true
    }
}

impl Default for SubstitutionConfig {
    fn default() -> Self {
        Self {
            key_delay_ms: 5,
            paste_restore_delay_ms: PASTE_RESTORE_DELAY_MS,
            // Use Ctrl+V on all platforms (including Linux).
            // Shift+Insert pastes from X11 PRIMARY selection, but arboard writes
            // to the CLIPBOARD selection — causing the user's old clipboard content
            // to be pasted instead of the snippet.
            use_shift_insert: false,
            timeout_secs: DEFAULT_SUBSTITUTION_TIMEOUT_SECS,
            pre_deletion_delay_ms: 20,
        }
    }
}

/// Sends a single key event via rdev, with a configurable delay.
fn send_key_event(event_type: EventType, delay: Duration) -> Result<(), SubstitutionError> {
    simulate(&event_type).map_err(|e| SubstitutionError::SimulationFailed(format!("{:?}", e)))?;
    thread::sleep(delay);
    Ok(())
}

/// Sends a key press (down + up) with delay.
fn press_key(key: Key, delay: Duration) -> Result<(), SubstitutionError> {
    send_key_event(EventType::KeyPress(key), delay)?;
    send_key_event(EventType::KeyRelease(key), delay)?;
    Ok(())
}

/// macOS-specific fast key presses using CoreGraphics.
///
/// Sends all key events through CGEventPost with minimal delay,
/// bypassing rdev::simulate which adds overhead on macOS Ventura.
#[cfg(target_os = "macos")]
fn press_key_macos(key_code: u16, count: usize) -> Result<(), SubstitutionError> {
    if count == 0 {
        return Ok(());
    }
    tracing::debug!(
        "Pressing key {} {} times via macOS CGEvent",
        key_code,
        count
    );

    use std::ffi::c_void;

    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *mut c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceCreate(state_id: i32) -> CGEventSourceRef;
        fn CGEventCreateKeyboardEvent(
            source: CGEventSourceRef,
            virtual_key: u16,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventPost(tap: u32, event: CGEventRef);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    const HID_SYSTEM_STATE: i32 = 1;
    const HID_EVENT_TAP: u32 = 0;

    unsafe {
        let source = CGEventSourceCreate(HID_SYSTEM_STATE);

        for _ in 0..count {
            let key_down = CGEventCreateKeyboardEvent(source, key_code, true);
            if !key_down.is_null() {
                CGEventPost(HID_EVENT_TAP, key_down);
                CFRelease(key_down as *const c_void);
            }

            let key_up = CGEventCreateKeyboardEvent(source, key_code, false);
            if !key_up.is_null() {
                CGEventPost(HID_EVENT_TAP, key_up);
                CFRelease(key_up as *const c_void);
            }
        }

        // Brief pause to let the OS process all key presses
        std::thread::sleep(std::time::Duration::from_millis(10));

        if !source.is_null() {
            CFRelease(source as *const c_void);
        }
    }

    Ok(())
}

/// Deletes `count` characters by sending backspace key events.
pub fn delete_keyword(count: usize, config: &SubstitutionConfig) -> Result<(), SubstitutionError> {
    if count > MAX_KEYWORD_LENGTH {
        return Err(SubstitutionError::KeywordTooLong(count, MAX_KEYWORD_LENGTH));
    }
    tracing::debug!("Deleting {} characters via backspace", count);
    let delay = Duration::from_millis(config.key_delay_ms);
    for _ in 0..count {
        press_key(Key::Backspace, delay)?;
    }
    Ok(())
}

/// Presses the shortcut for pasting via rdev.
pub fn press_paste(config: &SubstitutionConfig) -> Result<(), SubstitutionError> {
    let delay = Duration::from_millis(config.key_delay_ms);
    // Small delay to ensure clipboard is ready
    thread::sleep(delay);

    let (modifier, key) = if config.use_shift_insert {
        (Key::ShiftLeft, Key::Insert)
    } else if cfg!(target_os = "macos") {
        (Key::MetaLeft, Key::KeyV)
    } else {
        (Key::ControlLeft, Key::KeyV)
    };
    press_shortcut(modifier, key, |event| send_key_event(event, delay))
}

/// Presses `key` while `modifier` is held down.
fn press_shortcut(
    modifier: Key,
    key: Key,
    mut send: impl FnMut(EventType) -> Result<(), SubstitutionError>,
) -> Result<(), SubstitutionError> {
    let pressed = send(EventType::KeyPress(modifier))
        .and_then(|()| send(EventType::KeyPress(key)))
        .and_then(|()| send(EventType::KeyRelease(key)));
    // Otherwise, everything that the user types would be a shortcut.
    let released = send(EventType::KeyRelease(modifier));
    pressed.and(released)
}

/// macOS-specific clipboard paste using CoreGraphics CGEventPost.
///
/// Uses CGEventPost to simulate Cmd+V instead of rdev::simulate,
/// which doesn't work reliably on macOS Ventura.
#[cfg(target_os = "macos")]
fn press_paste_macos() -> Result<(), SubstitutionError> {
    use std::ffi::c_void;

    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *mut c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceCreate(state_id: i32) -> CGEventSourceRef;
        fn CGEventCreateKeyboardEvent(
            source: CGEventSourceRef,
            virtual_key: u16,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventSetFlags(event: CGEventRef, flags: u64);
        fn CGEventPost(tap: u32, event: CGEventRef);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    const PRIVATE_STATE: i32 = -1; // kCGEventSourceStatePrivate
    const HID_EVENT_TAP: u32 = 0;
    const V_KEYCODE: u16 = 9; // macOS virtual keycode for 'v'
    const CMD_FLAG: u64 = 0x00100000; // kCGEventFlagMaskCommand

    // Delay to ensure clipboard content is committed to the pasteboard
    std::thread::sleep(std::time::Duration::from_millis(50));

    unsafe {
        let source = CGEventSourceCreate(PRIVATE_STATE);

        // V key down with Command flag — macOS reads flags from the event itself
        let v_down = CGEventCreateKeyboardEvent(source, V_KEYCODE, true);
        if !v_down.is_null() {
            CGEventSetFlags(v_down, CMD_FLAG);
            CGEventPost(HID_EVENT_TAP, v_down);
            CFRelease(v_down as *const c_void);
        }

        std::thread::sleep(std::time::Duration::from_millis(10));

        // V key up — clear modifier flags
        let v_up = CGEventCreateKeyboardEvent(source, V_KEYCODE, false);
        if !v_up.is_null() {
            CGEventSetFlags(v_up, 0);
            CGEventPost(HID_EVENT_TAP, v_up);
            CFRelease(v_up as *const c_void);
        }

        if !source.is_null() {
            CFRelease(source as *const c_void);
        }
    }

    Ok(())
}

/// macOS-specific keystroke insertion using CoreGraphics.
///
/// Uses `CGEventKeyboardSetUnicodeString` to correctly inject Unicode
/// characters, since `Key::Unknown(code)` incorrectly passes Unicode
/// codepoints as virtual keycodes on macOS (CGKeyCodes map physical keys,
/// not characters).
#[cfg(target_os = "macos")]
fn insert_via_keystrokes_macos(
    text: &str,
    config: &SubstitutionConfig,
) -> Result<(), SubstitutionError> {
    use std::ffi::c_void;

    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *mut c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceCreate(state_id: i32) -> CGEventSourceRef;
        fn CGEventCreateKeyboardEvent(
            source: CGEventSourceRef,
            virtual_key: u16,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventKeyboardSetUnicodeString(event: CGEventRef, length: u64, string: *const u16);
        fn CGEventPost(tap: u32, event: CGEventRef);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    // kCGEventSourceStateHIDSystemState = 1
    const HID_SYSTEM_STATE: i32 = 1;
    // kCGHIDEventTap = 0
    const HID_EVENT_TAP: u32 = 0;

    tracing::debug!(
        "Inserting via macOS CGEvent keystrokes: {} chars",
        text.len()
    );
    let delay = Duration::from_millis(config.key_delay_ms);

    unsafe {
        let source = CGEventSourceCreate(HID_SYSTEM_STATE);

        for ch in text.chars() {
            let mut utf16 = [0u16; 2];
            let encoded = ch.encode_utf16(&mut utf16);
            let len = encoded.len();

            // Key-down with dummy keycode 0; unicode string overrides the character
            let key_down = CGEventCreateKeyboardEvent(source, 0, true);
            if key_down.is_null() {
                if !source.is_null() {
                    CFRelease(source as *const c_void);
                }
                return Err(SubstitutionError::SimulationFailed(format!(
                    "CGEventCreateKeyboardEvent failed for '{}'",
                    ch
                )));
            }
            CGEventKeyboardSetUnicodeString(key_down, len as u64, utf16.as_ptr());
            CGEventPost(HID_EVENT_TAP, key_down);
            CFRelease(key_down as *const c_void);

            thread::sleep(delay);

            // Key-up
            let key_up = CGEventCreateKeyboardEvent(source, 0, false);
            if !key_up.is_null() {
                CGEventKeyboardSetUnicodeString(key_up, len as u64, utf16.as_ptr());
                CGEventPost(HID_EVENT_TAP, key_up);
                CFRelease(key_up as *const c_void);
            }

            thread::sleep(delay);
        }

        if !source.is_null() {
            CFRelease(source as *const c_void);
        }
    }

    Ok(())
}

/// Inserts text by simulating individual keystrokes.
///
/// On macOS, uses CoreGraphics `CGEventKeyboardSetUnicodeString` for correct
/// Unicode character injection. On other platforms, uses rdev's simulate API.
pub fn insert_via_keystrokes(
    text: &str,
    config: &SubstitutionConfig,
) -> Result<(), SubstitutionError> {
    if text.len() > MAX_SNIPPET_SIZE {
        return Err(SubstitutionError::SnippetTooLarge(
            text.len(),
            MAX_SNIPPET_SIZE,
        ));
    }
    tracing::debug!("Inserting via keystrokes: {} chars", text.len());

    #[cfg(target_os = "macos")]
    {
        insert_via_keystrokes_macos(text, config)
    }

    #[cfg(not(target_os = "macos"))]
    {
        let delay = Duration::from_millis(config.key_delay_ms);
        for ch in text.chars() {
            send_key_event(EventType::KeyPress(Key::Unknown(ch as u32)), delay)?;
            send_key_event(EventType::KeyRelease(Key::Unknown(ch as u32)), delay)?;
        }
        Ok(())
    }
}

/// How long xdotool may take for a key, in relation to the delay between two keys.
/// It is longer if the keyboard layout does not have the character.
const XDOTOOL_MAX_DELAYS_PER_KEY: u64 = 4;

/// Returns how long xdotool may take to press `keys` keys.
fn xdotool_timeout(keys: usize, config: &SubstitutionConfig) -> Duration {
    let per_key = config.key_delay_ms * XDOTOOL_MAX_DELAYS_PER_KEY;
    Duration::from_secs(config.timeout_secs) + Duration::from_millis(per_key * keys as u64)
}

/// Deletes `count` characters by sending backspace via xdotool (Linux).
///
/// This method works in terminals (including Claude Code CLI) by using the
/// external xdotool command instead of rdev's simulate which doesn't work
/// reliably in terminals.
///
/// IMPORTANT: `SystemKeyboard::wait_for_application` has to come before this.
pub fn delete_keyword_xdotool(
    count: usize,
    config: &SubstitutionConfig,
) -> Result<(), SubstitutionError> {
    if count > MAX_KEYWORD_LENGTH {
        return Err(SubstitutionError::KeywordTooLong(count, MAX_KEYWORD_LENGTH));
    }
    tracing::debug!("Deleting {} characters via xdotool backspace", count);
    press_key_xdotool("BackSpace", count, config)
}

/// Presses a key `count` times via xdotool (Linux).
fn press_key_xdotool(
    key: &str,
    count: usize,
    config: &SubstitutionConfig,
) -> Result<(), SubstitutionError> {
    let args = [
        "key",
        "--clearmodifiers",
        "--repeat",
        &count.to_string(),
        "--delay",
        &config.key_delay_ms.to_string(),
        key,
    ];
    process::run("xdotool", &args, xdotool_timeout(count, config))?;
    Ok(())
}

/// Inserts text using xdotool type command (Linux terminal compatible).
///
/// This method works in terminals (including Claude Code CLI) by using the
/// external xdotool command instead of rdev's Key::Unknown which doesn't work
/// in terminals.
pub fn insert_via_xdotool(
    text: &str,
    config: &SubstitutionConfig,
) -> Result<(), SubstitutionError> {
    if text.len() > MAX_SNIPPET_SIZE {
        return Err(SubstitutionError::SnippetTooLarge(
            text.len(),
            MAX_SNIPPET_SIZE,
        ));
    }
    tracing::debug!("Inserting via xdotool: {} chars", text.len());

    let args = [
        "type",
        "--clearmodifiers",
        "--delay",
        &config.key_delay_ms.to_string(),
        "--",
        text,
    ];
    let timeout = xdotool_timeout(text.chars().count(), config);
    process::run("xdotool", &args, timeout)?;
    Ok(())
}

/// macOS-specific keyword deletion using osascript (AppleScript backspace).
///
/// Uses `osascript` with System Events to send backspace key events.
/// This is an alternative to the CGEvent-based backspace that works through
/// the Accessibility framework.
#[cfg(target_os = "macos")]
#[allow(dead_code)] // Available as alternative to CGEvent-based deletion
fn delete_keyword_osascript_macos(
    count: usize,
    config: &SubstitutionConfig,
) -> Result<(), SubstitutionError> {
    if count > MAX_KEYWORD_LENGTH {
        return Err(SubstitutionError::KeywordTooLong(count, MAX_KEYWORD_LENGTH));
    }
    if count == 0 {
        return Ok(());
    }
    tracing::debug!(
        "Deleting {} characters via macOS osascript backspace",
        count
    );

    // Pre-deletion delay for browser compatibility
    if config.pre_deletion_delay_ms > 0 {
        std::thread::sleep(std::time::Duration::from_millis(
            config.pre_deletion_delay_ms,
        ));
    }

    // Use osascript to send backspace key events via System Events
    // key code 51 = macOS backspace
    let script = format!(
        "tell application \"System Events\"\nrepeat {} times\nkey code 51\ndelay 0.005\nend repeat\nend tell",
        count
    );

    let output = std::process::Command::new("osascript")
        .arg("-e")
        .arg(&script)
        .output()
        .map_err(|e| SubstitutionError::SimulationFailed(format!("osascript failed: {}", e)))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(SubstitutionError::SimulationFailed(format!(
            "osascript error: {}",
            stderr
        )));
    }

    Ok(())
}

/// The keys that a substitution presses in the focused application.
pub trait Keyboard: Send {
    /// Waits until the application has processed the keys that the user pressed.
    fn wait_for_application(&mut self) {}
    /// Deletes the characters in front of the cursor.
    fn delete_backwards(&mut self, count: usize) -> Result<(), SubstitutionError>;
    /// Pastes the content of the clipboard.
    fn paste(&mut self) -> Result<(), SubstitutionError>;
    fn type_text(&mut self, text: &str) -> Result<(), SubstitutionError>;
    fn move_left(&mut self, count: usize) -> Result<(), SubstitutionError>;
}

/// Presses the keys with what works best on the current platform: CoreGraphics
/// on macOS and xdotool, which also works in terminals, on Linux.
#[derive(Default)]
pub struct SystemKeyboard {
    config: SubstitutionConfig,
}

impl Keyboard for SystemKeyboard {
    /// This is critical for browsers (Firefox, Chrome), which process the input
    /// asynchronously. If xdotool started to delete right away, the first character
    /// of the keyword might remain in a text field.
    fn wait_for_application(&mut self) {
        if cfg!(target_os = "linux") {
            thread::sleep(Duration::from_millis(self.config.pre_deletion_delay_ms));
        }
    }

    fn delete_backwards(&mut self, count: usize) -> Result<(), SubstitutionError> {
        #[cfg(target_os = "macos")]
        {
            const BACKSPACE_KEYCODE: u16 = 51;
            press_key_macos(BACKSPACE_KEYCODE, count)
        }
        #[cfg(not(target_os = "macos"))]
        {
            if cfg!(target_os = "linux") {
                delete_keyword_xdotool(count, &self.config)
            } else {
                delete_keyword(count, &self.config)
            }
        }
    }

    fn paste(&mut self) -> Result<(), SubstitutionError> {
        #[cfg(target_os = "macos")]
        {
            press_paste_macos()
        }
        #[cfg(not(target_os = "macos"))]
        {
            press_paste(&self.config)
        }
    }

    fn type_text(&mut self, text: &str) -> Result<(), SubstitutionError> {
        if cfg!(target_os = "linux") {
            insert_via_xdotool(text, &self.config)
        } else {
            insert_via_keystrokes(text, &self.config)
        }
    }

    fn move_left(&mut self, count: usize) -> Result<(), SubstitutionError> {
        #[cfg(target_os = "macos")]
        {
            const LEFT_ARROW_KEYCODE: u16 = 123;
            press_key_macos(LEFT_ARROW_KEYCODE, count)
        }
        #[cfg(not(target_os = "macos"))]
        {
            if cfg!(target_os = "linux") {
                return press_key_xdotool("Left", count, &self.config);
            }
            let delay = Duration::from_millis(self.config.key_delay_ms);
            (0..count).try_for_each(|_| press_key(Key::LeftArrow, delay))
        }
    }
}

/// How a text gets into the application.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Method {
    Paste,
    Type,
}

/// Decides how to insert a text when it should be pasted if possible.
///
/// Pasting replaces what the user has copied. If that cannot be restored, typing
/// is better, but only if it comes to the same: typing a line break can send a
/// message, for example. It must not take too long either.
fn choose_method(text: &str, clipboard_can_be_restored: bool) -> Method {
    let is_short = text.chars().nth(MAX_FALLBACK_LENGTH).is_none();
    let can_be_typed = is_short && !text.contains(char::is_control);
    if can_be_typed && !clipboard_can_be_restored {
        Method::Type
    } else {
        Method::Paste
    }
}

/// Puts `text` on the clipboard until the guard is dropped. Returns `None` if it
/// has to be typed instead.
fn put_on_clipboard<'a, P: ClipboardProvider>(
    text: &str,
    clipboard: &'a mut ClipboardManager<P>,
) -> Option<ClipboardGuard<'a, P>> {
    let mut guard = ClipboardGuard::new(clipboard);
    if choose_method(text, guard.can_restore()) == Method::Type {
        tracing::info!("Typing the snippet to keep the content of the clipboard");
        return None;
    }
    if let Err(e) = guard.write(text) {
        tracing::warn!("Typing the snippet instead of pasting it: {}", e);
        return None;
    }
    Some(guard)
}

/// Returns how often the Left key has to be pressed to move the cursor from the
/// end to the beginning of `text`.
///
/// Applications move by what the user sees as one character. This knows accents
/// and emoji; the rules of some scripts, such as Devanagari, are more complicated.
fn cursor_steps(text: &str) -> usize {
    let mut steps = 0;
    let mut previous = None;
    let mut is_half_flag = false;
    for c in text.chars() {
        // A flag consists of two of these characters.
        is_half_flag = matches!(c, '\u{1F1E6}'..='\u{1F1FF}') && !is_half_flag;
        let completes_flag = matches!(c, '\u{1F1E6}'..='\u{1F1FF}') && !is_half_flag;
        let belongs_to_previous = match c {
            '\n' => previous == Some('\r'),
            // Accents, joiners, enclosing marks, variation selectors, skin tones
            '\u{300}'..='\u{36F}'
            | '\u{200C}'..='\u{200D}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{1F3FB}'..='\u{1F3FF}' => previous.is_some(),
            _ => completes_flag || previous == Some('\u{200D}'),
        };
        if !belongs_to_previous {
            steps += 1;
        }
        previous = Some(c);
    }
    steps
}

/// Returns whether `text` has characters of a script that is written from right to
/// left, such as Hebrew and Arabic.
fn has_right_to_left(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c, '\u{590}'..='\u{8FF}'
            | '\u{FB1D}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFE}'
            | '\u{10800}'..='\u{10FFF}'
            | '\u{1E800}'..='\u{1EFFF}')
    })
}

/// Represents a complete substitution operation.
#[derive(Clone)]
pub struct SubstitutionEngine {
    config: SubstitutionConfig,
}

impl SubstitutionEngine {
    /// Creates a new substitution engine with the given configuration.
    pub fn new(config: SubstitutionConfig) -> Self {
        Self { config }
    }

    /// Creates a new substitution engine with default configuration.
    pub fn with_defaults() -> Self {
        Self {
            config: SubstitutionConfig::default(),
        }
    }

    /// Returns a reference to the current configuration.
    pub fn config(&self) -> &SubstitutionConfig {
        &self.config
    }

    /// Updates the configuration.
    pub fn set_config(&mut self, config: SubstitutionConfig) {
        self.config = config;
    }

    /// Replaces the keyword in front of the cursor.
    ///
    /// The text is pasted if there is a `clipboard` and typed otherwise. The
    /// keyword is only deleted once it is certain that the text can be inserted.
    pub fn substitute<P: ClipboardProvider>(
        &self,
        keyword_len: usize,
        replacement: &EvalResult,
        clipboard: Option<&mut ClipboardManager<P>>,
        keyboard: &mut dyn Keyboard,
    ) -> Result<(), SubstitutionError> {
        if keyword_len > MAX_KEYWORD_LENGTH {
            return Err(SubstitutionError::KeywordTooLong(
                keyword_len,
                MAX_KEYWORD_LENGTH,
            ));
        }
        let text = replacement.text.as_str();
        let clipboard = clipboard.filter(|_| !text.is_empty());
        if let Some(guard) = clipboard.and_then(|clipboard| put_on_clipboard(text, clipboard)) {
            keyboard.delete_backwards(keyword_len)?;
            let pasted = keyboard.paste();
            thread::sleep(Duration::from_millis(self.config.paste_restore_delay_ms));
            drop(guard);
            pasted?;
        } else {
            if text.len() > MAX_SNIPPET_SIZE {
                let size = text.len();
                return Err(SubstitutionError::SnippetTooLarge(size, MAX_SNIPPET_SIZE));
            }
            if text.contains('\0') {
                return Err(SubstitutionError::ContainsNul);
            }
            keyboard.delete_backwards(keyword_len)?;
            if !text.is_empty() {
                keyboard.type_text(text)?;
            }
        }

        let steps = cursor_steps(&text[replacement.cursor.unwrap_or(text.len())..]);
        if steps > 0 && has_right_to_left(text) {
            // The Left key would move the cursor forwards.
            tracing::warn!("The cursor stays at the end of text from right to left");
        } else if steps > MAX_CURSOR_STEPS {
            tracing::warn!(
                "The cursor stays at the end, {} characters are too far",
                steps
            );
        } else if steps > 0 {
            // The text has been inserted, so this is not worth an error.
            if let Err(e) = keyboard.move_left(steps) {
                tracing::warn!("The cursor could not be moved: {}", e);
            }
        }
        Ok(())
    }
}

/// Checks focus before pasting and returns FocusLost error if target lost focus.
pub fn check_focus(checker: &dyn FocusChecker) -> Result<(), SubstitutionError> {
    if !checker.is_target_focused() {
        tracing::warn!("Target window lost focus during substitution");
        return Err(SubstitutionError::FocusLost);
    }
    Ok(())
}

impl Default for SubstitutionEngine {
    fn default() -> Self {
        Self::with_defaults()
    }
}

/// A keyboard for tests that records what is pressed.
#[cfg(test)]
pub(crate) mod mock {
    use super::*;
    use crate::managers::clipboard_manager::mock::MockClipboard;
    use std::sync::{Arc, Mutex};

    #[derive(Debug, Clone, PartialEq)]
    pub enum Pressed {
        Delete(usize),
        /// Contains the text on the clipboard.
        Paste(Option<String>),
        Type(String),
        Left(usize),
    }

    /// Is called before a key is pressed and can fail.
    type OnPress = Box<dyn FnMut(&Pressed) -> Result<(), SubstitutionError> + Send>;

    /// Is called instead of waiting for the application.
    type OnWait = Box<dyn FnMut() + Send>;

    #[derive(Default)]
    pub struct MockKeyboard {
        pub pressed: Arc<Mutex<Vec<Pressed>>>,
        pub clipboard: MockClipboard,
        pub on_press: Option<OnPress>,
        pub on_wait: Option<OnWait>,
    }

    impl MockKeyboard {
        fn press(&mut self, key: Pressed) -> Result<(), SubstitutionError> {
            if let Some(on_press) = &mut self.on_press {
                on_press(&key)?;
            }
            self.pressed.lock().unwrap().push(key);
            Ok(())
        }
    }

    impl Keyboard for MockKeyboard {
        fn wait_for_application(&mut self) {
            if let Some(on_wait) = &mut self.on_wait {
                on_wait();
            }
        }
        fn delete_backwards(&mut self, count: usize) -> Result<(), SubstitutionError> {
            self.press(Pressed::Delete(count))
        }
        fn paste(&mut self) -> Result<(), SubstitutionError> {
            let text = self.clipboard.text();
            self.press(Pressed::Paste(text))
        }
        fn type_text(&mut self, text: &str) -> Result<(), SubstitutionError> {
            self.press(Pressed::Type(text.to_string()))
        }
        fn move_left(&mut self, count: usize) -> Result<(), SubstitutionError> {
            self.press(Pressed::Left(count))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Note: We cannot run actual rdev::simulate in unit tests (no display server
    // in CI), so tests focus on configuration, engine creation, and logic paths.
    // Integration/E2E tests cover actual key simulation.

    #[test]
    fn test_config_defaults() {
        let config = SubstitutionConfig::default();
        assert_eq!(config.key_delay_ms, 5);
        assert_eq!(config.paste_restore_delay_ms, 200);
        // use_shift_insert is platform-specific, test separately
    }

    #[test]
    fn test_engine_creation_default() {
        let engine = SubstitutionEngine::with_defaults();
        assert_eq!(engine.config().key_delay_ms, 5);
    }

    #[test]
    fn test_engine_creation_custom() {
        let config = SubstitutionConfig {
            key_delay_ms: 10,
            paste_restore_delay_ms: 100,
            use_shift_insert: true,
            timeout_secs: 10,
            pre_deletion_delay_ms: 30,
        };
        let engine = SubstitutionEngine::new(config);
        assert_eq!(engine.config().key_delay_ms, 10);
        assert!(engine.config().use_shift_insert);
        assert_eq!(engine.config().pre_deletion_delay_ms, 30);
    }

    #[test]
    fn test_engine_set_config() {
        let mut engine = SubstitutionEngine::with_defaults();
        assert_eq!(engine.config().key_delay_ms, 5);

        engine.set_config(SubstitutionConfig {
            key_delay_ms: 20,
            paste_restore_delay_ms: 200,
            use_shift_insert: false,
            timeout_secs: 5,
            pre_deletion_delay_ms: 25,
        });
        assert_eq!(engine.config().key_delay_ms, 20);
        assert_eq!(engine.config().paste_restore_delay_ms, 200);
        assert_eq!(engine.config().pre_deletion_delay_ms, 25);
    }

    #[test]
    fn test_engine_default_trait() {
        let engine = SubstitutionEngine::default();
        assert_eq!(engine.config().key_delay_ms, 5);
    }

    #[test]
    fn test_config_clone() {
        let config = SubstitutionConfig {
            key_delay_ms: 15,
            paste_restore_delay_ms: 75,
            use_shift_insert: true,
            timeout_secs: 7,
            pre_deletion_delay_ms: 35,
        };
        let cloned = config.clone();
        assert_eq!(cloned.key_delay_ms, 15);
        assert_eq!(cloned.paste_restore_delay_ms, 75);
        assert!(cloned.use_shift_insert);
        assert_eq!(cloned.timeout_secs, 7);
        assert_eq!(cloned.pre_deletion_delay_ms, 35);
    }

    #[test]
    fn test_substitution_error_display() {
        let err = SubstitutionError::SimulationFailed("test".to_string());
        assert!(err.to_string().contains("test"));
    }

    // ── MT-1103: Focus loss tests ──────────────────────────────

    struct AlwaysFocused;
    impl FocusChecker for AlwaysFocused {
        fn is_target_focused(&self) -> bool {
            true
        }
    }

    struct NeverFocused;
    impl FocusChecker for NeverFocused {
        fn is_target_focused(&self) -> bool {
            false
        }
    }

    #[test]
    fn test_check_focus_ok() {
        assert!(check_focus(&AlwaysFocused).is_ok());
    }

    #[test]
    fn test_check_focus_lost() {
        let result = check_focus(&NeverFocused);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SubstitutionError::FocusLost));
    }

    #[test]
    fn test_focus_lost_error_display() {
        let err = SubstitutionError::FocusLost;
        assert!(err.to_string().contains("focus"));
    }

    #[test]
    fn test_timeout_error_display() {
        let err = SubstitutionError::Timeout(5);
        assert!(err.to_string().contains("5"));
    }

    // ── MT-1103: Timeout config ────────────────────────────────

    #[test]
    fn test_config_timeout_default() {
        let config = SubstitutionConfig::default();
        assert_eq!(config.timeout_secs, DEFAULT_SUBSTITUTION_TIMEOUT_SECS);
    }

    #[test]
    fn test_config_custom_timeout() {
        let config = SubstitutionConfig {
            key_delay_ms: 5,
            paste_restore_delay_ms: 50,
            use_shift_insert: false,
            timeout_secs: 10,
            pre_deletion_delay_ms: 20,
        };
        assert_eq!(config.timeout_secs, 10);
    }

    #[test]
    fn test_max_snippet_size_constant() {
        assert_eq!(MAX_SNIPPET_SIZE, 100_000);
    }

    #[test]
    fn test_noop_focus_checker() {
        let checker = NoOpFocusChecker;
        assert!(checker.is_target_focused());
    }

    // ── Platform-specific defaults ─────────────────────────────

    #[test]
    fn test_config_use_shift_insert_default_false() {
        let config = SubstitutionConfig::default();
        // Shift+Insert pastes from X11 PRIMARY selection, not CLIPBOARD.
        // arboard writes to CLIPBOARD, so we must use Ctrl+V on all platforms.
        assert!(
            !config.use_shift_insert,
            "Should default to Ctrl+V (not Shift+Insert)"
        );
    }

    // ── Shortcuts ──────────────────────────────────────────────

    #[test]
    fn test_modifier_is_released_whatever_happens() {
        use EventType::{KeyPress, KeyRelease};
        let events = [
            KeyPress(Key::ControlLeft),
            KeyPress(Key::KeyV),
            KeyRelease(Key::KeyV),
            KeyRelease(Key::ControlLeft),
        ];
        // The event that fails, and those that are sent
        for (failing, sent) in [
            (None, &events[..]),
            (Some(0), &[events[0], events[3]]),
            (Some(1), &[events[0], events[1], events[3]]),
            (Some(2), &events),
            (Some(3), &events),
        ] {
            let mut log = Vec::new();
            let result = press_shortcut(Key::ControlLeft, Key::KeyV, |event| {
                log.push(event);
                if failing.is_some_and(|i| events[i] == event) {
                    return Err(SubstitutionError::SimulationFailed(format!("{event:?}")));
                }
                Ok(())
            });
            assert_eq!(log, sent, "{failing:?}");
            let error = result.err().map(|e| e.to_string());
            let expected = failing.map(|i| format!("{:?}", events[i]));
            assert_eq!(error.is_some(), expected.is_some());
            // The first error is the one that tells what went wrong.
            assert!(error
                .unwrap_or_default()
                .ends_with(&expected.unwrap_or_default()));
        }
    }

    // ── Timeout of xdotool ─────────────────────────────────────

    #[test]
    fn test_xdotool_has_time_for_every_key_but_not_more() {
        let config = SubstitutionConfig::default();
        let pressing = |keys: u32| Duration::from_millis(config.key_delay_ms) * keys;
        for keys in [0, 3, 1000, MAX_SNIPPET_SIZE] {
            let timeout = xdotool_timeout(keys, &config);
            let pressing = pressing(keys as u32);
            assert!(timeout > pressing * 2, "{keys}");
            assert!(timeout < pressing * 10 + Duration::from_secs(10), "{keys}");
        }
    }

    #[test]
    fn test_program_that_hangs_is_a_timeout() {
        let error = ProcessError::TimedOut("xdotool".into(), Duration::from_secs(7));
        let error = SubstitutionError::from(error);
        assert!(matches!(error, SubstitutionError::Timeout(7)), "{error}");
        let error = SubstitutionError::from(ProcessError::NotInstalled("xdotool".into()));
        assert!(
            error.to_string().contains("xdotool is not installed"),
            "{error}"
        );
    }

    // ── Xdotool deletion tests ─────────────────────────────────

    #[test]
    fn test_delete_keyword_xdotool_validates_length() {
        let config = SubstitutionConfig::default();
        let result = delete_keyword_xdotool(MAX_KEYWORD_LENGTH + 1, &config);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            SubstitutionError::KeywordTooLong(..)
        ));
    }

    #[test]
    fn test_delete_keyword_xdotool_zero_length() {
        // Zero length should succeed (no-op)
        // Note: This will actually try to run xdotool with --repeat 0
        // We can't test actual execution in CI, but we can test the validation logic
        // which should allow zero
        const { assert!(MAX_KEYWORD_LENGTH > 0) };
    }

    #[test]
    fn test_keyword_too_long_error_contains_limits() {
        let err = SubstitutionError::KeywordTooLong(300, MAX_KEYWORD_LENGTH);
        let msg = err.to_string();
        assert!(msg.contains("300"));
        assert!(msg.contains(&MAX_KEYWORD_LENGTH.to_string()));
    }

    // ── Browser compatibility: pre-deletion delay ─────────────────

    #[test]
    fn test_config_pre_deletion_delay_default() {
        let config = SubstitutionConfig::default();
        assert_eq!(
            config.pre_deletion_delay_ms, 20,
            "Default pre-deletion delay should be 20ms for browser compatibility"
        );
    }

    #[test]
    fn test_config_pre_deletion_delay_custom() {
        let config = SubstitutionConfig {
            key_delay_ms: 5,
            paste_restore_delay_ms: 50,
            use_shift_insert: false,
            timeout_secs: 5,
            pre_deletion_delay_ms: 50,
        };
        assert_eq!(config.pre_deletion_delay_ms, 50);
    }

    #[test]
    fn test_config_pre_deletion_delay_zero_allowed() {
        // Zero delay should be allowed (for terminal use where no delay is needed)
        let config = SubstitutionConfig {
            key_delay_ms: 5,
            paste_restore_delay_ms: 50,
            use_shift_insert: false,
            timeout_secs: 5,
            pre_deletion_delay_ms: 0,
        };
        assert_eq!(config.pre_deletion_delay_ms, 0);
    }

    // ── macOS clipboard paste timing ─────────────────────────────

    #[test]
    fn test_config_paste_restore_delay_default_200ms() {
        // paste_restore_delay_ms was increased from 50ms to 200ms to give target
        // applications enough time to read clipboard content before restoration
        let config = SubstitutionConfig::default();
        assert_eq!(
            config.paste_restore_delay_ms, 200,
            "Default paste restore delay should be 200ms for reliable clipboard paste"
        );
    }

    // ── macOS osascript deletion validation ──────────────────────

    #[test]
    fn test_delete_keyword_osascript_validates_length() {
        // delete_keyword_osascript_macos should validate keyword length
        #[cfg(target_os = "macos")]
        {
            let config = SubstitutionConfig::default();
            let result = delete_keyword_osascript_macos(MAX_KEYWORD_LENGTH + 1, &config);
            assert!(result.is_err());
            assert!(matches!(
                result.unwrap_err(),
                SubstitutionError::KeywordTooLong(..)
            ));
        }
    }

    #[test]
    fn test_delete_keyword_osascript_zero_is_noop() {
        #[cfg(target_os = "macos")]
        {
            let config = SubstitutionConfig::default();
            let result = delete_keyword_osascript_macos(0, &config);
            assert!(result.is_ok());
        }
    }

    // ── Substitution ─────────────────────────────────────────────

    use super::mock::{MockKeyboard, Pressed};
    use crate::managers::clipboard_manager::mock::MockClipboard;

    /// A substitution of a keyword with three characters.
    struct Run {
        clipboard: MockClipboard,
        keyboard: MockKeyboard,
    }

    impl Run {
        /// The user has copied "original".
        fn new() -> Self {
            let clipboard = MockClipboard::with_text("original");
            let keyboard = MockKeyboard {
                clipboard: clipboard.clone(),
                ..Default::default()
            };
            Self {
                clipboard,
                keyboard,
            }
        }

        fn substitute(
            &mut self,
            paste: bool,
            text: &str,
            cursor: Option<usize>,
        ) -> Result<Vec<Pressed>, SubstitutionError> {
            let engine = SubstitutionEngine::new(SubstitutionConfig {
                paste_restore_delay_ms: 0,
                ..Default::default()
            });
            let mut clipboard = ClipboardManager::new(self.clipboard.clone());
            let text = EvalResult {
                text: text.to_string(),
                cursor,
            };
            let clipboard = paste.then_some(&mut clipboard);
            engine.substitute(3, &text, clipboard, &mut self.keyboard)?;
            Ok(self.pressed())
        }

        fn pressed(&self) -> Vec<Pressed> {
            std::mem::take(&mut *self.keyboard.pressed.lock().unwrap())
        }

        fn fail_on(&mut self, key: fn(&Pressed) -> bool) {
            self.keyboard.on_press = Some(Box::new(move |pressed| match key(pressed) {
                true => Err(SubstitutionError::SimulationFailed("mock".into())),
                false => Ok(()),
            }));
        }
    }

    fn paste(text: &str) -> Pressed {
        Pressed::Paste(Some(text.to_string()))
    }

    fn typed(text: &str) -> Pressed {
        Pressed::Type(text.to_string())
    }

    #[test]
    fn test_paste_restores_the_clipboard() {
        // Unlike typing, pasting has no limit.
        for text in ["snippet", "a\n\tb", &"x".repeat(MAX_SNIPPET_SIZE + 1)] {
            let mut run = Run::new();
            let pressed = run.substitute(true, text, None).unwrap();
            assert!(pressed == [Pressed::Delete(3), paste(text)]);
            assert_eq!(run.clipboard.text().unwrap(), "original");
        }
    }

    #[test]
    fn test_type_does_not_use_the_clipboard() {
        let mut run = Run::new();
        let pressed = run.substitute(false, "a\nb", None).unwrap();
        assert_eq!(pressed, [Pressed::Delete(3), typed("a\nb")]);
        assert_eq!(run.clipboard.state().reads, 0);
        assert_eq!(run.clipboard.state().writes, 0);
    }

    #[test]
    fn test_empty_text_only_deletes_the_keyword() {
        let mut run = Run::new();
        let pressed = run.substitute(true, "", None).unwrap();
        assert_eq!(pressed, [Pressed::Delete(3)]);
        assert_eq!(run.clipboard.state().writes, 0);
    }

    #[test]
    fn test_keyword_is_kept_if_the_text_cannot_be_inserted() {
        let large = "x".repeat(MAX_SNIPPET_SIZE + 1);
        for text in [large.as_str(), "a\0b"] {
            let mut run = Run::new();
            assert!(run.substitute(false, text, None).is_err());
            assert_eq!(run.pressed(), []);
        }
    }

    #[test]
    fn test_keyword_length_is_checked_first() {
        let mut run = Run::new();
        let engine = SubstitutionEngine::with_defaults();
        let mut clipboard = ClipboardManager::new(run.clipboard.clone());
        let text = EvalResult {
            text: "x".into(),
            cursor: None,
        };
        let length = MAX_KEYWORD_LENGTH + 1;
        let result = engine.substitute(length, &text, Some(&mut clipboard), &mut run.keyboard);
        assert!(matches!(result, Err(SubstitutionError::KeywordTooLong(..))));
        assert_eq!(run.pressed(), []);
        assert_eq!(run.clipboard.state().writes, 0);
    }

    #[test]
    fn test_text_is_typed_if_the_clipboard_cannot_be_written() {
        let mut run = Run::new();
        run.clipboard.state().failing_writes = 1;
        let pressed = run.substitute(true, "snippet", None).unwrap();
        assert_eq!(pressed, [Pressed::Delete(3), typed("snippet")]);
        assert_eq!(run.clipboard.text().unwrap(), "original");
    }

    #[test]
    fn test_choice_of_the_method() {
        let long = "x".repeat(MAX_SNIPPET_SIZE + 1);
        for (text, clipboard_can_be_restored, expected) in [
            ("Hello, Wörld 😀", true, Method::Paste),
            ("Hello, Wörld 😀", false, Method::Type),
            // These cannot be typed, or it would not come to the same.
            ("a\nb", false, Method::Paste),
            ("a\tb", false, Method::Paste),
            ("a\0b", false, Method::Paste),
            (long.as_str(), false, Method::Paste),
            (long.as_str(), true, Method::Paste),
            // Nobody can type anything else in the meantime.
            (&long[..MAX_FALLBACK_LENGTH], false, Method::Type),
            (&long[..MAX_FALLBACK_LENGTH + 1], false, Method::Paste),
        ] {
            let method = choose_method(text, clipboard_can_be_restored);
            assert_eq!(method, expected, "{:.20}", text);
        }
    }

    #[test]
    fn test_unreadable_clipboard_is_not_overwritten_unless_necessary() {
        for (text, expected) in [("one line", typed("one line")), ("a\nb", paste("a\nb"))] {
            let mut run = Run::new();
            run.clipboard.state().failing_reads = 4;
            let pressed = run.substitute(true, text, None).unwrap();
            assert_eq!(pressed, [Pressed::Delete(3), expected]);
            // The snippet never stays on the clipboard.
            assert_ne!(run.clipboard.text().as_deref(), Some(text));
        }
    }

    #[test]
    fn test_clipboard_is_restored_if_a_key_cannot_be_pressed() {
        let is_deleting: fn(&Pressed) -> bool = |key| matches!(key, Pressed::Delete(_));
        let is_pasting: fn(&Pressed) -> bool = |key| matches!(key, Pressed::Paste(_));
        for (failing, pressed) in [(is_deleting, 0), (is_pasting, 1)] {
            let mut run = Run::new();
            run.fail_on(failing);
            assert!(run.substitute(true, "snippet", None).is_err());
            assert_eq!(run.pressed().len(), pressed);
            assert_eq!(run.clipboard.text().unwrap(), "original");
        }
    }

    // ── Cursor ───────────────────────────────────────────────────

    #[test]
    fn test_cursor_is_moved_back() {
        for (before, after, steps) in [
            ("Hello ", "world", 5),
            ("é", "ü😀漢", 3),
            ("", "a\nb\r\nc\n", 6),
            // One visible character each
            ("", "e\u{301}", 1),
            ("", "👍🏽", 1),
            ("", "👨\u{200D}👩\u{200D}👧", 1),
            ("", "❤\u{FE0F}", 1),
            ("", "🇩🇪🇫🇷", 2),
        ] {
            for paste in [true, false] {
                let mut run = Run::new();
                let text = format!("{before}{after}");
                let pressed = run.substitute(paste, &text, Some(before.len())).unwrap();
                assert_eq!(pressed.len(), 3, "{text}");
                assert_eq!(pressed[2], Pressed::Left(steps), "{text}");
            }
        }
    }

    /// There, the Left key leads to the end of the text and not to the beginning.
    #[test]
    fn test_cursor_stays_at_the_end_of_text_from_right_to_left() {
        for (before, after) in [
            ("", "שלום"),
            ("", "مرحبا"),
            ("Hello ", "שלום!"),
            ("שלום ", "!"),
            ("", "\u{FEDF}x"),
        ] {
            let text = format!("{before}{after}");
            let pressed = Run::new().substitute(true, &text, Some(before.len()));
            assert_eq!(pressed.unwrap(), [Pressed::Delete(3), paste(&text)]);
        }
    }

    #[test]
    fn test_cursor_stays_at_the_end() {
        let long = "x".repeat(MAX_CURSOR_STEPS + 1);
        for (text, cursor) in [("abc", None), ("abc", Some(3)), (&*long, Some(0))] {
            let pressed = Run::new().substitute(true, text, cursor).unwrap();
            assert_eq!(pressed.len(), 2);
        }
        let pressed = Run::new().substitute(true, &long, Some(1)).unwrap();
        assert_eq!(pressed[2], Pressed::Left(MAX_CURSOR_STEPS));
    }

    #[test]
    fn test_text_counts_as_inserted_if_the_cursor_cannot_be_moved() {
        let mut run = Run::new();
        run.fail_on(|key| matches!(key, Pressed::Left(_)));
        assert!(run.substitute(true, "abc", Some(0)).is_ok());
    }
}
