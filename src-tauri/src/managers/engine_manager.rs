//! Expansion engine orchestration and lifecycle management.
//!
//! The `EngineManager` ties together all components needed for automatic text expansion:
//! - Keyboard hook (platform-specific)
//! - Input buffer management
//! - Matching engine (keyword detection)
//! - Substitution engine (text replacement)
//! - Clipboard manager
//!
//! It handles the full expansion pipeline: keystrokes → buffer → match → expand.
//!
//! # Threads and locks
//!
//! The hook calls `Shared::on_word` on its own thread for every key. That must be
//! quick, because the system may wait for it. Everything slow happens on a new
//! thread for each expansion, see `Expansion`.
//!
//! The locks have to be taken in this order:
//!
//! 1. `Shared::output`, only by an expansion and by `connect_clipboard`. It is held
//!    until the text is inserted, so nothing else may wait for it.
//! 2. `Shared::inner`, held by the commands and by the hook for a short time. It is
//!    never held while something sleeps, waits or runs a program.
//! 3. the lock inside `InputManager`. The hook releases it before it calls
//!    `on_word`. Otherwise, a key would wait for a command that waits for the key.
//!
//! The locks inside `ActiveApp` and the hooks are held for single assignments only.

use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use thiserror::Error;

use crate::managers::{
    active_app::ActiveApp,
    clipboard_manager::{ArboardProvider, ClipboardError, ClipboardManager, ClipboardProvider},
    expansion_pipeline::{play_expansion_sound, ExpansionPipeline, ExpansionResult},
    input_manager::{InputManager, Suppression},
    matching::MatchResult,
    substitution::{Keyboard, SubstitutionError, SystemKeyboard},
};
use crate::models::preferences::PasteMethod;
use crate::models::{Combo, Preferences};
use crate::platform::keyboard_hook::{FocusDetector, KeyboardHook, PlatformError};
use crate::platform::Platform;

#[cfg(target_os = "linux")]
use crate::platform::{shared_listener::SharedListenerHook, x11_focus::X11FocusDetector};

#[cfg(target_os = "macos")]
use crate::platform::macos::{IOHIDKeyboardHook, MacOSFocusDetector};

// No capture or focus backend exists for other platforms: use inert fallbacks.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use crate::platform::unsupported::{UnsupportedFocusDetector, UnsupportedKeyboardHook};

/// How long an expansion waits before it does anything. On macOS, the hook has to
/// return before the system delivers the keys that the engine presses.
const HOOK_RETURN_DELAY: Duration = Duration::from_millis(5);

/// The name that identifies the windows of this application.
const OWN_APP_NAME: &str = "muttontext";

/// Errors from engine operations.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("Platform error: {0}")]
    Platform(#[from] PlatformError),

    #[error("Engine is not running")]
    NotRunning,

    #[error("Engine is already running")]
    AlreadyRunning,

    #[error("Lock acquisition failed")]
    LockError,

    #[error(transparent)]
    Clipboard(#[from] ClipboardError),
}

/// Creates a hook. This happens at every start, because some hooks cannot be
/// started twice.
type CreateHook = Box<dyn Fn() -> Box<dyn KeyboardHook> + Send>;

/// Opens the clipboard.
type ConnectClipboard = Box<dyn Fn() -> Result<Box<dyn ClipboardProvider>, ClipboardError> + Send>;

type PlaySound = Box<dyn Fn() + Send + Sync>;

/// What the engine uses of the system. Tests use mocks instead.
pub(crate) struct EngineParts {
    pub create_hook: CreateHook,
    pub focus_detector: Box<dyn FocusDetector>,
    pub keyboard: Box<dyn Keyboard>,
    pub connect_clipboard: ConnectClipboard,
    /// Decides how the text is inserted.
    pub platform: Platform,
    /// Plays the sound for an expansion. It must not block.
    pub play_sound: PlaySound,
}

impl EngineParts {
    fn system() -> Self {
        Self {
            platform: Platform::CURRENT,
            create_hook: Box::new(create_system_hook),
            focus_detector: create_system_focus_detector(),
            keyboard: Box::new(SystemKeyboard::default()),
            connect_clipboard: Box::new(|| Ok(Box::new(ArboardProvider::new()?))),
            play_sound: Box::new(play_expansion_sound),
        }
    }

    /// The parts for an engine that only gets the keys of `hook` and has no
    /// clipboard. It behaves as on Linux, whatever the test runs on.
    #[cfg(test)]
    pub fn mock(hook: &crate::platform::mock::MockKeyboardHook) -> Self {
        let hook = hook.clone();
        Self {
            platform: Platform::Linux,
            create_hook: Box::new(move || Box::new(hook.clone())),
            focus_detector: Box::new(crate::platform::mock::MockFocusDetector::new()),
            keyboard: Box::new(crate::managers::substitution::mock::MockKeyboard::default()),
            connect_clipboard: Box::new(|| Err(ClipboardError::AccessFailed("no display".into()))),
            play_sound: Box::new(|| {}),
        }
    }
}

/// Creates the platform-specific keyboard hook.
fn create_system_hook() -> Box<dyn KeyboardHook> {
    #[cfg(target_os = "linux")]
    {
        Box::new(SharedListenerHook::system())
    }

    #[cfg(target_os = "macos")]
    {
        Box::new(IOHIDKeyboardHook::new())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Box::new(UnsupportedKeyboardHook::new())
    }
}

/// Creates the platform-specific focus detector.
fn create_system_focus_detector() -> Box<dyn FocusDetector> {
    #[cfg(target_os = "linux")]
    {
        Box::new(X11FocusDetector::new())
    }

    #[cfg(target_os = "macos")]
    {
        Box::new(MacOSFocusDetector::new())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Box::new(UnsupportedFocusDetector)
    }
}

/// The system clipboard, opened when it is first needed.
///
/// Opening fails while there is no display, for example during login. Once it
/// is open it is kept: on Linux the program that owns the clipboard has to stay
/// connected for others to be able to paste.
struct SystemClipboard {
    connect: ConnectClipboard,
    manager: Option<ClipboardManager<Box<dyn ClipboardProvider>>>,
}

impl SystemClipboard {
    /// Returns the clipboard, trying to open it if that has not worked yet.
    fn get(&mut self) -> Result<&mut ClipboardManager<Box<dyn ClipboardProvider>>, ClipboardError> {
        match &mut self.manager {
            Some(manager) => Ok(manager),
            empty => Ok(empty.insert(ClipboardManager::new((self.connect)()?))),
        }
    }
}

/// Whether to paste snippets or to type them. There is no xdotool on macOS, where
/// this method pastes as well.
fn uses_paste(method: PasteMethod, platform: Platform) -> bool {
    match method {
        PasteMethod::Clipboard => true,
        PasteMethod::SimulateKeystrokes => false,
        PasteMethod::XdotoolType => platform == Platform::MacOs,
    }
}

/// Current state of the expansion engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineStatus {
    /// Engine is stopped (not listening for keystrokes).
    Stopped,
    /// Engine is running and actively expanding text.
    Running,
    /// Engine is paused (listening but not expanding).
    Paused,
    /// The engine was started, but it does not get any keys. Contains the reason.
    Failed(String),
}

/// What the commands change and the hook reads.
struct EngineInner {
    create_hook: CreateHook,
    input_manager: InputManager,
    /// An expansion keeps the one that it was started with.
    pipeline: Arc<ExpansionPipeline>,
    /// What the user wants. `Failed` is found out when it is needed.
    status: EngineStatus,
    platform: Platform,
    paste_method: PasteMethod,
    /// Whether the user has excluded applications.
    has_exclusions: bool,
    /// The labels of the windows of this application that have the focus according
    /// to their events, see `EngineManager::set_window_check`.
    focused_windows: HashSet<String>,
}

