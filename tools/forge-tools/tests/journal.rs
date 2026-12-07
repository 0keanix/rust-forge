#![expect(clippy::unwrap_used, reason = "tests")]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{TempDir, fixture, write, write_crate};
use forge_tools::crate_check::{HttpClient, HttpResponse, check_and_record, days_from_date};
use forge_tools::journal::{self, Journal, line_is_valid};
use serde_json::{Value, json};

/// Journal location for a run of the binary.
enum Loc<'a> {
    Path(&'a Path),
    Off(&'a Path),
    Unset,
}

fn run(args: &[&str], cwd: &Path, stdin: &str, loc: &Loc) -> (i32, String) {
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
    match loc {
        Loc::Path(p) => {
            cmd.env("FORGE_JOURNAL_PATH", p);
        }
        Loc::Off(p) => {
            cmd.env("FORGE_JOURNAL_PATH", p).env("FORGE_JOURNAL", "0");
        }
        Loc::Unset => {}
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

fn lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            assert!(line_is_valid(&v), "invalid journal line {l}");
            v
        })
        .collect()
}

const MANIFEST: &str = "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nanyhow = \"1\"\n";

fn manifest_edit(dir: &Path, old: &str, new: &str) -> String {
    json!({
        "session_id": "s1",
        "cwd": dir,
        "hook_event_name": "PreToolUse",
        "tool_name": "Edit",
        "tool_input": {
            "file_path": dir.join("Cargo.toml"),
            "old_string": old,
            "new_string": new
        }
    })
    .to_string()
}

fn manifest_dir(tag: &str) -> TempDir {
    let dir = TempDir::new(tag);
    write(&dir.path().join("Cargo.toml"), MANIFEST);
    write(&dir.path().join("src/lib.rs"), "");
    dir
}

#[test]
fn manifest_block_records_crate_and_reason() {
    let dir = manifest_dir("j-manifest");
    let j = dir.path().join("data/journal.jsonl");
    for (old, new) in [
        ("anyhow = \"1\"\n", "anyhow = \"1\"\nclap = \"4\"\n"),
        ("anyhow = \"1\"\n", "anyhow = \"2\"\n"),
        (
            "anyhow = \"1\"\n",
            "anyhow = \"1\"\nfoo = { git = \"https://example.com/foo\" }\n",
        ),
    ] {
        let (code, out) = run(
            &["hook", "pre-edit-manifest"],
            dir.path(),
            &manifest_edit(dir.path(), old, new),
            &Loc::Path(&j),
        );
        assert_eq!(code, 0);
        assert!(out.contains("\"deny\""), "{out}");
    }
    let got: Vec<(String, String)> = lines(&j)
        .iter()
        .map(|l| {
            assert_eq!(l["event"], "manifest_block");
            (
                l["crate"].as_str().unwrap_or("<none>").to_owned(),
                l["reason"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("clap".to_owned(), "new_dependency".to_owned()),
            ("anyhow".to_owned(), "version_change".to_owned()),
            ("<none>".to_owned(), "git_dependency".to_owned()),
        ]
    );
    let id = std::fs::read_to_string(dir.path().join("target/forge/project-id")).unwrap();
    assert!(lines(&j).iter().all(|l| l["project"] == id.trim()));
}

fn subagent_input(dir: &Path, agent: &str, message: &str) -> String {
    json!({
        "session_id": "s1",
        "cwd": dir,
        "hook_event_name": "SubagentStop",
        "agent_type": agent,
        "last_assistant_message": message
    })
    .to_string()
}

#[test]
fn fixer_unresolved_records_codes_only() {
    let dir = manifest_dir("j-fixer");
    let j = dir.path().join("journal.jsonl");
    let secret = format!(
        "UNRESOLVED\nE0499 {}/src/lib.rs:3:5 cannot borrow `v` as mutable more than once\n    let a = &mut v; // SECRET_SOURCE\nerror[E0502]: also",
        dir.path().display()
    );
    for (agent, msg) in [
        ("rust-forge:compile-fixer", secret.as_str()),
        ("compile-fixer", "fixed everything"),
        ("reviewer", "UNRESOLVED E0308"),
    ] {
        let out = run(
            &["hook", "subagent-stop"],
            dir.path(),
            &subagent_input(dir.path(), agent, msg),
            &Loc::Path(&j),
        );
        assert_eq!(out, (0, String::new()));
    }
    let got = lines(&j);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0]["event"], "fixer_unresolved");
    assert_eq!(got[0]["codes"], json!(["E0499", "E0502"]));
    let text = std::fs::read_to_string(&j).unwrap();
    for leak in [
        dir.path().to_str().unwrap(),
        "SECRET_SOURCE",
        "cannot borrow",
        "lib.rs",
    ] {
        assert!(!text.contains(leak), "journal leaks {leak}: {text}");
    }
}

