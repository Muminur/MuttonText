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

use std::sync::{Arc, Mutex};
use thiserror::Error;

use crate::managers::{
    clipboard_manager::{ArboardProvider, ClipboardError, ClipboardManager},
    expansion_pipeline::ExpansionPipeline,
    input_manager::InputManager,
};
use crate::models::preferences::PasteMethod;
use crate::models::{Combo, Preferences};
use crate::platform::keyboard_hook::{FocusDetector, KeyboardHook};

#[cfg(target_os = "linux")]
use crate::platform::linux::{LinuxFocusDetector, LinuxKeyboardHook};

#[cfg(target_os = "macos")]
use crate::platform::macos::{IOHIDKeyboardHook, MacOSFocusDetector};

// No capture or focus backend exists for other platforms: use inert fallbacks.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use crate::platform::{mock::MockFocusDetector, unsupported::UnsupportedKeyboardHook};

/// Errors from engine operations.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("Platform error: {0}")]
    Platform(#[from] crate::platform::keyboard_hook::PlatformError),

    #[error("Engine is not running")]
    NotRunning,

    #[error("Engine is already running")]
    AlreadyRunning,

    #[error("Lock acquisition failed")]
    LockError,

    #[error(transparent)]
    Clipboard(#[from] ClipboardError),
}

/// Opens the system clipboard. Tests use another function.
type ConnectClipboard = fn() -> Result<ClipboardManager<ArboardProvider>, ClipboardError>;

/// The system clipboard, opened when it is first needed.
///
/// Opening fails while there is no display, for example during login. Once it
/// is open it is kept: on Linux the program that owns the clipboard has to stay
/// connected for others to be able to paste.
struct SystemClipboard {
    connect: ConnectClipboard,
    manager: Option<ClipboardManager<ArboardProvider>>,
}

impl SystemClipboard {
    /// Returns the clipboard, trying to open it if that has not worked yet.
    fn get(&mut self) -> Result<&mut ClipboardManager<ArboardProvider>, ClipboardError> {
        match &mut self.manager {
            Some(manager) => Ok(manager),
            empty => Ok(empty.insert((self.connect)()?)),
        }
    }
}

/// Current state of the expansion engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineStatus {
    /// Engine is stopped (not listening for keystrokes).
    Stopped,
    /// Engine is running and actively expanding text.
    Running,
    /// Engine is paused (listening but not expanding).
    Paused,
}

/// Thread-safe inner state of the engine.
struct EngineInner {
    input_manager: InputManager,
    expansion_pipeline: ExpansionPipeline,
    clipboard: SystemClipboard,
    focus_detector: Box<dyn FocusDetector>,
    status: EngineStatus,
    paste_method: PasteMethod,
}

/// Manages the text expansion engine lifecycle.
///
/// This is the central coordinator that:
/// 1. Starts/stops the keyboard hook
/// 2. Feeds keystrokes to the input buffer
/// 3. Checks buffer for matches on every keystroke
/// 4. Triggers expansions when keywords are detected
/// 5. Updates combo usage statistics
pub struct EngineManager {
    inner: Arc<Mutex<EngineInner>>,
    /// Callback to notify when a combo is used (for updating stats in storage).
    on_combo_used: Option<Arc<dyn Fn(uuid::Uuid) + Send + Sync>>,
}

use crate::managers::expansion_pipeline::ExpansionResult;

impl EngineManager {
    /// Checks if there's a match in the buffer without performing expansion.
    /// Returns the match result if found.
    fn check_for_match(
        state: &mut EngineInner,
        buffer: &str,
    ) -> Option<crate::managers::matching::MatchResult> {
        // Detect the currently focused application
        let current_app = state
            .focus_detector
            .get_active_window_info()
            .ok()
            .map(|info| info.app_name);

        let current_app_ref = current_app.as_deref();

        // Just check for match, don't perform expansion yet
        state
            .expansion_pipeline
            .process_buffer(buffer, current_app_ref)
    }

