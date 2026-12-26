use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use super::matching::MatchingMode;

/// Errors arising from combo validation.
#[derive(Debug, Error, PartialEq)]
pub enum ComboValidationError {
    #[error("Keyword must not be empty")]
    EmptyKeyword,
    #[error("Keyword must be at least 2 characters, got {0}")]
    KeywordTooShort(usize),
    #[error("Keyword must not contain spaces, tabs or line breaks")]
    KeywordContainsSpaces,
    #[error("Keyword must not contain control characters")]
    KeywordContainsControlCharacters,
    #[error("Snippet must not be empty")]
    EmptySnippet,
    #[error("{field} must be at most {max} characters, got {actual}")]
    TooLong {
        field: &'static str,
        max: usize,
        actual: usize,
    },
}

// Far above anything that is typed by hand. The limits only stop damaged or
// absurd input, such as an import with the columns mixed up.
pub const MIN_KEYWORD_CHARS: usize = 2;
pub const MAX_KEYWORD_CHARS: usize = 128;
pub const MAX_NAME_CHARS: usize = 500;
pub const MAX_DESCRIPTION_CHARS: usize = 10_000;
pub const MAX_SNIPPET_CHARS: usize = 1_000_000;

/// Checks a keyword that has been trimmed. These rules apply wherever a combo
/// enters the library: create, update, import and restore.
pub fn validate_keyword(keyword: &str) -> Result<(), ComboValidationError> {
    if keyword.is_empty() {
        return Err(ComboValidationError::EmptyKeyword);
    }
    if keyword.chars().any(char::is_whitespace) {
        return Err(ComboValidationError::KeywordContainsSpaces);
    }
    if keyword.chars().any(char::is_control) {
        return Err(ComboValidationError::KeywordContainsControlCharacters);
    }
    let length = keyword.chars().count();
    if length < MIN_KEYWORD_CHARS {
        return Err(ComboValidationError::KeywordTooShort(length));
    }
    check_length("Keyword", keyword, MAX_KEYWORD_CHARS)
}

fn check_length(field: &'static str, value: &str, max: usize) -> Result<(), ComboValidationError> {
    let actual = value.chars().count();
    if actual > max {
        return Err(ComboValidationError::TooLong { field, max, actual });
    }
    Ok(())
}

/// Returns whether typing `keyword` can ever trigger an expansion.
///
/// The keyboard hooks only collect ASCII letters and digits. Every other
/// character ends the current word, so a keyword such as `;sig` is stored but
/// never found. Such keywords are common in imported libraries and stay valid;
/// the user gets a warning instead of an error.
pub fn keyword_can_trigger(keyword: &str) -> bool {
    !keyword.is_empty() && keyword.chars().all(|c| c.is_ascii_alphanumeric())
}

fn enabled_by_default() -> bool {
    true
}

/// A combo maps a typed keyword to an expanded text snippet.
///
/// Fields that a combo can work without have defaults, so that a file in which
/// one is missing still loads.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Combo {
    pub id: Uuid,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub keyword: String,
    pub snippet: String,
    pub group_id: Uuid,
    #[serde(default)]
    pub matching_mode: MatchingMode,
    #[serde(default)]
    pub case_sensitive: bool,
    /// The switch of this combo alone. It only expands if its group is enabled
    /// as well, see `ComboManager::active_combos`.
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(default)]
    pub use_count: u64,
    #[serde(default)]
    pub last_used: Option<DateTime<Utc>>,
    #[serde(default = "Utc::now")]
    pub created_at: DateTime<Utc>,
    #[serde(default = "Utc::now")]
    pub modified_at: DateTime<Utc>,
}

impl Combo {
    /// Checks all fields. The keyword is expected to be trimmed.
    pub fn validate(&self) -> Result<(), ComboValidationError> {
        validate_keyword(&self.keyword)?;
        if self.snippet.is_empty() {
            return Err(ComboValidationError::EmptySnippet);
        }
        check_length("Name", &self.name, MAX_NAME_CHARS)?;
        check_length("Description", &self.description, MAX_DESCRIPTION_CHARS)?;
        check_length("Snippet", &self.snippet, MAX_SNIPPET_CHARS)
    }

    /// Trims the keyword and checks all fields.
    pub fn normalize_and_validate(&mut self) -> Result<(), ComboValidationError> {
        self.keyword = self.keyword.trim().to_string();
        self.validate()
    }

