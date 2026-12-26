//! Linux (X11/Wayland) session detection.
//!
//! The keyboard hook and the focus detector for Linux are in `shared_listener` and
//! `x11_focus`, which compile everywhere, so that they can be tested everywhere.
//!
//! # Wayland Limitations
//!
//! Wayland's security model restricts global keyboard listening.
//! Under pure Wayland (no XWayland), `rdev` may not receive events
//! unless the compositor provides a protocol like
//! `zwp_input_method_v2` or `wlr-input-inhibitor`. Users on Wayland
//! may need to run MuttonText under XWayland or grant special
//! compositor permissions. This is a known limitation shared by all
//! text expanders on Wayland.

#![cfg(target_os = "linux")]

use crate::platform::keyboard_hook::PlatformError;

// ---------------------------------------------------------------------------
// Wayland Detection & Status
// ---------------------------------------------------------------------------

/// Represents the current Wayland session status.
///
/// This enum helps determine what input method approach is available:
/// - **NotAvailable**: Not running under Wayland at all (pure X11)
/// - **XWaylandFallback**: Running under Wayland but XWayland is available;
///   rdev can use X11 API via XWayland compatibility layer
/// - **NativePortal**: Running under native Wayland; would need Portal API
///   (ashpd) for global input (not yet implemented)
/// - **Unknown**: Cannot determine session type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaylandStatus {
    /// Not running under Wayland (pure X11 session).
    NotAvailable,
    /// Running under Wayland but XWayland is available as fallback.
    XWaylandFallback,
    /// Running under native Wayland (Portal API would be required).
    NativePortal,
    /// Session type could not be determined.
    Unknown,
}

/// Detects the current Wayland session status.
///
/// Checks environment variables to determine if we're running under Wayland
/// and whether XWayland is available as a fallback.
///
/// # Detection Logic
///
/// 1. Check `$XDG_SESSION_TYPE`: if "wayland", we're under Wayland
/// 2. Check `$WAYLAND_DISPLAY`: if set, confirms Wayland is running
/// 3. Check `$DISPLAY`: if set while Wayland is active, XWayland is available
///
/// # Returns
///
/// - `NotAvailable`: Neither Wayland nor XWayland detected (pure X11)
/// - `XWaylandFallback`: Wayland is running AND XWayland is available
/// - `NativePortal`: Wayland is running but no XWayland (needs Portal API)
/// - `Unknown`: Cannot determine session type
///
/// # Compositor-Specific Notes
///
/// ## GNOME (Mutter)
/// - XWayland enabled by default
/// - Global input requires Portal API or GNOME Shell extensions
/// - rdev works via XWayland fallback
///
/// ## KDE Plasma (KWin)
/// - XWayland enabled by default
/// - Global input requires Portal API or KWin scripts
/// - rdev works via XWayland fallback
///
/// ## Sway (wlroots-based)
/// - XWayland optional but usually enabled
/// - Global input requires wlr-protocols or Portal API
/// - rdev works via XWayland if enabled
///
/// ## Future Work: Native Wayland Support
///
/// For pure Wayland compositors without XWayland, we would need:
/// - Portal API via `ashpd` crate for global shortcuts
/// - Text input protocol (`zwp_input_method_v2`) for snippet insertion
/// - This is deferred to a future milestone
pub fn detect_wayland_status() -> WaylandStatus {
    use std::env;

    // Check if we're in a Wayland session
    let session_type = env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let wayland_display = env::var("WAYLAND_DISPLAY").ok();

    let is_wayland = session_type == "wayland" || wayland_display.is_some();

    if !is_wayland {
        // Pure X11 or unknown session
        return WaylandStatus::NotAvailable;
    }

    // We're under Wayland - check if XWayland is available
    if is_xwayland_available() {
        WaylandStatus::XWaylandFallback
    } else {
        WaylandStatus::NativePortal
    }
}

/// Checks if XWayland is available as a fallback.
///
/// XWayland allows X11 applications to run under Wayland compositors,
/// which means `rdev` can hook into keyboard events via the X11 API.
///
/// # Detection
///
/// Checks for the `$DISPLAY` environment variable, which is set by
/// XWayland when it's running. If present alongside Wayland indicators,
/// we can use X11-based input monitoring.
///
/// # Returns
///
/// `true` if `$DISPLAY` is set (XWayland available), `false` otherwise.
pub fn is_xwayland_available() -> bool {
    std::env::var("DISPLAY").is_ok()
}

