//! Read-only access to the local Teletype data files.
//!
//! Every function here reads. Nothing is written, nothing is created, and the
//! recording paths stored in `history` are deliberately never returned: the
//! privacy rule is that the audio stays on the machine, and the MCP surface is
//! text only.
//!
//! The two files read are:
//!
//! - `<data dir>/teletype.db` — dictation history and usage.
//! - `<data dir>/learning/learning.sqlite` — the dictionary (lexicon).

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Map, Value};
use teletype_core::history::{DictationEntry, DictationHistory};
use teletype_core::insights;
use teletype_core::persist;

/// The app identifier from `tauri.conf.json`; the data directory is derived
/// from it on every platform.
const APP_ID: &str = "com.teletype.app";

/// Where the app keeps its data.
///
/// `TELETYPE_DATA_DIR` wins, so a test or an unusual install can point the
/// server somewhere else. Otherwise the platform default for the app id.
pub fn resolve_data_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("TELETYPE_DATA_DIR") {
        let path = PathBuf::from(dir);
        if !path.as_os_str().is_empty() {
            return Ok(path);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or("HOME is not set; set TELETYPE_DATA_DIR instead")?;
        return Ok(home
            .join("Library")
            .join("Application Support")
            .join(APP_ID));
    }
    #[cfg(windows)]
    {
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .ok_or("APPDATA is not set; set TELETYPE_DATA_DIR instead")?;
        return Ok(appdata.join(APP_ID));
    }
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        if let Some(dir) = std::env::var_os("XDG_DATA_HOME") {
            let path = PathBuf::from(dir);
            if !path.as_os_str().is_empty() {
                return Ok(path.join(APP_ID));
            }
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or("HOME is not set; set TELETYPE_DATA_DIR instead")?;
        Ok(home.join(".local").join("share").join(APP_ID))
    }
}

/// The last `limit` dictations, newest first.
pub fn history_list(
    dir: &Path,
    limit: usize,
    window: Option<(u64, u64)>,
) -> Result<Vec<Value>, String> {
    let entries = persist::read_history(dir, window)?;
    Ok(entries.iter().take(limit).map(entry_json).collect())
}

/// Full-text search over dictations. Falls back to a case-insensitive
/// substring scan when the database has no FTS index.
pub fn history_search(dir: &Path, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let found = match persist::read_history_search(dir, query, limit) {
        Ok(rows) => rows,
        Err(_) => {
            let needle = query.to_lowercase();
            persist::read_history(dir, None)?
                .into_iter()
                .filter(|e| e.text.to_lowercase().contains(&needle))
                .take(limit)
                .collect()
        }
    };
    Ok(found.iter().map(entry_json).collect())
}

/// One dictation by id, or `null` when it does not exist.
pub fn history_get(dir: &Path, id: &str) -> Result<Value, String> {
    match persist::read_history_entry(dir, id)? {
        Some(entry) => Ok(entry_json(&entry)),
        None => Ok(Value::Null),
    }
}

/// The same insights payload the Insights screen shows, computed locally.
pub fn insights_summary(dir: &Path) -> Result<Value, String> {
    let entries = persist::read_history(dir, None)?;
    let history = DictationHistory { entries };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let report = insights::compute(&history, now_ms);
    serde_json::to_value(report).map_err(|e| e.to_string())
}

