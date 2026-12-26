//! Evaluation of the variables in a snippet.
//!
//! | Variable                               | Inserts                                 |
//! |----------------------------------------|-----------------------------------------|
//! | `#{date}`, `#{time}`, `#{dateTime}`    | `2026-12-25`, `14:30:05`, or both       |
//! | `#{dateTime:FORMAT}`                   | the time in a strftime format           |
//! | `#{dateTime:SHIFT}`                    | the time shifted by e.g. `+1d` or `-2h` |
//! | `#{dateTime:SHIFT:FORMAT}`             | both                                    |
//! | `#{clipboard}`                         | the text on the clipboard               |
//! | `#{combo:KEYWORD}`                     | the snippet of another active combo     |
//! | `#{upper:KEYWORD}`, `#{lower:KEYWORD}` | the same in upper or lower case         |
//! | `#{cursor}`                            | nothing, the cursor is moved here       |
//! | `#{envVar:NAME}`                       | a variable in `ALLOWED_ENV_VARS`        |
//!
//! Snippets may also contain code, where `#{...}` has another meaning. All other
//! text is therefore left alone, and so is a variable that cannot be evaluated,
//! e.g. because its format is invalid or the other combo does not exist.
//!
//! Backslashes directly in front of a variable escape it: `\#{date}` inserts
//! `#{date}` and `\\#{date}` inserts a backslash and the date. Inside of a
//! variable, `\}` is a brace and `\\` a backslash. Everywhere else a backslash
//! has no meaning.

use std::env;
use std::fmt::Write;
use std::rc::Rc;

use chrono::format::StrftimeItems;
use chrono::{DateTime, Datelike, Local, Months, NaiveDateTime, TimeDelta, TimeZone};
use thiserror::Error;

use crate::managers::clipboard_manager::ClipboardProvider;

/// Reasons why a variable or a whole snippet cannot be evaluated.
#[derive(Debug, Error, PartialEq)]
pub enum VariableError {
    #[error("it needs a parameter")]
    MissingParameter,

    #[error("it does not take a parameter")]
    UnexpectedParameter,

    #[error("there is no active combo with the keyword '{0}'")]
    ComboNotFound(String),

    #[error("the combo '{0}' contains itself or is nested too deeply")]
    RecursionDetected(String),

    #[error("invalid time shift '{0}'")]
    InvalidTimeShift(String),

    #[error("invalid date format '{0}'")]
    InvalidFormat(String),

    #[error("access to the environment variable '{0}' is not allowed")]
    EnvVarNotAllowed(String),

    #[error("the environment variable '{0}' is not set")]
    EnvVarNotSet(String),

    #[error("the text would be longer than {MAX_OUTPUT_SIZE} bytes")]
    OutputTooLarge,

    #[error("there are more than {MAX_VARIABLES} variables")]
    TooManyVariables,
}

impl VariableError {
    /// Whether the evaluation ends. Other errors only affect one variable.
    fn is_fatal(&self) -> bool {
        matches!(self, Self::OutputTooLarge | Self::TooManyVariables)
    }
}

// Combos can contain each other, so a few small ones can add up to any size. The
// limits apply to everything that is inserted for one keyword.
const MAX_NESTING: usize = 10;
const MAX_VARIABLES: usize = 1_000;
const MAX_OUTPUT_SIZE: usize = 1_000_000;

/// Longest parameter in bytes. It ends the search for a missing brace.
const MAX_PARAMETER_SIZE: usize = 1_000;

/// The environment variables that a snippet may use. Snippets can be imported
/// from others, so nothing that may contain a secret belongs here.
const ALLOWED_ENV_VARS: &[&str] = &[
    "HOME",
    "USER",
    "USERNAME",
    "LANG",
    "SHELL",
    "TERM",
    "PATH",
    "COMPUTERNAME",
    "HOSTNAME",
    "OS",
    "PROCESSOR_ARCHITECTURE",
    "TMP",
    "TEMP",
    "TMPDIR",
];

/// What the variables of a snippet refer to.
pub struct EvalContext<'a> {
    now: DateTime<Local>,
    clipboard: Option<&'a mut dyn ClipboardProvider>,
    combo_lookup: &'a dyn Fn(&str) -> Option<String>,
    env_lookup: fn(&str) -> Option<String>,
}

impl<'a> EvalContext<'a> {
    /// `combo_lookup` returns the snippet for a keyword.
    pub fn new(
        clipboard: Option<&'a mut dyn ClipboardProvider>,
        combo_lookup: &'a dyn Fn(&str) -> Option<String>,
    ) -> Self {
        Self {
            now: Local::now(),
            clipboard,
            combo_lookup,
            env_lookup: |name| env::var(name).ok(),
        }
    }
}