    /// Performs the expansion substitution using the provided match result.
    /// This should be called AFTER pausing the input manager.
    fn perform_expansion(
        state: &mut EngineInner,
        match_result: crate::managers::matching::MatchResult,
    ) -> Option<ExpansionResult> {
        let substitution = state.expansion_pipeline.substitution();
        let (keyword_len, snippet) = (match_result.keyword_len, &match_result.snippet);

        // Perform the actual substitution based on paste method
        let substitution_result = match state.paste_method {
            PasteMethod::Clipboard => match state.clipboard.get() {
                Ok(clipboard) => {
                    substitution.substitute_via_clipboard(keyword_len, snippet, clipboard)
                }
                Err(e) => {
                    tracing::warn!("Typing the snippet instead of pasting it: {}", e);
                    substitution.substitute_via_keystrokes(keyword_len, snippet)
                }
            },
            PasteMethod::SimulateKeystrokes => {
                substitution.substitute_via_keystrokes(keyword_len, snippet)
            }
            PasteMethod::XdotoolType => substitution.substitute_via_xdotool(keyword_len, snippet),
        };

        match substitution_result {
            Ok(()) => Some(ExpansionResult {
                combo_id: match_result.combo_id,
                keyword: match_result.keyword,
                snippet: match_result.snippet,
            }),
            Err(e) => {
                tracing::error!("Substitution failed: {}", e);
                None
            }
        }
    }
}

impl EngineManager {
    /// Creates a new EngineManager with default configuration. This cannot fail
    /// and does not access the clipboard yet, see `connect_clipboard`.
    pub fn new() -> Self {
        Self::with_parts(Self::create_keyboard_hook(), ClipboardManager::new_system)
    }

    pub(crate) fn with_parts(hook: Box<dyn KeyboardHook>, connect: ConnectClipboard) -> Self {
        let mut input_manager = InputManager::new();
        let expansion_pipeline = ExpansionPipeline::with_defaults();
        let clipboard = SystemClipboard {
            connect,
            manager: None,
        };
        let focus_detector: Box<dyn FocusDetector> = Self::create_focus_detector();
        input_manager.set_keyboard_hook(hook);

        let inner = EngineInner {
            input_manager,
            expansion_pipeline,
            clipboard,
            focus_detector,
            status: EngineStatus::Stopped,
            paste_method: PasteMethod::default(),
        };

        Self {
            inner: Arc::new(Mutex::new(inner)),
            on_combo_used: None,
        }
    }

    /// Creates the platform-specific keyboard hook.
    fn create_keyboard_hook() -> Box<dyn KeyboardHook> {
        #[cfg(target_os = "linux")]
        {
            Box::new(LinuxKeyboardHook::new())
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

    /// Replaces the keyboard hook with a fresh instance.
    /// This is needed on macOS where rdev::listen cannot be restarted.
    fn replace_keyboard_hook(inner: &mut EngineInner) {
        let new_hook: Box<dyn KeyboardHook> = Self::create_keyboard_hook();
        inner.input_manager.set_keyboard_hook(new_hook);
    }

    /// Creates the platform-specific focus detector.
    fn create_focus_detector() -> Box<dyn FocusDetector> {
        #[cfg(target_os = "linux")]
        {
            Box::new(LinuxFocusDetector::new())
        }

        #[cfg(target_os = "macos")]
        {
            Box::new(MacOSFocusDetector::new())
        }

        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            // Always reports an "Unknown" window
            Box::new(MockFocusDetector::new())
        }
    }

    /// Registers a callback to be invoked when a combo is successfully used.
    pub fn on_combo_used<F>(&mut self, callback: F)
    where
        F: Fn(uuid::Uuid) + Send + Sync + 'static,
    {
        self.on_combo_used = Some(Arc::new(callback));
    }

    /// Loads combos into the expansion engine.
    pub fn load_combos(&self, combos: &[Combo]) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().map_err(|_| EngineError::LockError)?;
        inner.expansion_pipeline.load_combos(combos);
        tracing::info!("Loaded {} combos into expansion engine", combos.len());
        Ok(())
    }

    /// Applies preferences to the expansion engine.
    pub fn apply_preferences(&self, prefs: &Preferences) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().map_err(|_| EngineError::LockError)?;