/// The dictionary as the user sees it.
///
/// Two sources are merged: `dictionary.json`, which holds the words the
/// Dictionary screen lists today, and the `lexicon` table of the learning
/// store, which holds terms the learning loop promoted. A term in both is
/// reported once, from `dictionary.json`.
pub fn dictionary_list(dir: &Path, query: &str, limit: usize) -> Result<Vec<Value>, String> {
    let needle = query.trim().to_lowercase();
    let matches = |term: &str| needle.is_empty() || term.to_lowercase().contains(&needle);
    let mut out: Vec<Value> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    if let Ok(bytes) = std::fs::read(dir.join("dictionary.json")) {
        if let Ok(file) = serde_json::from_slice::<DictionaryFile>(&bytes) {
            for word in file.words {
                if !matches(&word.word) || !seen.insert(word.word.to_lowercase()) {
                    continue;
                }
                out.push(json!({
                    "term": word.word,
                    "pronunciation": word.pronunciation,
                    "aliases": word.aliases,
                    "usageCount": word.usage_count,
                    "learnedFrom": word.learned_from,
                    "learned": word.learned_created,
                    "source": "dictionary",
                }));
                if out.len() >= limit {
                    return Ok(out);
                }
            }
        }
    }

    for row in lexicon_rows(dir, query)? {
        let Some(term) = row.get("term").and_then(Value::as_str) else {
            continue;
        };
        if !seen.insert(term.to_lowercase()) {
            continue;
        }
        out.push(row);
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

/// Words from `dictionary.json`.
#[derive(serde::Deserialize)]
struct DictionaryFile {
    #[serde(default)]
    words: Vec<DictionaryWord>,
}

/// One word in `dictionary.json`; the JSON is camelCase.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DictionaryWord {
    word: String,
    #[serde(default)]
    pronunciation: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    usage_count: u32,
    #[serde(default)]
    learned_from: Option<String>,
    #[serde(default)]
    learned_created: bool,
}

/// Lexicon rows of the learning store, heaviest first. Empty when the store or
/// the table does not exist yet.
fn lexicon_rows(dir: &Path, query: &str) -> Result<Vec<Value>, String> {
    let path = dir.join("learning").join("learning.sqlite");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut stmt = match conn.prepare(
        "SELECT term, aliases_json, source, weight, hits, false_alarms, last_used, app_scope, learned_from
         FROM lexicon
         WHERE tombstoned = 0
           AND (?1 = '' OR lower(term) LIKE '%' || lower(?1) || '%')
         ORDER BY weight DESC, hits DESC, term ASC
         LIMIT ?2",
    ) {
        Ok(stmt) => stmt,
        // A store written by an older build may not have the table yet.
        Err(_) => return Ok(Vec::new()),
    };
    let rows = stmt
        .query_map(rusqlite::params![query.trim(), 200i64], |row| {
            let aliases: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
            let last_used: Option<i64> = row.get(6)?;
            Ok(json!({
                "term": row.get::<_, String>(0)?,
                "aliases": serde_json::from_str::<Vec<String>>(&aliases).unwrap_or_default(),
                "source": row.get::<_, Option<String>>(2)?,
                "weight": row.get::<_, Option<f64>>(3)?,
                "hits": row.get::<_, Option<i64>>(4)?,
                "falseAlarms": row.get::<_, Option<i64>>(5)?,
                "lastUsed": last_used.map(|ms| iso8601(ms.max(0) as u64)),
                "appScope": row.get::<_, Option<String>>(7)?,
                "learnedFrom": row.get::<_, Option<String>>(8)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// One history row as the tool surface shows it. `recording_path` is not
/// included on purpose.
fn entry_json(entry: &DictationEntry) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), json!(entry.id));
    out.insert("createdAt".into(), json!(iso8601(entry.created_at)));
    out.insert("createdAtMs".into(), json!(entry.created_at));
    out.insert("text".into(), json!(entry.text));
    out.insert("wordCount".into(), json!(entry.word_count));
    out.insert("durationMs".into(), json!(entry.duration_ms));
    if let Some(context) = &entry.context {
        out.insert("app".into(), json!(context.application_name));
        out.insert("appId".into(), json!(context.application_id));
        out.insert(
            "appType".into(),
            serde_json::to_value(context.application_type).unwrap_or(Value::Null),
        );
    }
    out.insert("asrModel".into(), json!(entry.asr_model));
    out.insert("polishModel".into(), json!(entry.polish_model));
    Value::Object(out)
}

/// `ms` since the epoch as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn iso8601(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to a calendar
/// date in the proleptic Gregorian calendar.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso8601_known_instants() {
        assert_eq!(iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601(1_000), "1970-01-01T00:00:01Z");
        // 2026-12-25T00:00:00Z
        assert_eq!(iso8601(1_798_156_800_000), "2026-12-25T00:00:00Z");
    }

    #[test]
    fn missing_data_dir_reads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(history_list(dir.path(), 10, None).unwrap().is_empty());
        assert!(history_search(dir.path(), "hello", 10).unwrap().is_empty());
        assert!(dictionary_list(dir.path(), "", 10).unwrap().is_empty());
        assert_eq!(history_get(dir.path(), "nope").unwrap(), Value::Null);
    }
}