/// What an expansion uses to insert the text.
struct Output {
    clipboard: SystemClipboard,
    keyboard: Box<dyn Keyboard>,
}

/// The parts of the engine that its threads share, see the module for the locks.
struct Shared {
    inner: Mutex<EngineInner>,
    output: Mutex<Output>,
    active_app: ActiveApp,
    play_sound: PlaySound,
    /// See `EngineManager::set_window_check`.
    is_window_focused: OnceLock<IsWindowFocused>,
}

/// Returns whether the window with this label has the focus.
type IsWindowFocused = Box<dyn Fn(&str) -> bool + Send + Sync>;

/// Is called with the ID of every combo that is used.
type OnComboUsed = Arc<dyn Fn(uuid::Uuid) + Send + Sync>;

/// Manages the text expansion engine lifecycle.
///
/// This is the central coordinator that:
/// 1. Starts/stops the keyboard hook
/// 2. Feeds keystrokes to the input buffer
/// 3. Checks buffer for matches on every keystroke
/// 4. Triggers expansions when keywords are detected
/// 5. Updates combo usage statistics
pub struct EngineManager {
    shared: Arc<Shared>,
    /// Callback to notify when a combo is used (for updating stats in storage).
    on_combo_used: Option<OnComboUsed>,
}

impl EngineInner {
    fn status(&self) -> EngineStatus {
        if self.status == EngineStatus::Stopped || self.input_manager.is_running() {
            return self.status.clone();
        }
        let reason = self.input_manager.failure();
        EngineStatus::Failed(reason.unwrap_or_else(|| "the keyboard cannot be read".into()))
    }

    /// Stops the hook, even if it has failed.
    fn stop(&mut self) -> Result<(), EngineError> {
        match self.input_manager.stop() {
            Ok(()) | Err(PlatformError::NotRunning) => {}
            Err(e) => return Err(e.into()),
        }
        self.status = EngineStatus::Stopped;
        tracing::info!("Expansion engine stopped");
        Ok(())
    }

    fn start(&mut self) -> Result<(), EngineError> {
        self.status = EngineStatus::Stopped;
        let hook = (self.create_hook)();
        self.input_manager.start(hook)?;
        self.status = EngineStatus::Running;
        tracing::info!("Expansion engine started");
        Ok(())
    }
}

impl Shared {
    /// For the commands. It fails if there was a panic in one of them.
    fn inner(&self) -> Result<MutexGuard<'_, EngineInner>, EngineError> {
        self.inner.lock().map_err(|_| EngineError::LockError)
    }

    fn output(&self) -> MutexGuard<'_, Output> {
        self.output.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts an expansion if `word` ends with a keyword. Called by the hook.
    fn on_word(self: &Arc<Self>, word: &str, on_combo_used: Option<&OnComboUsed>) {
        let Some(pipeline) = self.active_pipeline() else {
            return;
        };
        // Without the lock: a panic would make the engine unusable for the commands.
        let Some(matched) = pipeline.process_buffer(word, None) else {
            return;
        };
        let Ok(inner) = self.inner() else { return };
        if inner.status != EngineStatus::Running {
            return;
        }
        // From here on, the keys of the user and of the engine are kept apart. This
        // has to come before anything that takes time.
        let Some(suppression) = inner.input_manager.suppress(word) else {
            return;
        };
        let expansion = Expansion {
            shared: self.clone(),
            matched,
            pipeline,
            paste: uses_paste(inner.paste_method, inner.platform),
            has_exclusions: inner.has_exclusions,
            focused_windows: inner.focused_windows.clone(),
            suppression,
        };
        drop(inner);

        let on_combo_used = on_combo_used.cloned();
        let thread = std::thread::Builder::new().name("muttontext-expansion".into());
        let spawned = thread.spawn(move || {
            std::thread::sleep(HOOK_RETURN_DELAY);
            if let (Some(result), Some(on_combo_used)) = (expansion.run(), on_combo_used) {
                on_combo_used(result.combo_id);
            }
        });
        if let Err(e) = spawned {
            tracing::error!("The expansion could not be started: {}", e);
        }
    }

    /// Returns `None` if nothing can be expanded at the moment.
    fn active_pipeline(&self) -> Option<Arc<ExpansionPipeline>> {
        // After a panic, it is not certain that the excluded applications are known.
        let inner = self.inner().ok()?;
        let may_be_own_window = !inner.focused_windows.is_empty();
        let is_active = inner.status == EngineStatus::Running
            && (!may_be_own_window || self.is_window_focused.get().is_some());
        is_active.then(|| inner.pipeline.clone())
    }

    /// Returns whether one of these windows really has the focus. This can wait for
    /// the main thread, so it must not be called with a lock or by the hook.
    fn has_focus(&self, windows: &HashSet<String>) -> bool {
        match self.is_window_focused.get() {
            Some(is_focused) => windows.iter().any(|label| is_focused(label)),
            None => !windows.is_empty(),
        }
    }

    #[cfg(test)]
    fn is_expanding(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.input_manager.is_suppressed()
    }
}

/// The replacement of one keyword. The input is ignored as long as this exists.
struct Expansion {
    shared: Arc<Shared>,
    matched: MatchResult,
    pipeline: Arc<ExpansionPipeline>,
    paste: bool,
    has_exclusions: bool,
    /// The windows of this application that should have the focus.
    focused_windows: HashSet<String>,
    suppression: Suppression,
}

impl Expansion {
    /// Returns `None` if nothing was expanded. The input works again afterwards.
    fn run(mut self) -> Option<ExpansionResult> {
        let result = catch_unwind(AssertUnwindSafe(|| {
            // What the user types in the windows of this application is not expanded.
            if self.shared.has_focus(&self.focused_windows) {
                return None;
            }
            let is_excluded = |app: &str| self.pipeline.matcher().is_app_excluded(app);
            let active_app = &self.shared.active_app;
            if self.has_exclusions && !active_app.allows_expansion(is_excluded) {
                tracing::debug!("Nothing is expanded in this application");
                return None;
            }
            match self.replace() {
                Ok(result) => {
                    self.pipeline.signal_expansion(&*self.shared.play_sound);
                    Some(result)
                }
                Err(e @ SubstitutionError::Interrupted) => {
                    tracing::debug!("Nothing is replaced: {}", e);
                    None
                }
                Err(e) => {
                    tracing::error!("Substitution failed: {}", e);
                    None
                }
            }
        }));
        result.unwrap_or_else(|_| {
            tracing::error!("The expansion ended unexpectedly");
            None
        })
    }

    fn replace(&mut self) -> Result<ExpansionResult, SubstitutionError> {
        let mut output = self.shared.output();
        let Output {
            clipboard,
            keyboard,
        } = &mut *output;
        let clipboard = if self.paste || self.matched.snippet.contains("#{") {
            clipboard
                .get()
                .inspect_err(|e| tracing::warn!("Expanding without the clipboard: {}", e))
                .ok()
        } else {
            None
        };
        let mut keyboard = AnnouncedKeyboard {
            keyboard: &mut **keyboard,
            suppression: &mut self.suppression,
        };
        let matched = self.matched.clone();
        let result = self
            .pipeline
            .expand(matched, clipboard, self.paste, &mut keyboard)?;
        tracing::info!(
            "Expanded combo {} → {} chars",
            result.combo_id,
            result.text.len()
        );
        Ok(result)
    }
}

