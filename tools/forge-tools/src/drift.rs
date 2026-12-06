//! Drift check: compare the crate versions each domain skill was verified against with crates.io.

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::crate_check::HttpClient;

/// Template used by `--write-prd` when the repository copy is missing.
const EMBEDDED_TEMPLATE: &str = include_str!("../../../docs/prd/templates/drift-update.md");

/// Relation between a verified version and the newest stable one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Current,
    Compatible,
    Breaking,
    Unknown,
}

impl Class {
    pub fn as_str(self) -> &'static str {
        match self {
            Class::Current => "CURRENT",
            Class::Compatible => "COMPATIBLE",
            Class::Breaking => "BREAKING",
            Class::Unknown => "UNKNOWN",
        }
    }
}

/// One `(skill, crate)` pair and its classification.
#[derive(Debug, Clone)]
pub struct Finding {
    pub skill: String,
    pub krate: String,
    pub verified: String,
    pub newest: Option<String>,
    pub class: Class,
    /// `true` when the class is `UNKNOWN` because of a network failure (not a missing crate).
    pub network_error: bool,
}

/// Result of a drift run: printed text and exit code.
#[derive(Debug, Clone)]
pub struct Report {
    pub text: String,
    pub findings: Vec<Finding>,
    pub exit_code: i32,
}

fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().split(['-', '+']).next()?;
    let mut it = core.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next().unwrap_or("0").parse().ok()?;
    let patch = it.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// Classify `verified` against `newest` using Cargo's semver-compatibility rule.
pub fn classify(verified: &str, newest: &str) -> Class {
    let (Some(old), Some(new)) = (parse_version(verified), parse_version(newest)) else {
        return Class::Unknown;
    };
    if new <= old {
        return Class::Current;
    }
    let compatible = if old.0 >= 1 {
        old.0 == new.0
    } else {
        old.0 == new.0 && old.1 == new.1
    };
    if compatible {
        Class::Compatible
    } else {
        Class::Breaking
    }
}

/// Read `metadata.forge-verified` pairs from every `skills/rust-domain-*/SKILL.md` under `root`.
pub fn verified_pairs(root: &Path) -> Result<Vec<(String, String, String)>> {
    let skills = root.join("skills");
    let mut dirs: Vec<String> = std::fs::read_dir(&skills)
        .with_context(|| format!("reading {}", skills.display()))?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("rust-domain-"))
        .collect();
    dirs.sort();
    let mut out = Vec::new();
    for skill in dirs {
        let path = skills.join(&skill).join("SKILL.md");
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(list) = forge_verified(&text) {
            for (krate, version) in list {
                out.push((skill.clone(), krate, version));
            }
        }
    }
    Ok(out)
}

/// Parse the `forge-verified: a=1.2.3,b=0.4.5` line from a SKILL.md frontmatter.
pub fn forge_verified(text: &str) -> Option<Vec<(String, String)>> {
    let line = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("forge-verified:"))?;
    Some(
        line.split(',')
            .filter_map(|p| {
                let (k, v) = p.trim().split_once('=')?;
                Some((k.trim().to_owned(), v.trim().to_owned()))
            })
            .collect(),
    )
}

fn newest_stable(krate: &str, client: &dyn HttpClient) -> Result<Option<String>, String> {
    let url = format!("https://crates.io/api/v1/crates/{krate}");
    let resp = client
        .get(&url)
        .map_err(|e| format!("network error: {e}"))?;
    if resp.status == 404 {
        return Ok(None);
    }
    if resp.status != 200 {
        return Err(format!("HTTP status {}", resp.status));
    }
    let json: Value =
        serde_json::from_str(&resp.body).map_err(|_| "invalid JSON from crates.io".to_owned())?;
    Ok(json["crate"]["max_stable_version"]
        .as_str()
        .map(str::to_owned))
}

/// Run the drift check for the repository at `root`.
pub fn run(
    root: &Path,
    client: &dyn HttpClient,
    as_json: bool,
    write_prd: Option<&Path>,
) -> Result<Report> {
    let mut findings = Vec::new();
    for (skill, krate, verified) in verified_pairs(root)? {
        let (newest, class, network_error) = match newest_stable(&krate, client) {
            Ok(Some(n)) => {
                let c = classify(&verified, &n);
                (Some(n), c, false)
            }
            Ok(None) => (None, Class::Unknown, false),
            Err(_) => (None, Class::Unknown, true),
        };
        findings.push(Finding {
            skill,
            krate,
            verified,
            newest,
            class,
            network_error,
        });
    }

    let text = if as_json {
        let arr: Vec<Value> = findings
            .iter()
            .map(|f| {
                json!({
                    "skill": f.skill,
                    "crate": f.krate,
                    "verified": f.verified,
                    "newest": f.newest,
                    "class": f.class.as_str(),
                })
            })
            .collect();
        let mut s = serde_json::to_string_pretty(&arr).context("serializing findings")?;
        s.push('\n');
        s
    } else {
        findings
            .iter()
            .map(|f| {
                format!(
                    "{} {} {} -> {} {}\n",
                    f.skill,
                    f.krate,
                    f.verified,
                    f.newest.as_deref().unwrap_or("none"),
                    f.class.as_str()
                )
            })
            .collect()
    };

    if let Some(dir) = write_prd {
        let template = std::fs::read_to_string(root.join("docs/prd/templates/drift-update.md"))
            .unwrap_or_else(|_| EMBEDDED_TEMPLATE.to_owned());
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        for f in findings.iter().filter(|f| f.class == Class::Breaking) {
            let newest = f.newest.as_deref().unwrap_or_default();
            let domain = f.skill.strip_prefix("rust-domain-").unwrap_or(&f.skill);
            let body = template
                .replace("{{SKILL}}", &f.skill)
                .replace("{{DOMAIN}}", domain)
                .replace("{{CRATE}}", &f.krate)
                .replace("{{OLD_VERSION}}", &f.verified)
                .replace("{{NEW_VERSION}}", newest);
            let path = dir.join(format!("drift-{}-{}-{}.md", f.skill, f.krate, newest));
            std::fs::write(&path, body).with_context(|| format!("writing {}", path.display()))?;
        }
    }

    // A breaking finding is certain whatever happened to the other crates, so it outranks a network failure:
    // one unreachable crate must not hold back the update of another.
    let exit_code = if findings.iter().any(|f| f.class == Class::Breaking) {
        4
    } else if findings.iter().any(|f| f.network_error) {
        3
    } else {
        0
    };
    Ok(Report {
        text,
        findings,
        exit_code,
    })
}
