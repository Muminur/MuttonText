//! Expansion pipeline for MuttonText.
//!
//! Connects the matching engine to the substitution engine, orchestrating the
//! full flow: buffer analysis -> match detection -> variable evaluation ->
//! keyword deletion -> snippet insertion -> usage tracking.

use std::panic::{catch_unwind, AssertUnwindSafe};

use chrono::Utc;
use uuid::Uuid;

use crate::managers::clipboard_manager::{ClipboardManager, ClipboardProvider};
use crate::managers::matching::{MatchResult, MatcherEngine};
use crate::managers::substitution::{Keyboard, SubstitutionEngine, SubstitutionError};
use crate::managers::variable_evaluator::{EvalContext, EvalResult, VariableEvaluator};
use crate::models::{Combo, Preferences};

/// Result of a successful expansion.
#[derive(Debug, Clone)]
pub struct ExpansionResult {
    /// ID of the expanded combo.
    pub combo_id: Uuid,
    /// The keyword that was matched and removed.
    pub keyword: String,
    /// The text that was inserted.
    pub text: String,
}

/// The expansion pipeline connects buffer matching to text substitution.
///
/// It holds a `MatcherEngine` for detecting keywords and a `SubstitutionEngine`
/// for performing the actual text replacement.
#[derive(Clone)]
pub struct ExpansionPipeline {
    matcher: MatcherEngine,
    substitution: SubstitutionEngine,
    /// Whether sound feedback is enabled, see `signal_expansion`.
    play_sound: bool,
}

impl ExpansionPipeline {
    /// Creates a new expansion pipeline.
    pub fn new(matcher: MatcherEngine, substitution: SubstitutionEngine) -> Self {
        Self {
            matcher,
            substitution,
            play_sound: false,
        }
    }

    /// Creates a pipeline with default engines.
    pub fn with_defaults() -> Self {
        Self {
            matcher: MatcherEngine::new(),
            substitution: SubstitutionEngine::with_defaults(),
            play_sound: false,
        }
    }

    /// Returns a reference to the matcher engine.
    pub fn matcher(&self) -> &MatcherEngine {
        &self.matcher
    }

    /// Returns a mutable reference to the matcher engine.
    pub fn matcher_mut(&mut self) -> &mut MatcherEngine {
        &mut self.matcher
    }

    /// Returns a reference to the substitution engine.
    pub fn substitution(&self) -> &SubstitutionEngine {
        &self.substitution
    }

    /// Returns a mutable reference to the substitution engine.
    pub fn substitution_mut(&mut self) -> &mut SubstitutionEngine {
        &mut self.substitution
    }

    /// Loads combos into the matcher engine.
    pub fn load_combos(&mut self, combos: &[Combo]) {
        self.matcher.load_combos(combos);
    }

    /// Applies preferences to the pipeline.
    pub fn apply_preferences(&mut self, prefs: &Preferences) {
        self.matcher.set_excluded_apps(prefs.excluded_apps.clone());
        self.play_sound = prefs.play_sound;

        if !prefs.enabled {
            self.matcher.pause();
        } else {
            self.matcher.resume();
        }
    }

    /// Sets whether sound feedback is enabled.
    pub fn set_play_sound(&mut self, play: bool) {
        self.play_sound = play;
    }

    /// Checks the buffer for a matching combo.
    ///
    /// This is the pure matching step without performing substitution.
    /// Returns `Some(MatchResult)` if a combo keyword is detected at the end
    /// of the buffer.
    pub fn process_buffer(&self, buffer: &str, current_app: Option<&str>) -> Option<MatchResult> {
        self.matcher.find_match(buffer, current_app)
    }

