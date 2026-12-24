//! Platform-specific implementations for keyboard hooking and focus detection.
//!
//! This module defines cross-platform traits (`KeyboardHook`, `FocusDetector`)
//! and provides platform-specific implementations conditionally compiled for
//! Linux and macOS. A `mock` module is always available for testing, and
//! `unsupported` provides the no-op hook used on every other OS.

pub mod keyboard_hook;
pub mod mock;
pub mod unsupported;

// The macOS hooks have their own key tables, so on macOS only this module's tests use it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) mod rdev_common;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "macos")]
pub mod macos;

// Re-export core types for convenience.
pub use keyboard_hook::{
    FocusDetector, Key, KeyEvent, KeyEventType, KeyboardHook, Modifiers, MouseEvent,
    MouseEventType, PlatformError, WindowInfo,
};

// Re-export mock types.
pub use mock::{MockFocusDetector, MockKeyboardHook};

// Re-export the fallback for platforms without a capture backend.
pub use unsupported::UnsupportedKeyboardHook;

// Re-export platform implementations.
#[cfg(target_os = "linux")]
pub use linux::{
    detect_wayland_status, is_xwayland_available, LinuxFocusDetector, LinuxKeyboardHook,
    WaylandStatus,
};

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
    fn test_mock_types_accessible() {
        let _hook = MockKeyboardHook::new();
        let _det = MockFocusDetector::new();
    }
}
