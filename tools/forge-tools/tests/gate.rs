//! `scripts/forge-gate.sh` on temporary git repositories with stub `claude`, `cargo` and `rustc` first on PATH.
#![allow(clippy::unwrap_used, reason = "tests")]
mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{TempDir, write};

const STUB_CLAUDE: &str = r#"#!/usr/bin/env bash
# Canned `claude plugin eval`: score and exit code per "<side> <case>" from $STUB_SCORES (default 0.9, exit 0).
name=""; json=""; out=""; runs=default
while [ $# -gt 0 ]; do
  case $1 in
    --case) name=$2; shift ;;
    --runs) runs=$2; shift ;;
    --json) json=$2; shift ;;
    --output-dir) out=$2; shift ;;
  esac
  shift
done
side=head
case $out in */target/forge/gate/*) side=base ;; esac
echo "$side $name" >> "$STUB_LOG"
echo "$side $name $runs" >> "$STUB_LOG.runs"
score=0.9; code=0
line=$(grep "^$side $name " "$STUB_SCORES" 2>/dev/null | head -1)
if [ -n "$line" ]; then set -- $line; score=$3; code=${4:-0}; fi
# Same shape as a real aggregate-result.json (schemaVersion 1), reduced to the fields a reader may use.
printf '{"schemaVersion": 1, "costUsd": 0.1, "partial": false, "cases": [{"name": "%s", "aggregates": {"score": %s}}], "aggregates": {"casesTotal": 1, "overallScore": %s}}\n' "$name" "$score" "$score" > "$json"
exit $code
"#;

const STUB_OK: &str =
    "#!/usr/bin/env bash\nif [ \"$1\" = \"--print\" ]; then echo /nonexistent; fi\nexit 0\n";

/// `cargo` that fails the subcommand named in the file `$STUB_LOG.cargo-fail`, when that file exists.
const STUB_CARGO: &str = "#!/usr/bin/env bash\nif [ \"$1\" = \"$(cat \"$STUB_LOG.cargo-fail\" 2>/dev/null)\" ]; then exit 1; fi\nexit 0\n";

const STUB_PATH_FORGE_TOOLS: &str = "#!/usr/bin/env bash\necho used >> \"$STUB_LOG.path-forge-tools\"\necho 'VIOLATION: stub'\nexit 1\n";

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

fn exe(path: &Path, text: &str) {
    write(path, text);
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

struct Fixture {
    tmp: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let tmp = TempDir::new("gate");
        let repo_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let p = tmp.path().join("repo");
        std::fs::create_dir_all(&p).unwrap();
        git(&p, &["init", "-q", "-b", "main"]);
        for s in ["forge-gate.sh", "plugin-eval.sh"] {
            exe(
                &p.join("scripts").join(s),
                &std::fs::read_to_string(repo_src.join("scripts").join(s)).unwrap(),
            );
        }
        write(&p.join(".gitignore"), "target/\n");
        write(
            &p.join("skills/rust-domain-web/SKILL.md"),
            "---\nname: rust-domain-web\nmetadata:\n  forge-verified: axum=0.8.9\n---\n\nUse axum 0.8.9.\n",
        );
        write(
            &p.join("skills/rust-forge/SKILL.md"),
            "---\nname: rust-forge\n---\nLoop.\n",
        );
        write(
            &p.join("agents/implementer.md"),
            "---\nname: implementer\nmodel: sonnet\n---\nImplement.\n",
        );
        for c in [
            "domain-web",
            "domain-cli",
            "core-borrow-fix",
            "core-new-dependency",
            "trigger-rust-positive-1",
            "trigger-rust-negative-1",
        ] {
            write(&p.join("evals").join(c).join("prompt.md"), "Do it.\n");
        }
        write(&p.join("evals/domain-web/scaffold.sh"), "axum 0.8.9\n");
        commit(&p);
        git(&p, &["tag", "base"]);

        let stubs = tmp.path().join("stubs");
        exe(&stubs.join("claude"), STUB_CLAUDE);
        exe(&stubs.join("cargo"), STUB_CARGO);
        exe(&stubs.join("rustc"), STUB_OK);
        exe(&stubs.join("forge-tools"), STUB_PATH_FORGE_TOOLS);
        write(&tmp.path().join("scores"), "");
        Self { tmp }
    }

    fn repo(&self) -> PathBuf {
        self.tmp.path().join("repo")
    }

    fn scores(&self, text: &str) {
        write(&self.tmp.path().join("scores"), text);
    }

    fn log(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_to_string(self.tmp.path().join("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        v.sort();
        v
    }

    fn runs_log(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_to_string(self.tmp.path().join("log.runs"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        v.sort();
        v
    }

    fn path_forge_tools_used(&self) -> bool {
        self.tmp.path().join("log.path-forge-tools").exists()
    }

    fn gate(&self, kind: &str, policy_bin: bool) -> (i32, String) {
        let p = self.repo();
        commit(&p);
        let path = format!(
            "{}:{}",
            self.tmp.path().join("stubs").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut cmd = Command::new("bash");
        cmd.arg(p.join("scripts/forge-gate.sh"))
            .args(["base", "HEAD", kind])
            .current_dir(&p)
            .env("PATH", path)
            .env("STUB_LOG", self.tmp.path().join("log"))
            .env("STUB_SCORES", self.tmp.path().join("scores"))
            .env_remove("FORGE_EVAL_THRESHOLD")
            .env_remove("FORGE_GATE_TOLERANCE")
            .env_remove("FORGE_POLICY_BIN");
        if policy_bin {
            cmd.env("FORGE_POLICY_BIN", env!("CARGO_BIN_EXE_forge-tools"));
        }
        let o = cmd.output().unwrap();
        (
            o.status.code().unwrap_or(-1),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        )
    }

    fn drift_change(&self) {
        let p = self.repo();
        write(
            &p.join("skills/rust-domain-web/SKILL.md"),
            "---\nname: rust-domain-web\nmetadata:\n  forge-verified: axum=0.9.0\n---\n\nUse axum 0.9.0.\n",
        );
        write(&p.join("evals/domain-web/scaffold.sh"), "axum 0.9.0\n");
    }

    fn retro_agents_change(&self) {
        let p = self.repo();
        write(&p.join("evals/core-gap/prompt.md"), "New gap.\n");
        write(
            &p.join("agents/implementer.md"),
            "---\nname: implementer\nmodel: sonnet\n---\nImplement carefully.\n",
        );
    }

    fn retro_forge_skill_change(&self) {
        let p = self.repo();
        write(&p.join("evals/core-gap/prompt.md"), "New gap.\n");
        write(
            &p.join("skills/rust-forge/SKILL.md"),
            "---\nname: rust-forge\n---\nLoop carefully.\n",
        );
    }

    /// Make the stub `cargo` fail the given subcommand (`fmt`, `clippy` or `test`).
    fn cargo_fails(&self, subcommand: &str) {
        write(&self.tmp.path().join("log.cargo-fail"), subcommand);
    }
}

fn commit(p: &Path) {
    git(p, &["add", "-A"]);
    git(p, &["commit", "-q", "--allow-empty", "-m", "c"]);
}

fn lines(v: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = v.iter().map(|s| (*s).to_owned()).collect();
    v.sort();
    v
}

#[test]
fn happy_path_and_web_selection() {
    let f = Fixture::new();
    f.drift_change();
    let (code, out) = f.gate("drift", true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        f.log(),
        lines(&[
            "base domain-web",
            "head domain-web",
            "base trigger-rust-negative-1",
            "head trigger-rust-negative-1",
            "base trigger-rust-positive-1",
            "head trigger-rust-positive-1",
        ])
    );
    let summary = std::fs::read_to_string(f.repo().join("target/forge/gate/summary.md")).unwrap();
    assert!(summary.contains("| domain-web | 0.9 | 0.9 |"), "{summary}");
    assert!(summary.contains("Total eval cost: $0.60"), "{summary}");
    assert!(summary.contains("eligible"));
}

#[test]
fn trigger_cases_run_five_times_others_default() {
    let f = Fixture::new();
    f.drift_change();
    let (code, out) = f.gate("drift", true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        f.runs_log(),
        lines(&[
            "base domain-web default",
            "head domain-web default",
            "base trigger-rust-negative-1 5",
            "head trigger-rust-negative-1 5",
            "base trigger-rust-positive-1 5",
            "head trigger-rust-positive-1 5",
        ])
    );
}

#[test]
fn agents_change_selects_core_cases_only() {
    let f = Fixture::new();
    f.retro_agents_change();
    f.scores("base core-gap 0.2\n");
    let (code, out) = f.gate("retro", true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        f.log(),
        lines(&[
            "base core-gap",
            "head core-gap",
            "base core-borrow-fix",
            "head core-borrow-fix",
            "base core-new-dependency",
            "head core-new-dependency",
        ])
    );
}

#[test]
fn forge_skill_change_selects_core_and_trigger_cases() {
    let f = Fixture::new();
    f.retro_forge_skill_change();
    f.scores("base core-gap 0.2\n");
    let (code, out) = f.gate("retro", true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        f.log(),
        lines(&[
            "base core-gap",
            "head core-gap",
            "base core-borrow-fix",
            "head core-borrow-fix",
            "base core-new-dependency",
            "head core-new-dependency",
            "base trigger-rust-negative-1",
            "head trigger-rust-negative-1",
            "base trigger-rust-positive-1",
            "head trigger-rust-positive-1",
        ])
    );
}

#[test]
fn failed_cargo_gate_stops_before_eval() {
    for subcommand in ["fmt", "clippy", "test"] {
        let f = Fixture::new();
        f.drift_change();
        f.cargo_fails(subcommand);
        let (code, out) = f.gate("drift", true);
        assert_eq!(code, 1, "{subcommand}: {out}");
        assert!(
            out.contains(&format!("not eligible: cargo {subcommand} ")),
            "{subcommand}: {out}"
        );
        assert!(f.log().is_empty(), "{subcommand}: {:?}", f.log());
    }
}

#[test]
fn new_retro_case_passing_on_base_fails() {
    let f = Fixture::new();
    f.retro_agents_change();
    f.scores("base core-gap 0.9\n");
    let (code, out) = f.gate("retro", true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("already passes on base"), "{out}");
}

#[test]
fn head_below_threshold_fails() {
    let f = Fixture::new();
    f.drift_change();
    f.scores("head domain-web 0.5\n");
    let (code, out) = f.gate("drift", true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("below 0.8"), "{out}");
}

#[test]
fn head_mean_below_base_minus_tolerance_fails() {
    let f = Fixture::new();
    f.drift_change();
    f.scores(
        "base domain-web 1.0\nbase trigger-rust-negative-1 1.0\nbase trigger-rust-positive-1 1.0\n\
         head domain-web 0.85\nhead trigger-rust-negative-1 0.85\nhead trigger-rust-positive-1 0.85\n",
    );
    let (code, out) = f.gate("drift", true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("minus tolerance"), "{out}");
}

#[test]
fn eval_exit_2_fails_gate() {
    let f = Fixture::new();
    f.drift_change();
    f.scores("head domain-web 0.9 2\n");
    let (code, out) = f.gate("drift", true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("exited 2"), "{out}");
}

#[test]
fn policy_violation_stops_before_eval() {
    let f = Fixture::new();
    f.drift_change();
    write(&f.repo().join("scripts/extra.sh"), "#!/bin/sh\n");
    let (code, out) = f.gate("drift", true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("VIOLATION: paths"), "{out}");
    assert!(f.log().is_empty());
}

#[test]
fn policy_bin_is_used_instead_of_path() {
    let f = Fixture::new();
    f.drift_change();
    let (code, out) = f.gate("drift", true);
    assert_eq!(code, 0, "{out}");
    assert!(!f.path_forge_tools_used());

    let f = Fixture::new();
    f.drift_change();
    let (code, out) = f.gate("drift", false);
    assert_eq!(code, 1, "{out}");
    assert!(f.path_forge_tools_used());
}
