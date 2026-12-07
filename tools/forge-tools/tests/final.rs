//! PRD 99: whole-plugin checks (F-1, F-2, F-3 and the skill set as a whole).
#![expect(clippy::unwrap_used, clippy::panic, reason = "tests")]

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{TempDir, run, stdout};
use forge_tools::domains::MAPPING;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn dir_names(rel: &str) -> BTreeSet<String> {
    std::fs::read_dir(repo().join(rel))
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

fn domains() -> Vec<&'static str> {
    MAPPING.iter().map(|(d, _)| *d).collect()
}

fn description(skill: &str) -> String {
    read(&format!("skills/{skill}/SKILL.md"))
        .lines()
        .find_map(|l| l.strip_prefix("description: ").map(str::to_owned))
        .unwrap_or_else(|| panic!("{skill} has no description"))
}

/// The body of the README section `## <title>`, up to the next `## `.
fn readme_section(title: &str) -> String {
    let readme = read("README.md");
    let start = readme
        .find(&format!("\n## {title}\n"))
        .unwrap_or_else(|| panic!("README has no {title} section"));
    let rest = &readme[start + title.len() + 5..];
    rest[..rest.find("\n## ").unwrap_or(rest.len())].to_owned()
}

/// F-1: one `skills/rust-domain-<d>` per domain of the mapping, and no other domain skill.
#[test]
fn f1_one_domain_skill_per_mapped_domain() {
    assert_eq!(
        domains(),
        [
            "cli",
            "game",
            "web",
            "desktop",
            "wasm",
            "ffi-mobile",
            "ml",
            "embedded"
        ]
    );
    let expected: BTreeSet<String> = domains()
        .iter()
        .map(|d| format!("rust-domain-{d}"))
        .collect();
    let actual: BTreeSet<String> = dir_names("skills")
        .into_iter()
        .filter(|n| n.starts_with("rust-domain-"))
        .collect();
    assert_eq!(actual, expected);
    for skill in &expected {
        assert!(
            repo().join("skills").join(skill).join("SKILL.md").is_file(),
            "{skill} has no SKILL.md"
        );
        let name = read(&format!("skills/{skill}/SKILL.md"))
            .lines()
            .find_map(|l| l.strip_prefix("name: ").map(str::to_owned));
        assert_eq!(name.as_deref(), Some(skill.as_str()));
    }
}

/// F-2: 2 core cases, at least 5 trigger cases, and one `domain-<d>` case per domain whose scaffold is detected as `d`.
#[test]
fn f2_eval_cases_cover_core_triggers_and_every_domain() {
    let cases = dir_names("evals");
    let core: Vec<_> = cases.iter().filter(|c| c.starts_with("core-")).collect();
    assert_eq!(core.len(), 2, "{core:?}");
    let triggers = cases.iter().filter(|c| c.starts_with("trigger-")).count();
    assert!(triggers >= 5, "{triggers} trigger cases");
    let domain_cases: BTreeSet<String> = cases
        .iter()
        .filter(|c| c.starts_with("domain-"))
        .cloned()
        .collect();
    let expected: BTreeSet<String> = domains().iter().map(|d| format!("domain-{d}")).collect();
    assert_eq!(domain_cases, expected);

    for d in domains() {
        let dir = TempDir::new(&format!("final-scaffold-{d}"));
        let script = repo().join(format!("evals/domain-{d}/scaffold.sh"));
        let status = Command::new("bash")
            .arg(&script)
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success(), "domain-{d} scaffold failed");
        let out = run(&["domains"], dir.path(), "");
        assert_eq!(out.status.code(), Some(0), "domain-{d}");
        let detected: Vec<String> = stdout(&out)
            .lines()
            .filter_map(|l| l.split(' ').next().map(str::to_owned))
            .collect();
        assert_eq!(
            detected,
            [d],
            "domain-{d} scaffold is detected as {detected:?}"
        );
    }
}

/// F-3: README "Domains" lists exactly the 8 domain skills; README "Evals" has a table row for every case.
#[test]
fn f3_readme_lists_domain_skills_and_every_eval_case() {
    let section = readme_section("Domains");
    let listed: BTreeSet<String> = section
        .lines()
        .filter_map(|l| l.strip_prefix("- `rust-domain-"))
        .filter_map(|l| l.split('`').next())
        .map(|d| format!("rust-domain-{d}"))
        .collect();
    let expected: BTreeSet<String> = domains()
        .iter()
        .map(|d| format!("rust-domain-{d}"))
        .collect();
    assert_eq!(listed, expected);
    let mentioned: BTreeSet<&str> = section
        .match_indices("rust-domain-")
        .map(|(i, _)| {
            let rest = &section[i..];
            &rest[..rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .unwrap_or(rest.len())]
        })
        .filter(|s| *s != "rust-domain-")
        .collect();
    for m in mentioned {
        assert!(expected.contains(m), "README Domains names unknown {m}");
    }

    let evals = readme_section("Evals");
    let rows: BTreeSet<String> = evals
        .lines()
        .filter_map(|l| l.strip_prefix("| `"))
        .filter_map(|l| l.split('`').next())
        .map(str::to_owned)
        .collect();
    let cases = dir_names("evals")
        .into_iter()
        .filter(|c| repo().join("evals").join(c).join("prompt.md").is_file());
    for case in cases {
        assert!(rows.contains(&case), "README Evals has no row for {case}");
    }
}

/// Step 6: the core skill finds domain skills through `forge-tools domains` and lists none by name.
#[test]
fn core_skill_points_to_domains_without_listing_them() {
    let core = read("skills/rust-forge/SKILL.md");
    assert!(core.contains("forge-tools domains"));
    for d in domains() {
        assert!(
            !core.contains(&format!("rust-domain-{d}")),
            "core skill lists rust-domain-{d}"
        );
    }
}

/// Step 6: each domain skill's description names only its own key crates, so two domain skills do not claim the same
/// request; each points to the core skill it complements.
#[test]
fn domain_descriptions_do_not_claim_other_domains() {
    for (d, keys) in MAPPING {
        let desc = description(&format!("rust-domain-{d}"));
        assert!(
            keys.iter().any(|k| desc.contains(k)),
            "rust-domain-{d} names none of {keys:?}"
        );
        assert!(desc.contains("rust-forge"), "rust-domain-{d}");
        for (other, other_keys) in MAPPING.iter().filter(|(o, _)| o != d) {
            for k in *other_keys {
                let hit = desc.match_indices(k).any(|(i, _)| {
                    let before = desc[..i].chars().next_back();
                    let after = desc[i + k.len()..].chars().next();
                    let word = |c: Option<char>| {
                        c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    };
                    !word(before) && !word(after)
                });
                assert!(
                    !hit,
                    "rust-domain-{d} description names {k}, the key crate of {other}"
                );
            }
        }
    }
}
