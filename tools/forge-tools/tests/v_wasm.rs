//! v-wasm validation: behaviour PRD 07 specifies in its sections (Deliver, Skill content, Rules, Eval case)
//! outside the D-1..D-5 list, and API facts checked against the crate sources.
#![expect(clippy::unwrap_used, clippy::panic, reason = "tests")]

mod common;

use std::path::{Path, PathBuf};

use common::{chunks, clauses, says_together};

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
    let skill = read("skills/rust-domain-wasm/SKILL.md");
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

/// PRD 07 "Eval case" and "Deliver": prompt text and tags, Skill grader, llm rubric from the expected behaviour,
/// scaffold writes a workspace whose app Cargo.toml declares leptos (csr) at the verified version, and the
/// starting project does not already contain the work.
#[test]
fn domain_wasm_case_matches_prd() {
    let prompt = read("evals/domain-wasm/prompt.md");
    assert!(frontmatter(&prompt).contains("tags: [domain, wasm]"));
    assert_eq!(
        body(&prompt).trim(),
        "This repo is a workspace with a note-filtering crate and an empty Leptos app crate. Build a client-side \
         app with trunk that filters notes as you type, keeping the filter logic in the shared crate with host \
         tests and adding a wasm-bindgen-test for the browser part."
    );

    let skill = read("evals/domain-wasm/graders/skill-fired.md");
    assert!(skill.contains("type: tool_used") && skill.contains("tool: Skill"));
    assert!(skill.contains("rust-domain-wasm"));

    let rubric = read("evals/domain-wasm/graders/wasm-behaviour.md");
    assert!(frontmatter(&rubric).contains("type: llm"));
    let rubric = flat(body(&rubric));
    assert!(
        rubric.contains(
            "keeps filtering in the shared crate with host tests, builds the Leptos CSR app with trunk for \
             wasm32, gates non-wasm dependencies behind features, and adds a wasm-bindgen-test; host gates pass"
        ),
        "rubric lacks the PRD expected behaviour"
    );
    for needle in ["notes-filter", "wasm-bindgen-test", "SSR", "FAIL if"] {
        assert!(rubric.contains(needle), "rubric lacks {needle:?}");
    }

    let scaffold = read("evals/domain-wasm/scaffold.sh");
    let leptos = verified_of("leptos");
    let app = heredoc(&scaffold, "notes-app/Cargo.toml");
    assert!(
        app.lines().any(|l| l.starts_with("leptos =")
            && l.contains(&format!("\"{leptos}\""))
            && l.contains("\"csr\"")),
        "app does not declare leptos {leptos} with csr: {app}"
    );
    assert!(!app.contains("ssr") && !app.contains("hydrate"));
    let shared = heredoc(&scaffold, "notes-filter/Cargo.toml");
    for bad in ["leptos", "wasm-bindgen", "web-sys"] {
        assert!(!shared.contains(bad), "shared crate depends on {bad}");
    }
    let lock = heredoc(&scaffold, "Cargo.lock");
    assert!(lock.contains(&format!("name = \"leptos\"\nversion = \"{leptos}\"")));
    // A run that does nothing must not satisfy the rubric: no filter, no component, no browser test yet.
    let lib = heredoc(&scaffold, "notes-filter/src/lib.rs");
    assert!(!lib.contains("fn filter"), "scaffold already filters");
    let main = heredoc(&scaffold, "notes-app/src/main.rs");
    assert!(!main.contains("leptos") && !main.contains("view!"));
    assert!(!scaffold.contains("wasm_bindgen_test"));
}

