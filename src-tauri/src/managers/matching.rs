//! Matching engine for MuttonText.
//!
//! Provides `MatcherEngine` for efficient keyword detection in typed text buffers.

use std::cmp::Reverse;
use std::collections::HashMap;

use chrono::{DateTime, Utc};
use thiserror::Error;
use uuid::Uuid;

use crate::models::preferences::normalize_excluded_apps;
use crate::models::{Combo, MatchingMode};

/// Errors that can occur during matching operations.
#[derive(Debug, Error)]
pub enum MatchingError {
    #[error("No combos loaded in matcher engine")]
    NoCombosLoaded,
}

/// Result of a successful match.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchResult {
    /// The ID of the matched combo.
    pub combo_id: Uuid,
    /// The keyword that was matched.
    pub keyword: String,
    /// The snippet to expand into.
    pub snippet: String,
    /// Number of characters of the keyword in the buffer (for deletion).
    pub keyword_len: usize,
}

/// Returns true if the character is a word boundary.
#[inline]
fn is_word_boundary(c: char) -> bool {
    c.is_whitespace() || c.is_ascii_punctuation()
}

/// Returns the characters of `text` in lower case, from the last to the first.
/// Unlike `str::to_lowercase`, this does not allocate anything, and the Greek
/// sigma is the same at the end of a word.
#[inline]
fn lowercase_from_end(text: &str) -> impl Iterator<Item = char> + '_ {
    let characters = text.chars().rev().flat_map(|c| c.to_lowercase().rev());
    characters.map(|c| if c == 'ς' { 'σ' } else { c })
}

/// Indexes active combos for efficient matching against typed text buffers.
///
/// This runs on every key press. The last typed character selects the few combos
/// whose keyword ends with it, and comparing them does not allocate anything.
#[derive(Clone)]
pub struct MatcherEngine {
    /// The combos by the last character of the keyword in lower case. Those that
    /// are preferred come first, see `ComboEntry::rank`.
    by_last_char: HashMap<char, Vec<ComboEntry>>,
    /// Whether the engine is paused (skips all matching).
    is_paused: bool,
    /// List of excluded application names.
    excluded_apps: Vec<String>,
}

/// Internal lightweight representation of a combo for matching.
#[derive(Debug, Clone)]
struct ComboEntry {
    id: Uuid,
    keyword: String,
    snippet: String,
    mode: MatchingMode,
    case_sensitive: bool,
    modified_at: DateTime<Utc>,
    /// The number of characters of the keyword.
    keyword_len: usize,
}

impl ComboEntry {
    fn new(combo: &Combo) -> Self {
        Self {
            id: combo.id,
            keyword: combo.keyword.clone(),
            snippet: combo.snippet.clone(),
            mode: combo.matching_mode,
            case_sensitive: combo.case_sensitive,
            modified_at: combo.modified_at,
            keyword_len: combo.keyword.chars().count(),
        }
    }

    /// If several combos match, the one with the lowest rank is chosen: the one
    /// with the longest keyword, then a strict one, then the one that was changed
    /// last. The ID makes sure that it is always the same one.
    fn rank(&self) -> impl Ord {
        (
            Reverse(self.keyword_len),
            self.mode == MatchingMode::Loose,
            Reverse(self.modified_at),
            self.id,
        )
    }

    /// Returns whether `buffer` ends with the keyword and, for a strict combo,
    /// whether a word starts there.
    #[inline]
    fn matches(&self, buffer: &str) -> bool {
        let char_before = if self.case_sensitive {
            match buffer.strip_suffix(self.keyword.as_str()) {
                Some(before) => before.chars().next_back(),
                None => return false,
            }
        } else {
            let mut typed = lowercase_from_end(buffer);
            if !lowercase_from_end(&self.keyword).all(|c| typed.next() == Some(c)) {
                return false;
            }
            typed.next()
        };
        self.mode == MatchingMode::Loose || char_before.is_none_or(is_word_boundary)
    }

    /// Returns how many characters at the end of a matching `buffer` are the
    /// keyword. They can be fewer than in the keyword: "İ" is "i̇" in lower case,
    /// which has two characters.
    fn typed_len(&self, buffer: &str) -> usize {
        let mut missing = lowercase_from_end(&self.keyword).count();
        let mut typed = buffer.chars().rev();
        let mut len = 0;
        while missing > 0 {
            let Some(c) = typed.next() else { break };
            missing = missing.saturating_sub(c.to_lowercase().count());
            len += 1;
        }
        len
    }
}

