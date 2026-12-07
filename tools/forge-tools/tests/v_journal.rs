//! v-journal: PRD 10 behaviours the stage tests left unproven or proved only with the writer's own sanitizer.
#![expect(clippy::unwrap_used, reason = "tests")]

mod common;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use common::{TempDir, fixture, write, write_crate};
use forge_tools::crate_check::{HttpClient, HttpResponse, check_and_record, days_from_date};
use forge_tools::journal::{self, Journal};
use serde_json::{Value, json};

const MANIFEST: &str = "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nanyhow = \"1\"\n";
const BROKEN_LIB: &str = "pub fn f() -> u32 {\n    let leaked_identifier: u32 = \"SECRET_LITERAL\";\n    leaked_identifier\n}\n";
const BLOCKED: &str = "/dev/null/forge/journal.jsonl";

/// `None`: journal unset; `Some((path, off))`: `FORGE_JOURNAL_PATH`, plus `FORGE_JOURNAL=0` when `off`.
fn run(args: &[&str], cwd: &Path, stdin: &str, loc: Option<(&Path, bool)>) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_forge-tools"));
    cmd.args(args)
        .current_dir(cwd)
        .env("CARGO_NET_OFFLINE", "true")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("CLAUDE_PLUGIN_DATA")
        .env_remove("FORGE_JOURNAL_PATH")
        .env_remove("FORGE_JOURNAL")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some((p, off)) = loc {
        cmd.env("FORGE_JOURNAL_PATH", p);
        if off {
            cmd.env("FORGE_JOURNAL", "0");
        }
    }
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn raw_lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn is_code(s: &str) -> bool {
    s.len() == 5 && s.starts_with('E') && s[1..].bytes().all(|b| b.is_ascii_digit())
}

fn is_lint(s: &str) -> bool {
    s.strip_prefix("clippy::").is_some_and(|r| {
        !r.is_empty()
            && r.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    })
}

