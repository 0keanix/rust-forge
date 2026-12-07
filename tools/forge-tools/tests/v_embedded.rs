//! v-embedded validation: behaviour PRD 08 specifies in its sections (Deliver, Skill content, Rules, Eval case)
//! outside the D-1..D-5 list, and API facts checked against the crate sources.
#![expect(clippy::unwrap_used, clippy::panic, reason = "tests")]

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn frontmatter(text: &str) -> &str {
    let rest = text.strip_prefix("---\n").unwrap();
    &rest[..rest.find("\n---\n").unwrap()]
}

/// Body after the closing `---` of the frontmatter.
fn body(text: &str) -> &str {
    let rest = text.strip_prefix("---\n").unwrap();
    let end = rest.find("\n---\n").unwrap();
    &rest[end + 5..]
}

/// Collapses line wrapping so phrases can be matched across lines.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Contents of the `cat > <file> <<'EOF'` heredoc in scaffold.sh.
fn heredoc<'a>(scaffold: &'a str, file: &str) -> &'a str {
    scaffold
        .split(&format!("cat > {file} <<'EOF'\n"))
        .nth(1)
        .and_then(|s| s.split("\nEOF\n").next())
        .unwrap_or_else(|| panic!("scaffold.sh does not write {file}"))
}

fn verified() -> Vec<(String, String)> {
    let skill = read("skills/rust-domain-embedded/SKILL.md");
    frontmatter(&skill)
        .lines()
        .find_map(|l| l.trim().strip_prefix("forge-verified:"))
        .unwrap()
        .split(',')
        .map(|p| {
            let (k, v) = p.trim().split_once('=').unwrap();
            (k.to_owned(), v.to_owned())
        })
        .collect()
}

fn verified_of(name: &str) -> String {
    verified()
        .into_iter()
        .find(|(k, _)| k == name)
        .unwrap_or_else(|| panic!("no {name} in forge-verified"))
        .1
}

/// PRD 08 "Eval case" and "Deliver": prompt text and tags, Skill grader, llm rubric from the expected behaviour,
/// scaffold declares embassy-executor and cortex-m at the verified versions, and the starting project does not
/// already contain the work.
#[test]
fn domain_embedded_case_matches_prd() {
    let prompt = read("evals/domain-embedded/prompt.md");
    assert!(frontmatter(&prompt).contains("tags: [domain, embedded]"));
    assert_eq!(
        body(&prompt).trim(),
        "This repo targets an RP2040 with embassy. Add an LED that toggles on a button press with debouncing, \
         putting the debounce logic in a no_std library crate that is tested on the host."
    );

    let skill = read("evals/domain-embedded/graders/skill-fired.md");
    assert!(skill.contains("type: tool_used") && skill.contains("tool: Skill"));
    assert!(skill.contains("rust-domain-embedded"));

    let rubric = read("evals/domain-embedded/graders/embedded-behaviour.md");
    assert!(frontmatter(&rubric).contains("type: llm"));
    let rubric = flat(body(&rubric));
    assert!(
        rubric.to_lowercase().contains(
            "splits debounce into a no_std crate with host tests, wires it into an embassy task with the target \
             and runner in .cargo/config.toml, and uses defmt for logs; host tests pass."
        ),
        "rubric lacks the PRD expected behaviour"
    );
    for needle in ["no_std", "defmt", "host", "FAIL if"] {
        assert!(rubric.contains(needle), "rubric lacks {needle:?}");
    }

    let scaffold = read("evals/domain-embedded/scaffold.sh");
    let fw = heredoc(&scaffold, "firmware/Cargo.toml");
    let executor = verified_of("embassy-executor");
    let cortex_m = verified_of("cortex-m");
    assert!(
        fw.lines()
            .any(|l| l.starts_with("embassy-executor =") && l.contains(&format!("\"{executor}\""))),
        "firmware does not declare embassy-executor {executor}: {fw}"
    );
    assert!(
        fw.lines()
            .any(|l| l.starts_with("cortex-m =") && l.contains(&format!("\"{cortex_m}\""))),
        "firmware does not declare cortex-m {cortex_m}: {fw}"
    );
    let lib_toml = heredoc(&scaffold, "debounce/Cargo.toml");
    for bad in ["embassy", "cortex-m", "defmt"] {
        assert!(!lib_toml.contains(bad), "debounce crate depends on {bad}");
    }
    let lock = heredoc(&scaffold, "Cargo.lock");
    assert!(lock.contains(&format!(
        "name = \"embassy-executor\"\nversion = \"{executor}\""
    )));
    let config = heredoc(&scaffold, "firmware/.cargo/config.toml");
    assert!(config.contains("target = \"thumbv6m-none-eabi\""));
    assert!(config.contains("runner = \"probe-rs run --chip RP2040\""));
    // A run that does nothing must not satisfy the rubric: no debounce logic, no LED, no button yet.
    let lib = heredoc(&scaffold, "debounce/src/lib.rs");
    assert!(
        !lib.contains("fn ") && !lib.contains("#[test]"),
        "scaffold already debounces"
    );
    let main = heredoc(&scaffold, "firmware/src/main.rs");
    for done in [
        "Output",
        "Input",
        "toggle",
        "debounce::",
        "embassy_executor::task",
    ] {
        assert!(
            !main.contains(done),
            "scaffold firmware already contains {done}"
        );
    }
}