impl MatcherEngine {
    /// Creates a new empty `MatcherEngine`.
    pub fn new() -> Self {
        Self {
            by_last_char: HashMap::new(),
            is_paused: false,
            excluded_apps: Vec::new(),
        }
    }

    /// Loads (or reloads) all enabled combos into the engine index.
    pub fn load_combos(&mut self, combos: &[Combo]) {
        self.by_last_char.clear();
        for combo in combos.iter().filter(|c| c.enabled) {
            if let Some(last) = lowercase_from_end(&combo.keyword).next() {
                let entries = self.by_last_char.entry(last).or_default();
                entries.push(ComboEntry::new(combo));
            }
        }
        for entries in self.by_last_char.values_mut() {
            entries.sort_by_key(ComboEntry::rank);
        }
        tracing::debug!("MatcherEngine loaded {} combos", self.combo_count());
    }

    /// Sets the list of excluded application names. Blank names are ignored.
    pub fn set_excluded_apps(&mut self, apps: Vec<String>) {
        self.excluded_apps = normalize_excluded_apps(apps);
    }

    /// Returns true if the given application name is in the exclusion list.
    pub fn is_app_excluded(&self, app_name: &str) -> bool {
        let app_lower = app_name.to_lowercase();
        self.excluded_apps
            .iter()
            .any(|excluded| app_lower.contains(&excluded.to_lowercase()))
    }

    /// Pauses the engine. While paused, `find_match` always returns `None`.
    pub fn pause(&mut self) {
        self.is_paused = true;
        tracing::info!("MatcherEngine paused");
    }

    /// Resumes the engine.
    pub fn resume(&mut self) {
        self.is_paused = false;
        tracing::info!("MatcherEngine resumed");
    }

    /// Returns whether the engine is currently paused.
    pub fn is_paused(&self) -> bool {
        self.is_paused
    }

    /// Finds the combo to expand for the text that has just been typed. If several
    /// match, the longest keyword is preferred.
    ///
    /// Returns `None` if paused, buffer is empty, or no match is found.
    /// Optionally checks the current app against the exclusion list.
    #[inline]
    pub fn find_match(&self, buffer: &str, current_app: Option<&str>) -> Option<MatchResult> {
        if self.is_paused {
            return None;
        }
        let entry = self
            .entries_with_last_char_of(buffer)
            .iter()
            .find(|entry| entry.matches(buffer))?;
        if current_app.is_some_and(|app| self.is_app_excluded(app)) {
            return None;
        }
        Some(MatchResult {
            combo_id: entry.id,
            keyword: entry.keyword.clone(),
            snippet: entry.snippet.clone(),
            keyword_len: entry.typed_len(buffer),
        })
    }

    fn entries_with_last_char_of(&self, text: &str) -> &[ComboEntry] {
        lowercase_from_end(text)
            .next()
            .and_then(|last| self.by_last_char.get(&last))
            .map_or(&[], Vec::as_slice)
    }

    /// Returns the snippet of the combo with the given keyword.
    ///
    /// The same spelling is preferred. Otherwise, upper and lower case only
    /// matter if they do for that combo.
    pub fn find_snippet(&self, keyword: &str) -> Option<&str> {
        let entries = self.entries_with_last_char_of(keyword);
        let is_same = |entry: &&ComboEntry| {
            lowercase_from_end(&entry.keyword).eq(lowercase_from_end(keyword))
        };
        entries
            .iter()
            .find(|entry| entry.keyword == keyword)
            .or_else(|| {
                let mut entries = entries.iter().filter(|entry| !entry.case_sensitive);
                entries.find(is_same)
            })
            .map(|entry| entry.snippet.as_str())
    }

    /// Returns the number of indexed combos.
    pub fn combo_count(&self) -> usize {
        self.by_last_char.values().map(Vec::len).sum()
    }
}

