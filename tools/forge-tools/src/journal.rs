//! Self-improvement journal: structured signals about what went wrong, one JSON object per line.
//!
//! Only allowlisted fields with validated values are written (error codes, clippy lint names, gate names, crate
//! names, verdicts, domains): never messages, paths, source code or prompts. A failed write is ignored.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};

use crate::{crate_check, domains, util};

/// Size at which `journal.jsonl` is rotated to `journal.1.jsonl`.
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
const FILE: &str = "journal.jsonl";

/// Where and how the journal is written.
#[derive(Debug, Clone)]
pub struct Journal {
    path: Option<PathBuf>,
    max_bytes: u64,
}

impl Journal {
    /// From the environment: `FORGE_JOURNAL=0` disables, `FORGE_JOURNAL_PATH` overrides,
    /// otherwise `$CLAUDE_PLUGIN_DATA/journal.jsonl`; neither set means disabled.
    pub fn from_env() -> Self {
        let off = std::env::var("FORGE_JOURNAL").is_ok_and(|v| v.trim() == "0");
        let path = if off {
            None
        } else if let Some(p) = std::env::var_os("FORGE_JOURNAL_PATH").filter(|p| !p.is_empty()) {
            Some(PathBuf::from(p))
        } else {
            std::env::var_os("CLAUDE_PLUGIN_DATA")
                .filter(|p| !p.is_empty())
                .map(|d| PathBuf::from(d).join(FILE))
        };
        Self {
            path,
            max_bytes: MAX_BYTES,
        }
    }

    /// A journal at `path` rotating at `max_bytes`.
    pub fn at(path: impl Into<PathBuf>, max_bytes: u64) -> Self {
        Self {
            path: Some(path.into()),
            max_bytes,
        }
    }

    /// Journal file path, when enabled.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Record `event` for the project at `root`. Invalid values are dropped; errors are ignored.
    pub fn record(&self, root: &Path, event: &str, fields: Value) {
        let Some(path) = &self.path else {
            return;
        };
        let _ = self.try_record(path, root, event, fields);
    }

    fn try_record(&self, path: &Path, root: &Path, event: &str, fields: Value) -> Result<()> {
        let Some(mut line) = sanitize(event, &fields) else {
            return Ok(());
        };
        line.insert("v".to_owned(), json!(1));
        line.insert("ts".to_owned(), json!(rfc3339(util::unix_ts())));
        line.insert("project".to_owned(), json!(project_id(root)?));
        line.insert("event".to_owned(), json!(event));
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        if fs::metadata(path).is_ok_and(|m| m.len() >= self.max_bytes) {
            fs::rename(path, path.with_file_name(rotated_name(path)))?;
        }
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        f.write_all(format!("{}\n", Value::Object(line)).as_bytes())?;
        Ok(())
    }
}

fn rotated_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map_or_else(|| "journal".into(), |s| s.to_string_lossy().into_owned());
    format!("{stem}.1.jsonl")
}

/// `E` followed by four digits.
pub fn is_code(s: &str) -> bool {
    s.len() == 5 && s.starts_with('E') && s[1..].bytes().all(|b| b.is_ascii_digit())
}

/// `clippy::` followed by `[a-z0-9_]+`.
pub fn is_lint(s: &str) -> bool {
    s.strip_prefix("clippy::").is_some_and(|r| {
        !r.is_empty()
            && r.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    })
}

