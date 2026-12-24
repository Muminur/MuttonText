//! Import functionality for combos and groups from various formats.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

use crate::managers::combo_storage::{migrate_combo_library, CURRENT_SCHEMA_VERSION};
use crate::managers::versioned_file::schema_version;
use crate::models::combo::{Combo, ComboBuilder};
use crate::models::group::Group;
use crate::models::matching::MatchingMode;

/// Supported import formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportFormat {
    BeeftextJson,
    BeeftextCsv,
    TextExpanderCsv,
    MuttonTextJson,
}

/// How to resolve keyword conflicts during import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictResolution {
    Skip,
    Overwrite,
    Rename,
}

/// Result of an import operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported_count: usize,
    pub skipped_count: usize,
    pub errors: Vec<String>,
}

/// Entries read from an import file, before they are merged into the library.
#[derive(Debug, Clone, Default)]
pub struct ParsedImport {
    pub combos: Vec<Combo>,
    pub groups: Vec<Group>,
    /// Entries that could not be read, each explained in `errors`.
    pub skipped_count: usize,
    pub errors: Vec<String>,
}

/// Preview of what an import would produce.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub format: ImportFormat,
    pub combo_count: usize,
    pub group_count: usize,
}

/// Errors that can occur during import.
#[derive(Debug, Error)]
pub enum ImportError {
    #[error("Unrecognized import format")]
    UnrecognizedFormat,
    #[error("Invalid JSON: {0}")]
    InvalidJson(String),
    #[error("Invalid CSV: {0}")]
    InvalidCsv(String),
    #[error("Missing required field: {0}")]
    MissingField(String),
}