    /// Replaces the typed keyword with the evaluated snippet.
    ///
    /// The clipboard is used for `#{clipboard}` and, if `paste` is set, to insert
    /// the text. Without a clipboard, the text is typed.
    pub fn expand<P: ClipboardProvider>(
        &self,
        matched: MatchResult,
        mut clipboard: Option<&mut ClipboardManager<P>>,
        paste: bool,
        keyboard: &mut dyn Keyboard,
    ) -> Result<ExpansionResult, SubstitutionError> {
        let provider = clipboard.as_deref_mut().map(ClipboardManager::provider_mut);
        let text = render_snippet(
            &matched.snippet,
            provider.map(|provider| provider as &mut dyn ClipboardProvider),
            &|keyword| self.matcher.find_snippet(keyword).map(String::from),
        );
        let clipboard = clipboard.filter(|_| paste);
        self.substitution
            .substitute(matched.keyword_len, &text, clipboard, keyboard)?;
        Ok(ExpansionResult {
            combo_id: matched.combo_id,
            keyword: matched.keyword,
            text: text.text,
        })
    }

    /// Calls `play` after an expansion if the user wants a sound.
    pub fn signal_expansion(&self, play: &dyn Fn()) {
        if self.play_sound {
            play();
        }
    }
}

/// Returns the text to insert for a snippet.
///
/// This happens before the keyword is deleted and always succeeds: if the snippet
/// cannot be evaluated, it is inserted as it is.
pub fn render_snippet<'a>(
    snippet: &str,
    clipboard: Option<&'a mut dyn ClipboardProvider>,
    combo_lookup: &'a dyn Fn(&str) -> Option<String>,
) -> EvalResult {
    // A panic would otherwise leave the engine unusable until the next start.
    let result = catch_unwind(AssertUnwindSafe(|| {
        VariableEvaluator.evaluate(snippet, &mut EvalContext::new(clipboard, combo_lookup))
    }));
    match result {
        Ok(Ok(text)) => return text,
        Ok(Err(e)) => tracing::warn!("The snippet is inserted as it is: {}", e),
        Err(_) => tracing::error!("Evaluating the snippet failed, it is inserted as it is"),
    }
    EvalResult {
        text: snippet.to_string(),
        cursor: None,
    }
}

/// Updates usage statistics for a combo after successful expansion.
///
/// Increments `use_count` and sets `last_used` to now. This is no modification of
/// the combo itself. The caller is responsible for persisting the updated combo.
pub fn update_usage_stats(combo: &mut Combo) {
    combo.use_count = combo.use_count.saturating_add(1);
    combo.last_used = Some(Utc::now());
    tracing::debug!(
        "Updated usage stats for combo {}: use_count={}",
        combo.id,
        combo.use_count,
    );
}

/// Plays an expansion notification sound.
///
/// Generates a brief beep (880Hz sine wave, ~50ms duration) using the rodio crate.
/// The sound plays in a background thread and will not block the caller.
/// If the "sound" feature is disabled or audio playback fails, this silently does nothing.
pub(crate) fn play_expansion_sound() {
    #[cfg(feature = "sound")]
    {
        std::thread::spawn(|| {
            if let Err(e) = play_beep() {
                tracing::debug!("Failed to play expansion sound: {}", e);
            }
        });
    }

    #[cfg(not(feature = "sound"))]
    {
        tracing::debug!("Sound feature disabled, skipping expansion sound");
    }
}

