//! PRD 08 D-3: the domain-embedded eval scaffold is detected as the embedded domain with the pinned version.
#![expect(clippy::expect_used, clippy::panic, reason = "tests")]

mod common;

use std::path::Path;
use std::process::Command;

use common::{TempDir, run, stdout};

const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The version of `krate` named in the skill's `metadata.forge-verified`.
fn verified_version(krate: &str) -> String {
    let skill =
        std::fs::read_to_string(Path::new(REPO).join("skills/rust-domain-embedded/SKILL.md"))
            .expect("reading SKILL.md");
    let line = skill
        .lines()
        .find_map(|l| l.trim_start().strip_prefix("forge-verified:"))
        .expect("forge-verified line");
    line.split(',')
        .filter_map(|p| p.trim().split_once('='))
        .find(|(k, _)| *k == krate)
        .map(|(_, v)| v.to_owned())
        .unwrap_or_else(|| panic!("no {krate} pair in: {line}"))
}

#[test]
fn domain_embedded_scaffold_is_detected_as_embedded_with_verified_version() {
    let dir = TempDir::new("domain-embedded");
    let script = Path::new(REPO).join("evals/domain-embedded/scaffold.sh");
    let status = Command::new("bash")
        .arg(&script)
        .current_dir(dir.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .expect("running scaffold.sh");
    assert!(status.success(), "scaffold.sh failed: {status}");

    let out = run(&["domains"], dir.path(), "");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    let line = text
        .lines()
        .find(|l| l.split_whitespace().next() == Some("embedded"))
        .unwrap_or_else(|| panic!("no embedded domain in: {text}"));
    assert!(line.contains("skill=rust-domain-embedded"), "{line}");
    assert!(line.contains("crate=embassy-executor"), "{line}");
    let version = verified_version("embassy-executor");
    assert!(
        line.split_whitespace()
            .any(|w| w == format!("version={version}")),
        "expected version={version} in: {line}"
    );
}