const BROKEN_LIB: &str = "pub fn f() -> u32 {\n    let leaked_identifier: u32 = \"SECRET_LITERAL\";\n    leaked_identifier\n}\n";

#[test]
fn post_edit_records_codes_without_leaks() {
    let dir = TempDir::new("j-post");
    write_crate(dir.path(), BROKEN_LIB);
    let j = dir.path().join("journal.jsonl");
    let input = json!({
        "session_id": "s1",
        "cwd": dir.path(),
        "hook_event_name": "PostToolUse",
        "tool_name": "Write",
        "tool_input": { "file_path": dir.path().join("src/lib.rs"), "content": BROKEN_LIB }
    })
    .to_string();
    let with = run(&["hook", "post-edit"], dir.path(), &input, &Loc::Path(&j));
    assert!(with.1.contains("\"block\""), "{}", with.1);
    let got = lines(&j);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0]["event"], "edit_check_fail");
    assert_eq!(got[0]["codes"], json!(["E0308"]));
    let text = std::fs::read_to_string(&j).unwrap();
    for leak in [
        dir.path().to_str().unwrap(),
        "SECRET_LITERAL",
        "leaked_identifier",
        "mismatched types",
        "lib.rs",
    ] {
        assert!(!text.contains(leak), "journal leaks {leak}: {text}");
    }

    // J-4: same decision and output with the journal off, unset or unwritable.
    let blocked = Path::new("/dev/null/forge/journal.jsonl");
    for loc in [Loc::Off(&j), Loc::Unset, Loc::Path(blocked)] {
        assert_eq!(run(&["hook", "post-edit"], dir.path(), &input, &loc), with);
    }
    assert_eq!(lines(&j).len(), 1, "FORGE_JOURNAL=0 must not write");
}

#[test]
fn manifest_decision_unchanged_without_journal() {
    let dir = manifest_dir("j-nochange");
    let j = dir.path().join("journal.jsonl");
    let input = manifest_edit(
        dir.path(),
        "anyhow = \"1\"\n",
        "anyhow = \"1\"\nclap = \"4\"\n",
    );
    let with = run(
        &["hook", "pre-edit-manifest"],
        dir.path(),
        &input,
        &Loc::Path(&j),
    );
    let blocked = PathBuf::from("/dev/null/forge/journal.jsonl");
    for loc in [Loc::Off(&j), Loc::Unset, Loc::Path(&blocked)] {
        assert_eq!(
            run(&["hook", "pre-edit-manifest"], dir.path(), &input, &loc),
            with
        );
    }
    assert_eq!(lines(&j).len(), 1);
}

fn stop_input(dir: &Path, session: &str) -> String {
    json!({ "session_id": session, "cwd": dir, "hook_event_name": "Stop" }).to_string()
}

#[test]
fn stop_records_gate_fail_loop_guard_and_domains_once() {
    let dir = TempDir::new("j-stop");
    write_crate(dir.path(), BROKEN_LIB);
    let j = dir.path().join("journal.jsonl");
    // Two blocked stops, then the third with the counter at the limit lets the stop through.
    for _ in 0..2 {
        let (_, out) = run(
            &["hook", "stop"],
            dir.path(),
            &stop_input(dir.path(), "s1"),
            &Loc::Path(&j),
        );
        assert!(out.contains("\"block\""), "{out}");
    }
    let state_path = dir.path().join("target/forge/state.json");
    let mut state: Value =
        serde_json::from_str(&std::fs::read_to_string(&state_path).unwrap()).unwrap();
    state["stop_blocks"]["s1"] = json!(3);
    std::fs::write(&state_path, state.to_string()).unwrap();
    let (_, out) = run(
        &["hook", "stop"],
        dir.path(),
        &stop_input(dir.path(), "s1"),
        &Loc::Path(&j),
    );
    assert!(out.contains("systemMessage"), "{out}");

    let got = lines(&j);
    let events: Vec<&str> = got.iter().map(|l| l["event"].as_str().unwrap()).collect();
    // No domain detected: no `domains` line (PRD 10 §2).
    assert_eq!(
        events,
        ["gate_fail", "gate_fail", "gate_fail", "stop_loop_guard"]
    );
    assert_eq!(got[0]["gate"], "G1-check");
    assert_eq!(got[0]["codes"], json!(["E0308"]));
    assert_eq!(got[0]["lints"], json!([]));
    assert_eq!(got[3]["gates"], json!(["G1-check"]));
    let text = std::fs::read_to_string(&j).unwrap();
    for leak in [dir.path().to_str().unwrap(), "SECRET_LITERAL", "mismatched"] {
        assert!(!text.contains(leak), "journal leaks {leak}");
    }
}

