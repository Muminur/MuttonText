//! Character buffer and input management for keyword matching.
//!
//! `InputManager` accumulates typed characters into a buffer and resets
//! the buffer on word boundaries, non-printable keys, shortcuts and mouse
//! clicks. Consumers register a callback to be notified whenever the buffer
//! content changes.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::platform::keyboard_hook::{
    Key, KeyEvent, KeyEventType, KeyboardHook, ModifierTracker, Modifiers, PlatformError,
};

/// Helper to handle poisoned mutexes gracefully by recovering the inner data.
fn lock_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Default maximum buffer size in characters.
const DEFAULT_MAX_BUFFER_SIZE: usize = 256;

/// Default word boundary characters.
const DEFAULT_WORD_BOUNDARIES: &[char] = &[
    ' ', '\t', '\n', '\r', '.', ',', ';', ':', '!', '?', '(', ')', '[', ']', '{', '}', '<', '>',
    '/', '\\', '|', '"', '\'', '`', '~', '@', '#', '$', '%', '^', '&', '*', '-', '+', '=',
];

/// How long to wait after an expansion for the hook to report the keys that the
/// engine has pressed. It is normally over much sooner, as soon as all are seen.
const INJECTED_KEYS_TIMEOUT: Duration = Duration::from_millis(100);

/// How often to check whether they have been seen.
const INJECTED_KEYS_POLL_INTERVAL: Duration = Duration::from_millis(2);

/// Called with the current word whenever it changes, but not when it ends.
type BufferChangeCallback = Arc<dyn Fn(&str) + Send + Sync>;

/// What a key means for the current word.
enum KeyEffect {
    Type(char),
    Erase,
    /// The cursor moves, or what is typed next belongs to something else.
    NewWord,
}

/// The input during an expansion.
#[derive(Default)]
struct Expansion {
    /// The keys of the engine that the hook has not reported yet.
    injected: InjectedKeys,
    /// Whether the user has typed characters of the current word.
    is_word_started: bool,
    /// Whether the user has done anything since the word was typed.
    is_disturbed: bool,
}

/// Counts the keys that the engine presses, to tell them from those of the user.
#[derive(Default)]
struct InjectedKeys {
    backspace: usize,
    left: usize,
    paste: usize,
    /// Keys of a text. They can be any, as the hook does not know the layout.
    text: usize,
}

impl InjectedKeys {
    fn is_empty(&self) -> bool {
        self.backspace + self.left + self.paste + self.text == 0
    }

    /// Returns whether the engine has pressed this key, and removes it. If the user
    /// types while a text is typed, the last key of the text counts as the one of
    /// the user. That is right as well: it is what the cursor is behind.
    fn take(&mut self, event: &KeyEvent) -> bool {
        let count = match &event.key {
            Key::MouseButton => return false,
            Key::Backspace if self.backspace > 0 => &mut self.backspace,
            Key::Left if self.left > 0 => &mut self.left,
            Key::Char('v') if self.paste > 0 && event.modifiers.ctrl => &mut self.paste,
            _ => &mut self.text,
        };
        let is_expected = *count > 0;
        *count = count.saturating_sub(1);
        is_expected
    }
}

/// The state that the hook changes with every key.
///
/// The lock of this is never held while the callback or anything else is called,
/// see `EngineManager` for the order of all locks.
struct InputState {
    buffer: String,
    max_buffer_size: usize,
    is_paused: bool,
    word_boundary_chars: Vec<char>,
    on_buffer_change: Option<BufferChangeCallback>,
    /// Set if the beginning of the current word is not in the buffer. The rest of
    /// the word is ignored then: it could look like a keyword.
    is_word_incomplete: bool,
    expansion: Option<Expansion>,
    /// Changes when a hook is started or stopped. A hook that is stopped may still
    /// report a key.
    session: u64,
}

impl InputState {
    fn new() -> Self {
        Self {
            buffer: String::with_capacity(DEFAULT_MAX_BUFFER_SIZE),
            max_buffer_size: DEFAULT_MAX_BUFFER_SIZE,
            is_paused: false,
            word_boundary_chars: DEFAULT_WORD_BOUNDARIES.to_vec(),
            on_buffer_change: None,
            is_word_incomplete: false,
            expansion: None,
            session: 0,
        }
    }