/// Beeftext backup file, as written by `ComboList::toJsonDocument` in
/// <https://github.com/xmichelo/Beeftext>. Combos are read one by one so that
/// a single bad entry does not reject the whole file.
#[derive(Debug, Deserialize)]
struct BeeftextFile {
    combos: Option<Vec<Value>>,
    groups: Option<Vec<Value>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BeeftextCombo {
    name: Option<String>,
    keyword: Option<String>,
    snippet: Option<String>,
    description: Option<String>,
    enabled: Option<bool>,
    /// 0 = default, 1 = strict, 2 = loose. Since file format 9.
    matching_mode: Option<Value>,
    /// Replaced by `matching_mode` in file format 9.
    use_loose_match: Option<bool>,
    /// 0 = default, 1 = case sensitive, 2 = case insensitive. Since format 10.
    case_sensitivity: Option<i64>,
    /// The UUID of the group. A group name is accepted too.
    group: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BeeftextGroup {
    uuid: Option<String>,
    name: Option<String>,
    description: Option<String>,
    enabled: Option<bool>,
}

/// Native MuttonText JSON structures.
#[derive(Debug, Deserialize)]
struct MuttonTextFile {
    combos: Vec<Value>,
    #[serde(default)]
    groups: Vec<Value>,
}

impl ParsedImport {
    fn skip(&mut self, reason: String) {
        self.errors.push(reason);
        self.skipped_count += 1;
    }

    /// Returns the ID of the group called `name`, adding the group if needed.
    /// An empty name means "no group" and gives the nil ID.
    fn group_id_by_name(&mut self, name: &str) -> Uuid {
        if name.is_empty() {
            return Uuid::nil();
        }
        if let Some(group) = self.groups.iter().find(|g| g.name == name) {
            return group.id;
        }
        let group = Group::new(name);
        let id = group.id;
        self.groups.push(group);
        id
    }
}

pub struct ImportManager;

impl ImportManager {
    /// Auto-detect the format of the given content string.
    pub fn detect_format(content: &str) -> Result<ImportFormat, ImportError> {
        let trimmed = strip_bom(content).trim();

        // Try JSON first
        if trimmed.starts_with('{') {
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                let entries = |key: &str| val.get(key).and_then(|v| v.as_array());
                // Only MuttonText entries have an "id" (Beeftext uses "uuid")
                if entries("combos")
                    .into_iter()
                    .chain(entries("groups"))
                    .flatten()
                    .any(|entry| entry.get("id").is_some())
                {
                    return Ok(ImportFormat::MuttonTextJson);
                }
                // Beeftext JSON has combos with "keyword" and optional "group" string
                if val.get("combos").is_some() || val.get("groups").is_some() {
                    return Ok(ImportFormat::BeeftextJson);
                }
            }
        }

        // Try CSV detection
        if trimmed.contains(',') || trimmed.contains('\n') {
            let first_line = trimmed.lines().next().unwrap_or("");
            let lower = first_line.to_lowercase();
            // TextExpander CSV: Abbreviation,Content,Label
            if lower.contains("abbreviation") && lower.contains("content") {
                return Ok(ImportFormat::TextExpanderCsv);
            }
            // Beeftext CSV: Name,Keyword,Snippet,MatchingMode,Group
            if lower.contains("keyword") && lower.contains("snippet") {
                return Ok(ImportFormat::BeeftextCsv);
            }
        }

        Err(ImportError::UnrecognizedFormat)
    }

    /// Import from Beeftext JSON format.
    pub fn import_beeftext_json(content: &str) -> Result<ParsedImport, ImportError> {
        let file: BeeftextFile = parse_json(content)?;
        let mut parsed = ParsedImport::default();

        let mut group_ids: HashMap<Uuid, Uuid> = HashMap::new();
        for (i, value) in file.groups.unwrap_or_default().into_iter().enumerate() {
            let bg: BeeftextGroup = match serde_json::from_value(value) {
                Ok(group) => group,
                Err(e) => {
                    parsed.errors.push(format!("Group {}: {e}", i + 1));
                    continue;
                }
            };
            let Some(name) = bg.name.filter(|n| !n.is_empty()) else {
                continue;
            };
            let mut group = Group::with_description(name, bg.description.unwrap_or_default());
            group.enabled = bg.enabled.unwrap_or(true);
            if let Some(uuid) = bg.uuid.and_then(|u| Uuid::parse_str(&u).ok()) {
                group_ids.insert(uuid, group.id);
            }
            parsed.groups.push(group);
        }

        for (i, value) in file.combos.unwrap_or_default().into_iter().enumerate() {
            let label = combo_label(&value, i);
            let bc: BeeftextCombo = match serde_json::from_value(value) {
                Ok(combo) => combo,
                Err(e) => {
                    parsed.skip(format!("{label}: {e}"));
                    continue;
                }
            };

            let loose = match &bc.matching_mode {
                Some(mode) => mode.as_i64() == Some(2) || mode.as_str() == Some("loose"),
                None => bc.use_loose_match.unwrap_or(false),
            };
            let combo = ComboBuilder::new()
                .name(bc.name.unwrap_or_default())
                .description(bc.description.unwrap_or_default())
                .keyword(bc.keyword.unwrap_or_default())
                .snippet(bc.snippet.unwrap_or_default())
                .matching_mode(if loose {
                    MatchingMode::Loose
                } else {
                    MatchingMode::Strict
                })
                .case_sensitive(bc.case_sensitivity == Some(1))
                .enabled(bc.enabled.unwrap_or(true))
                .build();

            match combo {
                Ok(mut combo) => {
                    let group = bc.group.unwrap_or_default();
                    combo.group_id = match Uuid::parse_str(&group) {
                        Ok(uuid) => group_ids.get(&uuid).copied().unwrap_or_default(),
                        Err(_) => parsed.group_id_by_name(&group),
                    };
                    parsed.combos.push(combo);
                }
                Err(e) => parsed.skip(format!("{label}: {e}")),
            }
        }

        Ok(parsed)
    }

    /// Import from Beeftext CSV format.
    /// Columns: Name, Keyword, Snippet, MatchingMode, Group
    pub fn import_beeftext_csv(content: &str) -> Result<ParsedImport, ImportError> {
        import_csv(content, 3, |fields| CsvCombo {
            name: &fields[0],
            keyword: &fields[1],
            snippet: &fields[2],
            matching_mode: match fields.get(3) {
                Some(mode) if mode.eq_ignore_ascii_case("loose") => MatchingMode::Loose,
                _ => MatchingMode::Strict,
            },
            group: fields.get(4).map_or("", |group| group.as_str()),
        })
    }

    /// Import from TextExpander CSV format.
    /// Columns: Abbreviation, Content, Label
    pub fn import_textexpander_csv(content: &str) -> Result<ParsedImport, ImportError> {
        import_csv(content, 2, |fields| CsvCombo {
            name: fields.get(2).map_or("", |label| label.as_str()),
            keyword: &fields[0],
            snippet: &fields[1],
            matching_mode: MatchingMode::Strict,
            group: "",
        })
    }

    /// Import from native MuttonText JSON format: an export, `combos.json` or a
    /// backup.
    pub fn import_muttontext_json(content: &str) -> Result<ParsedImport, ImportError> {
        let invalid = |message: String| ImportError::InvalidJson(message);
        let json: Value = parse_json(content)?;
        let version = schema_version(json.get("metadata").unwrap_or(&json));
        let json = migrate_combo_library(json, version, CURRENT_SCHEMA_VERSION)
            .map_err(|e| invalid(e.to_string()))?;
        let file: MuttonTextFile =
            serde_json::from_value(json).map_err(|e| invalid(e.to_string()))?;
        let mut parsed = ParsedImport::default();

        for (i, value) in file.groups.into_iter().enumerate() {
            match serde_json::from_value::<Group>(value) {
                Ok(group) => parsed.groups.push(group),
                Err(e) => parsed.errors.push(format!("Group {}: {e}", i + 1)),
            }
        }
        for (i, value) in file.combos.into_iter().enumerate() {
            let label = combo_label(&value, i);
            match serde_json::from_value::<Combo>(value) {
                Ok(combo) => parsed.combos.push(combo),
                Err(e) => parsed.skip(format!("{label}: {e}")),
            }
        }

        Ok(parsed)
    }

    /// Preview an import without actually creating combos.
    pub fn preview_import(content: &str) -> Result<ImportPreview, ImportError> {
        let format = Self::detect_format(content)?;
        let (combo_count, group_count) = match format {
            ImportFormat::MuttonTextJson => {
                let file: MuttonTextFile = parse_json(content)?;
                (file.combos.len(), file.groups.len())
            }
            ImportFormat::BeeftextJson => {
                let file: BeeftextFile = parse_json(content)?;
                (
                    file.combos.map_or(0, |c| c.len()),
                    file.groups.map_or(0, |g| g.len()),
                )
            }
            ImportFormat::BeeftextCsv | ImportFormat::TextExpanderCsv => {
                (csv_data_records(content)?.len(), 0)
            }
        };
        Ok(ImportPreview {
            format,
            combo_count,
            group_count,
        })
    }
}

/// Removes the byte order mark that some editors put in front of UTF-8 files.
fn strip_bom(content: &str) -> &str {
    content.strip_prefix('\u{feff}').unwrap_or(content)
}

fn parse_json<T: DeserializeOwned>(content: &str) -> Result<T, ImportError> {
    serde_json::from_str(strip_bom(content)).map_err(|e| ImportError::InvalidJson(e.to_string()))
}

/// Names a combo of a JSON file in an error message.
fn combo_label(value: &Value, index: usize) -> String {
    match value.get("keyword").and_then(|k| k.as_str()) {
        Some(keyword) if !keyword.is_empty() => format!("Combo '{keyword}'"),
        _ => format!("Combo {}", index + 1),
    }
}

/// The combo fields that a CSV row provides.
struct CsvCombo<'a> {
    name: &'a str,
    keyword: &'a str,
    snippet: &'a str,
    matching_mode: MatchingMode,
    group: &'a str,
}