    /// Returns whether the same typed text can trigger both combos.
    pub fn same_trigger(&self, other: &Combo) -> bool {
        if self.case_sensitive && other.case_sensitive {
            self.keyword == other.keyword
        } else {
            self.keyword.to_lowercase() == other.keyword.to_lowercase()
        }
    }

    /// Returns whether both combos are switched on for the same trigger, which
    /// means that one of them can never expand. The switches of the groups do
    /// not count: otherwise enabling a group could create conflicts.
    pub fn conflicts_with(&self, other: &Combo) -> bool {
        self.id != other.id && self.enabled && other.enabled && self.same_trigger(other)
    }
}

/// Builder for constructing `Combo` instances incrementally.
#[derive(Debug, Default)]
pub struct ComboBuilder {
    name: Option<String>,
    description: Option<String>,
    keyword: Option<String>,
    snippet: Option<String>,
    group_id: Option<Uuid>,
    matching_mode: Option<MatchingMode>,
    case_sensitive: Option<bool>,
    enabled: Option<bool>,
}

impl ComboBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn keyword(mut self, keyword: impl Into<String>) -> Self {
        self.keyword = Some(keyword.into());
        self
    }

    pub fn snippet(mut self, snippet: impl Into<String>) -> Self {
        self.snippet = Some(snippet.into());
        self
    }

    pub fn group_id(mut self, group_id: Uuid) -> Self {
        self.group_id = Some(group_id);
        self
    }

    pub fn matching_mode(mut self, mode: MatchingMode) -> Self {
        self.matching_mode = Some(mode);
        self
    }

    pub fn case_sensitive(mut self, case_sensitive: bool) -> Self {
        self.case_sensitive = Some(case_sensitive);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = Some(enabled);
        self
    }

    /// Builds the `Combo`, returning a validation error if the keyword or snippet
    /// are invalid.
    pub fn build(self) -> Result<Combo, ComboValidationError> {
        let now = Utc::now();
        let mut combo = Combo {
            id: Uuid::new_v4(),
            name: self.name.unwrap_or_default(),
            description: self.description.unwrap_or_default(),
            keyword: self.keyword.unwrap_or_default(),
            snippet: self.snippet.unwrap_or_default(),
            group_id: self.group_id.unwrap_or_else(Uuid::new_v4),
            matching_mode: self.matching_mode.unwrap_or_default(),
            case_sensitive: self.case_sensitive.unwrap_or(false),
            enabled: self.enabled.unwrap_or(true),
            use_count: 0,
            last_used: None,
            created_at: now,
            modified_at: now,
        };
        combo.normalize_and_validate()?;
        Ok(combo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── ComboBuilder tests ──────────────────────────────────────────

    #[test]
    fn test_builder_creates_valid_combo() {
        let group_id = Uuid::new_v4();
        let combo = ComboBuilder::new()
            .name("Signature")
            .keyword("sig")
            .snippet("Best regards,\nJohn")
            .group_id(group_id)
            .build()
            .expect("should build");

        assert_eq!(combo.name, "Signature");
        assert_eq!(combo.keyword, "sig");
        assert_eq!(combo.snippet, "Best regards,\nJohn");
        assert_eq!(combo.group_id, group_id);
        assert!(combo.enabled);
        assert!(!combo.case_sensitive);
        assert_eq!(combo.matching_mode, MatchingMode::Strict);
        assert_eq!(combo.use_count, 0);
        assert!(combo.last_used.is_none());
    }

    #[test]
    fn test_builder_generates_uuid() {
        let c1 = ComboBuilder::new()
            .keyword("aa")
            .snippet("text")
            .build()
            .unwrap();
        let c2 = ComboBuilder::new()
            .keyword("bb")
            .snippet("text")
            .build()
            .unwrap();
        assert_ne!(c1.id, c2.id);
        assert!(!c1.id.is_nil());
    }

    #[test]
    fn test_builder_with_all_fields() {
        let combo = ComboBuilder::new()
            .name("Full")
            .description("A full combo")
            .keyword("full")
            .snippet("full text")
            .matching_mode(MatchingMode::Loose)
            .case_sensitive(true)
            .enabled(false)
            .build()
            .unwrap();

        assert_eq!(combo.description, "A full combo");
        assert_eq!(combo.matching_mode, MatchingMode::Loose);
        assert!(combo.case_sensitive);
        assert!(!combo.enabled);
    }

    #[test]
    fn test_builder_fails_empty_keyword() {
        let result = ComboBuilder::new().snippet("text").build();
        assert_eq!(result, Err(ComboValidationError::EmptyKeyword));
    }

    #[test]
    fn test_builder_fails_short_keyword() {
        let result = ComboBuilder::new().keyword("x").snippet("text").build();
        assert_eq!(result, Err(ComboValidationError::KeywordTooShort(1)));
    }

    #[test]
    fn test_builder_fails_keyword_with_spaces() {
        let result = ComboBuilder::new()
            .keyword("my key")
            .snippet("text")
            .build();
        assert_eq!(result, Err(ComboValidationError::KeywordContainsSpaces));
    }

    #[test]
    fn test_builder_fails_empty_snippet() {
        let result = ComboBuilder::new().keyword("sig").build();
        assert_eq!(result, Err(ComboValidationError::EmptySnippet));
    }

    // ── Validation tests ────────────────────────────────────────────

    #[test]
    fn test_validate_valid_combo() {
        let combo = ComboBuilder::new()
            .keyword("sig")
            .snippet("Regards")
            .build()
            .unwrap();
        assert!(combo.validate().is_ok());
    }

    #[test]
    fn test_validate_two_char_keyword() {
        let combo = ComboBuilder::new().keyword("ab").snippet("text").build();
        assert!(combo.is_ok());
    }

    fn build_with_keyword(keyword: &str) -> Result<Combo, ComboValidationError> {
        ComboBuilder::new().keyword(keyword).snippet("text").build()
    }

    #[test]
    fn test_keyword_length_is_counted_in_characters() {
        for one_char in ["é", "😀", "字"] {
            assert_eq!(
                build_with_keyword(one_char),
                Err(ComboValidationError::KeywordTooShort(1)),
                "{one_char}"
            );
        }
        assert!(build_with_keyword("éà").is_ok());
    }

    #[test]
    fn test_keyword_rejects_every_kind_of_whitespace() {
        for keyword in ["a b", "a\tb", "a\nb", "a\u{a0}b", "a\u{2003}b"] {
            assert_eq!(
                build_with_keyword(keyword),
                Err(ComboValidationError::KeywordContainsSpaces),
                "{keyword:?}"
            );
        }
    }

    #[test]
    fn test_keyword_rejects_control_characters() {
        for keyword in ["a\u{7}b", "ab\u{0}", "a\u{9b}b"] {
            assert_eq!(
                build_with_keyword(keyword),
                Err(ComboValidationError::KeywordContainsControlCharacters),
                "{keyword:?}"
            );
        }
    }

    #[test]
    fn test_keyword_is_trimmed() {
        let keyword = |k| build_with_keyword(k).map(|combo| combo.keyword);
        assert_eq!(keyword(" \tsig\n "), Ok("sig".to_string()));
        assert_eq!(keyword(" \t "), Err(ComboValidationError::EmptyKeyword));
        assert_eq!(
            keyword(" x "),
            Err(ComboValidationError::KeywordTooShort(1))
        );
    }

    #[test]
    fn test_maximum_lengths_are_counted_in_characters() {
        type Setter = fn(ComboBuilder, String) -> ComboBuilder;
        let fields: [(&str, usize, Setter); 4] = [
            ("Keyword", MAX_KEYWORD_CHARS, |b, v| b.keyword(v)),
            ("Name", MAX_NAME_CHARS, |b, v| b.name(v)),
            ("Description", MAX_DESCRIPTION_CHARS, |b, v| {
                b.description(v)
            }),
            ("Snippet", MAX_SNIPPET_CHARS, |b, v| b.snippet(v)),
        ];
        for (field, max, set) in fields {
            let valid = || ComboBuilder::new().keyword("sig").snippet("text");
            assert!(set(valid(), "é".repeat(max)).build().is_ok(), "{field}");
            let actual = max + 1;
            let result = set(valid(), "é".repeat(actual)).build();
            let error = result.err().map(|e| e.to_string());
            let expected = format!("{field} must be at most {max} characters, got {actual}");
            assert_eq!(error, Some(expected));
        }
    }

    #[test]
    fn test_keyword_can_trigger_only_with_ascii_letters_and_digits() {
        for keyword in ["sig", "SIG", "sig2", "2024", "aB3"] {
            assert!(keyword_can_trigger(keyword), "{keyword}");
        }
        // Punctuation ends a word in the input manager, other characters have
        // no key mapping at all.
        for keyword in [
            "", ";sig", "@@", "my_sig", "sig-2", "a.b", "naïve", "字字", "a b",
        ] {
            assert!(!keyword_can_trigger(keyword), "{keyword:?}");
        }
    }

    // ── Conflicts ───────────────────────────────────────────────────

    fn combo_with(keyword: &str, case_sensitive: bool) -> Combo {
        ComboBuilder::new()
            .keyword(keyword)
            .snippet("text")
            .case_sensitive(case_sensitive)
            .build()
            .unwrap()
    }

    #[test]
    fn test_same_trigger_ignores_case_unless_both_combos_are_case_sensitive() {
        let same = |a: (&str, bool), b: (&str, bool)| {
            let (a, b) = (combo_with(a.0, a.1), combo_with(b.0, b.1));
            assert_eq!(a.same_trigger(&b), b.same_trigger(&a));
            a.same_trigger(&b)
        };
        assert!(same(("sig", false), ("sig", false)));
        assert!(same(("sig", false), ("SIG", false)));
        assert!(same(("sig", true), ("SIG", false)));
        assert!(same(("sig", true), ("sig", true)));
        assert!(!same(("sig", true), ("SIG", true)));
        assert!(!same(("sig", false), ("sig2", false)));
        assert!(same(("ÉTÉ", false), ("été", false)));
    }

    #[test]
    fn test_conflicts_need_two_enabled_combos() {
        let a = combo_with("sig", false);
        let mut b = combo_with("sig", false);
        assert!(a.conflicts_with(&b));
        assert!(!a.conflicts_with(&a));
        b.enabled = false;
        assert!(!a.conflicts_with(&b));
        assert!(!b.conflicts_with(&a));
    }

    // ── Serialization tests ─────────────────────────────────────────

    #[test]
    fn test_combo_without_optional_fields_loads_with_defaults() {
        let json = r#"{
            "id": "3f2b8c1e-9d4a-4f6b-8a2e-1c5d7e9f0a1b",
            "keyword": "sig",
            "snippet": "Regards",
            "groupId": "00000000-0000-0000-0000-000000000001"
        }"#;
        let combo = serde_json::from_str::<Combo>(json).map_err(|e| e.to_string());
        let combo = combo.as_ref();
        assert_eq!(combo.map(|c| c.keyword.as_str()), Ok("sig"));
        // A missing flag must not switch the combo off.
        assert_eq!(combo.map(|c| c.enabled), Ok(true));
        assert_eq!(combo.map(|c| c.case_sensitive), Ok(false));
        assert_eq!(combo.map(|c| c.matching_mode), Ok(MatchingMode::Strict));
    }

    #[test]
    fn test_combo_serialization_roundtrip() {
        let combo = ComboBuilder::new()
            .name("Test")
            .keyword("test")
            .snippet("Hello")
            .build()
            .unwrap();
        let json = serde_json::to_string(&combo).expect("serialize");
        let deserialized: Combo = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(combo, deserialized);
    }

    #[test]
    fn test_combo_json_uses_camel_case() {
        let combo = ComboBuilder::new()
            .keyword("ck")
            .snippet("s")
            // We need to bypass validation for this test — build a combo directly.
            .build();
        // build will fail because snippet "s" is valid and keyword "ck" is 2 chars, so it succeeds
        let combo = combo.unwrap();
        let json = serde_json::to_string(&combo).expect("serialize");
        assert!(json.contains("groupId"));
        assert!(json.contains("matchingMode"));
        assert!(json.contains("caseSensitive"));
        assert!(json.contains("useCount"));
        assert!(json.contains("lastUsed"));
        assert!(json.contains("createdAt"));
        assert!(json.contains("modifiedAt"));
        // Must NOT contain snake_case
        assert!(!json.contains("group_id"));
        assert!(!json.contains("matching_mode"));
    }

    #[test]
    fn test_combo_clone() {
        let combo = ComboBuilder::new()
            .keyword("cl")
            .snippet("clone")
            .build()
            .unwrap();
        let cloned = combo.clone();
        assert_eq!(combo, cloned);
    }

    #[test]
    fn test_combo_debug_format() {
        let combo = ComboBuilder::new()
            .keyword("db")
            .snippet("debug")
            .build()
            .unwrap();
        let debug = format!("{:?}", combo);
        assert!(debug.contains("Combo"));
    }

    #[test]
    fn test_combo_timestamps_are_set() {
        let before = Utc::now();
        let combo = ComboBuilder::new()
            .keyword("ts")
            .snippet("time")
            .build()
            .unwrap();
        let after = Utc::now();
        assert!(combo.created_at >= before && combo.created_at <= after);
        assert_eq!(combo.created_at, combo.modified_at);
    }
}