#[test]
fn stop_records_detected_domains() {
    let dir = TempDir::new("j-domains");
    write(
        &dir.path().join("Cargo.toml"),
        "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nclap = \"4\"\n",
    );
    write(&dir.path().join("src/main.rs"), "fn main() {}\n");
    let j = dir.path().join("journal.jsonl");
    // Two stops in one session: `domains` is written once per session (PRD 10 §2).
    for _ in 0..2 {
        run(
            &["hook", "stop"],
            dir.path(),
            &stop_input(dir.path(), "s9"),
            &Loc::Path(&j),
        );
    }
    let got = lines(&j);
    assert_eq!(got[0]["event"], "domains");
    assert_eq!(got[0]["domains"], json!(["cli"]));
    let domains = got.iter().filter(|l| l["event"] == "domains").count();
    assert_eq!(domains, 1, "{got:?}");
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

#[test]
fn crate_check_records_verdict() {
    let dir = manifest_dir("j-crate");
    let j = dir.path().join("journal.jsonl");
    let journal = Journal::at(&j, journal::MAX_BYTES);
    let today = days_from_date("2026-11-04").unwrap();
    let ok = Fake(200, fixture("crates-io/serde.json"));
    check_and_record("serde", &ok, today, dir.path(), &journal);
    check_and_record(
        "nope-x",
        &Fake(404, String::new()),
        today,
        dir.path(),
        &journal,
    );
    check_and_record(
        "../etc/passwd",
        &Fake(404, String::new()),
        today,
        dir.path(),
        &journal,
    );
    let got: Vec<(Value, Value)> = lines(&j)
        .into_iter()
        .map(|l| {
            assert_eq!(l["event"], "crate_check");
            (l["crate"].clone(), l["verdict"].clone())
        })
        .collect();
    assert_eq!(
        got,
        [
            (json!("serde"), json!("OK")),
            (json!("nope-x"), json!("NOT_FOUND"))
        ]
    );
}

#[test]
fn rotates_at_size_limit() {
    let dir = manifest_dir("j-rotate");
    let j = dir.path().join("journal.jsonl");
    let journal = Journal::at(&j, 300);
    for _ in 0..20 {
        journal.record(dir.path(), "edit_check_fail", json!({ "codes": ["E0308"] }));
    }
    let rotated = dir.path().join("journal.1.jsonl");
    assert!(rotated.exists());
    assert!(std::fs::metadata(&j).unwrap().len() <= 300 + 200);
    assert!(std::fs::metadata(&rotated).unwrap().len() >= 300);
    let total = lines(&j).len() + lines(&rotated).len();
    assert!(total < 20, "older rotated file is replaced");
    assert!(!lines(&j).is_empty());
}

#[test]
fn record_drops_disallowed_fields_and_values() {
    let dir = manifest_dir("j-allow");
    let j = dir.path().join("journal.jsonl");
    let journal = Journal::at(&j, journal::MAX_BYTES);
    journal.record(
        dir.path(),
        "gate_fail",
        json!({
            "gate": "G2-clippy",
            "codes": ["E0308", "/abs/path", "E03080", "error: E0308"],
            "lints": ["clippy::unwrap_used", "clippy::Bad", "unused_variables"],
            "message": "secret",
            "file": "/abs/path/src/lib.rs"
        }),
    );
    journal.record(dir.path(), "unknown_event", json!({}));
    journal.record(
        dir.path(),
        "manifest_block",
        json!({ "crate": "x/y", "reason": "new_dependency" }),
    );
    let got = lines(&j);
    assert_eq!(got.len(), 1);
    let obj = got[0].as_object().unwrap();
    let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["codes", "event", "gate", "lints", "project", "ts", "v"]
    );
    assert_eq!(got[0]["codes"], json!(["E0308"]));
    assert_eq!(got[0]["lints"], json!(["clippy::unwrap_used"]));
    assert_eq!(got[0]["v"], 1);
}