/// Announces the keys before they are pressed, so that they are not mistaken for
/// those of the user.
struct AnnouncedKeyboard<'a> {
    keyboard: &'a mut dyn Keyboard,
    suppression: &'a mut Suppression,
}

impl Keyboard for AnnouncedKeyboard<'_> {
    fn wait_for_application(&mut self) {
        self.keyboard.wait_for_application();
    }

    fn delete_backwards(&mut self, count: usize) -> Result<(), SubstitutionError> {
        self.wait_for_application();
        // This has to be the last moment: finding out the active application or
        // reading the clipboard can take longer than typing the next characters.
        if !self.suppression.is_word_in_place() {
            return Err(SubstitutionError::Interrupted);
        }
        self.suppression.expect_backspace(count);
        self.keyboard.delete_backwards(count)?;
        self.suppression.set_replaced();
        Ok(())
    }

    fn paste(&mut self) -> Result<(), SubstitutionError> {
        self.suppression.expect_paste();
        self.keyboard.paste()
    }

    fn type_text(&mut self, text: &str) -> Result<(), SubstitutionError> {
        self.suppression.expect_text(text);
        self.keyboard.type_text(text)
    }

    fn move_left(&mut self, count: usize) -> Result<(), SubstitutionError> {
        self.suppression.expect_left(count);
        self.keyboard.move_left(count)
    }
}

impl EngineManager {
    /// Creates a new EngineManager with default configuration. This cannot fail
    /// and does not access the clipboard yet, see `connect_clipboard`.
    pub fn new() -> Self {
        Self::with_parts(EngineParts::system())
    }

    pub(crate) fn with_parts(parts: EngineParts) -> Self {
        let inner = EngineInner {
            create_hook: parts.create_hook,
            input_manager: InputManager::new(),
            pipeline: Arc::new(ExpansionPipeline::with_defaults()),
            status: EngineStatus::Stopped,
            platform: parts.platform,
            paste_method: PasteMethod::default_on(parts.platform),
            has_exclusions: false,
            focused_windows: HashSet::new(),
        };
        let output = Output {
            clipboard: SystemClipboard {
                connect: parts.connect_clipboard,
                manager: None,
            },
            keyboard: parts.keyboard,
        };
        Self {
            shared: Arc::new(Shared {
                inner: Mutex::new(inner),
                output: Mutex::new(output),
                active_app: ActiveApp::new(parts.focus_detector),
                play_sound: parts.play_sound,
                is_window_focused: OnceLock::new(),
            }),
            on_combo_used: None,
        }
    }

    /// Registers a callback to be invoked when a combo is successfully used. It
    /// has to be registered before the engine is started and may use the engine.
    pub fn on_combo_used<F>(&mut self, callback: F)
    where
        F: Fn(uuid::Uuid) + Send + Sync + 'static,
    {
        self.on_combo_used = Some(Arc::new(callback));
    }

    /// Loads combos into the expansion engine.
    pub fn load_combos(&self, combos: &[Combo]) -> Result<(), EngineError> {
        let mut inner = self.shared.inner()?;
        Arc::make_mut(&mut inner.pipeline).load_combos(combos);
        tracing::info!("Loaded {} combos into expansion engine", combos.len());
        Ok(())
    }

    /// Applies preferences to the expansion engine.
    pub fn apply_preferences(&self, prefs: &Preferences) -> Result<(), EngineError> {
        // The windows of MuttonText are always excluded. Normally, their events
        // say so, see `set_own_window_focused`.
        let is_own = |app: &String| app.eq_ignore_ascii_case(OWN_APP_NAME);
        let mut prefs = prefs.clone();
        let has_exclusions = !prefs.excluded_apps.iter().all(is_own);
        if !prefs.excluded_apps.iter().any(is_own) {
            prefs.excluded_apps.push(OWN_APP_NAME.to_string());
        }

        let mut inner = self.shared.inner()?;
        Arc::make_mut(&mut inner.pipeline).apply_preferences(&prefs);
        inner.paste_method = prefs.paste_method;
        inner.has_exclusions = has_exclusions;
        inner.input_manager.discard_buffer();
        tracing::info!(
            "Applied preferences to expansion engine (paste_method: {:?}, excluded_apps: {:?})",
            prefs.paste_method,
            prefs.excluded_apps
        );
        Ok(())
    }

    /// Starts the expansion engine.
    ///
    /// This begins listening for keystrokes and will automatically expand
    /// matching keywords. Whether the system lets us listen may only turn out
    /// later, see `EngineStatus::Failed`.
    pub fn start(&self) -> Result<(), EngineError> {
        let mut inner = self.shared.inner()?;
        if matches!(inner.status(), EngineStatus::Running | EngineStatus::Paused) {
            return Err(EngineError::AlreadyRunning);
        }
        self.start_hook(&mut inner)
    }

    fn start_hook(&self, inner: &mut EngineInner) -> Result<(), EngineError> {
        // The engine must not keep itself alive.
        let shared = Arc::downgrade(&self.shared);
        let on_combo_used = self.on_combo_used.clone();
        inner.input_manager.on_buffer_change(move |word| {
            if let Some(shared) = shared.upgrade() {
                shared.on_word(word, on_combo_used.as_ref());
            }
        });
        inner.start()
    }

    /// Stops the expansion engine.
    pub fn stop(&self) -> Result<(), EngineError> {
        let mut inner = self.shared.inner()?;
        if inner.status == EngineStatus::Stopped {
            return Err(EngineError::NotRunning);
        }
        inner.stop()
    }

    /// Restarts the engine (stop + start with fresh hook).
    pub fn restart(&self) -> Result<(), EngineError> {
        let mut inner = self.shared.inner()?;
        inner.stop()?;
        self.start_hook(&mut inner)
    }

    /// Opens the clipboard ahead of the first expansion, to find out whether it
    /// is available. Expansions fall back to typing while it is not.
    ///
    /// This waits for a running expansion, so it is only meant for the startup.
    pub fn connect_clipboard(&self) -> Result<(), EngineError> {
        self.shared.output().clipboard.get()?;
        Ok(())
    }

    /// Pauses the expansion engine (hook keeps running but expansions don't fire).
    pub fn pause(&self) -> Result<(), EngineError> {
        let mut inner = self.shared.inner()?;
        if inner.status() != EngineStatus::Running {
            return Err(EngineError::NotRunning);
        }
        inner.input_manager.pause();
        inner.status = EngineStatus::Paused;
        tracing::info!("Expansion engine paused");
        Ok(())
    }

    /// Resumes the expansion engine from paused state.
    pub fn resume(&self) -> Result<(), EngineError> {
        let mut inner = self.shared.inner()?;
        if inner.status() != EngineStatus::Paused {
            return Err(EngineError::NotRunning);
        }
        inner.input_manager.resume();
        inner.status = EngineStatus::Running;
        tracing::info!("Expansion engine resumed");
        Ok(())
    }

    /// Returns the current engine status.
    pub fn status(&self) -> Result<EngineStatus, EngineError> {
        Ok(self.shared.inner()?.status())
    }

    /// Has to be called when a window of this application gets or loses the focus.
    /// Nothing is expanded in it.
    pub fn set_own_window_focused(&self, label: &str, is_focused: bool) {
        let Ok(mut inner) = self.shared.inner() else {
            return;
        };
        let has_changed = if is_focused {
            inner.focused_windows.insert(label.to_string())
        } else {
            inner.focused_windows.remove(label)
        };
        if has_changed {
            inner.input_manager.start_new_word();
        }
    }