/// Reads the rows after the header. `map` is only called for rows with at least
/// `min_fields` fields.
fn import_csv(
    content: &str,
    min_fields: usize,
    map: impl Fn(&[String]) -> CsvCombo<'_>,
) -> Result<ParsedImport, ImportError> {
    let mut parsed = ParsedImport::default();
    for record in csv_data_records(content)? {
        let line = record.line;
        if record.unterminated {
            parsed.skip(format!(
                "Line {line}: a quoted field is never closed, the rest of the file was ignored"
            ));
            continue;
        }
        if record.fields.len() < min_fields {
            parsed.skip(format!("Line {line}: too few fields"));
            continue;
        }
        let row = map(&record.fields);
        let combo = ComboBuilder::new()
            .name(row.name)
            .keyword(row.keyword)
            .snippet(row.snippet)
            .matching_mode(row.matching_mode)
            .build();
        match combo {
            Ok(mut combo) => {
                combo.group_id = parsed.group_id_by_name(row.group);
                parsed.combos.push(combo);
            }
            Err(e) => parsed.skip(format!("Line {line}: {e}")),
        }
    }
    Ok(parsed)
}

/// One CSV record. A record spans several lines if a quoted field does.
#[derive(Debug, Default, PartialEq)]
struct CsvRecord {
    /// The line the record starts on, counted from 1.
    line: usize,
    fields: Vec<String>,
    /// The file ended inside a quoted field.
    unterminated: bool,
}