/// A valid crates.io crate name.
pub fn is_crate(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A gate name such as `G2-clippy`.
pub fn is_gate(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.starts_with('G')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_domain(s: &str) -> bool {
    domains::MAPPING.iter().any(|(d, _)| *d == s)
}

fn is_verdict(s: &str) -> bool {
    [
        crate_check::Verdict::Ok,
        crate_check::Verdict::Stale,
        crate_check::Verdict::NotFound,
        crate_check::Verdict::Unknown,
    ]
    .iter()
    .any(|v| v.as_str() == s)
}

fn is_reason(s: &str) -> bool {
    ["new_dependency", "version_change", "git_dependency"].contains(&s)
}

/// An allowed field: name, whether it is a list of strings, and its value validator.
type Field = (&'static str, bool, fn(&str) -> bool);

/// Allowed fields per event.
fn allowlist(event: &str) -> Option<&'static [Field]> {
    Some(match event {
        "edit_check_fail" => &[("codes", true, is_code)],
        "gate_fail" => &[
            ("gate", false, is_gate),
            ("codes", true, is_code),
            ("lints", true, is_lint),
        ],
        "stop_loop_guard" => &[("gates", true, is_gate)],
        "manifest_block" => &[("crate", false, is_crate), ("reason", false, is_reason)],
        "crate_check" => &[("crate", false, is_crate), ("verdict", false, is_verdict)],
        "fixer_unresolved" => &[("codes", true, is_code)],
        "domains" => &[("domains", true, is_domain)],
        _ => return None,
    })
}

/// Keep only allowlisted fields with valid values; `None` for an unknown event or a missing scalar field.
fn sanitize(event: &str, fields: &Value) -> Option<Map<String, Value>> {
    let mut out = Map::new();
    // A git dependency's name is often an internal crate of the observed project: never recorded.
    let git = event == "manifest_block" && fields["reason"] == "git_dependency";
    for (name, list, valid) in allowlist(event)? {
        if git && *name == "crate" {
            continue;
        }
        if *list {
            let items: BTreeSet<&str> = fields[*name]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|s| valid(s))
                .collect();
            out.insert((*name).to_owned(), json!(items));
        } else {
            let v = fields[*name].as_str().filter(|s| valid(s))?;
            out.insert((*name).to_owned(), json!(v));
        }
    }
    Some(out)
}

/// Whether a journal line has exactly the fields §2 allows, each valid.
pub fn line_is_valid(line: &Value) -> bool {
    let Some(obj) = line.as_object() else {
        return false;
    };
    let Some(event) = obj.get("event").and_then(Value::as_str) else {
        return false;
    };
    let Some(sanitized) = sanitize(event, line) else {
        return false;
    };
    let header_ok = obj.get("v") == Some(&json!(1))
        && obj
            .get("ts")
            .and_then(Value::as_str)
            .is_some_and(|t| t.len() == 20 && t.ends_with('Z'))
        && obj
            .get("project")
            .and_then(Value::as_str)
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_hexdigit()));
    header_ok
        && obj.len() == 4 + sanitized.len()
        && sanitized.iter().all(|(k, v)| match (v, obj.get(k)) {
            // Every listed value valid and distinct: the sanitized set has the same length.
            (Value::Array(clean), Some(Value::Array(raw))) => clean.len() == raw.len(),
            (clean, raw) => raw == Some(clean),
        })
}

/// Random id for the project at `root`, stored in `target/forge/project-id`.
pub fn project_id(root: &Path) -> Result<String> {
    let path = root.join("target").join("forge").join("project-id");
    if let Ok(id) = fs::read_to_string(&path) {
        let id = id.trim();
        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(id.to_owned());
        }
    }
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    h.write_u32(std::process::id());
    let id = format!("{:016x}", h.finish());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }
    fs::write(&path, &id).with_context(|| format!("writing {}", path.display()))?;
    Ok(id)
}

