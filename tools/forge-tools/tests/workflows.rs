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

/// Whether the token of `job` can write: its own `permissions`, else the workflow's. No block at all means the
/// repository default, which may be read-write, so it counts as write.
fn can_write(doc: &Yaml, job: &Yaml) -> bool {
    let perms = if job["permissions"].is_badvalue() {
        &doc["permissions"]
    } else {
        &job["permissions"]
    };
    match perms {
        Yaml::Hash(h) => h.values().any(|v| v.as_str() == Some("write")),
        Yaml::String(s) => s != "read-all",
        _ => true,
    }
}

/// The `run` scripts of a job's steps, in order.
fn runs(job: &Yaml) -> Vec<&str> {
    job["steps"]
        .as_vec()
        .unwrap()
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect()
}

/// Index of the first step whose `run` contains `needle`.
fn step_index(job: &Yaml, needle: &str) -> usize {
    job["steps"]
        .as_vec()
        .unwrap()
        .iter()
        .position(|s| s["run"].as_str().is_some_and(|r| r.contains(needle)))
        .unwrap()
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
    let publish = &doc["jobs"]["publish"];
    let needs: Vec<&str> = publish["needs"]
        .as_vec()
        .unwrap()
        .iter()
        .filter_map(Yaml::as_str)
        .collect();
    assert!(needs.contains(&"gate"), "{needs:?}");
    assert_eq!(
        publish["if"].as_str(),
        Some("needs.gate.outputs.code == '0'")
    );
    assert!(runs(publish).concat().contains("sha256sum --check"));
}

/// A job that runs the gate, cargo, the eval wrapper or the agent executes code an automatic change can reach, so
/// its token must be read-only.
#[test]
fn jobs_that_run_change_code_cannot_write() {
    let mut judged = Vec::new();
    for (name, _, doc) in workflows() {
        for (job_name, job) in doc["jobs"].as_hash().unwrap() {
            let run = runs(job).concat();
            if [
                "forge-gate.sh",
                "cargo ",
                "scaffold",
                "plugin-eval",
                "claude -p",
            ]
            .iter()
            .any(|n| run.contains(n))
            {
                assert!(!can_write(&doc, job), "{name}: {job_name:?}");
                judged.push(format!("{name}:{}", job_name.as_str().unwrap()));
            }
        }
    }
    assert_eq!(
        judged,
        [
            "ci.yml:check",
            "forge-auto.yml:gate",
            "drift.yml:change",
            "drift.yml:gate"
        ]
    );
}

/// A job whose token can write runs neither cargo nor anything from the repository: git, gh and the two actions
/// that fetch its inputs.
#[test]
fn jobs_that_can_write_run_no_repository_code() {
    let mut writers = Vec::new();
    for (name, _, doc) in workflows() {
        for (job_name, job) in doc["jobs"].as_hash().unwrap() {
            if !can_write(&doc, job) {
                continue;
            }
            writers.push(format!("{name}:{}", job_name.as_str().unwrap()));
            let run = runs(job).concat();
            for needle in [
                "cargo",
                "scripts/",
                ".sh",
                "forge-tools",
                "plugin-eval",
                "claude",
                "npm ",
                "bash ",
                "./",
            ] {
                assert!(!run.contains(needle), "{name}: {job_name:?} runs {needle}");
            }
            for step in job["steps"].as_vec().unwrap() {
                if let Some(uses) = step["uses"].as_str() {
                    assert!(
                        uses.starts_with("actions/checkout@")
                            || uses.starts_with("actions/download-artifact@"),
                        "{name}: {job_name:?} uses {uses}"
                    );
                }
            }
        }
    }
    assert_eq!(writers, ["forge-auto.yml:publish", "drift.yml:publish"]);
}

/// The publish job of forge-auto.yml never checks out the pull request.
#[test]
fn forge_auto_publish_has_no_checkout() {
    let doc = workflows().remove(1).2;
    let publish = &doc["jobs"]["publish"];
    for step in publish["steps"].as_vec().unwrap() {
        assert!(
            !step["uses"]
                .as_str()
                .is_some_and(|u| u.starts_with("actions/checkout@"))
        );
    }
    let run = runs(publish).concat();
    assert!(run.contains("--match-head-commit \"$HEAD_SHA\""), "{run}");
    assert!(
        publish["steps"].as_vec().unwrap().iter().any(|s| {
            s["env"]["HEAD_SHA"].as_str() == Some("${{ needs.gate.outputs.head_sha }}")
        })
    );
}

/// Nothing of a change is built or run before the base policy judged it.
#[test]
fn base_tools_and_policy_come_before_change_code() {
    let all = workflows();
    // drift.yml: the policy binary and the hooks' forge-tools are built from main before the patch is applied,
    // and the base policy runs before the gate.
    let gate = &all[2].2["jobs"]["gate"];
    let apply = step_index(gate, "git apply");
    assert!(step_index(gate, "cargo build --release --locked") < apply);
    assert!(step_index(gate, "cargo install --path tools/forge-tools") < apply);
    let policy = step_index(gate, "automerge-check");
    assert!(apply < policy && policy < step_index(gate, "forge-gate.sh"));
    // forge-auto.yml: the base policy runs before head's forge-tools is built.
    let gate = &all[1].2["jobs"]["gate"];
    let policy = step_index(gate, "automerge-check");
    assert!(policy < step_index(gate, "cargo install --path head/tools/forge-tools"));
    assert!(policy < step_index(gate, "forge-gate.sh"));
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
