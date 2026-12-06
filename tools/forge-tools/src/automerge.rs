//! Deterministic automerge policy for `forge-auto` pull requests.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::drift::forge_verified;

/// Default line limit: an automatic change must stay small enough to read in the history.
pub const DEFAULT_MAX_LINES: u64 = 200;

/// Top-level directories an automatic change may touch. CI, hooks, tools, scripts and PRDs stay out of reach so a
/// change can never edit the gate that judges it.
const ALLOWED_ROOTS: [&str; 3] = ["skills/", "agents/", "evals/"];

/// Kind of automatic change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Kind {
    Retro,
    Drift,
}

/// Policy result.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub violations: Vec<String>,
}

impl Outcome {
    pub fn exit_code(&self) -> i32 {
        i32::from(!self.violations.is_empty())
    }

    pub fn text(&self) -> String {
        let mut s: String = self
            .violations
            .iter()
            .map(|v| format!("VIOLATION: {v}\n"))
            .collect();
        s.push_str(if self.violations.is_empty() {
            "automerge-check: eligible\n"
        } else {
            "automerge-check: not eligible\n"
        });
        s
    }
}

fn git(repo: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .with_context(|| format!("running git {}", args.join(" ")))?;
    if !out.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// File contents at `rev`, or `None` when the path does not exist there.
fn show(repo: &Path, rev: &str, path: &str) -> Option<String> {
    git(repo, &["show", &format!("{rev}:{path}")]).ok()
}

/// Case directory names under `evals/` at `rev`.
fn cases(repo: &Path, rev: &str) -> Result<BTreeSet<String>> {
    let out = git(repo, &["ls-tree", "-d", "--name-only", rev, "evals/"])?;
    Ok(out
        .lines()
        .filter_map(|l| l.strip_prefix("evals/"))
        .map(str::to_owned)
        .collect())
}

fn model_line(text: &str) -> Option<String> {
    text.lines()
        .find(|l| l.trim_start().starts_with("model:"))
        .map(|l| l.trim().to_owned())
}

/// Length of the dotted version number (`0.8.9`, `1.2`) at the start of `s`, or 0 when there is none.
fn version_len(s: &str) -> usize {
    let b = s.as_bytes();
    let digits = |from: usize| {
        b.iter()
            .skip(from)
            .take_while(|c| c.is_ascii_digit())
            .count()
    };
    let mut len = digits(0);
    let mut dotted = false;
    while len > 0 && b.get(len) == Some(&b'.') {
        let n = digits(len + 1);
        if n == 0 {
            break;
        }
        len += 1 + n;
        dotted = true;
    }
    if dotted { len } else { 0 }
}

/// `line` with every dotted version number and every `checksum = "…"` value replaced by a placeholder, so two
/// lines that differ only in those compare equal. A bare integer is not a version: `exit 0` must not become `exit 1`.
fn mask_versions(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if let Some(value) = rest
            .strip_prefix("checksum")
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('='))
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('"'))
            && let Some((_, after)) = value.split_once('"')
        {
            out.push_str("checksum = \"<checksum>\"");
            rest = after;
            continue;
        }
        let len = version_len(rest);
        if len > 0 {
            out.push_str("<version>");
            rest = rest.get(len..).unwrap_or_default();
            continue;
        }
        out.push(c);
        rest = rest.get(c.len_utf8()..).unwrap_or_default();
    }
    out
}

/// What changed in a drift scaffold beyond version numbers and checksum values, or `None`.
fn scaffold_violation(old: &str, new: &str) -> Option<String> {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    if old.len() != new.len() {
        return Some(format!("{} lines became {}", old.len(), new.len()));
    }
    old.iter()
        .zip(&new)
        .position(|(a, b)| mask_versions(a) != mask_versions(b))
        .map(|i| format!("line {}", i + 1))
}

fn max_lines() -> u64 {
    std::env::var("FORGE_AUTOMERGE_MAX_LINES")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(DEFAULT_MAX_LINES)
}

