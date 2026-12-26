//! Update checking logic (no HTTP -- just version comparison and skip logic).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use thiserror::Error;

/// Errors that can occur in update operations.
#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("Invalid version string: {0}")]
    InvalidVersion(String),
}

/// Information about a software version.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub version: String,
    pub release_url: String,
    pub release_notes: String,
    pub published_at: String,
}

/// What the user should be told about the latest release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateStatus {
    /// The app is up to date.
    Latest,
    /// There is a newer version.
    Available,
    /// There is a newer version, but the user has skipped it.
    Skipped,
}

/// Manages update checking logic.
pub struct UpdateManager {
    pub current_version: String,
    pub last_check: Option<DateTime<Utc>>,
}

impl UpdateManager {
    pub fn new(current_version: String) -> Self {
        Self {
            current_version,
            last_check: None,
        }
    }

    /// Compares the latest release with this version. `skipped` is the release
    /// that the user has skipped.
    pub fn check(&self, latest: &str, skipped: Option<&str>) -> UpdateStatus {
        let is_skipped = || skipped.is_some_and(|s| without_prefix(s) == without_prefix(latest));
        match Self::compare_versions(&self.current_version, latest) {
            Ok(Ordering::Less) if is_skipped() => UpdateStatus::Skipped,
            Ok(Ordering::Less) => UpdateStatus::Available,
            _ => UpdateStatus::Latest,
        }
    }

    /// Check if enough time has elapsed since the last check.
    pub fn should_check(&self, interval_hours: u32) -> bool {
        match self.last_check {
            None => true,
            Some(last) => {
                let elapsed = Utc::now() - last;
                elapsed.num_hours() >= interval_hours as i64
            }
        }
    }

    /// Parse a semver string into (major, minor, patch).
    pub fn parse_version(version: &str) -> Result<(u32, u32, u32), UpdateError> {
        let v = without_prefix(version);
        // Strip any pre-release suffix (e.g. "-beta.1")
        let v = v.split('-').next().unwrap_or(v);
        let parts: Vec<&str> = v.split('.').collect();
        if parts.len() != 3 {
            return Err(UpdateError::InvalidVersion(version.to_string()));
        }
        let major = parts[0]
            .parse::<u32>()
            .map_err(|_| UpdateError::InvalidVersion(version.to_string()))?;
        let minor = parts[1]
            .parse::<u32>()
            .map_err(|_| UpdateError::InvalidVersion(version.to_string()))?;
        let patch = parts[2]
            .parse::<u32>()
            .map_err(|_| UpdateError::InvalidVersion(version.to_string()))?;
        Ok((major, minor, patch))
    }

    /// Compare two semver strings. Two pre-releases of the same version count as
    /// equal, because only full releases are offered as an update.
    pub fn compare_versions(current: &str, latest: &str) -> Result<Ordering, UpdateError> {
        let c = Self::parse_version(current)?;
        let l = Self::parse_version(latest)?;
        let is_release = |version: &str| !version.contains('-');
        Ok(c.cmp(&l).then(is_release(current).cmp(&is_release(latest))))
    }
}