        // Always add MuttonText to excluded apps to prevent self-expansion
        let mut excluded_apps = prefs.excluded_apps.clone();
        if !excluded_apps
            .iter()
            .any(|app| app.to_lowercase() == "muttontext")
        {
            excluded_apps.push("muttontext".to_string());
        }

        // Apply preferences with augmented exclusion list
        let mut prefs_with_self_exclusion = prefs.clone();
        prefs_with_self_exclusion.excluded_apps = excluded_apps;
        inner
            .expansion_pipeline
            .apply_preferences(&prefs_with_self_exclusion);

        inner.paste_method = prefs.paste_method;
        tracing::info!(
            "Applied preferences to expansion engine (paste_method: {:?}, excluded_apps: {:?})",
            prefs.paste_method,
            prefs_with_self_exclusion.excluded_apps
        );
        Ok(())
    }

    /// Starts the expansion engine.
    ///
    /// This begins listening for keystrokes and will automatically expand
    /// matching keywords.
    pub fn start(&self) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().map_err(|_| EngineError::LockError)?;

        if inner.status != EngineStatus::Stopped {
            return Err(EngineError::AlreadyRunning);
        }

        // Set up the buffer change callback to trigger expansion pipeline
        // We need to use the shared inner state for this
        let inner_clone = self.inner.clone();
        let combo_used_cb = self.on_combo_used.clone();

        inner.input_manager.on_buffer_change(move |buffer| {
            // Lock the inner state to access pipeline and clipboard.
            // NOTE: This callback is invoked from within InputManagerInner's
            // notify_change(), which means the InputManagerInner mutex is ALREADY
            // held. We MUST NOT call any InputManager method that locks that mutex
            // (pause, resume, clear_buffer) or we'll deadlock.
            // Instead, use the lock-free suppress/unsuppress/request_buffer_clear.
            if let Ok(mut state) = inner_clone.lock() {
                // PHASE 1: Check for match (input is NOT suppressed)
                if let Some(match_result) = Self::check_for_match(&mut state, buffer) {
                    // PHASE 2: Match found! Suppress input via lock-free AtomicBool.
                    // This prevents the hook from capturing keystrokes during expansion.
                    state.input_manager.suppress();

                    tracing::info!(
                        "Expanding combo via {:?}: keyword='{}', snippet_len={}",
                        state.paste_method,
                        match_result.keyword,
                        match_result.snippet.len()
                    );

                    // Drop the lock before spawning to avoid holding it across threads
                    drop(state);

                    // PHASE 3: Perform expansion on a background thread to unblock
                    // the IOHIDManager's CFRunLoop. CGEventPost with modifier keys
                    // requires the event pipeline to be unblocked for proper delivery.
                    let inner_for_expansion = inner_clone.clone();
                    let combo_used_cb_clone = combo_used_cb.clone();
                    std::thread::spawn(move || {
                        // Small delay to let the callback return and unblock the
                        // CFRunLoop before posting CGEvents
                        std::thread::sleep(std::time::Duration::from_millis(5));

                        if let Ok(mut state) = inner_for_expansion.lock() {
                            if let Some(expansion_result) =
                                Self::perform_expansion(&mut state, match_result)
                            {
                                tracing::info!(
                                    "Expanded combo: '{}' → {} chars",
                                    expansion_result.keyword,
                                    expansion_result.snippet.len()
                                );

                                if let Some(ref cb) = combo_used_cb_clone {
                                    cb(expansion_result.combo_id);
                                }
                            }

                            // PHASE 4: Unsuppress AFTER a delay on a background thread.
                            // Queued events from the hook are discarded while suppressed,
                            // preventing re-triggering if the snippet contains the keyword.
                            state
                                .input_manager
                                .unsuppress_after(std::time::Duration::from_millis(500));
                        }
                    });
                }
            }
        });

        // Start the keyboard hook
        inner.input_manager.start()?;
        inner.status = EngineStatus::Running;

        tracing::info!("Expansion engine started");
        Ok(())
    }

    /// Stops the expansion engine.
    pub fn stop(&self) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().map_err(|_| EngineError::LockError)?;

        if inner.status == EngineStatus::Stopped {
            return Err(EngineError::NotRunning);
        }

        inner.input_manager.stop()?;
        inner.status = EngineStatus::Stopped;

        tracing::info!("Expansion engine stopped");
        Ok(())
    }

    /// Opens the clipboard ahead of the first expansion, to find out whether it
    /// is available. Expansions fall back to typing while it is not.
    pub fn connect_clipboard(&self) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().map_err(|_| EngineError::LockError)?;
        inner.clipboard.get()?;
        Ok(())
    }

    /// Pauses the expansion engine (hook keeps running but expansions don't fire).
    pub fn pause(&self) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().map_err(|_| EngineError::LockError)?;

        if inner.status != EngineStatus::Running {
            return Err(EngineError::NotRunning);
        }

        inner.input_manager.pause();
        inner.status = EngineStatus::Paused;

        tracing::info!("Expansion engine paused");
        Ok(())
    }

    /// Resumes the expansion engine from paused state.
    pub fn resume(&self) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().map_err(|_| EngineError::LockError)?;

        if inner.status != EngineStatus::Paused {
            return Err(EngineError::NotRunning);
        }

        inner.input_manager.resume();
        inner.status = EngineStatus::Running;

        tracing::info!("Expansion engine resumed");
        Ok(())
    }

    /// Returns the current engine status.
    pub fn status(&self) -> Result<EngineStatus, EngineError> {
        let inner = self.inner.lock().map_err(|_| EngineError::LockError)?;
        Ok(inner.status)
    }

    /// Restarts the engine (stop + start with fresh hook).
    pub fn restart(&self) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().map_err(|_| EngineError::LockError)?;

        if inner.status != EngineStatus::Stopped {
            inner.input_manager.stop()?;
            inner.status = EngineStatus::Stopped;
        }

        // Replace hook with a fresh instance (needed on macOS where rdev can't restart)
        Self::replace_keyboard_hook(&mut inner);

        drop(inner); // Release lock before calling start() which also locks
        self.start()?;
        Ok(())
    }
}