#[test]
fn rfc3339_formats_utc() {
    assert_eq!(journal::rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(journal::rfc3339(1_700_000_000), "2023-11-14T22:13:20Z");
    assert_eq!(journal::rfc3339(951_782_400), "2000-02-29T00:00:00Z");
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn entry(days_ago: u64, project: &str, event: &str, fields: Value) -> String {
    let mut v = fields;
    v["v"] = json!(1);
    v["ts"] = json!(journal::rfc3339(now() - days_ago * 86_400));
    v["project"] = json!(project);
    v["event"] = json!(event);
    format!("{v}\n")
}

#[test]
fn summary_counts_projects_since_and_order() {
    let dir = TempDir::new("j-summary");
    let j = dir.path().join("journal.jsonl");
    let mut text = String::new();
    // E0499: 3 events in 2 projects; E0308: 4 events in 1 project; clippy lint: 1 in 1; old E0382 outside --since.
    text += &entry(1, "aa", "edit_check_fail", json!({ "codes": ["E0499"] }));
    text += &entry(
        2,
        "bb",
        "gate_fail",
        json!({ "gate": "G1-check", "codes": ["E0499"], "lints": [] }),
    );
    text += &entry(
        3,
        "aa",
        "edit_check_fail",
        json!({ "codes": ["E0499", "E0308"] }),
    );
    for d in [1, 2, 4] {
        text += &entry(d, "cc", "edit_check_fail", json!({ "codes": ["E0308"] }));
    }
    text += &entry(40, "dd", "edit_check_fail", json!({ "codes": ["E0382"] }));
    text += "not json\n";
    write(&j, &text);
    // Rotated file is read too.
    write(
        &dir.path().join("journal.1.jsonl"),
        &entry(
            5,
            "ee",
            "crate_check",
            json!({ "crate": "serde", "verdict": "STALE" }),
        ),
    );

    let (code, out) = run(
        &["journal", "summary", "--json"],
        dir.path(),
        "",
        &Loc::Path(&j),
    );
    assert_eq!(code, 0, "{out}");
    let rows: Vec<Value> = serde_json::from_str(&out).unwrap();
    let key = |r: &Value| {
        (
            r["event"].as_str().unwrap().to_owned(),
            r["key"].as_str().unwrap().to_owned(),
            r["count"].as_u64().unwrap(),
            r["projects"].as_u64().unwrap(),
        )
    };
    let got: Vec<_> = rows.iter().map(key).collect();
    let s = |x: &str| x.to_owned();
    assert_eq!(
        got,
        [
            (s("edit_check_fail"), s("E0308"), 4, 2),
            (s("edit_check_fail"), s("E0499"), 2, 1),
            (s("crate_check"), s("serde:STALE"), 1, 1),
            (s("gate_fail"), s("E0499"), 1, 1),
            (s("gate_fail"), s("G1-check"), 1, 1),
        ]
    );
    assert!(rows[0]["first_seen"].as_str().unwrap() < rows[0]["last_seen"].as_str().unwrap());

    let (_, all) = run(
        &["journal", "summary", "--json", "--since", "60"],
        dir.path(),
        "",
        &Loc::Path(&j),
    );
    let rows: Vec<Value> = serde_json::from_str(&all).unwrap();
    assert!(rows.iter().any(|r| r["key"] == "E0382"));

    let (_, short) = run(
        &["journal", "summary", "--json", "--since", "2"],
        dir.path(),
        "",
        &Loc::Path(&j),
    );
    let rows: Vec<Value> = serde_json::from_str(&short).unwrap();
    assert!(rows.iter().all(|r| r["key"] != "serde:STALE"));

    let (_, md) = run(&["journal", "summary"], dir.path(), "", &Loc::Path(&j));
    assert!(md.starts_with("| event | key | count | projects | first seen | last seen |\n"));
    assert!(md.contains("| edit_check_fail | E0308 | 4 | 2 |"));
}

#[test]
fn hooks_json_wires_subagent_stop() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let hooks: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("hooks/hooks.json")).unwrap())
            .unwrap();
    let cmd = hooks["hooks"]["SubagentStop"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(cmd.starts_with("command -v forge-tools >/dev/null 2>&1 || exit 0;"));
    assert!(cmd.ends_with("forge-tools hook subagent-stop"));
}

#[test]
fn retro_command_and_readme() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let retro = std::fs::read_to_string(root.join("commands/retro.md")).unwrap();
    let fm = retro
        .strip_prefix("---\n")
        .and_then(|r| r.split_once("\n---\n"))
        .unwrap()
        .0;
    let doc = &yaml_rust2::YamlLoader::load_from_str(fm).unwrap()[0];
    assert!(!doc["description"].as_str().unwrap().is_empty());
    assert!(doc["allowed-tools"].as_str().is_some());
    for needle in [
        "forge-tools journal summary",
        "count ≥ 3",
        "≥ 2 projects",
        "scripts/forge-gate.sh",
        "forge-auto:retro",
    ] {
        assert!(retro.contains(needle), "retro.md lacks {needle}");
    }
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    let section = readme.split("## Self-improvement").nth(1).unwrap();
    for needle in [
        "never",
        "$CLAUDE_PLUGIN_DATA/journal.jsonl",
        "FORGE_JOURNAL=0",
        "/rust-forge:retro",
    ] {
        assert!(section.contains(needle), "README section lacks {needle}");
    }
}