fn is_crate(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()[0].is_ascii_alphabetic()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_word(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// PRD 10 §2, written here independently of the writer's sanitizer.
fn check_line(l: &Value) {
    let obj = l.as_object().unwrap();
    assert_eq!(obj["v"], 1, "{l}");
    let ts = obj["ts"].as_str().unwrap();
    assert!(
        ts.len() == 20 && ts.ends_with('Z') && &ts[10..11] == "T",
        "{l}"
    );
    assert!(obj["project"].as_str().is_some_and(is_word), "{l}");
    let event = obj["event"].as_str().unwrap();
    let allowed: &[&str] = match event {
        "edit_check_fail" | "fixer_unresolved" => &["codes"],
        "gate_fail" => &["gate", "codes", "lints"],
        "stop_loop_guard" => &["gates"],
        "manifest_block" if obj["reason"] == "git_dependency" => &["reason"],
        "manifest_block" => &["reason", "crate"],
        "crate_check" => &["crate", "verdict"],
        "domains" => &["domains"],
        _ => &["<unknown event>"],
    };
    let mut keys: Vec<&str> = obj
        .keys()
        .map(String::as_str)
        .filter(|k| !["v", "ts", "project", "event"].contains(k))
        .collect();
    keys.sort_unstable();
    let mut want = allowed.to_vec();
    want.sort_unstable();
    assert_eq!(keys, want, "fields of {l}");
    let strs = |k: &str| -> Vec<String> {
        obj[k]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect()
    };
    for k in keys {
        match k {
            "codes" => assert!(strs(k).iter().all(|c| is_code(c)), "{l}"),
            "lints" => assert!(strs(k).iter().all(|c| is_lint(c)), "{l}"),
            "gates" | "domains" => assert!(strs(k).iter().all(|c| is_word(c)), "{l}"),
            "crate" => assert!(is_crate(obj[k].as_str().unwrap()), "{l}"),
            "reason" => assert!(
                ["new_dependency", "version_change", "git_dependency"]
                    .contains(&obj[k].as_str().unwrap()),
                "{l}"
            ),
            _ => assert!(obj[k].as_str().is_some_and(is_word), "{l}"),
        }
    }
}

fn manifest_input(dir: &Path, new: &str) -> String {
    json!({
        "session_id": "s1",
        "cwd": dir,
        "hook_event_name": "PreToolUse",
        "tool_name": "Edit",
        "tool_input": {
            "file_path": dir.join("Cargo.toml"),
            "old_string": "anyhow = \"1\"\n",
            "new_string": new
        }
    })
    .to_string()
}

struct Fake(u16, String);

impl HttpClient for Fake {
    fn get(&self, _url: &str) -> Result<HttpResponse, String> {
        Ok(HttpResponse {
            status: self.0,
            body: self.1.clone(),
        })
    }
}

/// J-3: every line from every source passes a test-side allowlist; no path, source or message leaks;
/// a git dependency is recorded without its name.
#[test]
fn every_source_passes_test_side_allowlist() {
    let dir = TempDir::new("vj-allow");
    write_crate(dir.path(), BROKEN_LIB);
    let j = dir.path().join("journal.jsonl");
    let loc = Some((j.as_path(), false));
    let post = json!({
        "session_id": "s1", "cwd": dir.path(), "hook_event_name": "PostToolUse", "tool_name": "Write",
        "tool_input": { "file_path": dir.path().join("src/lib.rs"), "content": BROKEN_LIB }
    })
    .to_string();
    run(&["hook", "post-edit"], dir.path(), &post, loc);
    let stop =
        json!({ "session_id": "s1", "cwd": dir.path(), "hook_event_name": "Stop" }).to_string();
    run(&["hook", "stop"], dir.path(), &stop, loc);
    let git = "anyhow = \"1\"\ninternal-secret-crate = { git = \"https://example.com/x\" }\n";
    let mdir = TempDir::new("vj-allow-manifest");
    write(&mdir.path().join("Cargo.toml"), MANIFEST);
    write(&mdir.path().join("src/lib.rs"), "");
    let (_, out) = run(
        &["hook", "pre-edit-manifest"],
        mdir.path(),
        &manifest_input(mdir.path(), git),
        loc,
    );
    assert!(out.contains("\"deny\""), "{out}");
    let fixer = json!({
        "session_id": "s1", "cwd": dir.path(), "hook_event_name": "SubagentStop",
        "agent_type": "compile-fixer",
        "last_assistant_message": format!("UNRESOLVED E0308 at {}/src/lib.rs: mismatched types", dir.path().display())
    })
    .to_string();
    run(&["hook", "subagent-stop"], dir.path(), &fixer, loc);
    let today = days_from_date("2026-11-04").unwrap();
    let journal = Journal::at(&j, journal::MAX_BYTES);
    check_and_record(
        "serde",
        &Fake(200, fixture("crates-io/serde.json")),
        today,
        dir.path(),
        &journal,
    );

    let got = raw_lines(&j);
    let events: Vec<&str> = got.iter().map(|l| l["event"].as_str().unwrap()).collect();
    for e in [
        "edit_check_fail",
        "gate_fail",
        "manifest_block",
        "fixer_unresolved",
        "crate_check",
    ] {
        assert!(events.contains(&e), "{e} missing from {events:?}");
    }
    got.iter().for_each(check_line);
    let text = std::fs::read_to_string(&j).unwrap();
    for leak in [
        dir.path().to_str().unwrap(),
        mdir.path().to_str().unwrap(),
        "SECRET_LITERAL",
        "leaked_identifier",
        "mismatched",
        "lib.rs",
        "internal-secret-crate",
        "example.com",
    ] {
        assert!(!text.contains(leak), "journal leaks {leak}: {text}");
    }
}

/// J-4 for stop and subagent-stop: decision and output unchanged with the journal off, unset or unwritable.
#[test]
fn stop_and_subagent_stop_unchanged_without_journal() {
    let dir = TempDir::new("vj-j4");
    write_crate(dir.path(), BROKEN_LIB);
    let j = dir.path().join("journal.jsonl");
    let blocked = Path::new(BLOCKED);
    let fixer = json!({
        "session_id": "s1", "cwd": dir.path(), "hook_event_name": "SubagentStop",
        "agent_type": "rust-forge:compile-fixer", "last_assistant_message": "UNRESOLVED E0499"
    })
    .to_string();
    let with = run(
        &["hook", "subagent-stop"],
        dir.path(),
        &fixer,
        Some((&j, false)),
    );
    assert_eq!(raw_lines(&j).len(), 1);
    for loc in [Some((j.as_path(), true)), None, Some((blocked, false))] {
        assert_eq!(
            run(&["hook", "subagent-stop"], dir.path(), &fixer, loc),
            with
        );
    }
    assert_eq!(raw_lines(&j).len(), 1, "FORGE_JOURNAL=0 must not write");

    // Each stop gets a fresh session so the loop-guard counter does not change the decision between runs.
    let stop = |s: &str| {
        json!({ "session_id": s, "cwd": dir.path(), "hook_event_name": "Stop" }).to_string()
    };
    let (code, out) = run(&["hook", "stop"], dir.path(), &stop("a"), Some((&j, false)));
    assert!(out.contains("\"block\""), "{out}");
    assert!(raw_lines(&j).iter().any(|l| l["event"] == "gate_fail"));
    let n = raw_lines(&j).len();
    for (s, loc) in [
        ("b", Some((j.as_path(), true))),
        ("c", None),
        ("d", Some((blocked, false))),
    ] {
        let (c, o) = run(&["hook", "stop"], dir.path(), &stop(s), loc);
        assert_eq!((c, no_log_ts(&o)), (code, no_log_ts(&out)));
    }
    assert_eq!(raw_lines(&j).len(), n, "FORGE_JOURNAL=0 must not write");
}

/// The gate log file name starts with a Unix timestamp; the rest of the output must match exactly.
fn no_log_ts(out: &str) -> String {
    let mut rest = out;
    let mut norm = String::new();
    while let Some(i) = rest.find("/logs/") {
        norm.push_str(&rest[..i + 6]);
        rest = rest[i + 6..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    norm.push_str(rest);
    norm
}

/// §2 in nested layouts: a crate inside another crate that is not a workspace is its own project; a crate inside a
/// workspace that does not list it has no project cargo can locate, so nothing is recorded. The verdict is the
/// same in both.
#[test]
fn crate_check_in_nested_crates_records_for_the_inner_project_or_nothing() {
    let inner_manifest = MANIFEST.replace("fixture", "inner");
    let today = days_from_date("2026-11-04").unwrap();
    for (tag, outer_head, recorded) in [
        ("vj-nested-plain", "", true),
        ("vj-nested-ws", "[workspace]\nmembers = [\".\"]\n\n", false),
    ] {
        let dir = TempDir::new(tag);
        write(
            &dir.path().join("Cargo.toml"),
            &format!("{outer_head}{MANIFEST}"),
        );
        write(&dir.path().join("src/lib.rs"), "");
        let inner = dir.path().join("inner");
        write(&inner.join("Cargo.toml"), &inner_manifest);
        write(&inner.join("src/lib.rs"), "");
        let j = dir.path().join("journal.jsonl");
        let journal = Journal::at(&j, journal::MAX_BYTES);
        let report = check_and_record(
            "serde",
            &Fake(200, fixture("crates-io/serde.json")),
            today,
            &inner,
            &journal,
        );
        assert_eq!(report.verdict.as_str(), "OK", "{tag}");
        let rows = raw_lines(&j);
        assert_eq!(rows.len(), usize::from(recorded), "{tag}: {rows:?}");
        assert_eq!(
            inner.join("target/forge/project-id").is_file(),
            recorded,
            "{tag}: the row belongs to the inner crate"
        );
        assert!(
            !dir.path().join("target").exists(),
            "{tag}: outer crate touched"
        );
        if recorded {
            let id = std::fs::read_to_string(inner.join("target/forge/project-id")).unwrap();
            assert_eq!(rows[0]["project"], id.trim(), "{tag}");
            assert_eq!(rows[0]["verdict"], "OK", "{tag}");
        }
    }
}

/// §2: `crate_check` is recorded only inside a cargo project.
#[test]
fn crate_check_outside_cargo_project_writes_nothing() {
    let dir = TempDir::new("vj-nocargo");
    let j = dir.path().join("journal.jsonl");
    let journal = Journal::at(&j, journal::MAX_BYTES);
    let today = days_from_date("2026-11-04").unwrap();
    check_and_record(
        "serde",
        &Fake(200, fixture("crates-io/serde.json")),
        today,
        dir.path(),
        &journal,
    );
    assert!(!j.exists(), "{:?}", raw_lines(&j));
    assert!(!dir.path().join("target").exists());
}

fn entry(project: &str, event: &str, fields: Value) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut v = fields;
    v["v"] = json!(1);
    v["ts"] = json!(journal::rfc3339(now - 3600));
    v["project"] = json!(project);
    v["event"] = json!(event);
    format!("{v}\n")
}

/// J-6 / §3: `<crate>:<verdict>` keys keep OK apart from failures, a git block is keyed `git_dependency`,
/// and no row has an empty key.
#[test]
fn summary_keys_crate_verdict_git_and_never_empty() {
    let dir = TempDir::new("vj-summary");
    let j = dir.path().join("journal.jsonl");
    let mut text = String::new();
    text += &entry(
        "aa",
        "crate_check",
        json!({ "crate": "serde", "verdict": "OK" }),
    );
    text += &entry(
        "bb",
        "crate_check",
        json!({ "crate": "serde", "verdict": "STALE" }),
    );
    text += &entry(
        "aa",
        "manifest_block",
        json!({ "reason": "git_dependency" }),
    );
    text += &entry(
        "aa",
        "manifest_block",
        json!({ "crate": "clap", "reason": "new_dependency" }),
    );
    text += &entry("aa", "edit_check_fail", json!({ "codes": [] }));
    text += &entry("aa", "stop_loop_guard", json!({ "gates": [] }));
    write(&j, &text);
    let (code, out) = run(
        &["journal", "summary", "--json"],
        dir.path(),
        "",
        Some((&j, false)),
    );
    assert_eq!(code, 0, "{out}");
    let rows: Vec<Value> = serde_json::from_str(&out).unwrap();
    let mut got: Vec<(String, String, u64)> = rows
        .iter()
        .map(|r| {
            (
                r["event"].as_str().unwrap().to_owned(),
                r["key"].as_str().unwrap().to_owned(),
                r["count"].as_u64().unwrap(),
            )
        })
        .collect();
    got.sort();
    let s = |x: &str| x.to_owned();
    assert_eq!(
        got,
        [
            (s("crate_check"), s("serde:OK"), 1),
            (s("crate_check"), s("serde:STALE"), 1),
            (s("manifest_block"), s("clap"), 1),
            (s("manifest_block"), s("git_dependency"), 1),
        ]
    );
    let (_, md) = run(&["journal", "summary"], dir.path(), "", Some((&j, false)));
    assert!(!md.contains("|  |"), "empty key row: {md}");
}

/// §2: a crate name on a `git_dependency` line is never written, even when a caller passes one.
#[test]
fn writer_drops_crate_name_of_git_dependency() {
    let dir = TempDir::new("vj-git");
    write(&dir.path().join("Cargo.toml"), MANIFEST);
    let j = dir.path().join("journal.jsonl");
    Journal::at(&j, journal::MAX_BYTES).record(
        dir.path(),
        "manifest_block",
        json!({ "crate": "internal", "reason": "git_dependency" }),
    );
    let got = raw_lines(&j);
    assert_eq!(got.len(), 1);
    check_line(&got[0]);
    assert!(got[0].get("crate").is_none(), "{}", got[0]);
}

/// J-7: retro names the failure events that count as candidates, and that `domains` rows and OK checks do not.
#[test]
fn retro_names_candidate_failure_events() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let retro = std::fs::read_to_string(root.join("commands/retro.md")).unwrap();
    let step1 = retro.split("\n2. ").next().unwrap();
    for needle in [
        "`edit_check_fail`",
        "`gate_fail`",
        "`stop_loop_guard`",
        "`manifest_block`",
        "`fixer_unresolved`",
        "`crate_check` with a verdict other than `OK`",
        "`domains` rows are context",
        "not patterns",
    ] {
        assert!(step1.contains(needle), "retro.md step 1 lacks {needle}");
    }
}
