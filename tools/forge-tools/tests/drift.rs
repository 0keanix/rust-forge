#![allow(clippy::unwrap_used, reason = "tests")]
mod common;

use std::collections::HashMap;

use common::{TempDir, write};
use forge_tools::crate_check::{HttpClient, HttpResponse};
use forge_tools::drift::{Class, classify, run};

/// Recorded crates.io responses keyed by crate name; a missing key is a network failure.
struct Recorded(HashMap<&'static str, (u16, String)>);

impl HttpClient for Recorded {
    fn get(&self, url: &str) -> Result<HttpResponse, String> {
        let name = url
            .strip_prefix("https://crates.io/api/v1/crates/")
            .unwrap();
        self.0
            .get(name)
            .map(|(status, body)| HttpResponse {
                status: *status,
                body: body.clone(),
            })
            .ok_or_else(|| "connection refused".to_owned())
    }
}

fn body(v: &str) -> (u16, String) {
    (
        200,
        format!("{{\"crate\":{{\"max_stable_version\":\"{v}\"}}}}"),
    )
}

fn skill(root: &std::path::Path, name: &str, verified: &str) {
    write(
        &root.join("skills").join(name).join("SKILL.md"),
        &format!(
            "---\nname: {name}\ndescription: x\nmetadata:\n  forge-verified: {verified}\n---\n\n# {name}\n"
        ),
    );
}

#[test]
fn classifies_zero_x_and_one_x() {
    assert_eq!(classify("0.8.9", "0.8.9"), Class::Current);
    assert_eq!(classify("0.8.9", "0.8.12"), Class::Compatible);
    assert_eq!(classify("0.8.9", "0.9.0"), Class::Breaking);
    assert_eq!(classify("4.6.7", "4.6.7"), Class::Current);
    assert_eq!(classify("4.6.7", "4.9.0"), Class::Compatible);
    assert_eq!(classify("4.6.7", "5.0.0"), Class::Breaking);
    assert_eq!(classify("1.2.0", "1.1.0"), Class::Current);
}

fn repo() -> TempDir {
    let t = TempDir::new("drift");
    skill(
        t.path(),
        "rust-domain-web",
        "axum=0.8.9,tower=0.5.3,sqlx=0.9.1",
    );
    skill(
        t.path(),
        "rust-domain-cli",
        "clap=4.6.7,anyhow=1.0.0,gone-crate=1.0.0",
    );
    t
}

fn client() -> Recorded {
    Recorded(HashMap::from([
        ("axum", body("0.9.0")),
        ("tower", body("0.5.3")),
        ("sqlx", body("0.9.4")),
        ("clap", body("5.0.1")),
        ("anyhow", body("1.0.100")),
        ("gone-crate", (404, "{\"errors\":[]}".to_owned())),
    ]))
}

#[test]
fn lines_and_breaking_exit() {
    let t = repo();
    let r = run(t.path(), &client(), false, None).unwrap();
    assert_eq!(r.exit_code, 4);
    for line in [
        "rust-domain-web axum 0.8.9 -> 0.9.0 BREAKING\n",
        "rust-domain-web tower 0.5.3 -> 0.5.3 CURRENT\n",
        "rust-domain-web sqlx 0.9.1 -> 0.9.4 COMPATIBLE\n",
        "rust-domain-cli clap 4.6.7 -> 5.0.1 BREAKING\n",
        "rust-domain-cli anyhow 1.0.0 -> 1.0.100 COMPATIBLE\n",
        "rust-domain-cli gone-crate 1.0.0 -> none UNKNOWN\n",
    ] {
        assert!(r.text.contains(line), "{line} in {}", r.text);
    }
}

#[test]
fn not_found_alone_is_not_exit_3() {
    let t = TempDir::new("drift-nf");
    skill(t.path(), "rust-domain-cli", "gone-crate=1.0.0,tower=0.5.3");
    let r = run(t.path(), &client(), false, None).unwrap();
    assert_eq!(r.findings[0].class, Class::Unknown);
    assert_eq!(r.exit_code, 0);
}

#[test]
fn network_failure_exits_3() {
    let t = TempDir::new("drift-net");
    skill(t.path(), "rust-domain-ml", "candle-core=0.11.1");
    let r = run(t.path(), &client(), false, None).unwrap();
    assert_eq!(r.exit_code, 3);
    assert!(
        r.text
            .contains("rust-domain-ml candle-core 0.11.1 -> none UNKNOWN")
    );
}

#[test]
fn breaking_outranks_network_failure() {
    let t = TempDir::new("drift-mixed");
    // `axum` is BREAKING in the recorded responses; `candle-core` has none, which is a network failure.
    skill(t.path(), "rust-domain-web", "axum=0.8.9");
    skill(t.path(), "rust-domain-ml", "candle-core=0.11.1");
    let r = run(t.path(), &client(), false, None).unwrap();
    assert_eq!(r.exit_code, 4, "{}", r.text);
    assert!(
        r.text
            .contains("rust-domain-web axum 0.8.9 -> 0.9.0 BREAKING")
    );
    assert!(
        r.text
            .contains("rust-domain-ml candle-core 0.11.1 -> none UNKNOWN")
    );
}

#[test]
fn json_output() {
    let t = repo();
    let r = run(t.path(), &client(), true, None).unwrap();
    let v: serde_json::Value = serde_json::from_str(&r.text).unwrap();
    let arr = v.as_array().unwrap();
    assert_eq!(arr.len(), 6);
    assert!(arr.iter().any(|x| x["crate"] == "axum"
        && x["class"] == "BREAKING"
        && x["verified"] == "0.8.9"
        && x["newest"] == "0.9.0"
        && x["skill"] == "rust-domain-web"));
}

#[test]
fn write_prd_fills_template() {
    let t = repo();
    let out = t.path().join("out");
    let r = run(t.path(), &client(), false, Some(&out)).unwrap();
    assert_eq!(r.exit_code, 4);
    let mut names: Vec<String> = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "drift-rust-domain-cli-clap-5.0.1.md",
            "drift-rust-domain-web-axum-0.9.0.md"
        ]
    );
    let prd = std::fs::read_to_string(out.join("drift-rust-domain-web-axum-0.9.0.md")).unwrap();
    for s in [
        "rust-domain-web",
        "axum",
        "0.8.9",
        "0.9.0",
        "evals/domain-web/scaffold.sh",
    ] {
        assert!(prd.contains(s), "{s}");
    }
    assert!(!prd.contains("{{"));
}

#[test]
fn repository_template_has_known_placeholders_only() {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/prd/templates/drift-update.md"),
    )
    .unwrap();
    let filled = text
        .replace("{{SKILL}}", "")
        .replace("{{DOMAIN}}", "")
        .replace("{{CRATE}}", "")
        .replace("{{OLD_VERSION}}", "")
        .replace("{{NEW_VERSION}}", "");
    assert!(!filled.contains("{{"));
    assert!(text.contains("D-1") && text.contains("D-4"));
}
