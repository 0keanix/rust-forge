//! Static checks of `.github/workflows/*.yml`.
#![allow(clippy::unwrap_used, reason = "tests")]

use std::path::{Path, PathBuf};
use std::process::Command;

use yaml_rust2::{Yaml, YamlLoader};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows")
}

fn workflows() -> Vec<(String, String, Yaml)> {
    ["ci.yml", "forge-auto.yml", "drift.yml"]
        .iter()
        .map(|n| {
            let text = std::fs::read_to_string(dir().join(n)).unwrap();
            let doc = YamlLoader::load_from_str(&text).unwrap().remove(0);
            ((*n).to_owned(), text, doc)
        })
        .collect()
}

fn env_has_secret(env: &Yaml) -> bool {
    env.as_hash().is_some_and(|h| {
        h.values()
            .any(|v| v.as_str().is_some_and(|s| s.contains("secrets.")))
    })
}

#[test]
fn workflows_parse_and_pin_actions() {
    for (name, text, doc) in workflows() {
        assert!(doc["jobs"].as_hash().is_some(), "{name}");
        for line in text.lines() {
            let Some(rest) = line.trim().trim_start_matches("- ").strip_prefix("uses:") else {
                continue;
            };
            let sha = rest.trim().split('@').nth(1).unwrap_or("");
            let sha = sha.split_whitespace().next().unwrap_or("");
            assert!(
                sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit()),
                "{name}: {line}"
            );
        }
        assert!(!text.contains("claude-code@latest"), "{name}");
    }
}

#[test]
fn secrets_only_in_step_env() {
    for (name, _, doc) in workflows() {
        assert!(!env_has_secret(&doc["env"]), "{name}: workflow env");
        for (job_name, job) in doc["jobs"].as_hash().unwrap() {
            assert!(!env_has_secret(&job["env"]), "{name}: {job_name:?} env");
        }
    }
}

#[test]
fn every_merge_matches_head_commit() {
    for (name, text, _) in workflows() {
        let merges: Vec<&str> = text.split("gh pr merge").skip(1).collect();
        for m in merges {
            let cmd: String = m
                .split('\n')
                .scan(true, |cont, l| {
                    if !*cont {
                        return None;
                    }
                    *cont = l.trim_end().ends_with('\\');
                    Some(l.to_owned())
                })
                .collect();
            assert!(cmd.contains("--match-head-commit"), "{name}: {cmd}");
        }
    }
}

#[test]
fn forge_auto_checks_repository_and_automerge() {
    let text = std::fs::read_to_string(dir().join("forge-auto.yml")).unwrap();
    assert!(text.contains(
        "github.event.pull_request.head.repo.full_name == github.event.pull_request.base.repo.full_name"
    ));
    assert!(text.contains("vars.FORGE_AUTOMERGE"));
    assert!(text.contains("FORGE_POLICY_BIN"));
    assert!(text.contains("gh pr merge"));
    // The gate script is the base revision's, never the one the pull request brings.
    assert!(text.contains(" ../base/scripts/forge-gate.sh "));
    assert!(!text.contains(" scripts/forge-gate.sh "));
}

#[test]
fn checkouts_never_persist_credentials() {
    let mut checkouts = 0;
    for (name, _, doc) in workflows() {
        for (job_name, job) in doc["jobs"].as_hash().unwrap() {
            for step in job["steps"].as_vec().unwrap() {
                if !step["uses"]
                    .as_str()
                    .is_some_and(|u| u.starts_with("actions/checkout@"))
                {
                    continue;
                }
                checkouts += 1;
                assert_eq!(
                    step["with"]["persist-credentials"].as_bool(),
                    Some(false),
                    "{name}: {job_name:?}"
                );
            }
        }
    }
    assert!(checkouts >= 5, "{checkouts}");
}

#[test]
fn gate_script_is_executable() {
    use std::os::unix::fs::PermissionsExt;
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/forge-gate.sh");
    let mode = std::fs::metadata(script).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111, "{mode:o}");
}

#[test]
fn drift_jobs_are_split() {
    let doc = workflows().remove(2).2;
    let change = &doc["jobs"]["change"];
    let gate = &doc["jobs"]["gate"];
    assert!(!change.is_badvalue() && !gate.is_badvalue());
    let perms = change["permissions"].as_hash().unwrap();
    for v in perms.values() {
        assert_ne!(v.as_str(), Some("write"));
    }
    assert_eq!(gate["needs"].as_str(), Some("change"));
}

#[test]
fn actionlint_passes_when_installed() {
    let files: Vec<PathBuf> = ["ci.yml", "forge-auto.yml", "drift.yml"]
        .iter()
        .map(|n| dir().join(n))
        .collect();
    match Command::new("actionlint").args(&files).output() {
        Ok(o) => assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout)),
        Err(_) => println!("SKIPPED: actionlint not installed"),
    }
}