// ---------------------------------------------------------------------------
// Wayland Keyboard Hook (Future Work)
// ---------------------------------------------------------------------------

/// Placeholder for a future native Wayland keyboard hook.
///
/// # Wayland Security Model Limitations
///
/// Wayland's security model restricts global input listening for privacy
/// and security reasons. Unlike X11, applications cannot arbitrarily
/// capture keyboard events system-wide.
///
/// ## Current Status (v1.0)
///
/// MuttonText works under Wayland via **XWayland fallback**:
/// - Most compositors (GNOME, KDE, Sway) ship with XWayland enabled
/// - `rdev` hooks into the X11 compatibility layer
/// - This provides full keyboard monitoring functionality
///
/// ## Future: Native Wayland Support
///
/// For pure Wayland (no XWayland), we would need:
///
/// ### Option 1: Portal API (Recommended)
/// - Use `org.freedesktop.portal.GlobalShortcuts` for trigger shortcuts
/// - Use `org.freedesktop.portal.InputCapture` (if available) for monitoring
/// - Implemented via `ashpd` crate
/// - Requires user permission grant via desktop environment
///
/// ### Option 2: Input Method Protocol
/// - Use `zwp_input_method_v2` Wayland protocol
/// - Requires compositor support (not universal)
/// - More complex implementation
///
/// ### Option 3: Compositor-Specific Extensions
/// - GNOME: Shell extensions with custom D-Bus API
/// - KDE: KWin scripts
/// - Sway: wlr-input-inhibitor protocol
/// - Not portable across compositors
///
/// ## Testing on Wayland
///
/// To test Wayland support, check session type:
/// ```bash
/// echo $XDG_SESSION_TYPE  # Should output "wayland"
/// echo $WAYLAND_DISPLAY   # Should be set (e.g., "wayland-0")
/// echo $DISPLAY           # If set, XWayland is available
/// ```
///
/// If `$DISPLAY` is not set, you're on pure Wayland and MuttonText
/// will need the Portal API implementation (future work).
///
/// ## Compositor Compatibility
///
/// | Compositor | XWayland Default | Native Portal Support |
/// |------------|------------------|------------------------|
/// | GNOME      | ✅ Yes           | ⏳ Partial (v43+)      |
/// | KDE Plasma | ✅ Yes           | ⏳ Partial (v5.27+)    |
/// | Sway       | ✅ Yes (optional)| ❌ Limited             |
/// | Hyprland   | ✅ Yes           | ❌ Limited             |
/// | Cosmic     | ⏳ TBD           | ⏳ TBD                 |
///
/// **Recommendation for users:** Ensure XWayland is enabled in your compositor
/// settings if MuttonText doesn't work out of the box.
pub struct WaylandKeyboardHook;

impl WaylandKeyboardHook {
    #[allow(dead_code)]
    pub fn new() -> Result<Self, PlatformError> {
        Err(PlatformError::NotSupported(
            "Wayland global keyboard hooks require compositor-specific protocols \
             (e.g. zwp_input_method_v2) or Portal API. Use XWayland or the X11 backend."
                .into(),
        ))
    }
}