    /// Forgets the current word, including what is still to come of it.
    fn discard_word(&mut self) {
        self.is_word_incomplete |= !self.buffer.is_empty();
        self.buffer.clear();
    }

    fn start_new_word(&mut self) {
        self.buffer.clear();
        self.is_word_incomplete = false;
        if let Some(expansion) = &mut self.expansion {
            expansion.is_word_started = false;
            expansion.is_disturbed = true;
        }
    }

    /// Begins to use another hook. An expansion is not affected.
    fn start_session(&mut self) {
        self.session += 1;
        self.buffer.clear();
        self.is_word_incomplete = self.expansion.is_some();
        self.is_paused = false;
    }

    fn push_char(&mut self, c: char) {
        if self.buffer.len() >= self.max_buffer_size {
            // Drop oldest half to avoid unbounded growth while keeping
            // recent context.
            let drain_to = self.buffer.len() / 2;
            // Find a char boundary at or after drain_to.
            let mut boundary = drain_to;
            while boundary < self.buffer.len() && !self.buffer.is_char_boundary(boundary) {
                boundary += 1;
            }
            self.buffer.drain(..boundary);
        }
        self.buffer.push(c);
    }

    fn effect_of(&self, event: &KeyEvent) -> KeyEffect {
        match &event.key {
            _ if is_shortcut(event.modifiers) => KeyEffect::NewWord,
            Key::Char(c) if !self.word_boundary_chars.contains(c) => KeyEffect::Type(*c),
            Key::Backspace => KeyEffect::Erase,
            _ => KeyEffect::NewWord,
        }
    }

    /// Processes a pressed key. Returns whether the current word has changed.
    fn press(&mut self, event: &KeyEvent) -> bool {
        let effect = self.effect_of(event);
        if let Some(expansion) = &mut self.expansion {
            if expansion.injected.take(event) {
                return false;
            }
            expansion.is_word_started |= matches!(effect, KeyEffect::Type(_));
            expansion.is_disturbed = true;
        }
        match effect {
            KeyEffect::NewWord => {
                self.start_new_word();
                false
            }
            KeyEffect::Type(_) if self.is_paused || self.expansion.is_some() => {
                self.is_word_incomplete = true;
                false
            }
            _ if self.is_word_incomplete => false,
            KeyEffect::Type(c) => {
                self.push_char(c);
                true
            }
            KeyEffect::Erase => self.buffer.pop().is_some() && !self.buffer.is_empty(),
        }
    }
}

/// Manages the character buffer driven by platform keyboard events.
pub struct InputManager {
    shared: Arc<Mutex<InputState>>,
    /// The hook from the last start.
    keyboard_hook: Option<Box<dyn KeyboardHook>>,
}

