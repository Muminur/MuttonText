//! Export functionality for combos and groups to various formats.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::managers::combo_storage::CURRENT_SCHEMA_VERSION;
use crate::models::combo::Combo;
use crate::models::group::Group;

/// Supported export formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    MuttonTextJson,
    TextExpanderCsv,
    CheatsheetCsv,
}

/// Errors that can occur during export.
#[derive(Debug, Error)]
pub enum ExportError {
    #[error("Serialization failed: {0}")]
    Serialization(String),
}

/// Internal structure for native JSON export.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MuttonTextFile {
    /// The same as in `combos.json`. Exports up to version 0.6.3 do not have it.
    schema_version: u32,
    combos: Vec<Combo>,
    groups: Vec<Group>,
}

/// Writes an export into the directory `dir` and returns the path of the new file.
/// A file that exists already is not replaced.
pub fn write_export(dir: &Path, format: ExportFormat, content: &str) -> io::Result<PathBuf> {
    let extension = match format {
        ExportFormat::MuttonTextJson => "json",
        ExportFormat::TextExpanderCsv | ExportFormat::CheatsheetCsv => "csv",
    };
    let mut number = 1;
    loop {
        let name = match number {
            1 => format!("muttontext-export.{extension}"),
            _ => format!("muttontext-export-{number}.{extension}"),
        };
        let path = dir.join(name);
        match File::create_new(&path) {
            Ok(mut file) => {
                let written = file.write_all(content.as_bytes());
                return match written.and_then(|()| file.sync_all()) {
                    Ok(()) => Ok(path),
                    Err(e) => {
                        // Half an export must not look like a whole one.
                        let _ = fs::remove_file(&path);
                        Err(e)
                    }
                };
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(e) => return Err(e),
        }
    }
}

pub struct ExportManager;

impl ExportManager {
    /// Export to native MuttonText JSON format.
    pub fn export_muttontext_json(
        combos: &[Combo],
        groups: &[Group],
    ) -> Result<String, ExportError> {
        let file = MuttonTextFile {
            schema_version: CURRENT_SCHEMA_VERSION,
            combos: combos.to_vec(),
            groups: groups.to_vec(),
        };
        serde_json::to_string_pretty(&file).map_err(|e| ExportError::Serialization(e.to_string()))
    }

    /// Export to TextExpander CSV format.
    /// Columns: Abbreviation,Content,Label
    pub fn export_textexpander_csv(combos: &[Combo]) -> Result<String, ExportError> {
        let mut out = String::from("Abbreviation,Content,Label\n");
        for combo in combos {
            out.push_str(&csv_escape(&combo.keyword));
            out.push(',');
            out.push_str(&csv_escape(&combo.snippet));
            out.push(',');
            out.push_str(&csv_escape(&combo.name));
            out.push('\n');
        }
        Ok(out)
    }

    /// Export to cheatsheet CSV format.
    /// Columns: Group,Keyword,Name,Description
    pub fn export_cheatsheet_csv(
        combos: &[Combo],
        groups: &[Group],
    ) -> Result<String, ExportError> {
        let mut out = String::from("Group,Keyword,Name,Description\n");
        for combo in combos {
            let group_name = groups
                .iter()
                .find(|g| g.id == combo.group_id)
                .map(|g| g.name.as_str())
                .unwrap_or("");
            out.push_str(&csv_escape_guarded(group_name));
            out.push(',');
            out.push_str(&csv_escape_guarded(&combo.keyword));
            out.push(',');
            out.push_str(&csv_escape_guarded(&combo.name));
            out.push(',');
            out.push_str(&csv_escape_guarded(&combo.description));
            out.push('\n');
        }
        Ok(out)
    }

    /// Export to the specified format.
    pub fn export_to_format(
        combos: &[Combo],
        groups: &[Group],
        format: ExportFormat,
    ) -> Result<String, ExportError> {
        match format {
            ExportFormat::MuttonTextJson => Self::export_muttontext_json(combos, groups),
            ExportFormat::TextExpanderCsv => Self::export_textexpander_csv(combos),
            ExportFormat::CheatsheetCsv => Self::export_cheatsheet_csv(combos, groups),
        }
    }
}

/// Escapes a field for CSV output (RFC 4180).
///
/// Leading and trailing whitespace is quoted as well, because importers
/// (including ours) trim unquoted fields.
fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) || field.trim() != field {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// Like `csv_escape`, for files that are meant to be opened in a spreadsheet:
/// a leading apostrophe stops fields such as `=1+1` from running as formulas.
///
/// This changes the text, so it must not be used for formats that are imported
/// again. The TextExpander export therefore leaves such fields as they are.
fn csv_escape_guarded(field: &str) -> String {
    if field.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("\"'{}\"", field.replace('"', "\"\""))
    } else {
        csv_escape(field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::combo::ComboBuilder;
    use crate::models::group::Group;

    // ── Writing the file ─────────────────────────────────────────

    #[test]
    fn test_write_export_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let write = |format, content| {
            let path = write_export(dir.path(), format, content).unwrap();
            assert_eq!(path.parent(), Some(dir.path()));
            path.file_name().unwrap().to_string_lossy().into_owned()
        };
        let names = [
            write(ExportFormat::MuttonTextJson, "one"),
            write(ExportFormat::MuttonTextJson, "two"),
            write(ExportFormat::MuttonTextJson, "three"),
            write(ExportFormat::TextExpanderCsv, "four"),
            write(ExportFormat::CheatsheetCsv, "five"),
        ];
        assert_eq!(
            names,
            [
                "muttontext-export.json",
                "muttontext-export-2.json",
                "muttontext-export-3.json",
                "muttontext-export.csv",
                "muttontext-export-2.csv",
            ]
        );
        for (name, content) in names.iter().zip(["one", "two", "three", "four", "five"]) {
            let written = std::fs::read_to_string(dir.path().join(name)).unwrap();
            assert_eq!(written, content);
        }
    }

    #[test]
    fn test_write_export_reports_a_directory_that_cannot_be_written_to() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        assert!(write_export(&missing, ExportFormat::MuttonTextJson, "").is_err());
    }

    fn test_combo(keyword: &str, snippet: &str, name: &str, group_id: uuid::Uuid) -> Combo {
        ComboBuilder::new()
            .name(name)
            .keyword(keyword)
            .snippet(snippet)
            .group_id(group_id)
            .build()
            .unwrap()
    }

    // ── MuttonText JSON ──────────────────────────────────────────

    #[test]
    fn test_export_muttontext_json() {
        let group = Group::new("Email");
        let combo = test_combo("sig", "hello", "Sig", group.id);
        let json = ExportManager::export_muttontext_json(&[combo], &[group]).unwrap();
        assert!(json.contains("sig"));
        assert!(json.contains("Email"));
    }

    #[test]
    fn test_export_muttontext_json_empty() {
        let json = ExportManager::export_muttontext_json(&[], &[]).unwrap();
        assert!(json.contains("combos"));
        assert!(json.contains("groups"));
    }

    #[test]
    fn test_export_import_roundtrip() {
        use crate::managers::import_manager::ImportManager;

        let group = Group::new("Test");
        let combo = test_combo("sig", "hello", "Sig", group.id);
        let json = ExportManager::export_muttontext_json(
            std::slice::from_ref(&combo),
            std::slice::from_ref(&group),
        )
        .unwrap();
        let result = ImportManager::import_muttontext_json(&json).unwrap();
        assert_eq!(result.combos.len(), 1);
        assert_eq!(result.combos[0].keyword, "sig");
        assert_eq!(result.groups[0].name, "Test");
    }

    // ── TextExpander CSV ─────────────────────────────────────────

    #[test]
    fn test_export_textexpander_csv() {
        let combo = test_combo("sig", "Best regards", "Signature", uuid::Uuid::nil());
        let csv = ExportManager::export_textexpander_csv(&[combo]).unwrap();
        assert!(csv.starts_with("Abbreviation,Content,Label\n"));
        assert!(csv.contains("sig,Best regards,Signature"));
    }

    #[test]
    fn test_export_textexpander_csv_empty() {
        let csv = ExportManager::export_textexpander_csv(&[]).unwrap();
        assert_eq!(csv, "Abbreviation,Content,Label\n");
    }

    // ── Cheatsheet CSV ───────────────────────────────────────────

    #[test]
    fn test_export_cheatsheet_csv() {
        let group = Group::new("Email");
        let combo = test_combo("sig", "hello", "Signature", group.id);
        let csv = ExportManager::export_cheatsheet_csv(&[combo], &[group]).unwrap();
        assert!(csv.starts_with("Group,Keyword,Name,Description\n"));
        assert!(csv.contains("Email,sig,Signature,"));
    }

    #[test]
    fn test_export_cheatsheet_csv_no_group() {
        let combo = test_combo("sig", "hello", "Sig", uuid::Uuid::nil());
        let csv = ExportManager::export_cheatsheet_csv(&[combo], &[]).unwrap();
        assert!(csv.contains(",sig,Sig,"));
    }

    // ── CSV Escaping ─────────────────────────────────────────────

    #[test]
    fn test_csv_escape_plain() {
        assert_eq!(csv_escape("hello"), "hello");
    }

    #[test]
    fn test_csv_escape_comma() {
        assert_eq!(csv_escape("hello, world"), "\"hello, world\"");
    }

    #[test]
    fn test_csv_escape_quotes() {
        assert_eq!(csv_escape(r#"say "hi""#), r#""say ""hi""""#);
    }

    #[test]
    fn test_csv_escape_newline() {
        assert_eq!(csv_escape("line1\nline2"), "\"line1\nline2\"");
    }

    #[test]
    fn test_csv_escape_carriage_return() {
        assert_eq!(csv_escape("line1\rline2"), "\"line1\rline2\"");
    }

    #[test]
    fn test_csv_escape_surrounding_whitespace() {
        assert_eq!(csv_escape("-- "), "\"-- \"");
        assert_eq!(csv_escape("\tdata"), "\"\tdata\"");
    }

    #[test]
    fn test_csv_escape_leaves_formula_characters_alone() {
        for field in ["=1+1", "+1+1", "-1-1", "@SUM(A1:A10)"] {
            assert_eq!(csv_escape(field), field);
        }
    }

    // ── CSV Injection Prevention ─────────────────────────────────

    #[test]
    fn test_csv_escape_guarded_quotes_the_guard() {
        assert_eq!(csv_escape_guarded("=1+1"), "\"'=1+1\"");
        assert_eq!(csv_escape_guarded("+1+1"), "\"'+1+1\"");
        assert_eq!(csv_escape_guarded("-1-1"), "\"'-1-1\"");
        assert_eq!(csv_escape_guarded("@SUM(A1:A10)"), "\"'@SUM(A1:A10)\"");
        assert_eq!(csv_escape_guarded("\tdata"), "\"'\tdata\"");
        assert_eq!(csv_escape_guarded("\rdata"), "\"'\rdata\"");
        assert_eq!(csv_escape_guarded("=1,2"), "\"'=1,2\"");
        assert_eq!(csv_escape_guarded("=\"a\""), "\"'=\"\"a\"\"\"");
    }

    #[test]
    fn test_csv_escape_guarded_leaves_safe_fields_alone() {
        assert_eq!(csv_escape_guarded("hello"), "hello");
        assert_eq!(csv_escape_guarded("a, b"), "\"a, b\"");
        assert_eq!(csv_escape_guarded(""), "");
    }

    #[test]
    fn test_cheatsheet_guards_formulas_and_textexpander_does_not() {
        let combo = test_combo("=1+1", "- a, b", "-name", uuid::Uuid::nil());
        let combos = [combo];
        let cheatsheet = ExportManager::export_cheatsheet_csv(&combos, &[]).unwrap();
        assert!(
            cheatsheet.ends_with(",\"'=1+1\",\"'-name\",\n"),
            "{cheatsheet}"
        );
        let textexpander = ExportManager::export_textexpander_csv(&combos).unwrap();
        assert!(
            textexpander.ends_with("\n=1+1,\"- a, b\",-name\n"),
            "{textexpander}"
        );
    }

    // ── export_to_format ─────────────────────────────────────────

    #[test]
    fn test_export_to_format_dispatches() {
        let group = Group::new("G");
        let combo = test_combo("sig", "hello", "Sig", group.id);
        let combos = [combo];
        let groups = [group];

        let json = ExportManager::export_to_format(&combos, &groups, ExportFormat::MuttonTextJson)
            .unwrap();
        assert!(json.contains("combos"));

        let csv = ExportManager::export_to_format(&combos, &groups, ExportFormat::TextExpanderCsv)
            .unwrap();
        assert!(csv.contains("Abbreviation"));

        let cheat =
            ExportManager::export_to_format(&combos, &groups, ExportFormat::CheatsheetCsv).unwrap();
        assert!(cheat.contains("Group,Keyword"));
    }

    // ── Error Display ────────────────────────────────────────────

    #[test]
    fn test_export_error_display() {
        let err = ExportError::Serialization("test".to_string());
        assert_eq!(err.to_string(), "Serialization failed: test");
    }

    // ── Format Serialization ─────────────────────────────────────

    #[test]
    fn test_export_format_serialization() {
        let json = serde_json::to_string(&ExportFormat::MuttonTextJson).unwrap();
        assert_eq!(json, r#""muttonTextJson""#);
    }
}