#[cfg(feature = "sound")]
fn play_beep() -> Result<(), Box<dyn std::error::Error>> {
    use rodio::source::{SineWave, Source};
    use rodio::{OutputStream, Sink};
    use std::time::Duration;

    // Create output stream and sink
    let (_stream, stream_handle) = OutputStream::try_default()?;
    let sink = Sink::try_new(&stream_handle)?;

    // Generate 880Hz sine wave (A5 note) for 50ms
    let source = SineWave::new(880.0)
        .take_duration(Duration::from_millis(50))
        .amplify(0.20); // 20% volume to avoid being too loud

    sink.append(source);
    sink.sleep_until_end();

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managers::clipboard_manager::mock::MockClipboard;
    use crate::managers::substitution::mock::{MockKeyboard, Pressed};
    use crate::managers::substitution::SubstitutionConfig;
    use crate::models::combo::ComboBuilder;
    use crate::models::matching::MatchingMode;

    fn make_combo(keyword: &str, snippet: &str) -> Combo {
        ComboBuilder::new()
            .keyword(keyword)
            .snippet(snippet)
            .matching_mode(MatchingMode::Strict)
            .build()
            .unwrap()
    }

    fn make_loose_combo(keyword: &str, snippet: &str) -> Combo {
        ComboBuilder::new()
            .keyword(keyword)
            .snippet(snippet)
            .matching_mode(MatchingMode::Loose)
            .build()
            .unwrap()
    }

    // ── process_buffer tests ──────────────────────────────────────

    #[test]
    fn test_process_buffer_match() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[make_combo("sig", "Best regards")]);

        let result = pipeline.process_buffer("hello sig", None);
        assert!(result.is_some());
        let m = result.unwrap();
        assert_eq!(m.keyword, "sig");
        assert_eq!(m.snippet, "Best regards");
    }

    #[test]
    fn test_process_buffer_no_match() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[make_combo("sig", "Best regards")]);

        let result = pipeline.process_buffer("hello world", None);
        assert!(result.is_none());
    }

    #[test]
    fn test_process_buffer_empty() {
        let pipeline = ExpansionPipeline::with_defaults();
        assert!(pipeline.process_buffer("", None).is_none());
    }

    #[test]
    fn test_process_buffer_paused() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[make_combo("sig", "Best regards")]);
        pipeline.matcher_mut().pause();

        assert!(pipeline.process_buffer("hello sig", None).is_none());
    }

    #[test]
    fn test_process_buffer_excluded_app() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[make_combo("sig", "Best regards")]);
        pipeline
            .matcher_mut()
            .set_excluded_apps(vec!["1password".into()]);

        assert!(pipeline
            .process_buffer("hello sig", Some("1Password"))
            .is_none());
        assert!(pipeline
            .process_buffer("hello sig", Some("notepad"))
            .is_some());
    }

    #[test]
    fn test_process_buffer_strict_no_mid_word() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[make_combo("sig", "Best regards")]);

        assert!(pipeline.process_buffer("testsig", None).is_none());
    }

    #[test]
    fn test_process_buffer_loose_mid_word() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[make_loose_combo("sig", "Best regards")]);

        assert!(pipeline.process_buffer("testsig", None).is_some());
    }

    #[test]
    fn test_process_buffer_disabled_combo() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        let mut combo = make_combo("sig", "Best regards");
        combo.enabled = false;
        pipeline.load_combos(&[combo]);

        assert!(pipeline.process_buffer("hello sig", None).is_none());
    }

    // ── apply_preferences tests ───────────────────────────────────

    #[test]
    fn test_apply_preferences_disabled() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[make_combo("sig", "Best regards")]);

        let prefs = Preferences {
            enabled: false,
            ..Default::default()
        };
        pipeline.apply_preferences(&prefs);

        assert!(pipeline.matcher().is_paused());
        assert!(pipeline.process_buffer("hello sig", None).is_none());
    }

    #[test]
    fn test_apply_preferences_enabled() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[make_combo("sig", "Best regards")]);

        let prefs = Preferences::default(); // enabled = true
        pipeline.apply_preferences(&prefs);

        assert!(!pipeline.matcher().is_paused());
        assert!(pipeline.process_buffer("hello sig", None).is_some());
    }

    #[test]
    fn test_apply_preferences_excluded_apps() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[make_combo("sig", "Best regards")]);

        let prefs = Preferences {
            excluded_apps: vec!["keepass".to_string()],
            ..Default::default()
        };
        pipeline.apply_preferences(&prefs);

        assert!(pipeline
            .process_buffer("hello sig", Some("KeePass"))
            .is_none());
    }

    #[test]
    fn test_apply_preferences_sound() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        let prefs = Preferences {
            play_sound: true,
            ..Default::default()
        };
        pipeline.apply_preferences(&prefs);
        // Just verify it doesn't panic
    }

    // ── update_usage_stats tests ──────────────────────────────────

    #[test]
    fn test_update_usage_stats_increments_count() {
        let mut combo = make_combo("sig", "Best regards");
        assert_eq!(combo.use_count, 0);
        assert!(combo.last_used.is_none());

        update_usage_stats(&mut combo);

        assert_eq!(combo.use_count, 1);
        assert!(combo.last_used.is_some());
    }

    #[test]
    fn test_update_usage_stats_multiple() {
        let mut combo = make_combo("sig", "Best regards");

        update_usage_stats(&mut combo);
        update_usage_stats(&mut combo);
        update_usage_stats(&mut combo);

        assert_eq!(combo.use_count, 3);
    }

    #[test]
    fn test_update_usage_stats_is_no_modification() {
        let mut combo = make_combo("sig", "Best regards");
        let modified_at = combo.modified_at - chrono::TimeDelta::days(1);
        combo.modified_at = modified_at;

        update_usage_stats(&mut combo);

        assert_eq!(combo.modified_at, modified_at);
    }

    // ── Evaluation of the snippet ─────────────────────────────────

    #[test]
    fn test_render_snippet_evaluates_variables() {
        let mut clipboard = MockClipboard::with_text("copied");
        let text = render_snippet(
            "<#{clipboard}> #{combo:x}#{cursor}!",
            Some(&mut clipboard),
            &|keyword| Some(format!("[{keyword}]")),
        );
        assert_eq!(text.text, "<copied> [x]!");
        assert_eq!(text.cursor, Some(12));
    }

    #[test]
    fn test_render_snippet_falls_back_to_the_snippet() {
        let mut clipboard = MockClipboard::with_text(&"x".repeat(600_000));
        let panics = |_: &str| -> Option<String> { panic!("in the lookup") };
        let finds_nothing = |_: &str| None;
        let snippet = "a #{cursor}#{clipboard}#{clipboard}";
        let text = render_snippet(snippet, Some(&mut clipboard), &finds_nothing);
        assert_eq!((text.text.as_str(), text.cursor), (snippet, None));

        for snippet in ["a #{date}#{combo:x}", "a #{cursor}#{upper:x}"] {
            let text = render_snippet(snippet, None, &panics);
            assert_eq!((text.text.as_str(), text.cursor), (snippet, None));
        }
    }

    // ── Expansion ─────────────────────────────────────────────────

    fn pipeline() -> ExpansionPipeline {
        let config = SubstitutionConfig {
            paste_restore_delay_ms: 0,
            ..Default::default()
        };
        let mut disabled = make_combo("off", "disabled");
        disabled.enabled = false;
        let mut pipeline =
            ExpansionPipeline::new(MatcherEngine::new(), SubstitutionEngine::new(config));
        pipeline.load_combos(&[
            make_combo("sig", "Dear #{cursor},\n#{upper:name}"),
            make_combo("name", "Zoë"),
            make_combo("path", r"C:\\temp\#{x}"),
            make_combo("quote", "> #{clipboard}"),
            make_combo("bad", "#{combo:off}"),
            disabled,
        ]);
        pipeline
    }

    /// Expands `keyword` while "copied" is on the clipboard.
    fn expand(keyword: &str, with_clipboard: bool, paste: bool) -> (String, Vec<Pressed>) {
        let pipeline = pipeline();
        let clipboard = MockClipboard::with_text("copied");
        let mut keyboard = MockKeyboard {
            clipboard: clipboard.clone(),
            ..Default::default()
        };
        let mut manager = ClipboardManager::new(clipboard.clone());
        let result = pipeline.expand(
            pipeline.process_buffer(keyword, None).unwrap(),
            with_clipboard.then_some(&mut manager),
            paste,
            &mut keyboard,
        );
        assert_eq!(clipboard.text().unwrap(), "copied");
        let pressed = keyboard.pressed.lock().unwrap().clone();
        (result.unwrap().text, pressed)
    }

    #[test]
    fn test_expand_inserts_the_evaluated_text() {
        let text = "Dear ,\nZOË";
        let paste = Pressed::Paste(Some(text.into()));
        for (with_clipboard, paste_if_possible, insert) in [
            (true, true, paste),
            (true, false, Pressed::Type(text.into())),
            (false, true, Pressed::Type(text.into())),
        ] {
            let (inserted, pressed) = expand("sig", with_clipboard, paste_if_possible);
            assert_eq!(inserted, text);
            assert_eq!(pressed, [Pressed::Delete(3), insert, Pressed::Left(5)]);
        }
    }

    #[test]
    fn test_expand_uses_the_clipboard_even_if_the_text_is_typed() {
        assert_eq!(expand("quote", true, true).0, "> copied");
        assert_eq!(expand("quote", true, false).0, "> copied");
        assert_eq!(expand("quote", false, false).0, "> ");
    }

    #[test]
    fn test_expand_keeps_what_is_not_a_variable() {
        assert_eq!(expand("path", true, true).0, r"C:\\temp\#{x}");
        assert_eq!(expand("bad", true, true).0, "#{combo:off}");
    }

    /// With the keywords as the matcher finds them, not as they are written.
    #[test]
    fn test_combos_that_contain_each_other() {
        let mut exact = make_combo("API", "exact");
        exact.case_sensitive = true;
        let mut disabled = make_combo("off", "disabled");
        disabled.enabled = false;
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[
            make_combo("Aa", "a #{combo:BB}"),
            make_combo("Bb", "b #{combo:aa}"),
            make_combo("self", "me #{upper:SELF}"),
            make_combo(
                "list",
                "#{combo:API} #{combo:api} #{combo:off} #{lower:Self}",
            ),
            exact,
            disabled,
        ]);
        for (keyword, expected) in [
            ("aa", "a b #{combo:aa}"),
            ("bb", "b a #{combo:BB}"),
            ("self", "me #{upper:SELF}"),
            ("list", "exact #{combo:api} #{combo:off} me #{upper:self}"),
        ] {
            let mut keyboard = MockKeyboard::default();
            let matched = pipeline.process_buffer(keyword, None).unwrap();
            let clipboard = None::<&mut ClipboardManager<MockClipboard>>;
            let result = pipeline.expand(matched, clipboard, false, &mut keyboard);
            assert_eq!(result.unwrap().text, expected);
        }
    }

    // ── Pipeline construction tests ───────────────────────────────

    #[test]
    fn test_pipeline_with_defaults() {
        let pipeline = ExpansionPipeline::with_defaults();
        assert_eq!(pipeline.matcher().combo_count(), 0);
        assert!(!pipeline.matcher().is_paused());
    }

    #[test]
    fn test_pipeline_load_combos() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.load_combos(&[
            make_combo("sig", "Signature"),
            make_combo("addr", "Address"),
        ]);
        assert_eq!(pipeline.matcher().combo_count(), 2);
    }

    #[test]
    fn test_pipeline_set_play_sound() {
        let mut pipeline = ExpansionPipeline::with_defaults();
        pipeline.set_play_sound(true);
        // No panic = success (sound is a stub)
    }

    // ── E2E-style integration test (no actual key simulation) ─────

    #[test]
    fn test_full_expansion_flow_detection() {
        // This tests the detection part of the pipeline end-to-end.
        // Actual key simulation requires a display server so we test the
        // match + result structure.
        let mut pipeline = ExpansionPipeline::with_defaults();
        let combo = make_combo("sig", "Best regards,\nJohn");
        let combo_id = combo.id;
        pipeline.load_combos(&[combo]);

        // Simulate typing "hello sig"
        let buffers = [
            "h",
            "he",
            "hel",
            "hell",
            "hello",
            "hello ",
            "hello s",
            "hello si",
            "hello sig",
        ];

        for &buf in &buffers[..buffers.len() - 1] {
            assert!(
                pipeline.process_buffer(buf, None).is_none(),
                "Should not match on '{}'",
                buf
            );
        }

        let result = pipeline.process_buffer("hello sig", None);
        assert!(result.is_some());
        let m = result.unwrap();
        assert_eq!(m.combo_id, combo_id);
        assert_eq!(m.keyword, "sig");
        assert_eq!(m.snippet, "Best regards,\nJohn");
        assert_eq!(m.keyword_len, 3);
    }

    #[test]
    fn test_play_expansion_sound_does_not_panic() {
        // Verify that calling play_expansion_sound() doesn't panic
        // even if audio system is unavailable or feature is disabled
        super::play_expansion_sound();
        // Give thread a moment to spawn if sound feature is enabled
        std::thread::sleep(std::time::Duration::from_millis(10));
        // If we reach here without panic, test passes
    }
}