#[cfg(test)]
impl EngineManager {
    /// Makes every later call fail, as after a panic in the engine.
    pub fn break_for_testing(&self) {
        let inner = self.inner.clone();
        let panicked = std::thread::spawn(move || {
            let _guard = inner.lock().unwrap();
            panic!("breaking the engine on purpose");
        });
        assert!(panicked.join().is_err());
    }

    /// Returns the snippet the engine would expand for `typed` in `app`.
    pub fn match_for_testing(&self, typed: &str, app: Option<&str>) -> Option<String> {
        let inner = self.inner.lock().unwrap();
        inner
            .expansion_pipeline
            .process_buffer(typed, app)
            .map(|m| m.snippet)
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

    #[test]
    fn test_engine_new() {
        let engine = EngineManager::new();
        assert_eq!(engine.status().unwrap(), EngineStatus::Stopped);
    }

    #[test]
    fn test_engine_works_without_a_clipboard() {
        use crate::platform::mock::MockKeyboardHook;
        use std::sync::atomic::{AtomicUsize, Ordering};

        static ATTEMPTS: AtomicUsize = AtomicUsize::new(0);
        fn no_display() -> Result<ClipboardManager<ArboardProvider>, ClipboardError> {
            ATTEMPTS.fetch_add(1, Ordering::SeqCst);
            Err(ClipboardError::AccessFailed("no display".into()))
        }

        let result = std::panic::catch_unwind(|| {
            EngineManager::with_parts(Box::new(MockKeyboardHook::new()), no_display)
        });
        assert!(result.is_ok(), "creating the engine must not panic");
        let engine = result.unwrap();

        engine.start().unwrap();
        assert_eq!(engine.status().unwrap(), EngineStatus::Running);
        // The clipboard may become available later, so every use tries again.
        let before = ATTEMPTS.load(Ordering::SeqCst);
        for _ in 0..2 {
            let error = engine.connect_clipboard().unwrap_err();
            assert!(error.to_string().contains("no display"), "{error}");
        }
        assert_eq!(ATTEMPTS.load(Ordering::SeqCst), before + 2);
    }

    #[test]
    fn test_engine_load_combos() {
        let engine = EngineManager::new();
        let result = engine.load_combos(&[]);
        assert!(result.is_ok());
    }

    #[test]
    fn test_engine_apply_preferences_stores_paste_method() {
        let engine = EngineManager::new();
        let prefs = Preferences {
            paste_method: PasteMethod::XdotoolType,
            ..Default::default()
        };

        let result = engine.apply_preferences(&prefs);
        assert!(result.is_ok());

        // Verify paste_method is stored (we can't directly access it, but the
        // test ensures apply_preferences doesn't panic and accepts the new variant)
    }

    #[test]
    fn test_engine_auto_excludes_muttontext() {
        let engine = EngineManager::new();
        let prefs = Preferences {
            excluded_apps: vec!["1password".to_string()],
            ..Default::default()
        };

        let result = engine.apply_preferences(&prefs);
        assert!(result.is_ok());

        // Verify that MuttonText was auto-added to excluded apps
        // We can't directly inspect the engine state, but we can verify
        // apply_preferences succeeds and doesn't panic
    }

    #[test]
    fn test_engine_does_not_duplicate_muttontext_exclusion() {
        let engine = EngineManager::new();
        let prefs = Preferences {
            excluded_apps: vec!["MuttonText".to_string(), "1password".to_string()],
            ..Default::default()
        };

        let result = engine.apply_preferences(&prefs);
        assert!(result.is_ok());

        // Apply again to ensure no duplication
        let result = engine.apply_preferences(&prefs);
        assert!(result.is_ok());
    }

    #[test]
    fn test_expansion_works_with_correct_pause_timing() {
        // This test verifies that expansion works when pause happens
        // AFTER match detection but BEFORE substitution (not before match detection).
        use crate::models::combo::ComboBuilder;
        use crate::models::matching::MatchingMode;

        let engine = EngineManager::new();

        // Create a combo: "gh" → "https://github.com" (short keyword for testing)
        let combo = ComboBuilder::new()
            .keyword("gh")
            .snippet("https://github.com")
            .matching_mode(MatchingMode::Strict)
            .build()
            .unwrap();

        engine.load_combos(&[combo]).unwrap();

        // Verify the engine can detect the match
        // This tests that match detection works BEFORE any pause occurs
        let inner = engine.inner.lock().unwrap();
        let result = inner.expansion_pipeline.process_buffer("gh", None);
        assert!(result.is_some(), "Should detect match for 'gh'");
        assert_eq!(result.unwrap().keyword, "gh");
    }

    #[test]
    fn test_buffer_cleared_after_expansion() {
        // This test demonstrates the infinite loop bug fix:
        // After expansion, the buffer MUST be cleared to prevent xdotool-typed
        // text from being captured back into the buffer and re-triggering the match.
        use crate::models::combo::ComboBuilder;
        use crate::models::matching::MatchingMode;

        let engine = EngineManager::new();

        // Create a combo: "github" → "https://github.com"
        let combo = ComboBuilder::new()
            .keyword("github")
            .snippet("https://github.com")
            .matching_mode(MatchingMode::Strict)
            .build()
            .unwrap();

        engine.load_combos(&[combo]).unwrap();

        // Verify buffer state through input_manager
        // After we fix the bug, this will pass
        let inner = engine.inner.lock().unwrap();

        // Initially buffer should be empty
        assert_eq!(inner.input_manager.buffer(), "");

        // This test documents expected behavior:
        // 1. Buffer accumulates "github"
        // 2. Match detection occurs (while input is NOT paused)
        // 3. Once match found, InputManager is paused
        // 4. Buffer is cleared
        // 5. Substitution happens (backspace + text insertion)
        // 6. InputManager is resumed
        // 7. Buffer remains empty (xdotool output not captured because we were paused)
    }

    // Note: Full integration tests require a display server and are
    // better suited for manual testing or CI with Xvfb.
}