/// PRD 07 "Rules for this skill", "Skill content", "Deliver" (line budget, README line, eval row), and the API
/// facts checked against leptos 0.8.23, yew 0.23.0, wasm-bindgen-test 0.3.80, getrandom 0.4.3 sources.
#[test]
fn domain_wasm_skill_and_readme_follow_prd() {
    let text = read("skills/rust-domain-wasm/SKILL.md");
    assert!(text.lines().count() <= 150, "SKILL.md over 150 lines");
    assert!(!repo().join("skills/rust-domain-wasm/references").exists());
    for (k, v) in verified() {
        assert!(
            v.split('.').count() == 3 && v.split('.').all(|p| p.parse::<u64>().is_ok()),
            "{k}={v} is not an exact version"
        );
    }
    for key in ["leptos", "yew", "wasm-bindgen"] {
        verified_of(key);
    }

    let desc = frontmatter(&text)
        .lines()
        .find_map(|l| l.strip_prefix("description: "))
        .unwrap();
    assert!((1..=1024).contains(&desc.chars().count()));
    let first = desc.split(". ").next().unwrap();
    for needle in ["wasm32-unknown-unknown", "Leptos", "Yew", "wasm-bindgen"] {
        assert!(first.contains(needle), "first sentence lacks {needle}");
    }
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
    for needle in [
        "rustup target add wasm32-unknown-unknown",
        "trunk serve",
        "trunk build --release",
        "csr",
        "leptos::mount::mount_to_body",
        "event_target_value",
        "yew::Renderer::<App>::new().render()",
        "target_arch = \"wasm32\"",
        "#[wasm_bindgen_test]",
        "wasm_bindgen_test_configure!(run_in_browser);",
        "wasm-pack test --headless --firefox",
        "host",
    ] {
        assert!(body.contains(needle), "SKILL.md lacks {needle:?}");
    }
    // yew 0.23.0 src/functional/mod.rs: `component` is the macro's name, `function_component` the older alias.
    assert!(body.contains("`#[component]`"), "yew 0.23 macro name");
    assert!(!body.contains("(`#[function_component]`) with hooks are the current style"));
    for c in chunks(&text)
        .iter()
        .filter(|c| c.contains("function_component"))
    {
        assert!(
            c.contains("older") || c.contains("alias"),
            "SKILL.md presents `#[function_component]` as current: {c}"
        );
    }
    // getrandom 0.4.3 src/backends.rs: the `wasm_js` feature alone selects the backend; no cfg flag.
    assert!(says_together(&text, &["getrandom", "wasm_js", "feature"]));
    assert!(
        !requires_getrandom_cfg(&text),
        "SKILL.md requires the `getrandom_backend` cfg flag, which getrandom 0.4 does not use"
    );
    assert!(!body.contains("plus the backend selection"));
    for bad in ["TODO", "TBD", "[insert"] {
        assert!(!text.contains(bad), "SKILL.md contains {bad}");
    }

    let readme = read("README.md");
    let domains = readme.split("## Domains").nth(1).unwrap();
    assert!(domains.contains("`rust-domain-wasm`"));
    assert!(
        readme.lines().any(|l| l.starts_with("| `domain-wasm` |")
            && l.contains("--case domain-wasm --runs 1 --ablation none")
            && l.contains('$')),
        "README Evals has no domain-wasm row with score and cost"
    );
}

/// True when `text` tells the reader to pass `--cfg getrandom_backend=...`. getrandom 0.4 selects the backend by
/// the `wasm_js` feature alone; naming the flag as what older versions needed, or as not needed, is fine.
fn requires_getrandom_cfg(text: &str) -> bool {
    clauses(text).iter().any(|c| {
        c.contains("getrandom_backend=")
            && !["older", "0.3", "not need", "no longer", "not required"]
                .iter()
                .any(|w| c.contains(w))
    })
}

#[test]
fn getrandom_cfg_check_flags_the_instruction_not_the_mention() {
    for wrong in [
        "- Enable `wasm_js` and set `RUSTFLAGS='--cfg getrandom_backend=\"wasm_js\"'`.",
        "- For getrandom 0.4 pass `--cfg getrandom_backend=\"wasm_js\"`; older versions use other names.",
    ] {
        assert!(requires_getrandom_cfg(wrong), "{wrong}");
    }
    for fine in [
        "- getrandom 0.4 needs the `wasm_js` feature alone; no `getrandom_backend` cfg flag.",
        "- getrandom 0.3 also needed `--cfg getrandom_backend=\"wasm_js\"`; 0.4 takes the feature alone.",
    ] {
        assert!(!requires_getrandom_cfg(fine), "{fine}");
    }
}