/// Returns all records but the header.
fn csv_data_records(content: &str) -> Result<Vec<CsvRecord>, ImportError> {
    let mut records = parse_csv_records(strip_bom(content));
    match records.first() {
        None => Err(ImportError::InvalidCsv("Empty CSV".to_string())),
        Some(header) if header.unterminated => Err(ImportError::InvalidCsv(
            "a quoted field in the header is never closed".to_string(),
        )),
        Some(_) => {
            records.remove(0);
            Ok(records)
        }
    }
}

/// Splits CSV text into records (RFC 4180), leaving out blank lines.
///
/// Quoted fields are kept exactly as written, others are trimmed. A quote only
/// opens a quoted field at the start of the field, so a stray one inside plain
/// text cannot swallow the rows after it.
fn parse_csv_records(content: &str) -> Vec<CsvRecord> {
    let mut records = Vec::new();
    let mut record = CsvRecord {
        line: 1,
        ..Default::default()
    };
    let mut line = 1;
    let mut field = String::new();
    let mut quoted = false; // the current field started with a quote
    let mut in_quotes = false; // ... which is still open
    let mut chars = content.chars().peekable();

    loop {
        let next = chars.next();
        if next == Some('\n') {
            line += 1;
        }
        match next {
            Some('"') if in_quotes => {
                if chars.next_if_eq(&'"').is_some() {
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            }
            Some(ch) if in_quotes => field.push(ch),
            Some('"') if !quoted && field.trim().is_empty() => {
                field.clear();
                quoted = true;
                in_quotes = true;
            }
            None | Some(',') | Some('\n') => {
                let text = std::mem::take(&mut field);
                let is_blank_line =
                    record.fields.is_empty() && !quoted && next != Some(',') && text.trim() == "";
                record.fields.push(if quoted {
                    text
                } else {
                    text.trim().to_string()
                });
                quoted = false;
                if next == Some(',') {
                    continue;
                }
                record.unterminated = in_quotes;
                let done = std::mem::replace(
                    &mut record,
                    CsvRecord {
                        line,
                        ..Default::default()
                    },
                );
                if !is_blank_line {
                    records.push(done);
                }
                if next.is_none() {
                    return records;
                }
            }
            // Padding between a closing quote and the separator
            Some(ch) if quoted && ch.is_whitespace() => {}
            Some(ch) => field.push(ch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Format Detection ─────────────────────────────────────────

    #[test]
    fn test_detect_beeftext_json() {
        let content =
            r#"{"combos":[{"keyword":"sig","snippet":"hello"}],"groups":[{"name":"G1"}]}"#;
        let fmt = ImportManager::detect_format(content).unwrap();
        assert_eq!(fmt, ImportFormat::BeeftextJson);
    }

    #[test]
    fn test_detect_muttontext_json() {
        let group_id = Uuid::new_v4();
        let combo = ComboBuilder::new()
            .keyword("sig")
            .snippet("hello")
            .group_id(group_id)
            .build()
            .unwrap();
        let group = Group::new("G1");
        let content = serde_json::json!({ "combos": [combo], "groups": [group] });
        let fmt = ImportManager::detect_format(&content.to_string()).unwrap();
        assert_eq!(fmt, ImportFormat::MuttonTextJson);
    }

    #[test]
    fn test_detect_beeftext_csv() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nSig,sig,hello,strict,G1";
        let fmt = ImportManager::detect_format(content).unwrap();
        assert_eq!(fmt, ImportFormat::BeeftextCsv);
    }

    #[test]
    fn test_detect_textexpander_csv() {
        let content = "Abbreviation,Content,Label\nsig,hello,Signature";
        let fmt = ImportManager::detect_format(content).unwrap();
        assert_eq!(fmt, ImportFormat::TextExpanderCsv);
    }

    #[test]
    fn test_detect_unrecognized() {
        let result = ImportManager::detect_format("just random text");
        assert!(result.is_err());
    }

    // ── Beeftext JSON Import ─────────────────────────────────────

    #[test]
    fn test_import_beeftext_json() {
        let content = r#"{
            "combos": [
                {"name":"Sig","keyword":"sig","snippet":"Best regards","matchingMode":"strict","group":"Email"},
                {"name":"Addr","keyword":"addr","snippet":"123 Main St","matchingMode":"loose","group":"Email"}
            ],
            "groups": [{"name":"Email"}]
        }"#;
        let result = ImportManager::import_beeftext_json(content).unwrap();
        assert_eq!(result.combos.len(), 2);
        assert_eq!(result.skipped_count, 0);
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.combos[0].keyword, "sig");
        assert_eq!(result.combos[1].matching_mode, MatchingMode::Loose);
    }

    #[test]
    fn test_import_beeftext_json_missing_keyword() {
        let content = r#"{"combos":[{"name":"Bad","snippet":"text"}],"groups":[]}"#;
        let result = ImportManager::import_beeftext_json(content).unwrap();
        assert_eq!(result.combos.len(), 0);
        assert_eq!(result.skipped_count, 1);
        assert!(!result.errors.is_empty());
    }

    #[test]
    fn test_import_beeftext_json_invalid() {
        let result = ImportManager::import_beeftext_json("not json");
        assert!(result.is_err());
    }

    // ── Beeftext CSV Import ──────────────────────────────────────

    #[test]
    fn test_import_beeftext_csv() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nSig,sig,hello,strict,Email";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].keyword, "sig");
        assert_eq!(result.groups.len(), 1);
    }

    #[test]
    fn test_import_beeftext_csv_empty() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\n";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 0);
    }

    #[test]
    fn test_import_beeftext_csv_too_few_fields() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nSig,sig";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 0);
        assert_eq!(result.skipped_count, 1);
    }

    // ── TextExpander CSV Import ──────────────────────────────────

    #[test]
    fn test_import_textexpander_csv() {
        let content = "Abbreviation,Content,Label\nsig,Best regards,Signature";
        let result = ImportManager::import_textexpander_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].keyword, "sig");
        assert_eq!(result.combos[0].name, "Signature");
    }

    // ── MuttonText JSON Import ───────────────────────────────────

    #[test]
    fn test_import_muttontext_json_roundtrip() {
        let group = Group::new("Test");
        let combo = ComboBuilder::new()
            .keyword("sig")
            .snippet("hello")
            .group_id(group.id)
            .build()
            .unwrap();
        let json = serde_json::json!({ "combos": [combo], "groups": [group] });
        let result = ImportManager::import_muttontext_json(&json.to_string()).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].keyword, "sig");
        assert_eq!(result.groups[0].name, "Test");
    }

    // ── Preview ──────────────────────────────────────────────────

    #[test]
    fn test_preview_beeftext_json() {
        let content = r#"{"combos":[{"keyword":"sig","snippet":"hello"}],"groups":[{"name":"G"}]}"#;
        let preview = ImportManager::preview_import(content).unwrap();
        assert_eq!(preview.format, ImportFormat::BeeftextJson);
        assert_eq!(preview.combo_count, 1);
        assert_eq!(preview.group_count, 1);
    }

    #[test]
    fn test_preview_csv() {
        let content = "Abbreviation,Content,Label\nsig,hello,Sig\naddr,123 Main,Addr";
        let preview = ImportManager::preview_import(content).unwrap();
        assert_eq!(preview.format, ImportFormat::TextExpanderCsv);
        assert_eq!(preview.combo_count, 2);
    }

    // ── CSV Parser ───────────────────────────────────────────────

    fn fields(line: &str) -> Vec<String> {
        parse_csv_records(line).remove(0).fields
    }

    #[test]
    fn test_parse_csv_simple() {
        assert_eq!(fields("a,b,c"), vec!["a", "b", "c"]);
    }

    #[test]
    fn test_parse_csv_quoted() {
        assert_eq!(fields(r#""hello, world",b,c"#)[0], "hello, world");
    }

    #[test]
    fn test_parse_csv_escaped_quotes() {
        assert_eq!(fields(r#""say ""hello""",b"#)[0], r#"say "hello""#);
    }

    #[test]
    fn test_parse_csv_empty_fields_and_blank_lines() {
        assert!(parse_csv_records("").is_empty());
        assert!(parse_csv_records("\n  \r\n\n").is_empty());
        assert_eq!(fields(","), vec!["", ""]);
        assert_eq!(fields("\"\""), vec![""]);
        assert_eq!(fields("a,\"\","), vec!["a", "", ""]);
    }

    // ── Error Display ────────────────────────────────────────────

    #[test]
    fn test_import_error_display() {
        let err = ImportError::UnrecognizedFormat;
        assert_eq!(err.to_string(), "Unrecognized import format");
    }

    // ── Serialization ────────────────────────────────────────────

    #[test]
    fn test_import_format_serialization() {
        let json = serde_json::to_string(&ImportFormat::BeeftextJson).unwrap();
        assert_eq!(json, r#""beeftextJson""#);
    }

    #[test]
    fn test_conflict_resolution_serialization() {
        let json = serde_json::to_string(&ConflictResolution::Rename).unwrap();
        assert_eq!(json, r#""rename""#);
    }

    // ── Beeftext CSV Real-World Formats ─────────────────────────────────

    #[test]
    fn test_import_beeftext_csv_multiple_rows() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nEmail Sig,esig,Best regards John,strict,Email\nAddress,addr,123 Main St,loose,Personal\nPhone,phn,555-1234,strict,Personal";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 3);
        assert_eq!(result.groups.len(), 2); // Email + Personal
        assert_eq!(result.combos[0].keyword, "esig");
        assert_eq!(result.combos[1].matching_mode, MatchingMode::Loose);
    }

    #[test]
    fn test_import_beeftext_csv_quoted_fields_with_commas() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nGreeting,grt,\"Hello, World!\",strict,General";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].snippet, "Hello, World!");
    }

    #[test]
    fn test_import_beeftext_csv_missing_optional_columns() {
        // Only 3 columns: Name, Keyword, Snippet (no MatchingMode or Group)
        let content = "Name,Keyword,Snippet\nSig,sig,hello";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].matching_mode, MatchingMode::Strict); // default
        assert_eq!(result.groups.len(), 0); // no group column
    }

    #[test]
    fn test_import_beeftext_csv_empty_rows_skipped() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nSig,sig,hello,strict,G1\n\n\nAddr,addr,123 Main,loose,G1";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 2);
    }

    #[test]
    fn test_import_beeftext_csv_unicode_content() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nGreet,hlo,Hello World,strict,Fun";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert!(result.combos[0].snippet.contains("Hello"));
    }

    #[test]
    fn test_import_beeftext_csv_whitespace_trimmed() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\n  Sig  ,  sig  ,  hello world  , strict , Email ";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].keyword, "sig");
        assert_eq!(result.combos[0].snippet, "hello world");
    }

    #[test]
    fn test_import_beeftext_csv_group_deduplication() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nA,ka,sa,strict,Shared\nB,kb,sb,strict,Shared\nC,kc,sc,strict,Other";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 3);
        assert_eq!(result.groups.len(), 2); // Shared + Other (deduplicated)
        assert_eq!(result.combos[0].group_id, result.combos[1].group_id);
        assert_ne!(result.combos[0].group_id, result.combos[2].group_id);
    }

    #[test]
    fn test_detect_format_beeftext_csv_case_insensitive() {
        let content = "NAME,KEYWORD,SNIPPET,MATCHINGMODE,GROUP\nSig,sig,hello,strict,G1";
        let fmt = ImportManager::detect_format(content).unwrap();
        assert_eq!(fmt, ImportFormat::BeeftextCsv);
    }

    #[test]
    fn test_import_beeftext_csv_quoted_snippet_with_embedded_quotes() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nQuote,qt,\"She said \"\"hello\"\"\",strict,G1";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].snippet, "She said \"hello\"");
    }

    // ── CSV records ──────────────────────────────────────────────

    #[test]
    fn test_csv_quoted_field_spans_lines() {
        let content = "Abbreviation,Content,Label\nsig,\"Best regards,\nJohn\",Signature\naddr,1 Main St,Address\n";
        let result = ImportManager::import_textexpander_csv(content).unwrap();
        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.combos.len(), 2);
        assert_eq!(result.combos[0].snippet, "Best regards,\nJohn");
        assert_eq!(result.combos[0].name, "Signature");
        assert_eq!(result.combos[1].keyword, "addr");
    }

    #[test]
    fn test_csv_beeftext_quoted_field_spans_lines() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nSig,sig,\"a\n\nb\",loose,Email";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].snippet, "a\n\nb");
        assert_eq!(result.combos[0].matching_mode, MatchingMode::Loose);
    }

    #[test]
    fn test_csv_crlf_line_endings_and_crlf_inside_quotes() {
        let content = "Abbreviation,Content,Label\r\nsig,\"a\r\nb\",Sig\r\naddr,Street,Addr\r\n";
        let result = ImportManager::import_textexpander_csv(content).unwrap();
        assert_eq!(result.combos.len(), 2);
        assert_eq!(result.combos[0].snippet, "a\r\nb");
        assert_eq!(result.combos[0].name, "Sig");
        assert_eq!(result.combos[1].name, "Addr");
    }

    #[test]
    fn test_csv_quoted_field_keeps_surrounding_whitespace() {
        let content = "Abbreviation,Content,Label\nsig, \"  padded \" , Label ";
        let result = ImportManager::import_textexpander_csv(content).unwrap();
        assert_eq!(result.combos[0].snippet, "  padded ");
        assert_eq!(result.combos[0].name, "Label");
    }

    #[test]
    fn test_csv_quote_inside_unquoted_field_is_literal() {
        let content = "Abbreviation,Content,Label\npipe,5\" pipe,Size\nnext,ok,Next";
        let result = ImportManager::import_textexpander_csv(content).unwrap();
        assert_eq!(result.combos.len(), 2);
        assert_eq!(result.combos[0].snippet, "5\" pipe");
        assert_eq!(result.combos[1].keyword, "next");
    }

    #[test]
    fn test_csv_unterminated_quote_is_reported() {
        let content =
            "Abbreviation,Content,Label\nok,fine,Ok\nsig,\"never closed\naddr,Street,Addr";
        let result = ImportManager::import_textexpander_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.skipped_count, 1);
        assert_eq!(result.errors.len(), 1);
        assert!(
            result.errors[0].starts_with("Line 3:"),
            "{:?}",
            result.errors
        );
    }

    #[test]
    fn test_csv_unterminated_quote_in_header_is_an_error() {
        let content = "Abbreviation,\"Content,Label\nsig,hello,Sig";
        assert!(ImportManager::import_textexpander_csv(content).is_err());
    }

    #[test]
    fn test_csv_error_line_numbers_count_physical_lines() {
        let content = "Abbreviation,Content,Label\nsig,\"a\nb\",Sig\nlonely";
        let result = ImportManager::import_textexpander_csv(content).unwrap();
        assert_eq!(result.errors, vec!["Line 4: too few fields".to_string()]);
    }

    #[test]
    fn test_csv_row_with_invalid_keyword_is_skipped_without_creating_its_group() {
        let content = "Name,Keyword,Snippet,MatchingMode,Group\nBad,two words,x,strict,Unused\nOk,okay,y,strict,Used";
        let result = ImportManager::import_beeftext_csv(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.skipped_count, 1);
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].name, "Used");
    }

    #[test]
    fn test_byte_order_mark_is_ignored() {
        let csv = "\u{feff}Abbreviation,Content,Label\nsig,hello,Sig";
        assert_eq!(ImportManager::preview_import(csv).unwrap().combo_count, 1);
        let json =
            "\u{feff}{\"combos\":[{\"keyword\":\"sig\",\"snippet\":\"hello\"}],\"groups\":[]}";
        assert_eq!(ImportManager::preview_import(json).unwrap().combo_count, 1);
        assert_eq!(
            ImportManager::import_beeftext_json(json)
                .unwrap()
                .combos
                .len(),
            1
        );
    }

    #[test]
    fn test_preview_csv_counts_records_not_lines() {
        let content = "Abbreviation,Content,Label\nsig,\"a\nb\n\nc\",Sig\n\naddr,Street,Addr\n";
        let preview = ImportManager::preview_import(content).unwrap();
        assert_eq!(preview.combo_count, 2);
    }

    #[test]
    fn test_textexpander_csv_export_import_roundtrip_is_exact() {
        use crate::managers::export_manager::ExportManager;

        let snippets = [
            "plain",
            "line1\nline2, x",
            "crlf\r\nline",
            "bare\rreturn",
            "She said \"hi\"",
            "\"",
            "=1+1",
            "=1,2",
            "+49 123",
            "- a, b\n- c",
            "-- ",
            "@home",
            "\ttabbed",
            "  spaces around  ",
            "\n",
            "'quoted'",
            "'=not a guard",
        ];
        let keywords = ["-sig", "+sig", "=sig", "@@mail", "a,b", "a\"b", "'=x"];
        let mut combos = Vec::new();
        for (i, snippet) in snippets.iter().enumerate() {
            combos.push((format!("kw{i}"), snippet.to_string()));
        }
        for keyword in keywords {
            combos.push((keyword.to_string(), "text".to_string()));
        }
        let library: Vec<Combo> = combos
            .iter()
            .map(|(keyword, snippet)| {
                ComboBuilder::new()
                    .name("-name, \"x\"")
                    .keyword(keyword)
                    .snippet(snippet)
                    .build()
                    .unwrap()
            })
            .collect();

        let csv = ExportManager::export_textexpander_csv(&library).unwrap();
        let result = ImportManager::import_textexpander_csv(&csv).unwrap();

        assert_eq!(result.errors, Vec::<String>::new());
        let imported: Vec<(String, String)> = result
            .combos
            .iter()
            .map(|c| (c.keyword.clone(), c.snippet.clone()))
            .collect();
        assert_eq!(imported, combos);
        assert!(result.combos.iter().all(|c| c.name == "-name, \"x\""));
    }

    // ── Entries that cannot be used ──────────────────────────────

    #[test]
    fn test_import_muttontext_json_skips_unreadable_combos() {
        let good = ComboBuilder::new()
            .keyword("sig")
            .snippet("hello")
            .build()
            .unwrap();
        let mut incomplete = serde_json::to_value(&good).unwrap();
        incomplete.as_object_mut().unwrap().remove("snippet");
        incomplete["keyword"] = "broken".into();
        let content = serde_json::json!({ "combos": [good, incomplete, 7], "groups": [] });

        let result = ImportManager::import_muttontext_json(&content.to_string()).unwrap();

        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].keyword, "sig");
        assert_eq!(result.skipped_count, 2);
        assert_eq!(result.errors.len(), 2);
        assert!(result.errors[0].contains("broken"), "{:?}", result.errors);
        assert!(result.errors[0].contains("snippet"), "{:?}", result.errors);
    }

    #[test]
    fn test_import_beeftext_json_skips_unreadable_combos() {
        let content = r#"{"combos":[{"keyword":5,"snippet":"x"},{"keyword":"sig","snippet":"hello"}],"groups":[]}"#;
        let result = ImportManager::import_beeftext_json(content).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.skipped_count, 1);
        assert_eq!(result.errors.len(), 1);
    }

    #[test]
    fn test_detect_muttontext_export_without_combos() {
        let content = serde_json::json!({ "combos": [], "groups": [Group::new("G1")] });
        let fmt = ImportManager::detect_format(&content.to_string()).unwrap();
        assert_eq!(fmt, ImportFormat::MuttonTextJson);
    }

    // ── Real Beeftext backup format ──────────────────────────────

    /// File format version 10, as written by Combo::toJsonObject and
    /// Group::toJsonObject in github.com/xmichelo/Beeftext.
    const BEEFTEXT_V10: &str = r#"{
        "fileFormatVersion": 10,
        "combos": [
            {"uuid":"{0f8fad5b-d9cb-469f-a165-70867728950e}","name":"Signature","keyword":"sig",
             "snippet":"Best regards","description":"Work mail","matchingMode":2,"caseSensitivity":1,
             "creationDateTime":"2020-01-01T10:00:00.000","modificationDateTime":"2020-01-01T10:00:00.000",
             "enabled":false,"group":"{7c9e6679-7425-40de-944b-e07fc1f90ae7}"},
            {"uuid":"{0f8fad5b-d9cb-469f-a165-70867728950f}","name":"Address","keyword":"addr",
             "snippet":"1 Main St","description":"","matchingMode":0,"caseSensitivity":0,
             "enabled":true,"group":"{99999999-7425-40de-944b-e07fc1f90ae7}"}
        ],
        "groups": [
            {"uuid":"{7c9e6679-7425-40de-944b-e07fc1f90ae7}","name":"Email","description":"Mail texts","enabled":false}
        ]
    }"#;

    #[test]
    fn test_import_beeftext_json_real_format() {
        let format = ImportManager::detect_format(BEEFTEXT_V10).unwrap();
        assert_eq!(format, ImportFormat::BeeftextJson);

        let result = ImportManager::import_beeftext_json(BEEFTEXT_V10).unwrap();

        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].name, "Email");
        assert_eq!(result.groups[0].description, "Mail texts");
        assert!(!result.groups[0].enabled);

        let sig = &result.combos[0];
        assert_eq!(sig.group_id, result.groups[0].id);
        assert_eq!(sig.description, "Work mail");
        assert_eq!(sig.matching_mode, MatchingMode::Loose);
        assert!(sig.case_sensitive);
        assert!(!sig.enabled);

        // Unknown group reference: no group, not a new group named after the UUID.
        let addr = &result.combos[1];
        assert!(addr.group_id.is_nil());
        assert_eq!(addr.matching_mode, MatchingMode::Strict);
        assert!(!addr.case_sensitive);
        assert!(addr.enabled);
    }

    #[test]
    fn test_import_beeftext_json_loose_flag_before_format_9() {
        let content = r#"{"fileFormatVersion":8,"combos":[
            {"keyword":"sig","snippet":"a","useLooseMatch":true},
            {"keyword":"addr","snippet":"b","useLooseMatch":false}],"groups":[]}"#;
        let result = ImportManager::import_beeftext_json(content).unwrap();
        assert_eq!(result.combos[0].matching_mode, MatchingMode::Loose);
        assert_eq!(result.combos[1].matching_mode, MatchingMode::Strict);
    }
}