/// A snippet after its variables have been evaluated.
#[derive(Debug, Clone, PartialEq)]
pub struct EvalResult {
    pub text: String,
    /// Where the cursor belongs, as a byte offset in `text`. `None` leaves it at
    /// the end.
    pub cursor: Option<usize>,
}

/// The main variable evaluator.
#[derive(Debug, Default)]
pub struct VariableEvaluator;

impl VariableEvaluator {
    /// Evaluates the variables in `snippet`. This only fails if the result would
    /// be too large.
    pub fn evaluate(
        &self,
        snippet: &str,
        ctx: &mut EvalContext<'_>,
    ) -> Result<EvalResult, VariableError> {
        if !snippet.contains("#{") {
            return Ok(EvalResult {
                text: snippet.to_string(),
                cursor: None,
            });
        }
        let mut evaluation = Evaluation {
            ctx,
            text: String::with_capacity(snippet.len()),
            cursor: None,
            clipboard_text: None,
            variables: 0,
            open_snippets: Vec::new(),
        };
        evaluation.append_snippet(snippet.into())?;
        Ok(EvalResult {
            text: evaluation.text,
            cursor: evaluation.cursor,
        })
    }
}

// ─── Parser ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
enum Name {
    Date,
    Time,
    DateTime,
    Clipboard,
    Combo,
    Upper,
    Lower,
    Cursor,
    EnvVar,
}

impl Name {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "date" => Self::Date,
            "time" => Self::Time,
            "dateTime" => Self::DateTime,
            "clipboard" => Self::Clipboard,
            "combo" => Self::Combo,
            "upper" => Self::Upper,
            "lower" => Self::Lower,
            "cursor" => Self::Cursor,
            "envVar" => Self::EnvVar,
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq)]
struct Variable<'a> {
    /// The variable as it is written in the snippet.
    source: &'a str,
    name: Name,
    /// Everything after the first colon.
    parameter: Option<String>,
}

/// Parses the variable at the beginning of `text`. Returns `None` if it is
/// anything else.
fn parse_variable(text: &str) -> Option<Variable<'_>> {
    let body = text.strip_prefix("#{")?;
    let name_len = body.bytes().take_while(u8::is_ascii_alphabetic).count();
    let name = Name::parse(&body[..name_len])?;
    let start = text.len() - body.len() + name_len + 1;
    match body.as_bytes().get(name_len)? {
        b'}' => {
            return Some(Variable {
                source: &text[..start],
                name,
                parameter: None,
            })
        }
        b':' => {}
        _ => return None,
    }

    let mut parameter = String::new();
    let mut chars = text[start..].char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        if offset > MAX_PARAMETER_SIZE {
            return None;
        }
        match c {
            '}' => {
                return Some(Variable {
                    source: &text[..=start + offset],
                    name,
                    parameter: Some(parameter),
                })
            }
            '\\' => {
                let escaped = chars.next_if(|(_, next)| matches!(next, '}' | '\\'));
                parameter.push(escaped.map_or('\\', |(_, next)| next));
            }
            _ => parameter.push(c),
        }
    }
    None
}

// ─── Evaluator ───────────────────────────────────────────────────────────────

/// The state while a snippet and the combos in it are evaluated.
struct Evaluation<'a, 'b> {
    ctx: &'a mut EvalContext<'b>,
    text: String,
    cursor: Option<usize>,
    /// The text on the clipboard, once a variable has needed it.
    clipboard_text: Option<Rc<str>>,
    /// Number of variables so far, including those in other combos.
    variables: usize,
    /// The snippets that are being evaluated, each one contained in the one
    /// before it.
    open_snippets: Vec<Rc<str>>,
}

impl Evaluation<'_, '_> {
    fn append(&mut self, text: &str) -> Result<(), VariableError> {
        self.text.push_str(text);
        if self.text.len() > MAX_OUTPUT_SIZE {
            return Err(VariableError::OutputTooLarge);
        }
        Ok(())
    }

    fn append_snippet(&mut self, snippet: Rc<str>) -> Result<(), VariableError> {
        self.open_snippets.push(snippet.clone());
        let mut rest = &*snippet;
        let mut search_start = 0;
        while let Some(offset) = rest[search_start..].find("#{") {
            let start = search_start + offset;
            let Some(variable) = parse_variable(&rest[start..]) else {
                search_start = start + "#{".len();
                continue;
            };
            let before = &rest[..start];
            let backslashes = before.len() - before.trim_end_matches('\\').len();
            self.append(&before[..before.len() - backslashes.div_ceil(2)])?;
            if backslashes % 2 == 1 {
                self.append(variable.source)?;
            } else {
                self.append_variable(&variable)?;
            }
            rest = &rest[start + variable.source.len()..];
            search_start = 0;
        }
        self.append(rest)?;
        self.open_snippets.pop();
        Ok(())
    }

