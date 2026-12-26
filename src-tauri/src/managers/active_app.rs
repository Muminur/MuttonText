//! Finds out whether the active application is excluded from expansion.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::platform::keyboard_hook::FocusDetector;

/// How long the active application is assumed to stay the same. Asking for it
/// starts programs on Linux, which takes some milliseconds.
pub(super) const ACTIVE_APP_CACHE_DURATION: Duration = Duration::from_millis(250);

/// The active application, as far as the platform can tell.
pub struct ActiveApp {
    detector: Box<dyn FocusDetector>,
    /// The name and when it was found out.
    last: Mutex<Option<(String, Instant)>>,
    /// Why the application could not be determined the last time.
    problem: Mutex<Option<String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ActiveApp {
    pub fn new(detector: Box<dyn FocusDetector>) -> Self {
        Self {
            detector,
            last: Mutex::new(None),
            problem: Mutex::new(None),
        }
    }

    /// Returns whether excluding applications works on this platform.
    pub fn is_supported(&self) -> bool {
        self.detector.is_supported()
    }

    /// Returns why the last expansion was prevented, if that was not because the
    /// application is excluded.
    pub fn problem(&self) -> Option<String> {
        lock(&self.problem).clone()
    }

    /// Returns whether to expand something. This can take a while.
    ///
    /// It is `false` if the application is unknown: it could be a password manager.
    /// On a platform that never knows the application, it is always `true`.
    pub fn allows_expansion(&self, is_excluded: impl Fn(&str) -> bool) -> bool {
        self.allows_expansion_at(Instant::now(), is_excluded)
    }

    fn allows_expansion_at(&self, now: Instant, is_excluded: impl Fn(&str) -> bool) -> bool {
        if !self.is_supported() {
            return true;
        }
        let last = lock(&self.last).clone();
        let last = last.filter(|(_, at)| now.duration_since(*at) < ACTIVE_APP_CACHE_DURATION);
        let app = match last {
            Some((app, _)) => app,
            None => match self.detector.get_active_window_info() {
                Ok(window) => {
                    *lock(&self.last) = Some((window.app_name.clone(), now));
                    *lock(&self.problem) = None;
                    window.app_name
                }
                Err(e) => {
                    self.report(format!(
                        "Nothing is expanded because there are excluded applications and the \
                         active one could not be determined: {e}"
                    ));
                    return false;
                }
            },
        };
        !is_excluded(&app)
    }

    /// Records a problem. It is only logged once, not with every keyword.
    fn report(&self, message: String) {
        let mut problem = lock(&self.problem);
        if problem.is_none() {
            tracing::warn!("{}", message);
        }
        *problem = Some(message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::keyboard_hook::WindowInfo;
    use crate::platform::mock::MockFocusDetector;

    fn window(app_name: &str) -> WindowInfo {
        WindowInfo {
            app_name: app_name.into(),
            ..Default::default()
        }
    }

    /// A detector for the application "Vault", and what uses it.
    fn vault_is_active() -> (MockFocusDetector, ActiveApp) {
        let detector = MockFocusDetector::new();
        detector.set_window_info(window("Vault"));
        (detector.clone(), ActiveApp::new(Box::new(detector)))
    }

    fn is_vault(app: &str) -> bool {
        app == "Vault"
    }

    #[test]
    fn test_excluded_app() {
        let (detector, app) = vault_is_active();
        assert!(!app.allows_expansion(is_vault));
        // This is what the user wants, so there is nothing to report.
        assert_eq!(app.problem(), None);
        assert!(app.allows_expansion(|app| app == "Editor"));
        assert!(detector.queries() > 0);
    }

    #[test]
    fn test_app_is_remembered_for_a_moment() {
        let (detector, app) = vault_is_active();
        let start = Instant::now();
        assert!(!app.allows_expansion_at(start, is_vault));
        detector.set_window_info(window("Editor"));
        let soon = start + ACTIVE_APP_CACHE_DURATION / 2;
        assert!(!app.allows_expansion_at(soon, is_vault));
        assert_eq!(detector.queries(), 1);
        let later = start + ACTIVE_APP_CACHE_DURATION;
        assert!(app.allows_expansion_at(later, is_vault));
        assert_eq!(detector.queries(), 2);
    }

    #[test]
    fn test_unknown_app_prevents_the_expansion() {
        let (detector, app) = vault_is_active();
        let start = Instant::now();
        assert!(app.allows_expansion_at(start, |_| false));
        detector.fail();
        let later = start + ACTIVE_APP_CACHE_DURATION;
        // The old name is no replacement.
        assert!(!app.allows_expansion_at(later, |_| false));
        let problem = app.problem().unwrap();
        assert!(problem.contains("no active window"), "{problem}");
        assert!(problem.contains("excluded"), "{problem}");

        // Failures are not remembered.
        detector.set_window_info(window("Editor"));
        assert!(app.allows_expansion_at(later, |_| false));
        assert_eq!(app.problem(), None);
    }

    #[test]
    fn test_platform_without_detection_keeps_expanding() {
        let (detector, app) = vault_is_active();
        assert!(app.is_supported());
        detector.set_unsupported();
        assert!(!app.is_supported());
        assert!(app.allows_expansion(is_vault));
        assert_eq!(detector.queries(), 0);
        assert_eq!(app.problem(), None);
    }
}