impl InputManager {
    /// Create a new `InputManager` with default settings.
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Mutex::new(InputState::new())),
            keyboard_hook: None,
        }
    }

    /// Set the maximum buffer size.
    pub fn set_max_buffer_size(&mut self, size: usize) {
        lock_mutex(&self.shared).max_buffer_size = size;
    }

    /// Set the word boundary characters.
    pub fn set_word_boundary_chars(&mut self, chars: Vec<char>) {
        lock_mutex(&self.shared).word_boundary_chars = chars;
    }

    /// Register a callback invoked with the current word whenever it changes. It
    /// runs on the thread of the hook, which must not be blocked for long.
    pub fn on_buffer_change<F>(&mut self, callback: F)
    where
        F: Fn(&str) + Send + Sync + 'static,
    {
        lock_mutex(&self.shared).on_buffer_change = Some(Arc::new(callback));
    }

    /// Start listening for the events of `hook`, which must not have been used
    /// before: some cannot be started twice.
    pub fn start(&mut self, mut hook: Box<dyn KeyboardHook>) -> Result<(), PlatformError> {
        if self.is_running() {
            return Err(PlatformError::AlreadyRunning);
        }
        let session = {
            let mut state = lock_mutex(&self.shared);
            state.start_session();
            state.session
        };
        let shared = self.shared.clone();
        hook.start(Box::new(move |event| {
            Self::handle_event(&shared, session, &event);
        }))?;
        self.keyboard_hook = Some(hook);
        tracing::info!("InputManager started");
        Ok(())
    }

    /// Stop listening for keyboard events.
    pub fn stop(&mut self) -> Result<(), PlatformError> {
        lock_mutex(&self.shared).start_session();
        let mut hook = self.keyboard_hook.take();
        let hook = hook.as_mut().ok_or(PlatformError::NotRunning)?;
        hook.stop()?;
        tracing::info!("InputManager stopped");
        Ok(())
    }

    /// Returns whether the hook is reporting keys.
    pub fn is_running(&self) -> bool {
        let hook = self.keyboard_hook.as_ref();
        hook.is_some_and(|hook| hook.is_running())
    }

    /// Returns why the hook does not report keys any more.
    pub fn failure(&self) -> Option<String> {
        self.keyboard_hook.as_ref()?.failure()
    }

    /// Pause input processing without stopping the hook.
    pub fn pause(&self) {
        let mut state = lock_mutex(&self.shared);
        state.is_paused = true;
        state.discard_word();
        tracing::debug!("InputManager paused");
    }

    /// Resume input processing.
    pub fn resume(&self) {
        lock_mutex(&self.shared).is_paused = false;
        tracing::debug!("InputManager resumed");
    }

    /// Returns whether input processing is paused.
    pub fn is_paused(&self) -> bool {
        lock_mutex(&self.shared).is_paused
    }

    /// Get the current buffer contents.
    pub fn buffer(&self) -> String {
        lock_mutex(&self.shared).buffer.clone()
    }

    /// Forgets the current word. What is typed next is ignored until a new word
    /// starts.
    pub fn discard_buffer(&self) {
        lock_mutex(&self.shared).discard_word();
    }

    /// Forgets the current word, because what is typed next goes somewhere else.
    pub fn start_new_word(&self) {
        lock_mutex(&self.shared).start_new_word();
    }

    /// Returns whether a `Suppression` exists.
    #[cfg(test)]
    pub fn is_suppressed(&self) -> bool {
        lock_mutex(&self.shared).expansion.is_some()
    }

    /// Ignores all input until the result is dropped, because `word` is going to be
    /// replaced. Returns `None` if that is no longer the current word.
    pub fn suppress(&self, word: &str) -> Option<Suppression> {
        let mut state = lock_mutex(&self.shared);
        if word.is_empty() || state.buffer != word || state.expansion.is_some() {
            return None;
        }
        state.discard_word();
        state.expansion = Some(Expansion::default());
        drop(state);
        let hook = self.keyboard_hook.as_ref();
        Some(Suppression {
            shared: self.shared.clone(),
            modifiers: hook.and_then(|hook| hook.modifiers()),
            sees_injected_keys: hook.is_some_and(|hook| hook.sees_injected_keys()),
            is_replaced: false,
            timeout: INJECTED_KEYS_TIMEOUT,
        })
    }

    /// Runs on the thread of the hook.
    fn handle_event(shared: &Mutex<InputState>, session: u64, event: &KeyEvent) {
        if event.event_type != KeyEventType::Press {
            return;
        }
        let (word, callback) = {
            let mut state = lock_mutex(shared);
            if state.session != session || !state.press(event) {
                return;
            }
            let Some(callback) = state.on_buffer_change.clone() else {
                return;
            };
            (state.buffer.clone(), callback)
        };
        // The hooks are called by C code, where a panic would end the program.
        if catch_unwind(AssertUnwindSafe(|| callback(&word))).is_err() {
            tracing::error!("Processing a key failed");
        }
    }
}

impl Default for InputManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Ignores the input while a word is replaced.
///
/// The engine announces the keys it is going to press. All other keys are those of
/// the user. They do not get into the buffer either, but they decide whether the
/// next word is complete.
///
/// Dropping this ends it in any case, even after an error or a panic. It takes up
/// to `INJECTED_KEYS_TIMEOUT` if announced keys have not been reported yet.
pub struct Suppression {
    shared: Arc<Mutex<InputState>>,
    modifiers: Option<Arc<ModifierTracker>>,
    sees_injected_keys: bool,
    is_replaced: bool,
    /// How long to wait at the end.
    timeout: Duration,
}

impl Suppression {
    fn expect(&self, add: impl FnOnce(&mut InjectedKeys)) {
        if self.sees_injected_keys {
            if let Some(expansion) = &mut lock_mutex(&self.shared).expansion {
                add(&mut expansion.injected);
            }
        }
    }

    /// Returns whether the cursor is still right behind the word. If the user has
    /// typed or clicked since then, deleting the word would delete something else.
    pub fn is_word_in_place(&self) -> bool {
        let state = lock_mutex(&self.shared);
        !state.expansion.as_ref().is_some_and(|e| e.is_disturbed)
    }