impl Default for MatcherEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::combo::ComboBuilder;

    fn make_combo(keyword: &str, snippet: &str, mode: MatchingMode, case_sensitive: bool) -> Combo {
        ComboBuilder::new()
            .keyword(keyword)
            .snippet(snippet)
            .matching_mode(mode)
            .case_sensitive(case_sensitive)
            .build()
            .unwrap()
    }

    fn strict(keyword: &str, snippet: &str) -> Combo {
        make_combo(keyword, snippet, MatchingMode::Strict, false)
    }

    fn loose(keyword: &str, snippet: &str) -> Combo {
        make_combo(keyword, snippet, MatchingMode::Loose, false)
    }

    // ── Lookup by keyword ─────────────────────────────────────────

    #[test]
    fn test_find_snippet() {
        let mut disabled = strict("off", "disabled");
        disabled.enabled = false;
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[
            strict("Sig", "any case"),
            loose("ägypten", "loose"),
            make_combo("API", "case-sensitive", MatchingMode::Strict, true),
            make_combo("SIG", "exact", MatchingMode::Loose, true),
            disabled,
        ]);
        for (keyword, expected) in [
            ("Sig", Some("any case")),
            ("sig", Some("any case")),
            ("SIG", Some("exact")),
            ("ÄGYPTEN", Some("loose")),
            ("API", Some("case-sensitive")),
            ("api", None),
            ("off", None),
            ("si", None),
            ("", None),
        ] {
            assert_eq!(engine.find_snippet(keyword), expected, "{keyword}");
        }
        // Whether a keyword may be expanded has been decided before.
        engine.pause();
        assert!(engine.find_snippet("sig").is_some());
    }

    // ── What matches ──────────────────────────────────────────────

    use MatchingMode::{Loose, Strict};

    /// Whether a library with only this combo expands `buffer`.
    fn matches(mode: MatchingMode, case_sensitive: bool, keyword: &str, buffer: &str) -> bool {
        let mut combo = make_combo("xx", "text", mode, case_sensitive);
        combo.keyword = keyword.into();
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[combo]);
        let found = engine.find_match(buffer, None);
        if let Some(found) = &found {
            assert_eq!(found.keyword, keyword);
            // This is what will be deleted.
            let kept = buffer.chars().count() - found.keyword_len;
            let deleted: String = buffer.chars().skip(kept).collect();
            assert_eq!(lowercase(&deleted), lowercase(keyword), "{buffer:?}");
        }
        found.is_some()
    }

    #[test]
    fn test_what_matches() {
        // Whether the keyword matches the typed text in the modes strict, strict
        // and case-sensitive, loose, loose and case-sensitive
        let (yes, no) = (true, false);
        for (keyword, buffer, expected) in [
            ("sig", "sig", [yes, yes, yes, yes]),
            ("sig", "SIG", [yes, no, yes, no]),
            ("SiG", "sIg", [yes, no, yes, no]),
            ("SIG", "SIG", [yes, yes, yes, yes]),
            // At the end of the text
            ("sig", "hello sig", [yes, yes, yes, yes]),
            ("sig", "hello   sig", [yes, yes, yes, yes]),
            ("sig", "sigs", [no, no, no, no]),
            ("sig", "sig ", [no, no, no, no]),
            // Behind something that ends a word
            ("sig", "a\tsig", [yes, yes, yes, yes]),
            ("sig", "a\nsig", [yes, yes, yes, yes]),
            ("sig", "a.sig", [yes, yes, yes, yes]),
            ("sig", "(SIG", [yes, no, yes, no]),
            ("sig", "a_sig", [yes, yes, yes, yes]),
            ("sig", "a\u{a0}sig", [yes, yes, yes, yes]),
            // In a word
            ("sig", "mysig", [no, no, yes, yes]),
            ("sig", "mySIG", [no, no, yes, no]),
            ("sig", "2sig", [no, no, yes, yes]),
            ("sig", "ésig", [no, no, yes, yes]),
            // Only a part of the keyword
            ("sig", "si", [no, no, no, no]),
            ("sig", "ig", [no, no, no, no]),
            ("sig", "g", [no, no, no, no]),
            ("sig", "xig", [no, no, no, no]),
            ("sig", "", [no, no, no, no]),
            ("", "sig", [no, no, no, no]),
            // Other characters
            (";sig", "a ;sig", [yes, yes, yes, yes]),
            (";sig", "a;sig", [no, no, yes, yes]),
            ("straße", "STRAßE", [yes, no, yes, no]),
            ("ÄGYPTEN", "ägypten", [yes, no, yes, no]),
            ("漢字", "a 漢字", [yes, yes, yes, yes]),
            ("漢字", "x漢字", [no, no, yes, yes]),
            ("ok😀", "ok😀", [yes, yes, yes, yes]),
            // The lower case of this letter has two characters.
            ("i\u{307}x", "aİx", [no, no, yes, no]),
            ("i\u{307}x", "İx", [yes, no, yes, no]),
            ("İx", "i\u{307}x", [yes, no, yes, no]),
            // This one has two lower cases, depending on where it is in a word.
            ("ΣΑΣ", "σας", [yes, no, yes, no]),
            ("σας", "ΣΑΣ", [yes, no, yes, no]),
        ] {
            let actual = [
                matches(Strict, false, keyword, buffer),
                matches(Strict, true, keyword, buffer),
                matches(Loose, false, keyword, buffer),
                matches(Loose, true, keyword, buffer),
            ];
            assert_eq!(actual, expected, "{keyword:?} in {buffer:?}");
        }
    }

    fn lowercase(text: &str) -> String {
        text.to_lowercase().replace('ς', "σ")
    }

    /// The definition of a match, which is slow but simple.
    fn should_match(mode: MatchingMode, case_sensitive: bool, keyword: &str, text: &str) -> bool {
        let (keyword, text) = if case_sensitive {
            (keyword.to_string(), text.to_string())
        } else {
            (lowercase(keyword), lowercase(text))
        };
        let is_in_word = |c: char| !c.is_whitespace() && !c.is_ascii_punctuation();
        match text.strip_suffix(&keyword) {
            Some(before) => mode == Loose || !before.ends_with(is_in_word),
            None => false,
        }
    }

    #[test]
    fn test_every_short_text_matches_as_defined() {
        for (characters, keywords) in [
            (
                ["a", "B", "b", " ", ".", "é", "É"],
                ["ab", "aB", "B", "bé", "É.b", ".a"],
            ),
            (
                ["Σ", "σ", "ς", " ", "İ", "ß", "ẞ"],
                ["ΣΣ", "σς", "İ", "ßσ", "SS", "ẞİ"],
            ),
        ] {
            // All texts with one to four of these characters
            let mut texts = vec![String::new()];
            for start in 0..400 {
                let longer = characters.map(|c| format!("{}{c}", texts[start]));
                texts.extend(longer);
            }
            for keyword in keywords {
                for mode in [Strict, Loose] {
                    for case_sensitive in [false, true] {
                        for text in &texts[1..] {
                            assert_eq!(
                                matches(mode, case_sensitive, keyword, text),
                                should_match(mode, case_sensitive, keyword, text),
                                "{keyword:?} in {text:?}, {mode:?}, {case_sensitive}"
                            );
                        }
                    }
                }
            }
        }
    }

    // ── Which combo is chosen ─────────────────────────────────────

    /// Returns the snippets that are found in many engines, whose hash maps are
    /// all ordered differently.
    fn found_snippets(combos: &[Combo], buffer: &str) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for turn in 0..50 {
            let mut combos = combos.to_vec();
            let first = turn % combos.len();
            combos.rotate_left(first);
            let mut engine = MatcherEngine::new();
            engine.load_combos(&combos);
            let snippet = engine.find_match(buffer, None).unwrap().snippet;
            if !found.contains(&snippet) {
                found.push(snippet);
            }
        }
        found
    }

    #[test]
    fn test_longest_keyword_is_chosen() {
        let combos = [
            loose("sig", "short"),
            loose("xsig", "long"),
            loose("ig", "shortest"),
            strict("sig", "strict"),
        ];
        assert_eq!(found_snippets(&combos, "xsig"), ["long"]);
        assert_eq!(found_snippets(&combos, "sig"), ["strict"]);
        assert_eq!(found_snippets(&combos, "wsig"), ["short"]);
        // The length is the number of characters, not of bytes.
        let combos = [loose("éé", "two"), loose("xéé", "three"), loose("é😀", "-")];
        assert_eq!(found_snippets(&combos, "xéé"), ["three"]);
    }

    #[test]
    fn test_newest_of_several_combos_with_the_same_keyword_is_chosen() {
        let mut combos = ["old", "new", "older"].map(|snippet| strict("sig", snippet));
        for (combo, days) in combos.iter_mut().zip([2, 1, 3]) {
            combo.modified_at -= chrono::TimeDelta::days(days);
        }
        assert_eq!(found_snippets(&combos, "sig"), ["new"]);

        // The time is the same after an import.
        let modified_at = combos[0].modified_at;
        for (combo, id) in combos.iter_mut().zip([8, 9, 7]) {
            combo.modified_at = modified_at;
            combo.id = Uuid::from_u128(id);
        }
        assert_eq!(found_snippets(&combos, "sig"), ["older"]);
    }

    #[test]
    fn test_find_snippet_chooses_the_same_combo() {
        let mut combos = ["old", "new"].map(|snippet| strict("sig", snippet));
        combos[0].modified_at -= chrono::TimeDelta::days(1);
        for combos in [[0, 1], [1, 0]].map(|order| order.map(|i| combos[i].clone())) {
            let mut engine = MatcherEngine::new();
            engine.load_combos(&combos);
            assert_eq!(engine.find_snippet("sig"), Some("new"));
            assert_eq!(engine.find_snippet("SIG"), Some("new"));
        }
    }

    // ── Cost of a key press ───────────────────────────────────────

    /// Counts the allocations of each thread.
    struct CountingAllocator;

    thread_local! {
        static ALLOCATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    unsafe impl std::alloc::GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
            let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
            unsafe { std::alloc::System.alloc(layout) }
        }
        unsafe fn dealloc(&self, pointer: *mut u8, layout: std::alloc::Layout) {
            unsafe { std::alloc::System.dealloc(pointer, layout) }
        }
    }

    #[global_allocator]
    static ALLOCATOR: CountingAllocator = CountingAllocator;

    #[test]
    fn test_text_without_a_match_costs_no_allocation() {
        let mut combos = Vec::new();
        for i in 0..500 {
            combos.push(strict(&format!("kw{i:04}"), "text"));
            combos.push(loose(&format!("LK{i:04}"), "text"));
        }
        let mut engine = MatcherEngine::new();
        engine.load_combos(&combos);
        for buffer in ["hello", "xkw0499", "KW049", "Ägypten 0499", "k"] {
            let before = ALLOCATIONS.get();
            let found = engine.find_match(buffer, None);
            let allocations = ALLOCATIONS.get() - before;
            assert!(found.is_none(), "{buffer}");
            assert_eq!(allocations, 0, "{buffer}");
        }
        assert!(engine.find_match("KW0499", None).is_some());
    }

    // ── MatcherEngine tests ───────────────────────────────────────

    #[test]
    fn test_engine_new_is_empty() {
        let engine = MatcherEngine::new();
        assert_eq!(engine.combo_count(), 0);
        assert!(!engine.is_paused());
    }

    #[test]
    fn test_engine_load_combos() {
        let mut engine = MatcherEngine::new();
        let combos = vec![strict("sig", "Signature"), loose("addr", "123 Main St")];
        engine.load_combos(&combos);
        assert_eq!(engine.combo_count(), 2);
    }

    #[test]
    fn test_engine_skips_disabled_combos() {
        let mut engine = MatcherEngine::new();
        let mut combo = strict("sig", "Signature");
        combo.enabled = false;
        engine.load_combos(&[combo]);
        assert_eq!(engine.combo_count(), 0);
    }

    #[test]
    fn test_engine_strict_match() {
        let mut engine = MatcherEngine::new();
        let combo = strict("sig", "Best regards");
        let combo_id = combo.id;
        engine.load_combos(&[combo]);

        let result = engine.find_match("hello sig", None);
        assert!(result.is_some());
        let m = result.unwrap();
        assert_eq!(m.combo_id, combo_id);
        assert_eq!(m.keyword, "sig");
        assert_eq!(m.snippet, "Best regards");
        assert_eq!(m.keyword_len, 3);
    }

    #[test]
    fn test_engine_strict_no_mid_word() {
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("sig", "Signature")]);
        assert!(engine.find_match("testsig", None).is_none());
    }

    #[test]
    fn test_engine_loose_match_mid_word() {
        let mut engine = MatcherEngine::new();
        let combo = loose("sig", "Signature");
        engine.load_combos(&[combo]);
        assert!(engine.find_match("testsig", None).is_some());
    }

    #[test]
    fn test_engine_empty_buffer() {
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("sig", "Signature")]);
        assert!(engine.find_match("", None).is_none());
    }

    #[test]
    fn test_engine_no_match() {
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("sig", "Signature")]);
        assert!(engine.find_match("hello world", None).is_none());
    }

    #[test]
    fn test_engine_pause_resume() {
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("sig", "Signature")]);

        engine.pause();
        assert!(engine.is_paused());
        assert!(engine.find_match("hello sig", None).is_none());

        engine.resume();
        assert!(!engine.is_paused());
        assert!(engine.find_match("hello sig", None).is_some());
    }

    #[test]
    fn test_engine_excluded_app() {
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("sig", "Signature")]);
        engine.set_excluded_apps(vec!["1password".to_string(), "keepass".to_string()]);

        assert!(engine.find_match("hello sig", Some("1Password")).is_none());
        assert!(engine.find_match("hello sig", Some("KeePass")).is_none());
        assert!(engine.find_match("hello sig", Some("notepad")).is_some());
        assert!(engine.find_match("hello sig", None).is_some());
    }

    #[test]
    fn test_engine_case_insensitive_match() {
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("sig", "Signature")]);
        assert!(engine.find_match("hello SIG", None).is_some());
    }

    #[test]
    fn test_engine_case_sensitive_match() {
        let mut engine = MatcherEngine::new();
        let combo = make_combo("sig", "Signature", MatchingMode::Strict, true);
        engine.load_combos(&[combo]);
        assert!(engine.find_match("hello sig", None).is_some());
        assert!(engine.find_match("hello SIG", None).is_none());
    }

    #[test]
    fn test_engine_reload_clears_previous() {
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("sig", "Signature")]);
        assert_eq!(engine.combo_count(), 1);

        engine.load_combos(&[strict("addr", "Address"), strict("tel", "Phone")]);
        assert_eq!(engine.combo_count(), 2);
        assert!(engine.find_match("hello sig", None).is_none());
    }

    #[test]
    fn test_blank_excluded_apps_do_not_exclude_every_app() {
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("sig", "Regards")]);
        engine.set_excluded_apps(vec!["".into(), "  ".into(), " KeePass ".into()]);
        assert!(engine.find_match("sig", Some("gedit")).is_some());
        assert!(engine.find_match("sig", Some("keepassxc")).is_none());
    }

    #[test]
    fn test_is_app_excluded_partial_match() {
        let mut engine = MatcherEngine::new();
        engine.set_excluded_apps(vec!["password".to_string()]);
        assert!(engine.is_app_excluded("1Password Manager"));
        assert!(!engine.is_app_excluded("notepad"));
    }

    // ── Benchmark-style test: 1000+ combos ────────────────────────

    #[test]
    fn test_engine_performance_large_library() {
        let mut engine = MatcherEngine::new();
        let mut combos = Vec::with_capacity(1500);

        // Generate 1000 strict combos
        for i in 0..1000 {
            combos.push(make_combo(
                &format!("kw{:04}", i),
                &format!("snippet {}", i),
                MatchingMode::Strict,
                false,
            ));
        }
        // Generate 500 loose combos
        for i in 0..500 {
            combos.push(make_combo(
                &format!("lk{:04}", i),
                &format!("loose snippet {}", i),
                MatchingMode::Loose,
                false,
            ));
        }

        engine.load_combos(&combos);
        assert_eq!(engine.combo_count(), 1500);

        // Match near end of list
        let result = engine.find_match("hello kw0999", None);
        assert!(result.is_some());
        assert_eq!(result.unwrap().keyword, "kw0999");

        // Match a loose combo
        let result = engine.find_match("testlk0499", None);
        assert!(result.is_some());
        assert_eq!(result.unwrap().keyword, "lk0499");

        // No match
        let result = engine.find_match("hello world", None);
        assert!(result.is_none());
    }

    #[test]
    fn test_engine_buffer_shorter_than_keyword() {
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("longkeyword", "snippet")]);
        assert!(engine.find_match("lo", None).is_none());
    }

    #[test]
    fn test_default_trait() {
        let engine = MatcherEngine::default();
        assert_eq!(engine.combo_count(), 0);
    }

    #[test]
    fn test_muttontext_window_is_excluded() {
        // Test that MuttonText's own window class is properly excluded
        let mut engine = MatcherEngine::new();
        engine.load_combos(&[strict("github", "https://github.com")]);
        engine.set_excluded_apps(vec!["muttontext".to_string()]);

        // MuttonText window should be excluded (case-insensitive)
        assert!(engine.find_match("github", Some("MuttonText")).is_none());
        assert!(engine.find_match("github", Some("muttontext")).is_none());
        assert!(engine.find_match("github", Some("MUTTONTEXT")).is_none());

        // Other apps should still work
        assert!(engine.find_match("github", Some("gedit")).is_some());
        assert!(engine.find_match("github", None).is_some());
    }
}