    /// Registers a function that returns whether a window of this application really
    /// has the focus. If the system does not say that a window has lost it, for
    /// example because the window was hidden, nothing would be expanded any more.
    ///
    /// It is called on the thread of an expansion, without any lock, and only if a
    /// window should have the focus. Only the first call of this has an effect.
    pub fn set_window_check<F>(&self, is_focused: F)
    where
        F: Fn(&str) -> bool + Send + Sync + 'static,
    {
        let _ = self.shared.is_window_focused.set(Box::new(is_focused));
    }

    /// Returns whether applications can be excluded on this platform.
    pub fn supports_exclusions(&self) -> bool {
        self.shared.active_app.is_supported()
    }

    /// Returns messages for the user about what does not work at the moment.
    pub fn warnings(&self) -> Vec<String> {
        let failure = match self.status() {
            Ok(EngineStatus::Failed(reason)) => {
                Some(format!("Text expansion does not work: {reason}."))
            }
            Ok(_) => None,
            Err(e) => {
                tracing::error!("The engine is not available: {}", e);
                Some(
                    "Text expansion does not work after an internal error. Restart MuttonText."
                        .into(),
                )
            }
        };
        let problem = self.shared.active_app.problem();
        failure.into_iter().chain(problem).collect()
    }
}

#[cfg(test)]
impl EngineManager {
    /// Makes every later call fail, as after a panic in the engine.
    pub fn break_for_testing(&self) {
        let shared = self.shared.clone();
        let panicked = std::thread::spawn(move || {
            let _guard = shared.inner.lock().unwrap();
            panic!("breaking the engine on purpose");
        });
        assert!(panicked.join().is_err());
    }

    /// Returns the snippet the engine would expand for `typed` in `app`.
    pub fn match_for_testing(&self, typed: &str, app: Option<&str>) -> Option<String> {
        let inner = self.shared.inner().unwrap();
        inner.pipeline.process_buffer(typed, app).map(|m| m.snippet)
    }
}