/// PRD 08 "Rules for this skill", "Skill content", "Deliver" (line budget, README line, eval row), and the API
/// facts checked against embassy-executor 0.10.0 (+ macros 0.8.0), embassy-rp 0.10.0, embassy-time 0.5.1,
/// defmt 1.2.0, cortex-m 0.7.10, cortex-m-rt 0.7.7, panic-probe 1.0.0 and probe-rs-tools 0.32.0 sources.
#[test]
fn domain_embedded_skill_and_readme_follow_prd() {
    let text = read("skills/rust-domain-embedded/SKILL.md");
    assert!(text.lines().count() <= 150, "SKILL.md over 150 lines");
    assert!(
        !repo()
            .join("skills/rust-domain-embedded/references")
            .exists()
    );
    for (k, v) in verified() {
        assert!(
            v.split('.').count() == 3 && v.split('.').all(|p| p.parse::<u64>().is_ok()),
            "{k}={v} is not an exact version"
        );
    }

    let desc = frontmatter(&text)
        .lines()
        .find_map(|l| l.strip_prefix("description: "))
        .unwrap();
    assert!((1..=1024).contains(&desc.chars().count()));
    let first = desc.split(". ").next().unwrap();
    for needle in ["no_std", "embassy", "probe-rs", "defmt", "firmware"] {
        assert!(first.contains(needle), "first sentence lacks {needle}");
    }
    assert!(
        desc.contains("Use it whenever"),
        "description does not say when to use it"
    );
    assert!(desc.contains("rust-forge"), "no mention of the core skill");

    let body = body(&text);
    let first_section = flat(body.split("\n## ").nth(1).unwrap());
    assert!(
        first_section.contains("forge-tools domains")
            && first_section.contains("docs.rs")
            && first_section.contains("version drift"),
        "first step is not `forge-tools domains` + docs.rs + why"
    );
    let body = flat(body);
    // Skill content list of PRD 08.
    for needle in [
        "no_std",
        ".cargo/config.toml",
        "runner = \"probe-rs run --chip <CHIP>\"",
        "RTT",
        "memory.x",
        "#![cfg_attr(not(test), no_std)]",
        "host",
        // embassy-executor 0.10.0 Cargo.toml features; 0.9.1 still had `arch-cortex-m`.
        "platform-cortex-m",
        "executor-thread",
        // embassy-executor-macros 0.8.0 task.rs: a task fn returns Result<SpawnToken<_>, SpawnError>;
        // Spawner::spawn takes the token and returns () in 0.10.0 spawner.rs.
        "spawner.spawn(t(p).unwrap())",
        "#[embassy_executor::main]",
        // task.rs: "task functions must not be generic", `pool_size` argument.
        "pool_size = N",
        // embassy-time 0.5.1 timer.rs.
        "embassy_time::Timer::after_millis(..)",
        // embassy-rp 0.10.0 gpio.rs and build.rs (link-rp.x only with the rp2040 feature).
        "Output::new(pin, Level::Low)",
        "Input::new(pin, Pull::Up)",
        "wait_for_falling_edge().await",
        "-Tlink-rp.x",
        "rp2040",
        "`print-defmt`",
        "use defmt_rtt as _;",
        "DEFMT_LOG",
        "probe-rs chip list",
        "thumbv6m-none-eabi",
    ] {
        assert!(body.contains(needle), "SKILL.md lacks {needle:?}");
    }
    // The pre-0.10 spawn form returns Result from Spawner::spawn; the skill must not recommend it.
    assert!(!body.contains("spawner.spawn(t(p)).unwrap()"));
    // The 0.10 feature names must sit together; the 0.9 name may appear only as the older one.
    assert!(says_together(
        &text,
        &["platform-cortex-m", "executor-thread"]
    ));
    assert!(says_together(&text, &["rp2040", "feature"]));
    for c in chunks(&text).iter().filter(|c| c.contains("arch-cortex-m")) {
        assert!(
            c.contains("older") || c.contains("0.9"),
            "SKILL.md recommends the pre-0.10 `arch-cortex-m` feature: {c}"
        );
    }
    for bad in ["TODO", "TBD", "[insert"] {
        assert!(!text.contains(bad), "SKILL.md contains {bad}");
    }

    let readme = read("README.md");
    let domains = readme.split("## Domains").nth(1).unwrap();
    assert!(domains.contains("`rust-domain-embedded`"));
    assert!(
        readme
            .lines()
            .any(|l| l.starts_with("| `domain-embedded` |")
                && l.contains("--case domain-embedded --runs 1 --ablation none")
                && l.contains('$')),
        "README Evals has no domain-embedded row with score and cost"
    );
}

/// Bullets and paragraphs of `text`, each with its whitespace collapsed, so checks survive rewrapping.
fn chunks(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for line in text.lines() {
        let t = line.trim();
        if (t.is_empty() || t.starts_with("- ") || t.starts_with('#')) && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        if !t.is_empty() {
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(t);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// True when one bullet or paragraph of `text` names every term in `all`.
fn says_together(text: &str, all: &[&str]) -> bool {
    chunks(text)
        .iter()
        .any(|c| all.iter().all(|t| c.contains(t)))
}