    /// Announces that Backspace is pressed `count` times.
    pub fn expect_backspace(&self, count: usize) {
        self.expect(|keys| keys.backspace += count);
    }

    /// Announces that the Left key is pressed `count` times.
    pub fn expect_left(&self, count: usize) {
        self.expect(|keys| keys.left += count);
    }

    /// Announces the shortcut for pasting.
    pub fn expect_paste(&self) {
        self.expect(|keys| keys.paste += 1);
    }

    /// Announces that `text` is typed.
    pub fn expect_text(&self, text: &str) {
        self.expect(|keys| keys.text += text.chars().count());
    }

    /// Has to be called when the word has been replaced. Otherwise, it is still
    /// there, and the user may be in the middle of it.
    pub fn set_replaced(&mut self) {
        self.is_replaced = true;
    }

    /// Returns whether the hook has reported everything that the engine did.
    fn is_settled(&self) -> bool {
        let modifiers = self.modifiers.as_ref().map(|m| m.current());
        let state = lock_mutex(&self.shared);
        let expansion = state.expansion.as_ref();
        !modifiers.is_some_and(is_shortcut) && expansion.is_none_or(|e| e.injected.is_empty())
    }
}

impl Drop for Suppression {
    fn drop(&mut self) {
        let deadline = Instant::now() + self.timeout;
        while !self.is_settled() && Instant::now() < deadline {
            std::thread::sleep(INJECTED_KEYS_POLL_INTERVAL);
        }
        let mut state = lock_mutex(&self.shared);
        let expansion = state.expansion.take().unwrap_or_default();
        // If a part of the text is missing, keys of the user may have been mistaken
        // for it.
        let is_word_started = expansion.is_word_started || expansion.injected.text > 0;
        if self.is_replaced && !is_word_started {
            state.is_word_incomplete = false;
        }
        // If a release was missed, the modifier would be stuck. If it is really
        // held down, the next key is a shortcut and no part of a word.
        let held = self.modifiers.as_ref().map(|m| m.release_all());
        if held.is_some_and(is_shortcut) {
            state.is_word_incomplete = true;
        }
    }
}