impl Default for EngineManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managers::active_app::ACTIVE_APP_CACHE_DURATION;
    use crate::managers::clipboard_manager::mock::MockClipboard;
    use crate::managers::substitution::mock::{MockKeyboard, Pressed};
    use crate::managers::substitution::SubstitutionConfig;
    use crate::models::combo::ComboBuilder;
    use crate::models::matching::MatchingMode;
    use crate::platform::keyboard_hook::{Key, KeyEvent, KeyEventType, Modifiers, WindowInfo};
    use crate::platform::mock::{MockFocusDetector, MockKeyboardHook};
    use rdev::EventType::{KeyPress, KeyRelease};
    use rdev::Key as RK;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{channel, Receiver};
    use std::time::Instant;

    /// Long enough for any thread to get its turn.
    const TIMEOUT: Duration = Duration::from_secs(20);

    fn wait_until(what: &str, condition: impl Fn() -> bool) {
        let started = Instant::now();
        while !condition() {
            assert!(started.elapsed() < TIMEOUT, "waited in vain: {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Returns false if this thread has the lock already. The other threads of a test
    /// take it now and then as well, but only for a moment.
    fn can_lock(shared: &Shared) -> bool {
        let started = Instant::now();
        while shared.inner.try_lock().is_err() {
            if started.elapsed() >= TIMEOUT {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        true
    }

    /// Runs `action` on another thread. Fails if it does not return in time.
    fn must_return<T: Send + 'static>(
        what: &str,
        action: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let (sender, result) = channel();
        std::thread::spawn(move || sender.send(action()));
        let result = result.recv_timeout(TIMEOUT);
        result.unwrap_or_else(|_| panic!("blocked: {what}"))
    }

    fn press(hook: &MockKeyboardHook, key: Key) {
        let event = KeyEvent::new(key, KeyEventType::Press, Modifiers::default());
        hook.inject_event(event);
    }

    fn type_char(hook: &MockKeyboardHook, c: char) {
        match c {
            ' ' => press(hook, Key::Space),
            c => press(hook, Key::Char(c)),
        }
    }

    /// On Linux, the hook also reports the keys that the engine presses.
    fn echo(hook: &MockKeyboardHook, pressed: &Pressed) {
        match pressed {
            Pressed::Delete(count) => (0..*count).for_each(|_| press(hook, Key::Backspace)),
            Pressed::Left(count) => (0..*count).for_each(|_| press(hook, Key::Left)),
            Pressed::Type(text) => text.chars().for_each(|c| type_char(hook, c)),
            Pressed::Paste(_) => shortcut(hook, RK::KeyV),
        }
    }

    /// Presses a key while Ctrl is held down.
    fn shortcut(hook: &MockKeyboardHook, key: RK) {
        for event in [
            KeyPress(RK::ControlLeft),
            KeyPress(key),
            KeyRelease(key),
            KeyRelease(RK::ControlLeft),
        ] {
            hook.inject_rdev_event(event);
        }
    }

    /// The preferences of a new user, on the same platform as `TestEngine::new`.
    /// `Preferences::default` depends on the one that the test runs on.
    fn preferences() -> Preferences {
        Preferences::default_on(Platform::Linux)
    }

    /// A running engine with mocks around it.
    struct TestEngine {
        engine: Arc<EngineManager>,
        hook: MockKeyboardHook,
        focus: MockFocusDetector,
        clipboard: MockClipboard,
        pressed: Arc<Mutex<Vec<Pressed>>>,
        /// The used combos and whether the engine was available at that moment.
        used: Receiver<(uuid::Uuid, bool)>,
        /// How often the sound was played.
        sounds: Arc<AtomicUsize>,
    }

    impl TestEngine {
        /// An engine as on Linux.
        fn new(combos: &[Combo]) -> Self {
            Self::on(Platform::Linux, combos)
        }

        fn on(platform: Platform, combos: &[Combo]) -> Self {
            Self::with_parts(platform, combos, None, || {}, |_| Ok(()))
        }

        fn with_detector(combos: &[Combo], detector: impl FocusDetector + 'static) -> Self {
            let detector = Some(Box::new(detector) as Box<dyn FocusDetector>);
            Self::with_parts(Platform::Linux, combos, detector, || {}, |_| Ok(()))
        }

        /// `on_wait` is called right before the keyword is deleted.
        fn with_waiting(combos: &[Combo], on_wait: impl FnMut() + Send + 'static) -> Self {
            Self::with_parts(Platform::Linux, combos, None, on_wait, |_| Ok(()))
        }

        /// `on_press` is called before a key is pressed, which it can prevent.
        fn with_keyboard(
            combos: &[Combo],
            on_press: impl FnMut(&Pressed) -> Result<(), SubstitutionError> + Send + 'static,
        ) -> Self {
            Self::with_parts(Platform::Linux, combos, None, || {}, on_press)
        }

        fn with_parts(
            platform: Platform,
            combos: &[Combo],
            detector: Option<Box<dyn FocusDetector>>,
            on_wait: impl FnMut() + Send + 'static,
            mut on_press: impl FnMut(&Pressed) -> Result<(), SubstitutionError> + Send + 'static,
        ) -> Self {
            let hook = MockKeyboardHook::new();
            let focus = MockFocusDetector::new();
            let clipboard = MockClipboard::with_text("old");
            let echo_hook = hook.clone();
            let keyboard = MockKeyboard {
                on_press: Some(Box::new(move |pressed| {
                    on_press(pressed)?;
                    echo(&echo_hook, pressed);
                    Ok(())
                })),
                on_wait: Some(Box::new(on_wait)),
                clipboard: clipboard.clone(),
                ..Default::default()
            };
            let pressed = keyboard.pressed.clone();
            let connected = clipboard.clone();
            let sounds = Arc::new(AtomicUsize::new(0));
            let played = sounds.clone();
            let mut engine = EngineManager::with_parts(EngineParts {
                platform,
                focus_detector: detector.unwrap_or_else(|| Box::new(focus.clone())),
                keyboard: Box::new(keyboard),
                connect_clipboard: Box::new(move || Ok(Box::new(connected.clone()))),
                play_sound: Box::new(move || {
                    played.fetch_add(1, Ordering::SeqCst);
                }),
                ..EngineParts::mock(&hook)
            });
            let (sender, used) = channel();
            let shared = Arc::downgrade(&engine.shared);
            engine.on_combo_used(move |id| {
                let shared = shared.upgrade().unwrap();
                let is_available = can_lock(&shared) && !shared.is_expanding();
                let _ = sender.send((id, is_available));
            });
            engine.load_combos(combos).unwrap();
            {
                // Nothing really reads the clipboard, so there is nothing to wait for.
                let mut inner = engine.shared.inner().unwrap();
                let substitution = Arc::make_mut(&mut inner.pipeline).substitution_mut();
                substitution.set_config(SubstitutionConfig {
                    paste_restore_delay_ms: 0,
                    ..Default::default()
                });
            }
            engine.start().unwrap();
            Self {
                engine: Arc::new(engine),
                hook,
                focus,
                clipboard,
                pressed,
                used,
                sounds,
            }
        }

        fn apply(&self, prefs: Preferences) {
            self.engine.apply_preferences(&prefs).unwrap();
        }

        fn set_active_app(&self, app_name: &str) {
            self.focus.set_window_info(WindowInfo {
                app_name: app_name.into(),
                ..Default::default()
            });
        }

        /// Types slowly enough for every expansion to end before the next key.
        /// Returns what the engine has pressed.
        fn type_text(&self, text: &str) -> Vec<Pressed> {
            for c in text.chars() {
                type_char(&self.hook, c);
                wait_until("the end of the expansion", || !self.is_expanding());
            }
            std::mem::take(&mut *self.pressed.lock().unwrap())
        }

        fn is_expanding(&self) -> bool {
            self.engine.shared.is_expanding()
        }

        fn status(&self) -> EngineStatus {
            self.engine.status().unwrap()
        }
    }

    fn combo(keyword: &str, snippet: &str) -> Combo {
        let combo = ComboBuilder::new().keyword(keyword).snippet(snippet);
        combo.build().unwrap()
    }

    fn pasted(keyword_len: usize, text: &str) -> Vec<Pressed> {
        vec![
            Pressed::Delete(keyword_len),
            Pressed::Paste(Some(text.into())),
        ]
    }

    // ── From the typed keys to the pressed keys ───────────────────

    #[test]
    fn test_what_is_pressed_for_a_keyword() {
        let mut loose = combo("lo", "Low");
        loose.matching_mode = MatchingMode::Loose;
        let mut case_sensitive = combo("Cs", "Case");
        case_sensitive.case_sensitive = true;
        let combos = [
            combo("sig", "Bye"),
            loose,
            case_sensitive,
            combo("name", "Zoë"),
            combo("greet", "Hi #{combo:name}#{cursor}!\n"),
            combo("clip", "<#{clipboard}>"),
            combo("empty", "#{cursor}"),
        ];
        let greeting = [pasted(5, "Hi Zoë!\n"), vec![Pressed::Left(2)]].concat();
        for (typed, expected) in [
            ("sig", pasted(3, "Bye")),
            ("SIG", pasted(3, "Bye")),
            ("x sig", pasted(3, "Bye")),
            ("xsig", vec![]),
            ("si g", vec![]),
            ("lo", pasted(2, "Low")),
            ("xlo", pasted(2, "Low")),
            ("Cs", pasted(2, "Case")),
            ("cs", vec![]),
            ("greet", greeting),
            ("clip", pasted(4, "<old>")),
            ("empty", vec![Pressed::Delete(5)]),
            // Every one of them, and nothing for the text that was inserted
            ("sig sig", [pasted(3, "Bye"), pasted(3, "Bye")].concat()),
        ] {
            let test = TestEngine::new(&combos);
            assert_eq!(test.type_text(typed), expected, "{typed}");
            assert_eq!(test.clipboard.text().as_deref(), Some("old"), "{typed}");
        }
    }

    #[test]
    fn test_snippet_with_its_own_keyword_is_expanded_once() {
        let combos = [combo("sig", "a sig")];
        for paste_method in [PasteMethod::Clipboard, PasteMethod::SimulateKeystrokes] {
            let test = TestEngine::new(&combos);
            test.apply(Preferences {
                paste_method,
                ..preferences()
            });
            assert_eq!(test.type_text("sig").len(), 2, "{paste_method:?}");
            assert_eq!(test.type_text(" x").len(), 0, "{paste_method:?}");
        }
    }

    #[test]
    fn test_snippet_is_typed_if_wanted_or_without_a_clipboard() {
        let expected = [Pressed::Delete(3), Pressed::Type("Bye".into())];
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        test.apply(Preferences {
            paste_method: PasteMethod::SimulateKeystrokes,
            ..preferences()
        });
        assert_eq!(test.type_text("sig"), expected);

        let test = TestEngine::new(&[combo("sig", "Bye")]);
        test.engine.shared.output().clipboard.connect =
            Box::new(|| Err(ClipboardError::AccessFailed("no display".into())));
        assert_eq!(test.type_text("sig"), expected);
    }

    /// How a snippet is inserted on every platform. This includes macOS, where a new
    /// user's snippets are typed and the clipboard is not used at all.
    #[test]
    fn test_insertion_on_every_platform() {
        use PasteMethod::{Clipboard, SimulateKeystrokes, XdotoolType};
        #[derive(Debug, Clone, Copy, PartialEq)]
        enum UserClipboard {
            Readable,
            Unreadable,
            Missing,
        }
        // The preference, if the user has changed it, and whether it means to paste
        for (platform, method, pastes) in [
            (Platform::Linux, None, true),
            (Platform::Linux, Some(Clipboard), true),
            (Platform::Linux, Some(SimulateKeystrokes), false),
            (Platform::Linux, Some(XdotoolType), false),
            (Platform::MacOs, None, false),
            (Platform::MacOs, Some(Clipboard), true),
            (Platform::MacOs, Some(SimulateKeystrokes), false),
            (Platform::MacOs, Some(XdotoolType), true),
            (Platform::Other, None, true),
            (Platform::Other, Some(Clipboard), true),
            (Platform::Other, Some(SimulateKeystrokes), false),
            (Platform::Other, Some(XdotoolType), false),
        ] {
            for clipboard in [
                UserClipboard::Readable,
                UserClipboard::Unreadable,
                UserClipboard::Missing,
            ] {
                // Typing a line break may not be the same as pasting it.
                for (snippet, can_be_typed_instead) in [("Bye", true), ("a\nb", false)] {
                    let test = TestEngine::on(platform, &[combo("sig", snippet)]);
                    if let Some(paste_method) = method {
                        test.apply(Preferences {
                            paste_method,
                            ..Preferences::default_on(platform)
                        });
                    }
                    match clipboard {
                        UserClipboard::Readable => {}
                        UserClipboard::Unreadable => {
                            test.clipboard.state().hangs_after = Some(0);
                        }
                        UserClipboard::Missing => {
                            test.engine.shared.output().clipboard.connect =
                                Box::new(|| Err(ClipboardError::AccessFailed("no display".into())));
                        }
                    }
                    let is_pasted = pastes
                        && match clipboard {
                            UserClipboard::Readable => true,
                            UserClipboard::Unreadable => !can_be_typed_instead,
                            UserClipboard::Missing => false,
                        };
                    let expected = match is_pasted {
                        true => Pressed::Paste(Some(snippet.into())),
                        false => Pressed::Type(snippet.into()),
                    };
                    let context = format!("{platform:?} {method:?} {clipboard:?} {snippet:?}");
                    let pressed = test.type_text("sig");
                    assert_eq!(pressed, [Pressed::Delete(3), expected], "{context}");
                    if !pastes {
                        let state = test.clipboard.state();
                        assert_eq!((state.reads, state.writes), (0, 0), "{context}");
                    }
                }
            }
        }
    }

    #[test]
    fn test_sound_is_played_for_an_expansion_if_the_user_wants_it() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        let sounds = || test.sounds.load(Ordering::SeqCst);
        assert_eq!(test.type_text("sig").len(), 2);
        assert_eq!(sounds(), 0);

        test.apply(Preferences {
            play_sound: true,
            ..Default::default()
        });
        test.type_text(" si");
        assert_eq!(sounds(), 0);
        test.type_text("g sig");
        assert_eq!(sounds(), 2);
    }

    #[test]
    fn test_no_sound_is_played_if_nothing_was_inserted() {
        let error = || SubstitutionError::SimulationFailed("mock".into());
        let test = TestEngine::with_keyboard(&[combo("sig", "Bye")], move |_| Err(error()));
        test.apply(Preferences {
            play_sound: true,
            ..Default::default()
        });
        test.type_text("sig");
        assert!(test.used.try_recv().is_err());
        assert_eq!(test.sounds.load(Ordering::SeqCst), 0);
    }

    // ── Privacy ───────────────────────────────────────────────────

    /// Collects what the whole test run logs, at every level.
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Log {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Passwords are typed and copied as well, so nothing of this may be logged,
    /// not even with RUST_LOG=trace. "zq7" is part of all texts of this test.
    #[test]
    fn test_what_the_user_types_inserts_or_copies_is_not_logged() {
        let log = Log::default();
        let writer = log.clone();
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .try_init()
            .expect("only one test can collect the log");

        let mut secret = combo(
            "zq7word",
            "zq7a #{clipboard} #{zq7b} #{envVar:ZQ7C} #{combo:zq7d} #{date:zq7e} #{cursor}",
        );
        secret.name = "zq7name".into();
        let test = TestEngine::new(&[secret.clone()]);
        test.clipboard.state().text = Some("zq7copied".into());
        for paste_method in [PasteMethod::Clipboard, PasteMethod::SimulateKeystrokes] {
            test.apply(Preferences {
                paste_method,
                ..Default::default()
            });
            let pressed = format!("{:?}", test.type_text("zq7typed zq7word"));
            assert!(pressed.contains("zq7copied"), "{pressed}");
        }
        let failing = |_: &Pressed| Err(SubstitutionError::SimulationFailed("mock".into()));
        TestEngine::with_keyboard(&[secret.clone()], failing).type_text("zq7word");
        crate::managers::expansion_pipeline::update_usage_stats(&mut secret);

        let log = String::from_utf8_lossy(&log.0.lock().unwrap()).to_lowercase();
        for message in [
            "expanded combo",
            "substitution failed",
            "is inserted as it is",
        ] {
            assert!(log.contains(message), "the log is incomplete: {message}");
        }
        let leaks: Vec<&str> = log.lines().filter(|line| line.contains("zq7")).collect();
        assert_eq!(leaks, Vec::<&str>::new());
    }

    #[test]
    fn test_shortcuts_are_not_typed() {
        let test = TestEngine::new(&[combo("cv", "Curriculum vitae")]);
        shortcut(&test.hook, RK::KeyC);
        shortcut(&test.hook, RK::KeyV);
        assert_eq!(test.type_text(""), []);
        // In the middle of a word
        test.type_text("c");
        shortcut(&test.hook, RK::KeyS);
        assert_eq!(test.type_text("v"), []);
        assert_eq!(test.type_text(" cv"), pasted(2, "Curriculum vitae"));
    }

    #[test]
    fn test_click_starts_a_new_word() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        for (before, after, count) in [("si", "g", 0), ("x", "sig", 2)] {
            test.type_text(before);
            let click = rdev::EventType::ButtonPress(rdev::Button::Left);
            test.hook.inject_rdev_event(click);
            assert_eq!(test.type_text(after).len(), count, "{before} {after}");
        }
    }

    // ── Excluded applications ─────────────────────────────────────

    #[test]
    fn test_excluded_applications() {
        let excluding = |apps: &[&str]| Preferences {
            excluded_apps: apps.iter().map(|app| app.to_string()).collect(),
            ..preferences()
        };
        // The excluded applications, the active one, whether something is expanded,
        // and how often the active application was queried
        for (excluded, active, is_expanded, queries) in [
            (&["keepass"][..], Some("KeePassXC"), false, 1),
            (&["keepass"], Some("Editor"), true, 1),
            (&["keepass"], None, false, 1),
            (&[], Some("KeePassXC"), true, 0),
            (&[], None, true, 0),
            // This is not the choice of the user, so it is not worth a query.
            (&["MuttonText"], None, true, 0),
        ] {
            let test = TestEngine::new(&[combo("sig", "Bye")]);
            test.apply(excluding(excluded));
            match active {
                Some(app) => test.set_active_app(app),
                None => test.focus.fail(),
            }
            let context = format!("{excluded:?} {active:?}");
            // Only a keyword is worth a query.
            assert_eq!(test.type_text("hello world "), [], "{context}");
            assert_eq!(test.focus.queries(), 0, "{context}");
            assert_eq!(!test.type_text("sig").is_empty(), is_expanded, "{context}");
            assert_eq!(test.focus.queries(), queries, "{context}");
            let is_reported = !test.engine.warnings().is_empty();
            assert_eq!(is_reported, active.is_none() && queries > 0, "{context}");
        }
    }

    #[test]
    fn test_exclusions_on_a_platform_without_detection() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        assert!(test.engine.supports_exclusions());
        test.apply(Preferences {
            excluded_apps: vec!["keepass".into()],
            ..preferences()
        });
        test.set_active_app("keepass");
        test.focus.set_unsupported();
        assert!(!test.engine.supports_exclusions());
        assert_eq!(test.type_text("sig"), pasted(3, "Bye"));
        assert!(test.engine.warnings().is_empty());
    }

    #[test]
    fn test_nothing_is_queried_while_expansion_is_disabled_or_there_are_no_combos() {
        for (combos, enabled) in [(vec![combo("sig", "Bye")], false), (vec![], true)] {
            let test = TestEngine::new(&combos);
            test.apply(Preferences {
                enabled,
                excluded_apps: vec!["keepass".into()],
                ..preferences()
            });
            assert_eq!(test.type_text("sig"), []);
            assert_eq!(test.focus.queries(), 0);
        }
    }

    /// Blocks until it is told what the active application is.
    struct SlowDetector {
        is_called: Mutex<std::sync::mpsc::Sender<()>>,
        app_name: Mutex<Receiver<String>>,
    }

    impl FocusDetector for SlowDetector {
        fn get_active_window_info(&self) -> Result<WindowInfo, PlatformError> {
            self.is_called.lock().unwrap().send(()).unwrap();
            let app_name = self.app_name.lock().unwrap().recv_timeout(TIMEOUT);
            Ok(WindowInfo {
                app_name: app_name.unwrap(),
                ..Default::default()
            })
        }
    }

    #[test]
    fn test_keys_during_the_query_are_not_part_of_a_keyword() {
        // The keys during the query, the application, and what happens then
        for (during, app, expected, next) in [
            ("", "Editor", pasted(3, "Bye"), pasted(3, "Bye")),
            // Deleting three characters would leave "signa".
            ("natur", "Editor", vec![], vec![]),
            ("nal ", "Editor", vec![], pasted(3, "Bye")),
            ("natur", "Vault", vec![], vec![]),
            ("nal ", "Vault", vec![], pasted(3, "Bye")),
        ] {
            let (is_called, calls) = channel();
            let (answer, app_name) = channel();
            let detector = SlowDetector {
                is_called: Mutex::new(is_called),
                app_name: Mutex::new(app_name),
            };
            let test = TestEngine::with_detector(&[combo("sig", "Bye")], detector);
            test.apply(Preferences {
                excluded_apps: vec!["vault".into()],
                ..preferences()
            });
            let hook = test.hook.clone();
            must_return("typing", move || {
                "sig".chars().for_each(|c| type_char(&hook, c));
            });
            calls.recv_timeout(TIMEOUT).unwrap();
            // The input is already ignored, and the hook is not blocked.
            assert!(test.is_expanding());
            let hook = test.hook.clone();
            must_return("typing during the query", move || {
                during.chars().for_each(|c| type_char(&hook, c));
            });
            assert_eq!(test.type_text(""), [], "it is still waiting");
            answer.send(app.to_string()).unwrap();
            wait_until("the end", || !test.is_expanding());
            assert_eq!(test.type_text(""), expected, "{during:?} {app}");

            answer.send("Editor".into()).unwrap();
            std::thread::sleep(ACTIVE_APP_CACHE_DURATION);
            assert_eq!(test.type_text("sig"), next, "{during:?} {app}");
        }
    }

    /// The application would delete something else than the keyword.
    #[test]
    fn test_keyword_is_kept_if_the_cursor_has_moved() {
        type Action = fn(&TestEngine);
        let actions: [(&str, Action); 5] = [
            ("click", |test| {
                let click = rdev::EventType::ButtonPress(rdev::Button::Left);
                test.hook.inject_rdev_event(click);
            }),
            ("arrow", |test| press(&test.hook, Key::Left)),
            ("backspace", |test| press(&test.hook, Key::Backspace)),
            ("shortcut", |test| shortcut(&test.hook, RK::Tab)),
            ("window of this application", |test| {
                test.engine.set_own_window_focused("main", true);
                test.engine.set_own_window_focused("main", false);
            }),
        ];
        for (name, action) in actions {
            let (is_waiting, waiting) = channel();
            let (go_on, continued) = channel::<()>();
            let test = TestEngine::with_waiting(&[combo("sig", "Bye")], move || {
                is_waiting.send(()).unwrap();
                let _ = continued.recv_timeout(TIMEOUT);
            });
            "sig".chars().for_each(|c| type_char(&test.hook, c));
            waiting.recv_timeout(TIMEOUT).unwrap();
            action(&test);
            drop(go_on);
            wait_until("the end", || !test.is_expanding());
            assert_eq!(test.type_text(""), [], "{name}");
            assert_eq!(test.clipboard.text().as_deref(), Some("old"), "{name}");
            test.type_text(" ");
            assert!(test.used.try_recv().is_err(), "{name}");
        }
    }

    #[test]
    fn test_nothing_is_expanded_in_the_own_windows() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        test.engine.set_own_window_focused("main", true);
        assert_eq!(test.type_text("sig"), []);
        // The events of two windows can come in any order.
        test.engine.set_own_window_focused("picker", true);
        test.engine.set_own_window_focused("main", false);
        assert_eq!(test.type_text(" sig"), []);
        test.type_text(" si");
        test.engine.set_own_window_focused("picker", false);
        assert_eq!(test.type_text("g"), []);
        assert_eq!(test.type_text(" sig"), pasted(3, "Bye"));
        // What is typed in the next window is a new word.
        test.type_text(" x");
        test.engine.set_own_window_focused("main", true);
        test.engine.set_own_window_focused("main", false);
        assert_eq!(test.type_text("sig"), pasted(3, "Bye"));
        assert_eq!(test.focus.queries(), 0);
    }

    /// Some systems do not say that a window has lost the focus if it is hidden.
    #[test]
    fn test_missed_event_does_not_disable_the_expansion() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        let focused = Arc::new(Mutex::new(vec!["main", "picker"]));
        let (windows, shared) = (focused.clone(), test.engine.shared.clone());
        test.engine.set_window_check(move |label| {
            // This waits for the main thread, which may be waiting for the engine.
            assert!(can_lock(&shared));
            windows.lock().unwrap().contains(&label)
        });
        test.engine.set_own_window_focused("main", true);
        test.engine.set_own_window_focused("picker", true);
        assert_eq!(test.type_text(" sig"), []);
        focused.lock().unwrap().remove(0);
        assert_eq!(test.type_text(" sig"), []);
        focused.lock().unwrap().clear();
        assert_eq!(test.type_text(" sig"), pasted(3, "Bye"));
        // The windows can be used again.
        focused.lock().unwrap().push("main");
        assert_eq!(test.type_text(" sig"), []);
    }

    // ── Pausing, stopping and failing ─────────────────────────────

    #[test]
    fn test_paused_engine() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        test.type_text("si");
        test.engine.pause().unwrap();
        assert_eq!(test.status(), EngineStatus::Paused);
        assert_eq!(test.type_text("g sig"), []);
        test.type_text(" si");
        test.engine.resume().unwrap();
        assert_eq!(test.status(), EngineStatus::Running);
        assert_eq!(test.type_text("g"), []);
        assert_eq!(test.type_text(" sig"), pasted(3, "Bye"));
    }

    #[test]
    fn test_new_preferences_discard_the_current_word() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        test.type_text("si");
        for enabled in [false, true] {
            test.apply(Preferences {
                enabled,
                ..preferences()
            });
        }
        assert_eq!(test.type_text("g"), []);
        assert_eq!(test.type_text(" sig"), pasted(3, "Bye"));
    }

    #[test]
    fn test_engine_can_be_started_again() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        let engine = &test.engine;
        assert!(matches!(engine.start(), Err(EngineError::AlreadyRunning)));
        type Again = fn(&EngineManager) -> Result<(), EngineError>;
        let ways: [(&str, Again); 4] = [
            ("stop and start", |e| e.stop().and_then(|()| e.start())),
            ("restart", |e| e.restart()),
            ("restart twice", |e| e.restart().and_then(|()| e.restart())),
            ("restart while paused", |e| {
                e.pause().and_then(|()| e.restart())
            }),
        ];
        for (name, again) in ways {
            test.type_text(" si");
            again(engine).unwrap();
            assert_eq!(test.status(), EngineStatus::Running, "{name}");
            // Each key counts once.
            assert_eq!(test.type_text("sig"), pasted(3, "Bye"), "{name}");
        }
        engine.stop().unwrap();
        assert_eq!(test.status(), EngineStatus::Stopped);
        assert!(matches!(engine.stop(), Err(EngineError::NotRunning)));
        assert_eq!(test.type_text("sig"), []);
    }

    #[test]
    fn test_failure_of_the_hook_is_reported() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        assert_eq!(test.engine.warnings(), Vec::<String>::new());
        type Command = fn(&EngineManager) -> Result<(), EngineError>;
        let commands: [(&str, Command); 3] = [
            ("start", |e| e.start()),
            ("restart", |e| e.restart()),
            ("stop", |e| e.stop()),
        ];
        for (name, command) in commands {
            test.hook.fail("no display");
            let failed = EngineStatus::Failed("no display".into());
            assert_eq!(test.status(), failed, "{name}");
            let warnings = test.engine.warnings();
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            assert!(warnings[0].contains("no display"), "{warnings:?}");
            assert!(test.engine.pause().is_err());
            command(&test.engine).unwrap();
            assert_eq!(test.engine.warnings(), Vec::<String>::new(), "{name}");
        }
        assert_eq!(test.status(), EngineStatus::Stopped);
    }

    #[test]
    fn test_panic_in_the_engine_is_reported() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        test.engine.break_for_testing();
        assert_eq!(test.type_text("sig"), []);
        let warnings = test.engine.warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("Restart MuttonText"), "{warnings:?}");
    }

    #[test]
    fn test_use_of_a_combo_is_reported_while_the_engine_is_available() {
        let sig = combo("sig", "Bye");
        let test = TestEngine::new(std::slice::from_ref(&sig));
        test.type_text("sig");
        assert_eq!(test.used.recv_timeout(TIMEOUT), Ok((sig.id, true)));
        assert!(test.used.try_recv().is_err());
    }

    #[test]
    fn test_failed_expansion() {
        for (failing, pressed, next) in [
            // The keyword is still there, so the word goes on.
            (Pressed::Delete(3), vec![], vec![]),
            (
                Pressed::Paste(Some("Bye".into())),
                vec![Pressed::Delete(3)],
                pasted(3, "Bye"),
            ),
        ] {
            for panics in [false, true] {
                let mut will_fail = Some(failing.clone());
                let test = TestEngine::with_keyboard(&[combo("sig", "Bye")], move |pressed| {
                    if will_fail.as_ref() == Some(pressed) {
                        will_fail = None;
                        assert!(!panics, "on purpose");
                        return Err(SubstitutionError::SimulationFailed("mock".into()));
                    }
                    Ok(())
                });
                assert_eq!(test.type_text("sig"), pressed);
                assert_eq!(test.status(), EngineStatus::Running);
                assert_eq!(test.clipboard.text().as_deref(), Some("old"));
                assert_eq!(test.type_text("sig"), next, "{failing:?}");
                test.type_text(" ");
                assert_eq!(test.type_text("sig"), pasted(3, "Bye"));
                // Only the successful ones count.
                let expected = if next.is_empty() { 1 } else { 2 };
                for _ in 0..expected {
                    test.used.recv_timeout(TIMEOUT).unwrap();
                }
                assert!(test.used.try_recv().is_err());
            }
        }
    }

    // ── Locks ─────────────────────────────────────────────────────

    #[test]
    fn test_commands_do_not_wait_for_an_expansion() {
        let (has_begun, beginning) = channel();
        let (go_on, end) = channel::<()>();
        let test = TestEngine::with_keyboard(&[combo("sig", "Bye")], move |_| {
            // Like a program that hangs
            has_begun.send(()).unwrap();
            let _ = end.recv_timeout(TIMEOUT * 2);
            Ok(())
        });
        "sig".chars().for_each(|c| type_char(&test.hook, c));
        beginning.recv_timeout(TIMEOUT).unwrap();

        let engine = test.engine.clone();
        must_return("a command during an expansion", move || {
            engine.load_combos(&[combo("new", "text")]).unwrap();
            engine.apply_preferences(&preferences()).unwrap();
            engine.pause().unwrap();
            engine.resume().unwrap();
            engine.set_own_window_focused("main", false);
            engine.warnings();
            engine.restart().unwrap();
            engine.stop().unwrap();
            assert_eq!(engine.status().unwrap(), EngineStatus::Stopped);
        });
        let hook = test.hook.clone();
        must_return("a key during an expansion", move || type_char(&hook, 'x'));

        drop(go_on);
        wait_until("the end", || !test.is_expanding());
        // It has used the combos from the beginning.
        assert_eq!(test.type_text(""), pasted(3, "Bye"));
    }

    /// In the wrong order, a key would wait for the command and the other way round.
    #[test]
    fn test_key_and_command_do_not_wait_for_each_other() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        let (shared, hook) = (test.engine.shared.clone(), test.hook.clone());
        must_return("a command and a key at the same time", move || {
            let inner = shared.inner.lock().unwrap();
            let key = std::thread::spawn(move || type_char(&hook, 's'));
            // From now on, the key waits for the engine.
            wait_until("the key", || inner.input_manager.buffer() == "s");
            inner.input_manager.pause();
            inner.input_manager.resume();
            drop(inner);
            key.join().unwrap();
        });
    }

    #[test]
    fn test_typing_and_commands_at_the_same_time() {
        let test = TestEngine::new(&[combo("sig", "Bye")]);
        let (hook, engine) = (test.hook.clone(), test.engine.clone());
        must_return("typing and commands at the same time", move || {
            let typing = std::thread::spawn(move || {
                "sig x"
                    .chars()
                    .cycle()
                    .take(2000)
                    .for_each(|c| type_char(&hook, c));
            });
            while !typing.is_finished() {
                engine.pause().unwrap();
                engine.apply_preferences(&preferences()).unwrap();
                engine.resume().unwrap();
                engine.restart().unwrap();
            }
            typing.join().unwrap();
        });
        wait_until("the end", || !test.is_expanding());
        test.type_text(" ");
        assert_eq!(test.type_text("sig"), pasted(3, "Bye"));
    }

    // ── Parts ─────────────────────────────────────────────────────

    #[test]
    fn test_new_engine_is_stopped() {
        assert_eq!(
            EngineManager::new().status().unwrap(),
            EngineStatus::Stopped
        );
    }

    #[test]
    fn test_clipboard_is_connected_when_it_is_available() {
        let attempts = Arc::new(Mutex::new(0));
        let counter = attempts.clone();
        let engine = EngineManager::with_parts(EngineParts {
            connect_clipboard: Box::new(move || {
                let mut attempts = counter.lock().unwrap();
                *attempts += 1;
                match *attempts {
                    1 | 2 => Err(ClipboardError::AccessFailed("no display".into())),
                    _ => Ok(Box::new(MockClipboard::default())),
                }
            }),
            ..EngineParts::mock(&MockKeyboardHook::new())
        });
        // It is not needed for this.
        engine.start().unwrap();
        assert_eq!(*attempts.lock().unwrap(), 0);
        for _ in 0..2 {
            let error = engine.connect_clipboard().unwrap_err();
            assert!(error.to_string().contains("no display"), "{error}");
        }
        for _ in 0..2 {
            engine.connect_clipboard().unwrap();
        }
        assert_eq!(*attempts.lock().unwrap(), 3);
    }

    #[test]
    fn test_methods_that_paste_on_every_platform() {
        use PasteMethod::{Clipboard, SimulateKeystrokes, XdotoolType};
        for (platform, methods) in [
            (Platform::Linux, &[Clipboard][..]),
            (Platform::MacOs, &[Clipboard, XdotoolType]),
            (Platform::Other, &[Clipboard]),
        ] {
            for method in [Clipboard, SimulateKeystrokes, XdotoolType] {
                let expected = methods.contains(&method);
                assert_eq!(uses_paste(method, platform), expected, "{platform:?}");
            }
        }
    }
}
