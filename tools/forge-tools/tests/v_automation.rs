//! v-automation: workflow behaviour from PRD 09 §6 that the A-5 checks in `workflows.rs` do not cover.
#![allow(clippy::unwrap_used, reason = "tests")]

use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

fn load(name: &str) -> (String, Yaml) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.github/workflows")
        .join(name);
    let text = std::fs::read_to_string(path).unwrap();
    let doc = YamlLoader::load_from_str(&text).unwrap().remove(0);
    (text, doc)
}

/// All `run` scripts of a job joined, plus its step `env` values.
fn job_text(job: &Yaml) -> String {
    let mut out = String::new();
    for step in job["steps"].as_vec().unwrap() {
        if let Some(r) = step["run"].as_str() {
            out.push_str(r);
            out.push('\n');
        }
        if let Some(env) = step["env"].as_hash() {
            for (k, v) in env {
                out.push_str(&format!(
                    "{}={}\n",
                    k.as_str().unwrap(),
                    v.as_str().unwrap_or("")
                ));
            }
        }
    }
    out
}

#[test]
fn ci_runs_gates_on_pull_requests_and_main() {
    let (_, doc) = load("ci.yml");
    assert!(!doc["on"]["pull_request"].is_badvalue());
    let branches = doc["on"]["push"]["branches"].as_vec().unwrap();
    assert!(branches.iter().any(|b| b.as_str() == Some("main")));
    let text = job_text(&doc["jobs"]["check"]);
    for cmd in [
        "cargo fmt --all -- --check",
        "cargo clippy --workspace --all-targets -- -D warnings",
        "cargo test --workspace",
    ] {
        assert!(text.contains(cmd), "ci.yml lacks {cmd}");
    }
}

#[test]
fn every_job_runs_on_ubuntu_latest() {
    for name in ["ci.yml", "forge-auto.yml", "drift.yml"] {
        let (_, doc) = load(name);
        for (job, body) in doc["jobs"].as_hash().unwrap() {
            assert_eq!(
                body["runs-on"].as_str(),
                Some("ubuntu-latest"),
                "{name}:{}",
                job.as_str().unwrap()
            );
        }
    }
}

#[test]
fn gate_jobs_install_linux_packages_and_pin_eval_model() {
    for name in ["forge-auto.yml", "drift.yml"] {
        let (_, doc) = load(name);
        let text = job_text(&doc["jobs"]["gate"]);
        for pkg in [
            "bubblewrap",
            "socat",
            "libwebkit2gtk-4.1-dev",
            "librsvg2-dev",
        ] {
            assert!(text.contains(pkg), "{name} gate lacks {pkg}");
        }
        assert!(
            text.contains("FORGE_EVAL_MODEL=${{ vars.FORGE_EVAL_MODEL || 'claude-opus-5-5' }}"),
            "{name}"
        );
    }
}

#[test]
fn triggers_match_prd() {
    let (_, doc) = load("forge-auto.yml");
    let types: Vec<&str> = doc["on"]["pull_request"]["types"]
        .as_vec()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect();
    assert_eq!(types, ["labeled", "synchronize"]);
    let (_, doc) = load("drift.yml");
    assert!(doc["on"]["schedule"][0]["cron"].as_str().is_some());
    assert!(!doc["on"]["workflow_dispatch"].is_badvalue());
}

#[test]
fn publish_squashes_with_forge_auto_subject_and_merge_window() {
    for name in ["forge-auto.yml", "drift.yml"] {
        let (_, doc) = load(name);
        let text = job_text(&doc["jobs"]["publish"]);
        assert!(text.contains("--squash"), "{name}");
        assert!(text.contains("--subject \"[forge-auto]"), "{name}");
        assert!(text.contains("--body-file"), "{name}");
        assert!(
            text.contains("24 hours ago") && text.contains("--state merged"),
            "{name}"
        );
        assert!(text.contains("--add-label needs-review"), "{name}");
    }
}

#[test]
fn forge_auto_gate_requires_same_repository_and_a_forge_auto_label() {
    let (_, doc) = load("forge-auto.yml");
    let condition: Vec<&str> = doc["jobs"]["gate"]["if"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .collect();
    assert_eq!(
        condition.join(" "),
        "github.event.pull_request.head.repo.full_name == github.event.pull_request.base.repo.full_name && \
         (contains(github.event.pull_request.labels.*.name, 'forge-auto:retro') || \
         contains(github.event.pull_request.labels.*.name, 'forge-auto:drift'))"
    );
}

#[test]
fn drift_claude_step_has_a_timeout() {
    let (_, doc) = load("drift.yml");
    let claude: Vec<&Yaml> = doc["jobs"]["change"]["steps"]
        .as_vec()
        .unwrap()
        .iter()
        .filter(|s| s["run"].as_str().is_some_and(|r| r.contains("claude -p")))
        .collect();
    assert_eq!(claude.len(), 1);
    assert!(claude[0]["timeout-minutes"].as_i64().is_some_and(|m| m > 0));
}

#[test]
fn drift_runs_once_a_week() {
    let (_, doc) = load("drift.yml");
    let schedule = doc["on"]["schedule"].as_vec().unwrap();
    assert_eq!(schedule.len(), 1);
    // minute hour day-of-month month day-of-week: one fixed time on one weekday.
    let cron: Vec<&str> = schedule[0]["cron"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .collect();
    assert_eq!(cron.len(), 5, "{cron:?}");
    assert!(cron[0].parse::<u8>().is_ok_and(|m| m < 60), "{cron:?}");
    assert!(cron[1].parse::<u8>().is_ok_and(|h| h < 24), "{cron:?}");
    assert_eq!(cron[2..4], ["*", "*"], "{cron:?}");
    assert!(cron[4].parse::<u8>().is_ok_and(|d| d <= 7), "{cron:?}");
}