/// The tag of a release starts with a "v", its version does not.
fn without_prefix(version: &str) -> &str {
    version.strip_prefix('v').unwrap_or(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Version Parsing ──────────────────────────────────────────

    #[test]
    fn test_parse_version_basic() {
        assert_eq!(UpdateManager::parse_version("1.2.3").unwrap(), (1, 2, 3));
    }

    #[test]
    fn test_parse_version_with_v_prefix() {
        assert_eq!(UpdateManager::parse_version("v1.0.0").unwrap(), (1, 0, 0));
    }

    #[test]
    fn test_parse_version_invalid() {
        assert!(UpdateManager::parse_version("1.2").is_err());
        assert!(UpdateManager::parse_version("abc").is_err());
        assert!(UpdateManager::parse_version("1.2.x").is_err());
    }

    #[test]
    fn test_parse_version_prerelease_stripped() {
        assert_eq!(
            UpdateManager::parse_version("1.2.3-beta.1").unwrap(),
            (1, 2, 3)
        );
    }

    // ── Version Comparison ───────────────────────────────────────

    #[test]
    fn test_compare_versions_equal() {
        assert_eq!(
            UpdateManager::compare_versions("1.0.0", "1.0.0").unwrap(),
            Ordering::Equal
        );
    }

    #[test]
    fn test_compare_versions_less() {
        assert_eq!(
            UpdateManager::compare_versions("1.0.0", "1.0.1").unwrap(),
            Ordering::Less
        );
        assert_eq!(
            UpdateManager::compare_versions("1.0.0", "1.1.0").unwrap(),
            Ordering::Less
        );
        assert_eq!(
            UpdateManager::compare_versions("1.0.0", "2.0.0").unwrap(),
            Ordering::Less
        );
    }

    #[test]
    fn test_compare_versions_greater() {
        assert_eq!(
            UpdateManager::compare_versions("2.0.0", "1.0.0").unwrap(),
            Ordering::Greater
        );
    }

    // ── Update Available ─────────────────────────────────────────

    #[test]
    fn test_check() {
        use UpdateStatus::{Available, Latest, Skipped};
        let mgr = UpdateManager::new("1.1.0".to_string());
        for (latest, skipped, expected) in [
            ("1.2.0", None, Available),
            ("1.1.0", None, Latest),
            ("1.0.9", None, Latest),
            ("1.2.0", Some("1.2.0"), Skipped),
            // Skipping one version does not hide the next one.
            ("1.3.0", Some("1.2.0"), Available),
            // The skipped version has been installed later.
            ("1.1.0", Some("1.1.0"), Latest),
            // The "v" of a release tag makes no difference.
            ("v1.2.0", Some("1.2.0"), Skipped),
            ("1.2.0", Some("v1.2.0"), Skipped),
            // A pre-release is not the version that it leads to.
            ("1.2.0", Some("1.2.0-beta.1"), Available),
            ("not a version", None, Latest),
            ("not a version", Some("not a version"), Latest),
        ] {
            let status = mgr.check(latest, skipped);
            assert_eq!(status, expected, "{latest} {skipped:?}");
        }
    }

    #[test]
    fn test_update_status_serialization_matches_the_frontend_type() {
        use UpdateStatus::{Available, Latest, Skipped};
        let json = serde_json::to_value([Latest, Available, Skipped]).unwrap();
        assert_eq!(json, serde_json::json!(["latest", "available", "skipped"]));
    }

    #[test]
    fn test_a_release_is_newer_than_its_pre_release() {
        for (current, latest, expected) in [
            ("1.2.0-beta.1", "1.2.0", Ordering::Less),
            ("1.2.0", "1.2.0-beta.1", Ordering::Greater),
            ("1.2.0-beta.1", "1.2.0-beta.1", Ordering::Equal),
            ("1.2.0", "1.3.0-beta.1", Ordering::Less),
        ] {
            let order = UpdateManager::compare_versions(current, latest).unwrap();
            assert_eq!(order, expected, "{current} {latest}");
        }
    }

    // ── Check Timing ─────────────────────────────────────────────

    #[test]
    fn test_should_check_no_previous() {
        let mgr = UpdateManager::new("1.0.0".to_string());
        assert!(mgr.should_check(24));
    }

    #[test]
    fn test_should_check_recent() {
        let mut mgr = UpdateManager::new("1.0.0".to_string());
        mgr.last_check = Some(Utc::now());
        assert!(!mgr.should_check(24));
    }

    #[test]
    fn test_should_check_old() {
        let mut mgr = UpdateManager::new("1.0.0".to_string());
        mgr.last_check = Some(Utc::now() - chrono::Duration::hours(25));
        assert!(mgr.should_check(24));
    }

    // ── Error Display ────────────────────────────────────────────

    #[test]
    fn test_update_error_display() {
        let err = UpdateError::InvalidVersion("bad".to_string());
        assert_eq!(err.to_string(), "Invalid version string: bad");
    }

    // ── Serialization ────────────────────────────────────────────

    #[test]
    fn test_version_info_serialization() {
        let info = VersionInfo {
            version: "1.0.0".to_string(),
            release_url: "https://example.com".to_string(),
            release_notes: "Bug fixes".to_string(),
            published_at: "2024-01-01".to_string(),
        };
        let json = serde_json::to_string(&info).unwrap();
        assert!(json.contains("releaseUrl"));
        assert!(json.contains("releaseNotes"));
        assert!(json.contains("publishedAt"));
        let back: VersionInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(back.version, "1.0.0");
    }
}