// ---------------------------------------------------------------------------
// Tests (only compiled on Linux)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wayland_hook_not_supported() {
        let result = WaylandKeyboardHook::new();
        assert!(result.is_err());
    }

    // ---------------------------------------------------------------------------
    // Wayland Detection Tests
    // ---------------------------------------------------------------------------

    #[test]
    fn test_wayland_status_not_available_on_x11() {
        // Simulate pure X11 environment (no Wayland indicators)
        use std::env;

        // Save original values
        let orig_session_type = env::var("XDG_SESSION_TYPE").ok();
        let orig_wayland_display = env::var("WAYLAND_DISPLAY").ok();
        let orig_display = env::var("DISPLAY").ok();

        // Set X11 session
        env::remove_var("XDG_SESSION_TYPE");
        env::remove_var("WAYLAND_DISPLAY");
        env::set_var("DISPLAY", ":0");

        let status = detect_wayland_status();
        assert_eq!(status, WaylandStatus::NotAvailable);

        // Restore original values
        if let Some(val) = orig_session_type {
            env::set_var("XDG_SESSION_TYPE", val);
        } else {
            env::remove_var("XDG_SESSION_TYPE");
        }
        if let Some(val) = orig_wayland_display {
            env::set_var("WAYLAND_DISPLAY", val);
        } else {
            env::remove_var("WAYLAND_DISPLAY");
        }
        if let Some(val) = orig_display {
            env::set_var("DISPLAY", val);
        } else {
            env::remove_var("DISPLAY");
        }
    }

    #[test]
    fn test_wayland_status_xwayland_fallback() {
        use std::env;

        // Save original values
        let orig_session_type = env::var("XDG_SESSION_TYPE").ok();
        let orig_wayland_display = env::var("WAYLAND_DISPLAY").ok();
        let orig_display = env::var("DISPLAY").ok();

        // Simulate Wayland with XWayland
        env::set_var("XDG_SESSION_TYPE", "wayland");
        env::set_var("WAYLAND_DISPLAY", "wayland-0");
        env::set_var("DISPLAY", ":0");

        let status = detect_wayland_status();
        assert_eq!(status, WaylandStatus::XWaylandFallback);

        // Restore original values
        if let Some(val) = orig_session_type {
            env::set_var("XDG_SESSION_TYPE", val);
        } else {
            env::remove_var("XDG_SESSION_TYPE");
        }
        if let Some(val) = orig_wayland_display {
            env::set_var("WAYLAND_DISPLAY", val);
        } else {
            env::remove_var("WAYLAND_DISPLAY");
        }
        if let Some(val) = orig_display {
            env::set_var("DISPLAY", val);
        } else {
            env::remove_var("DISPLAY");
        }
    }

    #[test]
    fn test_wayland_status_native_portal() {
        use std::env;

        // Save original values
        let orig_session_type = env::var("XDG_SESSION_TYPE").ok();
        let orig_wayland_display = env::var("WAYLAND_DISPLAY").ok();
        let orig_display = env::var("DISPLAY").ok();

        // Simulate pure Wayland without XWayland
        env::set_var("XDG_SESSION_TYPE", "wayland");
        env::set_var("WAYLAND_DISPLAY", "wayland-0");
        env::remove_var("DISPLAY");

        let status = detect_wayland_status();
        assert_eq!(status, WaylandStatus::NativePortal);

        // Restore original values
        if let Some(val) = orig_session_type {
            env::set_var("XDG_SESSION_TYPE", val);
        } else {
            env::remove_var("XDG_SESSION_TYPE");
        }
        if let Some(val) = orig_wayland_display {
            env::set_var("WAYLAND_DISPLAY", val);
        } else {
            env::remove_var("WAYLAND_DISPLAY");
        }
        if let Some(val) = orig_display {
            env::set_var("DISPLAY", val);
        } else {
            env::remove_var("DISPLAY");
        }
    }

    #[test]
    fn test_wayland_status_via_wayland_display_var() {
        use std::env;

        // Save original values
        let orig_session_type = env::var("XDG_SESSION_TYPE").ok();
        let orig_wayland_display = env::var("WAYLAND_DISPLAY").ok();
        let orig_display = env::var("DISPLAY").ok();

        // Simulate detection via WAYLAND_DISPLAY only (no XDG_SESSION_TYPE)
        env::remove_var("XDG_SESSION_TYPE");
        env::set_var("WAYLAND_DISPLAY", "wayland-1");
        env::set_var("DISPLAY", ":1");

        let status = detect_wayland_status();
        assert_eq!(status, WaylandStatus::XWaylandFallback);

        // Restore original values
        if let Some(val) = orig_session_type {
            env::set_var("XDG_SESSION_TYPE", val);
        } else {
            env::remove_var("XDG_SESSION_TYPE");
        }
        if let Some(val) = orig_wayland_display {
            env::set_var("WAYLAND_DISPLAY", val);
        } else {
            env::remove_var("WAYLAND_DISPLAY");
        }
        if let Some(val) = orig_display {
            env::set_var("DISPLAY", val);
        } else {
            env::remove_var("DISPLAY");
        }
    }

    #[test]
    fn test_is_xwayland_available_when_display_set() {
        use std::env;

        // Save original value
        let orig_display = env::var("DISPLAY").ok();

        env::set_var("DISPLAY", ":0");
        assert!(is_xwayland_available());

        // Restore original value
        if let Some(val) = orig_display {
            env::set_var("DISPLAY", val);
        } else {
            env::remove_var("DISPLAY");
        }
    }

    #[test]
    fn test_is_xwayland_available_when_display_not_set() {
        use std::env;

        // Save original value
        let orig_display = env::var("DISPLAY").ok();

        env::remove_var("DISPLAY");
        assert!(!is_xwayland_available());

        // Restore original value
        if let Some(val) = orig_display {
            env::set_var("DISPLAY", val);
        } else {
            env::remove_var("DISPLAY");
        }
    }
}