/// Returns whether a key does not type anything with these modifiers.
fn is_shortcut(modifiers: Modifiers) -> bool {
    modifiers.ctrl || modifiers.alt || modifiers.meta
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::mock::MockKeyboardHook;
    use rdev::EventType::{KeyPress, KeyRelease};
    use rdev::Key as RK;
    use std::sync::mpsc::channel;

    /// Long enough for any thread to get its turn.
    const TIMEOUT: Duration = Duration::from_secs(20);

    /// A running manager whose hook is controlled by the test.
    struct Running {
        manager: InputManager,
        hook: MockKeyboardHook,
        /// What the callback was called with.
        words: Arc<Mutex<Vec<String>>>,
    }

    impl Running {
        fn new() -> Self {
            Self::with_hook(MockKeyboardHook::new())
        }

        fn with_hook(hook: MockKeyboardHook) -> Self {
            let words = Arc::new(Mutex::new(Vec::new()));
            let mut manager = InputManager::new();
            let log = words.clone();
            manager.on_buffer_change(move |word| lock_mutex(&log).push(word.to_string()));
            manager.start(Box::new(hook.clone())).unwrap();
            Self {
                manager,
                hook,
                words,
            }
        }

        fn press(&self, key: Key) {
            self.press_with(key, Modifiers::default());
        }

        fn press_with(&self, key: Key, modifiers: Modifiers) {
            for event_type in [KeyEventType::Press, KeyEventType::Release] {
                let event = KeyEvent::new(key.clone(), event_type, modifiers);
                self.hook.inject_event(event);
            }
        }

        /// Types the text and returns the buffer.
        fn type_text(&self, text: &str) -> String {
            for c in text.chars() {
                self.press(match c {
                    ' ' => Key::Space,
                    c => Key::Char(c),
                });
            }
            self.manager.buffer()
        }

        fn suppress(&self) -> Suppression {
            let buffer = self.manager.buffer();
            self.manager.suppress(&buffer).expect("it is unchanged")
        }
    }

    // ── What the keys do ──────────────────────────────────────────

    #[test]
    fn test_characters_and_backspace() {
        let running = Running::new();
        assert_eq!(running.type_text("hey"), "hey");
        running.press(Key::Backspace);
        assert_eq!(running.manager.buffer(), "he");
        assert_eq!(running.type_text("llo"), "hello");
        for _ in 0..7 {
            running.press(Key::Backspace);
        }
        assert_eq!(running.type_text("x"), "x");
    }

    #[test]
    fn test_keys_that_start_a_new_word() {
        let running = Running::new();
        for key in [
            Key::Space,
            Key::Enter,
            Key::Escape,
            Key::Tab,
            Key::Delete,
            Key::Left,
            Key::Right,
            Key::Up,
            Key::Down,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::F(5),
            Key::MouseButton,
            Key::Other("Meta".into()),
        ] {
            running.type_text("ab");
            running.press(key.clone());
            assert_eq!(running.manager.buffer(), "", "{key}");
        }
        for c in ".,!?()/".chars() {
            assert_eq!(running.type_text(&format!("ab{c}")), "", "{c}");
        }
    }

    #[test]
    fn test_shortcuts_start_a_new_word_but_shift_does_not() {
        let none = Modifiers::default();
        #[rustfmt::skip]
        let cases = [
            (Modifiers { ctrl: true, ..none }, ""),
            (Modifiers { alt: true, ..none }, ""),
            (Modifiers { meta: true, ..none }, ""),
            (Modifiers { ctrl: true, shift: true, ..none }, ""),
            (Modifiers { shift: true, ..none }, "abc"),
        ];
        for (modifiers, buffer) in cases {
            let running = Running::new();
            running.type_text("ab");
            running.press_with(Key::Char('c'), modifiers);
            assert_eq!(running.manager.buffer(), buffer, "{modifiers:?}");
        }
    }

    #[test]
    fn test_events_like_on_linux() {
        let press_and_release = |key| [KeyPress(key), KeyRelease(key)];
        let with = |modifier, key| {
            let [press, release] = press_and_release(key);
            vec![KeyPress(modifier), press, release, KeyRelease(modifier)]
        };
        let click = vec![rdev::EventType::ButtonPress(rdev::Button::Left)];
        for (name, events, buffer) in [
            ("copy", with(RK::ControlLeft, RK::KeyC), "x"),
            ("switch window", with(RK::Alt, RK::Tab), "x"),
            ("launcher", press_and_release(RK::MetaLeft).to_vec(), "x"),
            ("click", click, "x"),
            ("upper case", with(RK::ShiftLeft, RK::KeyB), "abx"),
            ("AltGr", with(RK::AltGr, RK::KeyE), "aex"),
        ] {
            let running = Running::new();
            running.type_text("a");
            for event in events {
                running.hook.inject_rdev_event(event);
            }
            assert_eq!(running.type_text("x"), buffer, "{name}");
        }
        // Copying and pasting is not typing "cv".
        let running = Running::new();
        for key in [RK::KeyC, RK::KeyV] {
            for event in with(RK::ControlLeft, key) {
                running.hook.inject_rdev_event(event);
            }
        }
        assert_eq!(running.manager.buffer(), "");
        assert!(lock_mutex(&running.words).is_empty());
    }

    #[test]
    fn test_max_buffer_size() {
        let mut running = Running::new();
        running.manager.set_max_buffer_size(5);
        assert_eq!(running.type_text("abcde"), "abcde");
        assert_eq!(running.type_text("f"), "cdef");
        assert_eq!(running.type_text("é"), "cdefé");
    }

    #[test]
    fn test_custom_word_boundaries() {
        let mut running = Running::new();
        running.manager.set_word_boundary_chars(vec!['.']);
        assert_eq!(running.type_text("a,"), "a,");
        assert_eq!(running.type_text("."), "");
    }

    // ── The callback ──────────────────────────────────────────────

    #[test]
    fn test_callback_gets_the_current_word() {
        let running = Running::new();
        running.type_text("ab");
        running.press(Key::Backspace);
        running.type_text(" c");
        assert_eq!(*lock_mutex(&running.words), ["a", "ab", "a", "c"]);
    }

    #[test]
    fn test_manager_can_be_used_by_others_during_the_callback() {
        let mut manager = InputManager::new();
        let shared = manager.shared.clone();
        let (sender, result) = channel();
        manager.on_buffer_change(move |_| {
            // Like a command that pauses the engine at this moment
            let (shared, (done, is_done)) = (shared.clone(), channel());
            std::thread::spawn(move || {
                lock_mutex(&shared).discard_word();
                done.send(())
            });
            sender.send(is_done.recv_timeout(TIMEOUT / 10)).unwrap();
        });
        let hook = MockKeyboardHook::new();
        manager.start(Box::new(hook.clone())).unwrap();
        let event = KeyEvent::new(Key::Char('a'), KeyEventType::Press, Modifiers::default());
        std::thread::spawn(move || hook.inject_event(event));
        assert_eq!(result.recv_timeout(TIMEOUT), Ok(Ok(())));
    }

    #[test]
    fn test_panic_of_the_callback_does_not_reach_the_hook() {
        // The hooks call it from C code, where a panic would end the program.
        let mut running = Running::new();
        running.manager.on_buffer_change(|word| {
            assert_ne!(word, "a", "on purpose");
        });
        assert_eq!(running.type_text("ab"), "ab");
    }

    // ── Pausing and stopping ──────────────────────────────────────

    #[test]
    fn test_word_is_discarded_when_paused() {
        let running = Running::new();
        running.type_text("si");
        running.manager.pause();
        assert!(running.manager.is_paused());
        assert_eq!(running.manager.buffer(), "");
        assert_eq!(running.type_text("x sig"), "");
        running.manager.resume();
        assert!(!running.manager.is_paused());
        // This is the rest of a word whose beginning is not known.
        assert_eq!(running.type_text("sig"), "");
        assert_eq!(running.type_text(" sig"), "sig");
        assert_eq!(*lock_mutex(&running.words), ["s", "si", "s", "si", "sig"]);
    }

    #[test]
    fn test_discarded_word() {
        for (typed, then, buffer) in [
            ("si", "g", ""),
            ("si", "g sig", "sig"),
            // Nothing was typed yet, so the next word is complete.
            ("", "sig", "sig"),
            ("si ", "sig", "sig"),
        ] {
            let running = Running::new();
            running.type_text(typed);
            running.manager.discard_buffer();
            assert_eq!(running.manager.buffer(), "");
            assert_eq!(running.type_text(then), buffer, "{typed:?} {then:?}");
        }
    }

    #[test]
    fn test_start_and_stop() {
        let mut running = Running::new();
        assert!(running.manager.is_running());
        let again = running.manager.start(Box::new(MockKeyboardHook::new()));
        assert!(matches!(again, Err(PlatformError::AlreadyRunning)));

        running.type_text("si");
        running.manager.pause();
        running.manager.stop().unwrap();
        assert!(!running.manager.is_running());
        assert!(matches!(
            running.manager.stop(),
            Err(PlatformError::NotRunning)
        ));

        // The manager starts afresh.
        running
            .manager
            .start(Box::new(running.hook.clone()))
            .unwrap();
        assert!(!running.manager.is_paused());
        assert_eq!(running.type_text("sig"), "sig");
    }

    #[test]
    fn test_late_events_of_a_stopped_hook_are_ignored() {
        let mut running = Running::new();
        let old = running.hook.callback_for_testing();
        running.manager.stop().unwrap();
        running
            .manager
            .start(Box::new(MockKeyboardHook::new()))
            .unwrap();
        let event = KeyEvent::new(Key::Char('a'), KeyEventType::Press, Modifiers::default());
        old(event);
        assert_eq!(running.manager.buffer(), "");
    }

    #[test]
    fn test_failure_of_the_hook() {
        let mut running = Running::new();
        assert_eq!(running.manager.failure(), None);
        running.hook.fail("no display");
        assert!(!running.manager.is_running());
        assert_eq!(running.manager.failure().as_deref(), Some("no display"));
        running
            .manager
            .start(Box::new(MockKeyboardHook::new()))
            .unwrap();
        assert_eq!(running.manager.failure(), None);
    }

    // ── During an expansion ───────────────────────────────────────

    #[test]
    fn test_suppression_needs_an_unchanged_buffer() {
        let running = Running::new();
        running.type_text("sig");
        assert!(running.manager.suppress("si").is_none());
        let suppression = running.manager.suppress("sig");
        assert!(suppression.is_some());
        assert!(running.manager.suppress("sig").is_none());
        assert!(running.manager.suppress("").is_none());
        drop(suppression);

        // The command came between the key and this call.
        running.type_text(" sig");
        running.manager.pause();
        assert!(running.manager.suppress("sig").is_none());
    }

    #[test]
    fn test_keys_of_the_user_during_an_expansion() {
        // What is typed before and after the end, and the buffer at the end
        for (during, after, if_replaced, if_not_replaced) in [
            ("", "sig", "sig", ""),
            ("", " sig", "sig", "sig"),
            ("sig", "", "", ""),
            // The end of a word must not look like a word.
            ("x", "sig", "", ""),
            ("x", "sig sig", "sig", "sig"),
            ("x ", "sig", "sig", "sig"),
            (" ", "sig", "sig", "sig"),
            (" x", "sig", "", ""),
        ] {
            for (is_replaced, buffer) in [(true, if_replaced), (false, if_not_replaced)] {
                for hook in [MockKeyboardHook::new(), MockKeyboardHook::hardware_only()] {
                    let running = Running::with_hook(hook);
                    running.type_text("sig");
                    lock_mutex(&running.words).clear();
                    let mut suppression = running.suppress();
                    if is_replaced {
                        suppression.set_replaced();
                    }
                    assert_eq!(running.type_text(during), "");
                    assert!(lock_mutex(&running.words).is_empty());
                    drop(suppression);
                    assert_eq!(running.manager.buffer(), "");
                    let context = format!("{during:?} {after:?} {is_replaced}");
                    assert_eq!(running.type_text(after), buffer, "{context}");
                }
            }
        }
    }

    #[test]
    fn test_keys_of_the_engine_are_not_those_of_the_user() {
        for steps_back in [0, 2] {
            let running = Running::new();
            running.type_text("sig");
            let mut suppression = running.suppress();
            suppression.expect_backspace(3);
            assert!(!suppression.is_settled());
            for _ in 0..3 {
                running.press(Key::Backspace);
            }
            assert!(suppression.is_word_in_place());
            suppression.expect_text("Bye sig");
            running.type_text("Bye sig");
            suppression.expect_left(steps_back);
            for _ in 0..steps_back {
                running.press(Key::Left);
            }
            suppression.set_replaced();

            // Everything has arrived, so there is nothing to wait for.
            assert!(suppression.is_settled());
            drop(suppression);
            assert_eq!(running.type_text("sig"), "sig", "{steps_back}");
        }
    }

    #[test]
    fn test_word_is_in_place_until_the_user_does_something() {
        for key in [
            Key::Char('x'),
            Key::Space,
            Key::Backspace,
            Key::Left,
            Key::MouseButton,
        ] {
            for hook in [MockKeyboardHook::new(), MockKeyboardHook::hardware_only()] {
                let running = Running::with_hook(hook);
                running.type_text("sig");
                let suppression = running.suppress();
                // This is no key press that does anything.
                running.hook.inject_rdev_event(KeyPress(RK::ShiftLeft));
                assert!(suppression.is_word_in_place(), "{key}");
                running.press(key.clone());
                assert!(!suppression.is_word_in_place(), "{key}");
            }
        }
        // The next word goes to another window.
        let running = Running::new();
        running.type_text("sig");
        let suppression = running.suppress();
        running.manager.start_new_word();
        assert!(!suppression.is_word_in_place());
    }

    #[test]
    fn test_user_types_while_the_engine_types() {
        // The document contains "Byxe" or "By.x" in the end.
        for (seen, buffer) in [("Byxe", ""), ("Bxy.", "sig")] {
            let running = Running::new();
            running.type_text("sig");
            let mut suppression = running.suppress();
            suppression.expect_text("Bye");
            running.type_text(seen);
            suppression.set_replaced();
            drop(suppression);
            assert_eq!(running.type_text("sig"), buffer, "{seen}");
        }
    }

    /// xdotool may leave out a character that it cannot type.
    #[test]
    fn test_user_types_after_an_announced_key_that_is_never_pressed() {
        let running = Running::new();
        running.type_text("sig");
        let mut suppression = running.suppress();
        suppression.expect_text("Bye");
        // The last one could be from the engine or from the user.
        running.type_text("Bx");
        suppression.set_replaced();
        drop(suppression);
        assert_eq!(running.type_text("sig"), "");
        assert_eq!(running.type_text(" sig"), "sig");
    }

    #[test]
    fn test_click_while_the_engine_types() {
        let running = Running::new();
        running.type_text("sig");
        let mut suppression = running.suppress();
        suppression.expect_text("Bye");
        // It is not one of the three characters.
        running.press(Key::MouseButton);
        running.type_text("Bye");
        suppression.set_replaced();
        drop(suppression);
        assert_eq!(running.type_text("sig"), "sig");
    }

    #[test]
    fn test_pasting_like_on_linux() {
        let running = Running::new();
        running.type_text("sig");
        let mut suppression = running.suppress();
        suppression.expect_paste();
        suppression.timeout = TIMEOUT;
        for event in [KeyPress(RK::ControlLeft), KeyPress(RK::KeyV)] {
            running.hook.inject_rdev_event(event);
        }
        suppression.set_replaced();
        let hook = running.hook.clone();
        // The rest arrives when the engine has already finished.
        let late = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            for event in [KeyRelease(RK::KeyV), KeyRelease(RK::ControlLeft)] {
                hook.inject_rdev_event(event);
            }
        });
        drop(suppression);
        assert_eq!(running.type_text("sig"), "sig");
        late.join().unwrap();
    }

    #[test]
    fn test_late_keys_of_the_engine_are_waited_for() {
        let running = Running::new();
        running.type_text("sig");
        let mut suppression = running.suppress();
        suppression.expect_text("sig");
        suppression.set_replaced();
        suppression.timeout = TIMEOUT;
        let hook = running.hook.clone();
        let late = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            for c in "sig".chars() {
                let event = KeyEvent::new(Key::Char(c), KeyEventType::Press, Modifiers::default());
                hook.inject_event(event);
            }
        });
        drop(suppression);
        late.join().unwrap();
        assert_eq!(running.manager.buffer(), "");
        assert_eq!(running.type_text("x"), "x");
    }

    #[test]
    fn test_keys_that_never_arrive_do_not_block_the_input() {
        let running = Running::new();
        running.type_text("sig");
        let mut suppression = running.suppress();
        suppression.expect_backspace(3);
        suppression.set_replaced();
        let started = Instant::now();
        drop(suppression);
        assert!(started.elapsed() >= INJECTED_KEYS_TIMEOUT);
        assert!(started.elapsed() < TIMEOUT);
        assert_eq!(running.type_text("sig"), "sig");
    }

    #[test]
    fn test_hook_that_does_not_see_the_keys_of_the_engine() {
        let running = Running::with_hook(MockKeyboardHook::hardware_only());
        running.type_text("sig");
        let mut suppression = running.suppress();
        suppression.expect_text("Bye");
        // This is the user.
        running.type_text("x");
        suppression.set_replaced();
        assert!(suppression.is_settled());
        drop(suppression);
        assert_eq!(running.type_text("sig"), "");
        assert_eq!(running.type_text(" sig"), "sig");
    }

    #[test]
    fn test_input_works_again_after_a_panic() {
        let running = Running::new();
        running.type_text("sig");
        let suppression = running.suppress();
        let result = catch_unwind(AssertUnwindSafe(move || {
            let _suppression = suppression;
            panic!("on purpose");
        }));
        assert!(result.is_err());
        assert_eq!(running.type_text(" sig"), "sig");
    }

    #[test]
    fn test_modifier_is_not_stuck_after_an_expansion() {
        let running = Running::new();
        running.type_text("sig");
        let mut suppression = running.suppress();
        // xdotool restores the key while the user releases it.
        running.hook.inject_rdev_event(KeyPress(RK::ControlLeft));
        suppression.set_replaced();
        drop(suppression);

        // If the key is really down, this is no word.
        running.hook.inject_rdev_event(KeyPress(RK::KeyA));
        assert_eq!(running.manager.buffer(), "");
        running.hook.inject_rdev_event(KeyPress(RK::Space));
        running.hook.inject_rdev_event(KeyPress(RK::KeyA));
        assert_eq!(running.manager.buffer(), "a");
    }

    #[test]
    fn test_engine_can_be_restarted_during_an_expansion() {
        let mut running = Running::new();
        running.type_text("sig");
        let mut suppression = running.suppress();
        running.manager.stop().unwrap();
        running
            .manager
            .start(Box::new(running.hook.clone()))
            .unwrap();
        // The text is still being inserted.
        suppression.expect_text("sig");
        assert_eq!(running.type_text("sig"), "");
        suppression.set_replaced();
        drop(suppression);
        assert_eq!(running.type_text("sig"), "sig");
    }
}
