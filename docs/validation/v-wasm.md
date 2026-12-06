# Validation: v-wasm

Target: docs/prd/07-wasm.md · Date: 2026-12-06 · HEAD before fixes: f51985a

## Gates
| Gate | Result |
|---|---|
| fmt | PASS |
| clippy -D warnings | PASS |
| cargo test | PASS (73 passed: 71 before this run, plus 2 new in `tests/v_wasm.rs`) |

## Acceptance criteria
| AC | Test proving it | Status | Note |
|---|---|---|---|
| D-1 | gates above (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) | PASS | Run before and after this run's changes |
| D-2 | `tests/plugin.rs::skills_follow_spec`, `tests/plugin.rs::no_placeholders` | PASS | Iterates every `skills/*` dir: name, description 1–1024, ≤150 lines (SKILL.md is 111), exact `metadata.forge-verified` versions limited to the key crates `leptos`, `yew`, `wasm-bindgen`, `references/` named in SKILL.md (none exist). Not changed by stage 07 or by this run |
| D-3 | `tests/domain_wasm.rs::domain_wasm_scaffold_is_detected_as_wasm_with_verified_version` | PASS | Runs `scaffold.sh` in a temp dir, then `forge-tools domains`. Asserts `wasm`, `skill=rust-domain-wasm`, `crate=leptos` and `version=<forge-verified leptos>` |
| D-4 | `tests/plugin.rs::eval_suite_is_well_formed`, `tests/plugin.rs::host_buildable_domain_cases_grade_the_build` | PASS | domain-wasm has `skill-fired` (tool_used), `wasm-behaviour` (llm) and `gates-pass` (regex on `target/forge/state.json`) |
| D-5 | README.md "Evals" table, row `domain-wasm`; checked by `tests/v_wasm.rs::domain_wasm_skill_and_readme_follow_prd` | PASS | The row has the exact command, score 1.00 and cost $0.43. This validation did not re-run the case (paid run outside `cargo test`) |

PRD section behaviour outside the D-list, now covered by `tests/v_wasm.rs`:
- "Eval case": the prompt body matches word for word. Tags are `[domain, wasm]`. The `tool_used` Skill grader names `rust-domain-wasm`. The `llm` rubric contains the PRD's expected-behaviour sentence plus `notes-filter`, `wasm-bindgen-test`, SSR and a FAIL clause (`domain_wasm_case_matches_prd`).
- "Deliver": the app crate's `Cargo.toml` declares `leptos` at the forge-verified version with `csr` and without ssr or hydrate. `Cargo.lock` pins that version. The shared crate has no leptos, wasm-bindgen or web-sys dependency. The scaffold has no `filter` function, no Leptos code in `main.rs` and no `wasm_bindgen_test`, so a run that does nothing cannot satisfy the rubric (`domain_wasm_case_matches_prd`). SKILL.md is ≤150 lines with no `references/`. Every forge-verified version is exact and all three key crates are listed. The README Domains line exists (`domain_wasm_skill_and_readme_follow_prd`).
- "Rules for this skill": description length is checked. The first sentence names wasm32-unknown-unknown, Leptos, Yew and wasm-bindgen. The description mentions `rust-forge`. The first body section runs `forge-tools domains`, points to docs.rs and gives the reason (version drift). There is no TODO, TBD or `[insert` (`domain_wasm_skill_and_readme_follow_prd`).
- "Skill content": the test checks for the target install, `trunk serve` / `trunk build --release`, `csr`, `leptos::mount::mount_to_body`, `event_target_value`, `yew::Renderer::<App>::new().render()`, `target_arch = "wasm32"` gating, `#[wasm_bindgen_test]`, `wasm_bindgen_test_configure!(run_in_browser);`, `wasm-pack test --headless --firefox` and host testing (`domain_wasm_skill_and_readme_follow_prd`).
- Fail-before-fix: on the unfixed SKILL.md, `domain_wasm_skill_and_readme_follow_prd` failed at `v_wasm.rs:174` (the yew macro name). The getrandom assertion that follows it would also have failed on the old text. Both pass after the fix.

Weakened tests: `git diff ac0c1fc..f51985a` (since the v-desktop report) shows only the added `tests/domain_wasm.rs`, the new `evals/domain-wasm/` case, SKILL.md and README. There is no `#[ignore]`, no removed assertion, no `#[allow]`, and no edit to an existing fixture or test.

Skill and agent files: `skills/rust-domain-wasm/` has only SKILL.md and no `references/`. PRD 07 touches no agent files.

Eval graders: a run that does nothing fails the `llm` grader (no filter function, no component, no wasm-bindgen-test). `skill-fired` needs a real Skill call. `gates-pass` alone could pass on the untouched scaffold, so it is not the only grader. The PRD asked for a single run, and the README row exists.

## Claims checked in skill and agent text
Sources: crates.io API `max_stable_version` on 2026-12-06 (leptos 0.8.23, yew 0.23.0, wasm-bindgen 0.2.130, wasm-bindgen-test 0.3.80, getrandom 0.4.3, trunk 0.22.2, wasm-pack 0.15.1). I also read the published crate sources, which are the same sources docs.rs renders: leptos 0.8.23, leptos_dom 0.8.8, reactive_graph 0.2.16, yew 0.23.0, wasm-bindgen-test 0.3.80, getrandom 0.4.3 and 0.3.4, trunk 0.22.2, wasm-pack 0.15.1.