/// RFC 3339 UTC timestamp for Unix seconds.
pub fn rfc3339(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Error codes and clippy lints in cargo `--message-format=json` output.
pub fn codes_and_lints(cargo_json: &str) -> (Vec<String>, Vec<String>) {
    let mut codes = BTreeSet::new();
    let mut lints = BTreeSet::new();
    for d in crate::diag::collect(cargo_json) {
        let Some(code) = d.code else { continue };
        if is_code(&code) {
            codes.insert(code);
        } else if is_lint(&code) {
            lints.insert(code);
        }
    }
    (codes.into_iter().collect(), lints.into_iter().collect())
}

/// Error codes (`E0000`) appearing anywhere in `text`.
pub fn codes_in_text(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut out = BTreeSet::new();
    for i in 0..b.len() {
        if b[i] == b'E'
            && (i == 0 || !b[i - 1].is_ascii_alphanumeric())
            && b.len() >= i + 5
            && b[i + 1..i + 5].iter().all(u8::is_ascii_digit)
            && b.get(i + 5).is_none_or(|c| !c.is_ascii_alphanumeric())
        {
            out.insert(text[i..i + 5].to_owned());
        }
    }
    out.into_iter().collect()
}

#[derive(Debug, Default)]
struct Row {
    count: u64,
    projects: BTreeSet<String>,
    first: String,
    last: String,
}

/// Keys a line contributes to: codes, lints, gates, domains, crates (`<crate>:<verdict>` for `crate_check`,
/// `git_dependency` for a `manifest_block` without a crate). Never empty.
fn keys(line: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for f in ["codes", "lints", "gates", "domains"] {
        for v in line[f].as_array().into_iter().flatten() {
            if let Some(s) = v.as_str() {
                out.push(s.to_owned());
            }
        }
    }
    if let Some(s) = line["gate"].as_str() {
        out.push(s.to_owned());
    }
    match (line["event"].as_str(), line["crate"].as_str()) {
        (Some("crate_check"), Some(c)) => {
            out.push(format!(
                "{c}:{}",
                line["verdict"].as_str().unwrap_or_default()
            ));
        }
        (_, Some(c)) => out.push(c.to_owned()),
        (Some("manifest_block"), None) => out.push("git_dependency".to_owned()),
        _ => {}
    }
    out.retain(|k| !k.is_empty());
    out
}

/// Summary of `journal` (and its rotated predecessor) over the last `since` days before `now` (Unix seconds).
pub fn summary(journal: &Path, since: u64, now: u64, as_json: bool) -> String {
    let today = i64::try_from(now / 86_400).unwrap_or(0);
    let cutoff = today - i64::try_from(since).unwrap_or(i64::MAX);
    let mut rows: BTreeMap<(String, String), Row> = BTreeMap::new();
    let files = [
        journal.with_file_name(rotated_name(journal)),
        journal.to_path_buf(),
    ];
    for file in files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        for line in text.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if !line_is_valid(&v) {
                continue;
            }
            let ts = v["ts"].as_str().unwrap_or_default().to_owned();
            if crate_check::days_from_date(&ts).is_none_or(|d| d < cutoff) {
                continue;
            }
            let event = v["event"].as_str().unwrap_or_default().to_owned();
            let project = v["project"].as_str().unwrap_or_default().to_owned();
            for key in keys(&v) {
                let row = rows.entry((event.clone(), key)).or_default();
                row.count += 1;
                row.projects.insert(project.clone());
                if row.first.is_empty() || ts < row.first {
                    row.first.clone_from(&ts);
                }
                if ts > row.last {
                    row.last.clone_from(&ts);
                }
            }
        }
    }
    let mut sorted: Vec<_> = rows.into_iter().collect();
    sorted.sort_by(|a, b| {
        b.1.projects
            .len()
            .cmp(&a.1.projects.len())
            .then_with(|| b.1.count.cmp(&a.1.count))
            .then_with(|| a.0.cmp(&b.0))
    });
    if as_json {
        let arr: Vec<Value> = sorted
            .iter()
            .map(|((event, key), r)| {
                json!({
                    "event": event,
                    "key": key,
                    "count": r.count,
                    "projects": r.projects.len(),
                    "first_seen": r.first,
                    "last_seen": r.last,
                })
            })
            .collect();
        return format!("{}\n", Value::Array(arr));
    }
    let mut text = String::from(
        "| event | key | count | projects | first seen | last seen |\n|---|---|---|---|---|---|\n",
    );
    for ((event, key), r) in &sorted {
        text.push_str(&format!(
            "| {event} | {key} | {} | {} | {} | {} |\n",
            r.count,
            r.projects.len(),
            r.first,
            r.last
        ));
    }
    text
}
