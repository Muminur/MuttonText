//! Mock implementations of platform traits for testing.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::platform::keyboard_hook::{
    FocusDetector, KeyEvent, KeyboardHook, ModifierTracker, PlatformError, WindowInfo,
};
use crate::platform::rdev_common::to_key_event;

/// Helper to handle poisoned mutexes gracefully by recovering the inner data.
fn lock_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

type KeyCallback = Arc<dyn Fn(KeyEvent) + Send + Sync>;

// ---------------------------------------------------------------------------
// MockKeyboardHook
// ---------------------------------------------------------------------------

/// A keyboard hook that records calls and lets tests inject events. Clones share
/// their state, so that a test can keep one.
#[derive(Clone, Default)]
pub struct MockKeyboardHook {
    callback: Arc<Mutex<Option<KeyCallback>>>,
    failure: Arc<Mutex<Option<String>>>,
    modifiers: Arc<ModifierTracker>,
    is_hardware_only: bool,
}

impl MockKeyboardHook {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a hook that only gets the keys of the keyboard, like on macOS.
    pub fn hardware_only() -> Self {
        Self {
            is_hardware_only: true,
            ..Self::default()
        }
    }

    /// Simulate a key event as if it came from the OS.
    pub fn inject_event(&self, event: KeyEvent) {
        let callback = lock_mutex(&self.callback).clone();
        if let Some(callback) = callback {
            callback(event);
        }
    }

    /// Returns what the hook calls, like a thread of a hook that ends too late.
    #[cfg(test)]
    pub fn callback_for_testing(&self) -> Arc<dyn Fn(KeyEvent) + Send + Sync> {
        let callback = lock_mutex(&self.callback).clone();
        callback.expect("the hook is running")
    }

    /// Simulates an event of `rdev`, which is translated like on Linux.
    pub fn inject_rdev_event(&self, event: rdev::EventType) {
        if let Some(event) = to_key_event(&event, &self.modifiers) {
            self.inject_event(event);
        }
    }

    /// Lets the running hook fail.
    pub fn fail(&self, reason: &str) {
        *lock_mutex(&self.failure) = Some(reason.into());
        *lock_mutex(&self.callback) = None;
    }
}

impl KeyboardHook for MockKeyboardHook {
    fn start(
        &mut self,
        callback: Box<dyn Fn(KeyEvent) + Send + Sync>,
    ) -> Result<(), PlatformError> {
        if self.is_running() {
            return Err(PlatformError::AlreadyRunning);
        }
        *lock_mutex(&self.failure) = None;
        *lock_mutex(&self.callback) = Some(Arc::from(callback));
        tracing::info!("MockKeyboardHook started");
        Ok(())
    }

    fn stop(&mut self) -> Result<(), PlatformError> {
        let callback = lock_mutex(&self.callback).take();
        callback.ok_or(PlatformError::NotRunning)?;
        tracing::info!("MockKeyboardHook stopped");
        Ok(())
    }

    fn is_running(&self) -> bool {
        lock_mutex(&self.callback).is_some()
    }

    fn failure(&self) -> Option<String> {
        lock_mutex(&self.failure).clone()
    }

    fn modifiers(&self) -> Option<Arc<ModifierTracker>> {
        Some(self.modifiers.clone())
    }

    fn sees_injected_keys(&self) -> bool {
        !self.is_hardware_only
    }
}

// ---------------------------------------------------------------------------
// MockFocusDetector
// ---------------------------------------------------------------------------

/// A focus detector that returns a configurable `WindowInfo`. Clones share their
/// state, so that a test can keep one.
#[derive(Clone, Default)]
pub struct MockFocusDetector {
    /// An error if it is `None`.
    info: Arc<Mutex<Option<WindowInfo>>>,
    queries: Arc<AtomicUsize>,
    is_unsupported: Arc<AtomicBool>,
}

impl MockFocusDetector {
    /// Creates a detector that reports an unknown window.
    pub fn new() -> Self {
        let detector = Self::default();
        detector.set_window_info(WindowInfo::default());
        detector
    }

    /// Set the window info that will be returned by `get_active_window_info`.
    pub fn set_window_info(&self, info: WindowInfo) {
        *lock_mutex(&self.info) = Some(info);
    }

    /// Lets `get_active_window_info` fail from now on.
    pub fn fail(&self) {
        *lock_mutex(&self.info) = None;
    }

    /// Behaves like on a platform without focus detection.
    pub fn set_unsupported(&self) {
        self.is_unsupported.store(true, Ordering::SeqCst);
    }

    /// Returns how often `get_active_window_info` was called.
    pub fn queries(&self) -> usize {
        self.queries.load(Ordering::SeqCst)
    }
}

impl FocusDetector for MockFocusDetector {
    fn get_active_window_info(&self) -> Result<WindowInfo, PlatformError> {
        self.queries.fetch_add(1, Ordering::SeqCst);
        let info = lock_mutex(&self.info).clone();
        info.ok_or_else(|| PlatformError::Internal("no active window".into()))
    }

    fn is_supported(&self) -> bool {
        !self.is_unsupported.load(Ordering::SeqCst)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::keyboard_hook::{Key, KeyEventType, Modifiers};

    #[test]
    fn test_mock_hook_start_stop() {
        let mut hook = MockKeyboardHook::new();
        assert!(!hook.is_running());

        hook.start(Box::new(|_| {})).unwrap();
        assert!(hook.is_running());

        // Double start should error
        let err = hook.start(Box::new(|_| {}));
        assert!(err.is_err());

        hook.stop().unwrap();
        assert!(!hook.is_running());

        // Double stop should error
        let err = hook.stop();
        assert!(err.is_err());
    }

    #[test]
    fn test_mock_hook_inject_event() {
        let mut hook = MockKeyboardHook::new();
        let count = Arc::new(AtomicUsize::new(0));
        let count_clone = count.clone();

        hook.start(Box::new(move |_ev| {
            count_clone.fetch_add(1, Ordering::SeqCst);
        }))
        .unwrap();

        let ev = KeyEvent::new(Key::Char('a'), KeyEventType::Press, Modifiers::default());
        hook.inject_event(ev);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn test_mock_focus_detector_default() {
        let det = MockFocusDetector::new();
        let info = det.get_active_window_info().unwrap();
        assert_eq!(info, WindowInfo::default());
    }

    #[test]
    fn test_mock_focus_detector_set_info() {
        let det = MockFocusDetector::new();
        let custom = WindowInfo {
            title: "My App".into(),
            app_name: "myapp".into(),
            process_id: Some(1234),
        };
        det.set_window_info(custom.clone());
        assert_eq!(det.get_active_window_info().unwrap(), custom);
    }
}