| File | Claim | Source checked | Verdict (kept/fixed/removed) |
|---|---|---|---|
| skills/rust-domain-wasm/SKILL.md | `forge-verified: leptos=0.8.23,yew=0.23.0,wasm-bindgen=0.2.130` (newest stable) | crates.io API `max_stable_version` | kept |
| skills/rust-domain-wasm/SKILL.md | wasm-bindgen-test 0.3.80 and getrandom 0.4.3 are the versions the text was checked against | crates.io API (both newest stable). They are not added to forge-verified because `plugin.rs::skills_follow_spec` allows only domain key crates there | kept |
| skills/rust-domain-wasm/SKILL.md | leptos `csr`, `hydrate`, `ssr` features | leptos 0.8.23 `Cargo.toml` `[features]` | kept |
| skills/rust-domain-wasm/SKILL.md | `signal(initial)` returns `(ReadSignal, WriteSignal)` | reactive_graph 0.2.16 `src/signal.rs` `pub fn signal`, re-exported in `leptos::prelude` | kept |
| skills/rust-domain-wasm/SKILL.md | `leptos::mount::mount_to_body(App)` | leptos 0.8.23 `src/lib.rs` `pub mod mount`, `src/mount.rs:165` | kept |
| skills/rust-domain-wasm/SKILL.md | `event_target_value(&ev)` via `use leptos::prelude::*` | leptos_dom 0.8.8 `src/helpers.rs:97`; leptos prelude `pub use leptos_dom::helpers::*` | kept |
| skills/rust-domain-wasm/SKILL.md | `#[component]` returns `impl IntoView`, `view!`, `<For>` with `each`/`key` | leptos 0.8.23 `src/for_loop.rs` doc example (`each=`, `key=`), prelude | kept |
| skills/rust-domain-wasm/SKILL.md | yew `csr`, `ssr`, `hydration` features | yew 0.23.0 `Cargo.toml` `[features]` | kept |
| skills/rust-domain-wasm/SKILL.md | `yew::Renderer::<App>::new().render()` | yew 0.23.0 `src/renderer.rs` (`new`, `render`), `src/lib.rs:316` re-export | kept |
| skills/rust-domain-wasm/SKILL.md | "Function components (`#[function_component]`) … are the current style" | yew 0.23.0 `src/functional/mod.rs:63-66`: `function_component as component`, and `function_component` is "the older name" | fixed: names `#[component]`, with `#[function_component]` as the older name |
| skills/rust-domain-wasm/SKILL.md | getrandom 0.4 needs "the `wasm_js` feature, plus the backend selection described in its docs" | getrandom 0.4.3 `src/backends.rs:170-180` (the feature alone selects `wasm_js`) and README "WebAssembly support" (do not enable it in libraries); getrandom 0.3.4 README: the cfg flag is "no longer required" | fixed: "the `wasm_js` crate feature alone, enabled in the app crate rather than in libraries" |
| skills/rust-domain-wasm/SKILL.md | trunk: `index.html`, `<link data-trunk rel="rust">`, `trunk build --release`, runs wasm-bindgen at the version from `Cargo.lock` | trunk 0.22.2 `src/pipelines/html.rs:151`, `src/config/models/build.rs:30` (`release`), `src/pipelines/rust/wasm_bindgen.rs:55-65` (`find_wasm_bindgen_version` reads `Cargo.lock`), `src/tools.rs` (downloads wasm-bindgen release by version) | kept |
| skills/rust-domain-wasm/SKILL.md | `#[wasm_bindgen_test]`, `wasm_bindgen_test_configure!(run_in_browser);` | wasm-bindgen-test 0.3.80 `src/lib.rs:50-63` | kept |
| skills/rust-domain-wasm/SKILL.md | `wasm-bindgen-test-runner` as the cargo target runner | wasm-bindgen-test 0.3.80 README "wasm-bindgen-test-runner" | kept |
| skills/rust-domain-wasm/SKILL.md | `wasm-pack test --headless --firefox` (or `--chrome`) | wasm-pack 0.15.1 `src/command/test.rs:27-66` | kept |
| skills/rust-domain-wasm/SKILL.md | `rustup target add wasm32-unknown-unknown`, `cargo tree --target … -i <crate>`, `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` | rustup and Cargo book (target tables, `cargo tree --target`/`--invert`) | kept |
| skills/rust-domain-wasm/SKILL.md | `web-sys` types are each behind a cargo feature named after the type | web-sys crate docs ("requires the `X` feature") | kept |

## Fixes made
- SKILL.md §5: Yew 0.23's function-component attribute is `#[component]`, and `#[function_component]` is the older alias. The text had called the old name the current style. Covered by `tests/v_wasm.rs::domain_wasm_skill_and_readme_follow_prd`.
- SKILL.md §7: getrandom 0.4 needs only the `wasm_js` feature, and its docs advise enabling it in the binary crate rather than in libraries. The text had also asked for a backend selection that 0.4 does not have. Covered by the same test.
- Added `tests/v_wasm.rs` with two tests that cover the PRD section behaviour that D-1..D-5 does not cover (listed above).

## Remaining risks
- Advice quality and whether the agent follows it can only be checked through the paid eval (README row, 1.00 at $0.43). This run did not re-run it.
- Nothing in `cargo test` compiles for wasm32 or runs a browser test. The trunk, wasm-pack and wasm-bindgen-test-runner commands were checked against their sources only.
- `forge-verified` holds only the key crates. The wasm-bindgen-test and getrandom versions are named only in the body text, so a later drift check will not track them.