/// Evaluate the policy for `base...head` in the repository at `repo`. `Err` means a git failure.
pub fn check(repo: &Path, base: &str, head: &str, kind: Kind) -> Result<Outcome> {
    let range = format!("{base}...{head}");
    let merge_base = git(repo, &["merge-base", base, head])?.trim().to_owned();
    let status = git(repo, &["diff", "--name-status", "--no-renames", &range])?;
    let changes: Vec<(char, String)> = status
        .lines()
        .filter_map(|l| {
            let (s, p) = l.split_once('\t')?;
            Some((s.chars().next()?, p.to_owned()))
        })
        .collect();
    let base_cases = cases(repo, &merge_base)?;
    let head_cases = cases(repo, head)?;
    let mut v = Vec::new();

    // Paths.
    let outside: Vec<&str> = changes
        .iter()
        .map(|(_, p)| p.as_str())
        .filter(|p| !ALLOWED_ROOTS.iter().any(|r| p.starts_with(r)))
        .collect();
    if !outside.is_empty() {
        v.push(format!(
            "paths: changes outside skills/, agents/, evals/: {}",
            outside.join(", ")
        ));
    }

    // Skills touched.
    let skills: BTreeSet<String> = changes
        .iter()
        .filter_map(|(_, p)| p.strip_prefix("skills/")?.split_once('/'))
        .map(|(d, _)| d.to_owned())
        .collect();
    if kind == Kind::Drift && skills.len() != 1 {
        v.push(format!(
            "one-skill: changes under skills/ must touch exactly one skill directory, found {}",
            skills.len()
        ));
    }

    // Existing cases.
    let deleted_cases: Vec<&String> = base_cases.difference(&head_cases).collect();
    if !deleted_cases.is_empty() {
        v.push(format!(
            "cases: case directory deleted: {}",
            deleted_cases
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let allowed_scaffold = match (kind, skills.iter().next()) {
        (Kind::Drift, Some(s)) if skills.len() == 1 => s
            .strip_prefix("rust-domain-")
            .map(|d| format!("evals/domain-{d}/scaffold.sh")),
        _ => None,
    };
    let touched_existing: Vec<&str> = changes
        .iter()
        .filter(|(_, p)| {
            // Drift brings no new case either: the gate would run a new case's scaffold outside the sandbox, so for
            // drift every path under evals/ counts, not only the files of existing cases.
            (kind == Kind::Drift && p.starts_with("evals/"))
                || p.strip_prefix("evals/")
                    .and_then(|r| r.split_once('/'))
                    .is_some_and(|(c, _)| base_cases.contains(c))
        })
        .filter(|(s, p)| !(*s == 'M' && allowed_scaffold.as_deref() == Some(p.as_str())))
        .map(|(_, p)| p.as_str())
        .collect();
    if !touched_existing.is_empty() {
        let rule = match kind {
            Kind::Retro => "cases: files of existing cases modified or deleted",
            Kind::Drift => {
                "cases: under evals/ only scaffold.sh of the touched skill's domain case may change"
            }
        };
        v.push(format!("{rule}: {}", touched_existing.join(", ")));
    }

    // Drift scaffold contents. The gate runs this script outside the sandbox, so an automatic change may move the
    // versions it pins and nothing else.
    if let Some(path) = &allowed_scaffold
        && changes.iter().any(|(s, p)| *s == 'M' && p == path)
        && let (Some(old), Some(new)) = (show(repo, &merge_base, path), show(repo, head, path))
        && let Some(what) = scaffold_violation(&old, &new)
    {
        v.push(format!(
            "scaffold: {path} changes more than version numbers and checksum values ({what})"
        ));
    }

    // New case for retro.
    if kind == Kind::Retro && head_cases.difference(&base_cases).next().is_none() {
        v.push("new-case: no new case directory added under evals/".to_owned());
    }

    // Agent model lines.
    for (s, p) in &changes {
        if !(p.starts_with("agents/") && matches!(s, 'M' | 'D')) {
            continue;
        }
        let old = show(repo, &merge_base, p).as_deref().and_then(model_line);
        let new = show(repo, head, p).as_deref().and_then(model_line);
        if old != new {
            v.push(format!("model: the model: line of {p} changed"));
        }
    }

    // Line limit.
    let numstat = git(repo, &["diff", "--numstat", "--no-renames", &range])?;
    let total: u64 = numstat
        .lines()
        .map(|l| {
            l.split('\t')
                .take(2)
                .map(|n| n.parse::<u64>().unwrap_or(0))
                .sum::<u64>()
        })
        .sum();
    let limit = max_lines();
    if total > limit {
        v.push(format!(
            "size: {total} added plus deleted lines exceed FORGE_AUTOMERGE_MAX_LINES={limit}"
        ));
    }

    // Drift: forge-verified changed, versions only.
    if kind == Kind::Drift
        && let Some(skill) = skills.iter().next().filter(|_| skills.len() == 1)
    {
        let path = format!("skills/{skill}/SKILL.md");
        let old = show(repo, &merge_base, &path)
            .as_deref()
            .and_then(forge_verified);
        let new = show(repo, head, &path).as_deref().and_then(forge_verified);
        match (old, new) {
            (Some(o), Some(n)) if o == n => v.push(format!(
                "verified: metadata.forge-verified of {skill} did not change"
            )),
            (Some(o), Some(n)) => {
                let names =
                    |l: &[(String, String)]| l.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
                if names(&o) != names(&n) {
                    v.push(format!(
                        "verified: metadata.forge-verified of {skill} changed more than versions"
                    ));
                }
            }
            _ => v.push(format!(
                "verified: metadata.forge-verified of {skill} missing on base or head"
            )),
        }
    }

    Ok(Outcome { violations: v })
}
