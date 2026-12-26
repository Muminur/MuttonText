//! Platform-specific implementations for keyboard hooking and focus detection.
//!
//! This module defines cross-platform traits (`KeyboardHook`, `FocusDetector`)
//! and provides platform-specific implementations conditionally compiled for
//! Linux and macOS. A `mock` module is always available for testing, and
//! `unsupported` provides the no-op hook used on every other OS.

pub mod keyboard_hook;
pub mod mock;
pub mod unsupported;

// Only used on Linux, but tested on every platform.
pub mod rdev_common;
pub mod shared_listener;
pub mod x11_focus;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "macos")]
pub mod macos;

/// The system, as far as decisions depend on it. Code that gets it as a parameter
/// can be tested for every system on any of them, unlike `cfg!`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    MacOs,
    /// There is no hook, so nothing is expanded.
    Other,
}

impl Platform {
    /// The one that this program was built for.
    pub const CURRENT: Self = if cfg!(target_os = "linux") {
        Self::Linux
    } else if cfg!(target_os = "macos") {
        Self::MacOs
    } else {
        Self::Other
    };
}

// Re-export core types for convenience.
pub use keyboard_hook::{
    FocusDetector, Key, KeyEvent, KeyEventType, KeyboardHook, ModifierKey, ModifierTracker,
    Modifiers, PlatformError, WindowInfo,
};

// Re-export mock types.
pub use mock::{MockFocusDetector, MockKeyboardHook};

// Re-export the fallback for platforms without a capture backend.
pub use unsupported::{UnsupportedFocusDetector, UnsupportedKeyboardHook};

// Re-export platform implementations.
#[cfg(target_os = "linux")]
pub use linux::{detect_wayland_status, is_xwayland_available, WaylandStatus};

#[cfg(target_os = "macos")]
pub use macos::{
    check_accessibility_permission, check_accessibility_permission_with_prompt,
    request_accessibility_permission, IOHIDKeyboardHook, MacOSFocusDetector, MacOSKeyboardHook,
    PermissionStatus,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_platform_module_loads() {
        // Verify re-exports compile
        let _m = Modifiers::default();
        let _w = WindowInfo::default();
    }

    #[test]
    fn test_current_platform() {
        let expected = match std::env::consts::OS {
            "linux" => Platform::Linux,
            "macos" => Platform::MacOs,
            _ => Platform::Other,
        };
        assert_eq!(Platform::CURRENT, expected);
    }

    #[test]
    fn test_mock_types_accessible() {
        let _hook = MockKeyboardHook::new();
        let _det = MockFocusDetector::new();
    }
}