    fn append_variable(&mut self, variable: &Variable<'_>) -> Result<(), VariableError> {
        self.variables += 1;
        if self.variables > MAX_VARIABLES {
            return Err(VariableError::TooManyVariables);
        }
        match self.append_value(variable) {
            Err(e) if !e.is_fatal() => {
                // The error contains a part of the snippet, which may be private.
                tracing::warn!("A variable cannot be evaluated and is inserted as it is");
                self.append(variable.source)
            }
            result => result,
        }
    }

    /// Unless the error is fatal, nothing has been appended if this fails.
    fn append_value(&mut self, variable: &Variable<'_>) -> Result<(), VariableError> {
        let parameter = variable.parameter.as_deref();
        let required = || match parameter {
            Some(parameter) if !parameter.is_empty() => Ok(parameter),
            _ => Err(VariableError::MissingParameter),
        };
        match variable.name {
            Name::DateTime => self.append_date_time(parameter.unwrap_or_default()),
            Name::Combo => self.append_combo(required()?, |text| text.to_string()),
            Name::Upper => self.append_combo(required()?, str::to_uppercase),
            Name::Lower => self.append_combo(required()?, str::to_lowercase),
            Name::EnvVar => {
                let value = self.env_var(required()?)?;
                self.append(&value)
            }
            _ if parameter.is_some() => Err(VariableError::UnexpectedParameter),
            Name::Date => self.append_date_time("%Y-%m-%d"),
            Name::Time => self.append_date_time("%H:%M:%S"),
            Name::Clipboard => {
                let text = match &self.clipboard_text {
                    Some(text) => text.clone(),
                    None => self.read_clipboard().into(),
                };
                self.clipboard_text = Some(text.clone());
                self.append(&text)
            }
            Name::Cursor => {
                self.cursor.get_or_insert(self.text.len());
                Ok(())
            }
        }
    }

    /// Returns an empty string if there is something else than text on the
    /// clipboard.
    fn read_clipboard(&mut self) -> String {
        let Some(clipboard) = &mut self.ctx.clipboard else {
            tracing::warn!("The clipboard is not available, so #{{clipboard}} is empty");
            return String::new();
        };
        match clipboard.read_text() {
            // A NUL would end the text when it is passed to another program.
            Ok(text) => text.replace('\0', ""),
            Err(e) => {
                tracing::warn!("#{{clipboard}} is empty: {}", e);
                String::new()
            }
        }
    }

    fn env_var(&self, name: &str) -> Result<String, VariableError> {
        if !ALLOWED_ENV_VARS.contains(&name) {
            return Err(VariableError::EnvVarNotAllowed(name.to_string()));
        }
        (self.ctx.env_lookup)(name).ok_or_else(|| VariableError::EnvVarNotSet(name.to_string()))
    }

    fn append_combo(
        &mut self,
        keyword: &str,
        convert: impl Fn(&str) -> String,
    ) -> Result<(), VariableError> {
        let snippet = (self.ctx.combo_lookup)(keyword)
            .ok_or_else(|| VariableError::ComboNotFound(keyword.to_string()))?;
        let is_open = self.open_snippets.iter().any(|open| **open == *snippet);
        if is_open || self.open_snippets.len() > MAX_NESTING {
            return Err(VariableError::RecursionDetected(keyword.to_string()));
        }

        let start = self.text.len();
        let cursor_before = self.cursor;
        self.append_snippet(snippet.into())?;

        // The conversion may change the length, so the part in front of a cursor
        // is converted separately.
        let inserted = self.text.split_off(start);
        let cursor = match cursor_before {
            None => self.cursor.map(|cursor| cursor - start),
            Some(_) => None,
        };
        let (before_cursor, rest) = inserted.split_at(cursor.unwrap_or(0));
        self.append(&convert(before_cursor))?;
        if cursor.is_some() {
            self.cursor = Some(self.text.len());
        }
        self.append(&convert(rest))
    }

    /// `parameter` is a shift, a format, or both with a colon in between.
    fn append_date_time(&mut self, parameter: &str) -> Result<(), VariableError> {
        let (first, rest) = match parameter.split_once(':') {
            Some((first, rest)) => (first, Some(rest)),
            None => (parameter, None),
        };
        let (shift, format) = if first.is_empty() || is_time_shift(first) {
            (first, rest.unwrap_or_default())
        } else {
            ("", parameter)
        };

        let time = match shift {
            "" => self.ctx.now,
            shift => shift_time(self.ctx.now, shift)
                .ok_or_else(|| VariableError::InvalidTimeShift(shift.to_string()))?,
        };
        let format = match format {
            "" => "%Y-%m-%d %H:%M:%S",
            format => format,
        };
        // `to_string` would panic if the format is invalid.
        let invalid_format = || VariableError::InvalidFormat(format.to_string());
        let items = StrftimeItems::new(format).parse();
        let items = items.map_err(|_| invalid_format())?;
        let mut text = String::new();
        write!(text, "{}", time.format_with_items(items.iter())).map_err(|_| invalid_format())?;
        self.append(&text)
    }
}

