//! Fallback for operating systems without a capture backend.

use crate::platform::keyboard_hook::{
    FocusDetector, KeyEvent, KeyboardHook, PlatformError, WindowInfo,
};

/// A focus detector that knows nothing.
#[derive(Debug, Default)]
pub struct UnsupportedFocusDetector;

impl FocusDetector for UnsupportedFocusDetector {
    fn get_active_window_info(&self) -> Result<WindowInfo, PlatformError> {
        Err(PlatformError::NotSupported("focus detection".into()))
    }

    fn is_supported(&self) -> bool {
        false
    }
}

/// A keyboard hook that never delivers events.
#[derive(Debug, Default)]
pub struct UnsupportedKeyboardHook {
    running: bool,
}

impl UnsupportedKeyboardHook {
    pub fn new() -> Self {
        Self::default()
    }
}

impl KeyboardHook for UnsupportedKeyboardHook {
    fn start(
        &mut self,
        _callback: Box<dyn Fn(KeyEvent) + Send + Sync>,
    ) -> Result<(), PlatformError> {
        if self.running {
            return Err(PlatformError::AlreadyRunning);
        }
        self.running = true;
        tracing::warn!(
            "Key capture is not available on this OS ({}): text expansion will not work",
            std::env::consts::OS
        );
        Ok(())
    }

    fn stop(&mut self) -> Result<(), PlatformError> {
        if !self.running {
            return Err(PlatformError::NotRunning);
        }
        self.running = false;
        Ok(())
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unsupported_hook_lifecycle_matches_trait_contract() {
        let mut hook = UnsupportedKeyboardHook::new();
        assert!(!hook.is_running());
        assert!(matches!(hook.stop(), Err(PlatformError::NotRunning)));

        hook.start(Box::new(|_| {})).unwrap();
        assert!(hook.is_running());
        assert!(matches!(
            hook.start(Box::new(|_| {})),
            Err(PlatformError::AlreadyRunning)
        ));
        assert!(hook.is_running());

        hook.stop().unwrap();
        assert!(!hook.is_running());
        assert!(matches!(hook.stop(), Err(PlatformError::NotRunning)));
    }

    #[test]
    fn test_unsupported_hook_can_be_restarted() {
        let mut hook = UnsupportedKeyboardHook::new();
        hook.start(Box::new(|_| {})).unwrap();
        hook.stop().unwrap();
        hook.start(Box::new(|_| {})).unwrap();
        assert!(hook.is_running());
    }

    #[test]
    fn test_unsupported_hook_never_invokes_callback() {
        let mut hook = UnsupportedKeyboardHook::new();
        hook.start(Box::new(|_| panic!("callback must never be invoked")))
            .unwrap();
        hook.stop().unwrap();
    }
}