// ─── Time shifts ─────────────────────────────────────────────────────────────

/// Whether the text is meant to be a time shift. With a sign it is one even if
/// it is not valid, so that a mistake is not taken for a format.
fn is_time_shift(text: &str) -> bool {
    if text.starts_with(['+', '-']) {
        return !text.contains('%');
    }
    let digits = text.trim_end_matches(|c: char| "smhdwMy".contains(c));
    digits.len() + 1 == text.len()
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Shifts `now` by a number of seconds, minutes, hours, days, weeks, months or
/// years, written as e.g. `+30m` or `-1M`. Returns `None` if the shift is
/// invalid or the year does not have one to four digits.
fn shift_time(now: DateTime<Local>, shift: &str) -> Option<DateTime<Local>> {
    let unit = shift.chars().last()?;
    let number: i64 = shift[..shift.len() - unit.len_utf8()].parse().ok()?;
    let in_range = |time: &NaiveDateTime| (1..=9999).contains(&time.year());

    let duration = match unit {
        's' => TimeDelta::try_seconds(number)?,
        'm' => TimeDelta::try_minutes(number)?,
        'h' => TimeDelta::try_hours(number)?,
        'd' | 'w' | 'M' | 'y' => {
            let local = now.naive_local();
            let shifted = match unit {
                'd' => local.checked_add_signed(TimeDelta::try_days(number)?),
                'w' => local.checked_add_signed(TimeDelta::try_weeks(number)?),
                _ => {
                    let months = number.checked_mul(if unit == 'y' { 12 } else { 1 })?;
                    let count = Months::new(months.unsigned_abs().try_into().ok()?);
                    if months < 0 {
                        local.checked_sub_months(count)
                    } else {
                        local.checked_add_months(count)
                    }
                }
            };
            let shifted = shifted.filter(in_range)?;
            // A time that is skipped when the clocks go forward is an hour later.
            return [shifted, shifted + TimeDelta::hours(1)]
                .iter()
                .find_map(|time| Local.from_local_datetime(time).earliest());
        }
        _ => return None,
    };
    let shifted = now.naive_utc().checked_add_signed(duration);
    shifted
        .filter(in_range)
        .map(|time| Local.from_utc_datetime(&time))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managers::clipboard_manager::mock::MockClipboard;

    /// Evaluates `snippet` at 14:30:05 on 31 January 2026.
    fn try_run(
        snippet: &str,
        clipboard: &str,
        combos: &[(&str, &str)],
    ) -> Result<EvalResult, VariableError> {
        let mut clipboard = MockClipboard::with_text(clipboard);
        let lookup = |keyword: &str| {
            let combo = combos.iter().find(|(k, _)| *k == keyword);
            combo.map(|(_, snippet)| snippet.to_string())
        };
        let mut ctx = EvalContext {
            now: Local.with_ymd_and_hms(2026, 1, 31, 14, 30, 5).unwrap(),
            env_lookup: |name| (name != "TERM").then(|| format!("<{name}>")),
            ..EvalContext::new(Some(&mut clipboard), &lookup)
        };
        VariableEvaluator.evaluate(snippet, &mut ctx)
    }

    fn run(snippet: &str, clipboard: &str, combos: &[(&str, &str)]) -> (String, Option<usize>) {
        let result = try_run(snippet, clipboard, combos).unwrap();
        (result.text, result.cursor)
    }

    fn eval(snippet: &str) -> String {
        run(snippet, "clip", &[]).0
    }

    // ── Text that is not a variable ──────────────────────────────────

    #[test]
    fn test_snippet_without_variables_is_unchanged() {
        for snippet in [
            "",
            "hello world",
            r"C:\Users\me\\share",
            r"\\server\share\\",
            r"regex: \\d+\} \#",
            "# {date} {date} #(date) #",
            "tab\t, CR LF\r\n, NUL \0 and é😀",
        ] {
            assert_eq!(eval(snippet), snippet);
        }
    }

    #[test]
    fn test_backslashes_in_a_snippet_with_variables_are_unchanged() {
        assert_eq!(
            eval(r"C:\new\\dir\ #{clipboard} \n\\"),
            r"C:\new\\dir\ clip \n\\"
        );
    }

    /// What people had in their snippets before there were variables.
    #[test]
    fn test_ordinary_text_is_unchanged() {
        for text in [
            r"C:\Users\me\new\table.txt and \\server\share",
            r"^\s*(\d{1,3}\.){3}\d{1,3}\\?$ [#{}]+ \#\{",
            r##"{"path": "C:\\tmp", "color": "#fff", "nested": {"a": {}}}"##,
            r##"echo "${HOME}/$1" ${#array[@]} $(date) # a comment {"##,
            r#"puts "Hi #{name}, #{order.id}: \#{escaped}\n""#,
            "# Title\n## #1 {#anchor}\n- [ ] `code` **bold** [link](#a){:target}\n",
            "one\r\ntwo\r\n\r\n",
            "👨\u{200D}👩\u{200D}👧 𝒳 🇩🇪",
            "שלום #{שם} مرحبا",
            "100 % #",
            "#{",
            "##{{",
        ] {
            assert_eq!(eval(text), text);
            // Nor does a variable change the text around it.
            assert_eq!(
                eval(&format!("{text} #{{clipboard}} {text}")),
                format!("{text} clip {text}")
            );
        }
    }

    /// Code with string interpolation, typing errors and so on.
    #[test]
    fn test_unknown_and_malformed_variables_are_unchanged() {
        for snippet in [
            "#{",
            "}#{",
            "a #{ b",
            "#{}",
            "#{:x}",
            r#"puts "Hello #{name}, you are #{user.age} years old""#,
            r##""#{@first} #{items.map { |i| "#{i}: x" }.join(",")}""##,
            r#"#{date.strftime("%d")} #{time + 1}"#,
            ".col-#{$i} { width: math.div(100%, $i); }",
            r##"color: "#{theme:primary:500}""##,
            "#{Date} #{DATE} #{ date } #{dates}",
            "#{date",
            "#{dateTime:%Y",
            r"#{dateTime:%Y\}",
            // Backslashes only have a meaning in front of a variable.
            r"\#{name} \\#{name}",
        ] {
            assert_eq!(eval(snippet), snippet);
        }
    }

    #[test]
    fn test_variables_next_to_malformed_ones_are_evaluated() {
        assert_eq!(eval("#{ #{clipboard}"), "#{ clip");
        assert_eq!(eval("#{f(#{clipboard})} #{x}"), "#{f(clip)} #{x}");
    }

    #[test]
    fn test_escaped_variables() {
        for (snippet, expected) in [
            (r"\#{clipboard}", "#{clipboard}"),
            (r"\\#{clipboard}", r"\clip"),
            (r"\\\#{clipboard}", r"\#{clipboard}"),
            (r"\\\\#{clipboard}", r"\\clip"),
            (r"#{clipboard}\#{clipboard}", "clip#{clipboard}"),
            (r"C:\logs\\#{clipboard}.txt", r"C:\logs\clip.txt"),
            (r"\#{dateTime:%H\}}", r"#{dateTime:%H\}}"),
        ] {
            assert_eq!(eval(snippet), expected, "{snippet}");
        }
    }

    #[test]
    fn test_variables_that_are_not_available_are_unchanged() {
        for snippet in [
            "#{input} #{input:Time (hh:mm)}",
            "#{key:Enter} #{key:Tab:3} #{key:Tab:1000}",
            "#{shortcut:Ctrl+C} #{delay:500} #{delay:x}",
            "#{shell:ls} #{script:ls} #{shellScript:ls}",
            "#{appleScript:beep} #{powershell:Get-Date}",
        ] {
            assert_eq!(eval(snippet), snippet);
        }
    }

    #[test]
    fn test_missing_and_unexpected_parameters() {
        for snippet in [
            "#{date:%d}",
            "#{time:%H}",
            "#{clipboard:x}",
            "#{cursor:x}",
            "#{combo} #{combo:} #{upper} #{lower:}",
            "#{envVar} #{envVar:}",
        ] {
            assert_eq!(eval(snippet), snippet);
        }
    }

    // ── Date and time ────────────────────────────────────────────────

    #[test]
    fn test_date_and_time() {
        for (snippet, expected) in [
            ("#{date}", "2026-01-31"),
            ("#{time}", "14:30:05"),
            ("#{dateTime}", "2026-01-31 14:30:05"),
            ("#{dateTime:}", "2026-01-31 14:30:05"),
            ("#{dateTime:%Y}", "2026"),
            ("#{dateTime:%d.%m.%Y}", "31.01.2026"),
            ("#{dateTime:%H:%M}", "14:30"),
            ("#{dateTime:%H:%M:%S}", "14:30:05"),
            ("#{dateTime:at %H:%M: 100%%}", "at 14:30: 100%"),
            (r"#{dateTime:{%Y\}}", "{2026}"),
        ] {
            assert_eq!(eval(snippet), expected, "{snippet}");
        }
    }

    #[test]
    fn test_shifted_date_and_time() {
        for (snippet, expected) in [
            ("#{dateTime:+1d}", "2026-02-01 14:30:05"),
            ("#{dateTime:+1d:}", "2026-02-01 14:30:05"),
            ("#{dateTime:+1d:%Y-%m-%d %H:%M}", "2026-02-01 14:30"),
            ("#{dateTime:-2h:%H:%M:%S}", "12:30:05"),
            ("#{dateTime:+30m:%H:%M}", "15:00"),
            ("#{dateTime:45m:%H:%M}", "15:15"),
            ("#{dateTime:-5s:%S}", "00"),
            ("#{dateTime:+1w:%d.%m.}", "07.02."),
            ("#{dateTime:+0d:%H:%M}", "14:30"),
            ("#{dateTime::%Y}", "2026"),
            // Months and years follow the calendar.
            ("#{dateTime:+1M:%Y-%m-%d}", "2026-02-28"),
            ("#{dateTime:-2M:%Y-%m-%d}", "2025-11-30"),
            ("#{dateTime:+3y:%Y-%m-%d}", "2029-01-31"),
            ("#{dateTime:-1y:%Y-%m-%d}", "2025-01-31"),
            // The limits of what is accepted.
            ("#{dateTime:+7973y:%Y}", "9999"),
            ("#{dateTime:-2025y:%Y}", "0001"),
        ] {
            assert_eq!(eval(snippet), expected, "{snippet}");
        }
    }

    #[test]
    fn test_invalid_formats_and_shifts_are_unchanged() {
        for snippet in [
            "#{dateTime:%Q}",
            "#{dateTime:%}",
            "#{dateTime:100%}",
            "#{dateTime:+1d:%Q}",
            "#{dateTime:+abc:%Y}",
            "#{dateTime:+1x:%Y}",
            "#{dateTime:+:%Y}",
            "#{dateTime:-d:%Y}",
            "#{dateTime:+1é:%Y}",
            "#{dateTime:+7974y:%Y}",
            "#{dateTime:-2026y:%Y}",
            "#{dateTime:+300000y:%Y}",
            "#{dateTime:+99999999h:%Y}",
            "#{dateTime:+9223372036854775807s:%Y}",
            "#{dateTime:+9223372036854775807d:%Y}",
            "#{dateTime:-9223372036854775808w:%Y}",
            "#{dateTime:-9223372036854775808M:%Y}",
            "#{dateTime:+99999999999999999999d:%Y}",
        ] {
            assert_eq!(eval(snippet), snippet);
        }
    }

    /// An invalid one must neither panic nor change the snippet.
    #[test]
    fn test_no_format_and_no_shift_panics() {
        let mut formats = vec![
            "%".to_string(),
            "%%".into(),
            "%Y%".into(),
            "%%%".into(),
            "% Y".into(),
            "%\u{e9}%😀".into(),
            "%.3f%.f%3f%9f%.9f%1f".into(),
            "%:z%::z%:::z%#z%Z%+".into(),
            "%99999999999999999999d".into(),
        ];
        for c in (0..128).map(char::from).filter(|c| *c != '}' && *c != '\\') {
            formats.extend(["", "-", "_", "0", ".", ":", "#"].map(|flag| format!("a%{flag}{c}")));
        }
        for format in &formats {
            let text = eval(&format!("<#{{dateTime:+1d:{format}}}>"));
            assert!(text.starts_with('<') && text.ends_with('>'), "{format:?}");
        }

        let numbers = [
            "",
            "0",
            "1",
            "13",
            "24000",
            "99999999",
            "9223372036854775807",
        ];
        // Every hour of more than a year, so that all changes of the clock are met
        let start = NaiveDateTime::default() + TimeDelta::days(20_000);
        let times: Vec<_> = (0..24 * 400)
            .filter_map(|hour| {
                let time = start + TimeDelta::hours(hour) + TimeDelta::minutes(30);
                Local.from_local_datetime(&time).earliest()
            })
            .collect();
        for unit in "smhdwMyx%é".chars() {
            for number in numbers {
                for sign in ["", "+", "-", "+-", "--"] {
                    let shift = format!("{sign}{number}{unit}");
                    eval(&format!("#{{dateTime:{shift}:%c}}"));
                    shift_time(times[0], &shift);
                }
            }
            for time in &times {
                let shifted = shift_time(*time, &format!("1{unit}"));
                assert_eq!(shifted.is_some(), "smhdwMy".contains(unit), "{time} {unit}");
            }
        }
    }

    // ── Clipboard ────────────────────────────────────────────────────

    #[test]
    fn test_something_else_on_the_clipboard_is_no_text() {
        use crate::managers::clipboard_manager::ClipboardImage;
        let mut clipboard = MockClipboard::default();
        clipboard.state().image = Some(ClipboardImage {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        });
        let mut ctx = EvalContext::new(Some(&mut clipboard), &|_| None);
        let result = VariableEvaluator.evaluate("<#{clipboard}>", &mut ctx);
        assert_eq!(result.unwrap().text, "<>");
    }

    #[test]
    fn test_clipboard_text_is_inserted_as_it_is() {
        let run = |clipboard| run("<#{clipboard}>", clipboard, &[("sig", "x")]).0;
        assert_eq!(
            run("a\\\\b\r\n#{date} #{combo:sig}"),
            "<a\\\\b\r\n#{date} #{combo:sig}>"
        );
        assert_eq!(run(""), "<>");
        // It would end the arguments of xdotool.
        assert_eq!(run("a\0b"), "<ab>");
    }

    // ── Other combos ─────────────────────────────────────────────────

    #[test]
    fn test_other_combos() {
        let combos = [
            ("sig", "Best Regards, #{combo:name}"),
            ("name", "Jo #{clipboard}"),
            (":a:b", "colon"),
            ("x}", "brace"),
        ];
        for (snippet, expected) in [
            ("#{combo:name}", "Jo clip"),
            ("Bye. #{combo:sig}!", "Bye. Best Regards, Jo clip!"),
            ("#{lower:sig}", "best regards, jo clip"),
            (
                "#{upper:sig} #{combo:name}",
                "BEST REGARDS, JO CLIP Jo clip",
            ),
            ("#{combo::a:b}", "colon"),
            (r"#{combo:x\}}", "brace"),
        ] {
            assert_eq!(run(snippet, "clip", &combos).0, expected, "{snippet}");
        }
    }

    #[test]
    fn test_missing_combo_leaves_only_its_own_variable() {
        let combos = [("sig", "Bye #{lower:Gone}")];
        assert_eq!(
            run("#{combo:gone} #{clipboard} #{combo:sig}", "clip", &combos).0,
            "#{combo:gone} clip Bye #{lower:Gone}"
        );
    }

    #[test]
    fn test_loops_end_at_the_first_repetition() {
        let combos = [
            ("aa", "a #{combo:bb}"),
            ("bb", "b #{combo:aa}"),
            ("self", "me #{upper:self}"),
        ];
        assert_eq!(run("a #{combo:bb}", "", &combos).0, "a b #{combo:aa}");
        assert_eq!(run("me #{upper:self}", "", &combos).0, "me #{upper:self}");
        // The same combo twice in a row is not a loop.
        assert_eq!(
            run("#{combo:aa}, #{combo:aa}", "", &combos).0,
            "a b #{combo:aa}, a b #{combo:aa}"
        );
    }

    #[test]
    fn test_nesting_is_limited() {
        let combos: Vec<(String, String)> = (0..20)
            .map(|n| (format!("c{n}"), format!("{n} #{{combo:c{}}}", n + 1)))
            .collect();
        let combos: Vec<(&str, &str)> = combos.iter().map(|(k, s)| (&**k, &**s)).collect();
        assert_eq!(
            run("#{combo:c0}", "", &combos).0,
            "0 1 2 3 4 5 6 7 8 9 #{combo:c10}"
        );
    }

    #[test]
    fn test_the_clipboard_is_only_read_when_it_is_needed() {
        let mut clipboard = MockClipboard::with_text("text");
        let mut ctx = EvalContext::new(Some(&mut clipboard), &|_| None);
        let result = VariableEvaluator.evaluate(r"#{date} \#{clipboard}", &mut ctx);
        assert!(result.unwrap().text.ends_with(" #{clipboard}"));
        assert_eq!(clipboard.state().reads, 0);
    }

    /// Another program may need a while to answer.
    #[test]
    fn test_the_clipboard_is_read_once() {
        for reads_fail in [false, true] {
            let mut clipboard = MockClipboard::with_text("text");
            clipboard.state().failing_reads = if reads_fail { 9 } else { 0 };
            let lookup = |_: &str| Some("#{clipboard}".to_string());
            let mut ctx = EvalContext::new(Some(&mut clipboard), &lookup);
            let snippet = "#{clipboard}#{combo:x}#{clipboard}";
            let result = VariableEvaluator.evaluate(snippet, &mut ctx).unwrap();
            assert_eq!(result.text, if reads_fail { "" } else { "texttexttext" });
            assert_eq!(clipboard.state().reads, 1);
        }
    }

    #[test]
    fn test_snippet_without_a_clipboard() {
        let mut ctx = EvalContext::new(None, &|_| None);
        let result = VariableEvaluator.evaluate("<#{clipboard}>", &mut ctx);
        assert_eq!(result.unwrap().text, "<>");
    }

    // ── Cursor ───────────────────────────────────────────────────────

    #[test]
    fn test_first_cursor_counts() {
        let combos = [("sig", "Bye#{cursor} ß"), ("plain", "x")];
        for (snippet, expected) in [
            ("Hello #{cursor}world", ("Hello world", Some(6))),
            ("a#{cursor}b#{cursor}c", ("abc", Some(1))),
            ("é#{cursor}x", ("éx", Some(2))),
            ("#{combo:sig}#{cursor}", ("Bye ß", Some(3))),
            ("#{cursor}#{combo:sig}", ("Bye ß", Some(0))),
            ("ß#{upper:sig}", ("ßBYE SS", Some(5))),
            ("#{cursor}#{upper:sig}", ("BYE SS", Some(0))),
            ("#{upper:plain}", ("X", None)),
        ] {
            let (text, cursor) = run(snippet, "", &combos);
            assert_eq!((text.as_str(), cursor), expected, "{snippet}");
        }
    }

    // ── Environment variables ────────────────────────────────────────

    #[test]
    fn test_environment_variables() {
        for (snippet, expected) in [
            ("#{envVar:USER}", "<USER>"),
            // Not set.
            ("#{envVar:TERM}", "#{envVar:TERM}"),
            // Not in the list.
            ("#{envVar:AWS_SECRET_KEY}", "#{envVar:AWS_SECRET_KEY}"),
            ("#{envVar:user}", "#{envVar:user}"),
            // Windows does not distinguish these, but the list does.
            ("#{envVar:Path}", "#{envVar:Path}"),
            ("#{envVar:PATH }", "#{envVar:PATH }"),
        ] {
            assert_eq!(eval(snippet), expected);
        }
    }

    #[test]
    fn test_environment_of_the_process_is_used() {
        let mut ctx = EvalContext::new(None, &|_| None);
        let result = VariableEvaluator.evaluate("#{envVar:PATH}", &mut ctx);
        assert_eq!(result.unwrap().text, env::var("PATH").unwrap());
    }

    // ── Limits ───────────────────────────────────────────────────────

    #[test]
    fn test_number_of_variables_is_limited() {
        let snippet = "#{cursor}#{x}".repeat(MAX_VARIABLES);
        assert_eq!(eval(&snippet).len(), 4 * MAX_VARIABLES);
        let result = try_run(&(snippet + "#{date}"), "", &[]);
        assert_eq!(result, Err(VariableError::TooManyVariables));
    }

    /// Without a limit for all combos together this would take 100^9 steps.
    #[test]
    fn test_fan_out_is_limited() {
        let combos: Vec<(String, String)> = (0..9)
            .map(|n| {
                let next = format!("#{{combo:c{}}}", n + 1);
                (format!("c{n}"), next.repeat(100))
            })
            .chain([("c9".to_string(), "#{cursor}".to_string())])
            .collect();
        let combos: Vec<(&str, &str)> = combos.iter().map(|(k, s)| (&**k, &**s)).collect();
        let result = try_run("#{combo:c0}", "", &combos);
        assert_eq!(result, Err(VariableError::TooManyVariables));
    }

    #[test]
    fn test_size_of_the_text_is_limited() {
        let combos = [
            ("big", &*"#{clipboard}".repeat(3)),
            ("ligature", "#{clipboard}"),
        ];
        let third = "x".repeat(MAX_OUTPUT_SIZE / 3);
        assert!(try_run("#{combo:big}", &third, &combos).is_ok());
        assert_eq!(
            try_run("#{combo:big}xx", &third, &combos),
            Err(VariableError::OutputTooLarge)
        );
        // In upper case this has twice the size.
        assert_eq!(
            try_run(
                "#{upper:ligature}",
                &"ŉ".repeat(MAX_OUTPUT_SIZE / 2),
                &combos
            ),
            Err(VariableError::OutputTooLarge)
        );
        // The limit is only for snippets with variables.
        let large = "x".repeat(MAX_OUTPUT_SIZE + 1);
        assert_eq!(eval(&large), large);
    }

    #[test]
    fn test_many_unclosed_variables_do_not_take_long() {
        let started = std::time::Instant::now();
        let snippet = "#{combo:".repeat(20_000);
        assert_eq!(eval(&snippet), snippet);
        assert!(started.elapsed().as_secs() < 10);
    }

    // ── User interface ───────────────────────────────────────────────

    /// Every variable in the menu "Insert Variable" has to work as it is.
    #[test]
    fn test_all_variables_in_the_menu_are_evaluated() {
        let menu = include_str!("../../../src/components/combo/InsertVariableMenu.tsx");
        let variables: Vec<&str> = menu
            .split("syntax: \"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap())
            .collect();
        assert!(variables.len() >= 9, "{variables:?}");
        for variable in variables {
            let text = run(variable, "clip", &[("keyword", "Text")]).0;
            assert!(!text.contains("#{"), "{variable}: {text}");
            assert!(!text.contains("format"), "{variable}: {text}");
        }
    }
}
