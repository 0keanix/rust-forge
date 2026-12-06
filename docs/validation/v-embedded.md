# Validation: v-embedded

Target: docs/prd/08-embedded.md · Date: 2026-12-06 · HEAD before fixes: 52bc3aa

## Gates
| Gate | Result |
|---|---|
| fmt | PASS |
| clippy -D warnings | PASS |
| cargo test | PASS (77 passed: 75 before this run, plus 2 new in `tests/v_embedded.rs`) |

## Acceptance criteria
| AC | Test proving it | Status | Note |
|---|---|---|---|
| D-1 | gates above (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) | PASS | Run before and after this run's changes |
| D-2 | `tests/plugin.rs::skills_follow_spec`, `tests/plugin.rs::no_placeholders` | PASS | Iterates every `skills/*` dir: name, description 1–1024, ≤150 lines (SKILL.md is 112), exact `metadata.forge-verified` versions limited to the domain's key crates (`embassy-executor`, `cortex-m`), `references/` named in SKILL.md (none exist). Not changed by stage 08 or by this run |
| D-3 | `tests/domain_embedded.rs::domain_embedded_scaffold_is_detected_as_embedded_with_verified_version` | PASS | Runs `scaffold.sh` in a temp dir, then `forge-tools domains`. Asserts `embedded`, `skill=rust-domain-embedded`, `crate=embassy-executor` and `version=<forge-verified embassy-executor>` |
| D-4 | `tests/plugin.rs::eval_suite_is_well_formed`, `tests/plugin.rs::host_buildable_domain_cases_grade_the_build` | PASS | domain-embedded has `skill-fired` (tool_used Skill), `embedded-behaviour` (llm) and `gates-pass` (regex on `target/forge/state.json`) |
| D-5 | README.md "Evals" table, row `domain-embedded`; checked by `tests/v_embedded.rs::domain_embedded_skill_and_readme_follow_prd` | PASS | The row has the exact command, score 1.00 and cost $0.36. This validation did not re-run the case (paid run outside `cargo test`) |

PRD section behaviour outside the D-list, now covered by `tests/v_embedded.rs`:
- "Eval case": the prompt body matches word for word. Tags are `[domain, embedded]`. The Skill grader names `rust-domain-embedded`. The `llm` rubric contains the PRD's expected-behaviour sentence (compared case-insensitively, because the rubric starts it in lowercase after "Expected behaviour:") and a FAIL clause (`domain_embedded_case_matches_prd`).
- "Deliver": `firmware/Cargo.toml` declares `embassy-executor` and `cortex-m` at the forge-verified versions, and `Cargo.lock` pins embassy-executor at that version. The `debounce` crate has no embassy, cortex-m or defmt dependency. `firmware/.cargo/config.toml` sets the thumbv6m target and the probe-rs runner. The scaffold library has no function or test, and the firmware has no Output/Input/toggle/task, so a run that does nothing cannot satisfy the rubric. SKILL.md is ≤150 lines with no `references/`, and every version is exact. README has the Domains line (both tests).
- "Rules for this skill": description length is checked. The first sentence names no_std, embassy, probe-rs, defmt and firmware, and the description says "Use it whenever" and mentions `rust-forge`. The first body section runs `forge-tools domains`, points to docs.rs and gives the reason (version drift). There is no TODO, TBD or `[insert`.
- "Skill content": the test checks for `.cargo/config.toml` target and runner, RTT, `memory.x`, `cfg_attr(not(test), no_std)` host tests, and the verified API names listed in the claims table below.
- Fail-before-fix: no defect was found, so no assertion failed on the unfixed tree. Mutation check: changing the scaffold's `embassy-executor` to `0.9.1` makes `domain_embedded_case_matches_prd` fail at the forge-verified version assertion. Restoring it makes the test pass.

Weakened tests: `git diff b53a3c9..52bc3aa -- tools/forge-tools/tests` (since the v-wasm report) shows only the added `tests/domain_embedded.rs` (+61) and 28 added lines in `tests/hook.rs`, with no deleted lines. There is no `#[ignore]`, no removed assertion, no `#[allow]` and no edited fixture. The `hook.rs` source and test change (cd55083, `pre-edit-manifest` lets path and `workspace = true` dependencies pass) is an owner commit outside PRD 08's scope ("do not change forge-tools behaviour"). It comes with its own tests. It is recorded here and was not reverted.

Skill and agent files: `skills/rust-domain-embedded/` has only SKILL.md and no `references/`. PRD 08 touches no agent files.

## Claims checked in skill and agent text
Sources are the published crate tarballs from static.crates.io for the stated versions. embassy-executor 0.10.0 and cortex-m 0.7.10 are the current `max_stable_version` on crates.io.

| File | Claim | Source checked | Verdict (kept/fixed/removed) |
|---|---|---|---|
| skills/rust-domain-embedded/SKILL.md | `forge-verified: embassy-executor=0.10.0,cortex-m=0.7.10` | crates.io API `max_stable_version` for both crates | kept |
| skills/rust-domain-embedded/SKILL.md | executor features `platform-cortex-m`, `executor-thread`, `defmt` (0.10 names); older used `arch-cortex-m` | embassy-executor 0.10.0 Cargo.toml (`platform-cortex-m`, `executor-thread`, `defmt`); 0.9.1 Cargo.toml has `arch-cortex-m` | kept |
| skills/rust-domain-embedded/SKILL.md | task fn returns `Result<SpawnToken<_>, SpawnError>`; `Spawner::spawn` takes the token; old form `spawner.spawn(task()).unwrap()` | embassy-executor-macros 0.8.0 src/macros/task.rs:251; embassy-executor 0.10.0 src/spawner.rs:162 (`fn spawn<S>(&self, token: SpawnToken<S>)`); 0.9.1 spawner.rs:162 returns `Result<(), SpawnError>` | kept |
| skills/rust-domain-embedded/SKILL.md | `#[embassy_executor::main] async fn main(spawner: Spawner)` | embassy-executor-macros 0.8.0 src/macros/main.rs (one spawner argument) | kept |
| skills/rust-domain-embedded/SKILL.md | tasks not generic; `#[embassy_executor::task(pool_size = N)]` | task.rs:15 `pool_size`, task.rs:62 "task functions must not be generic" | kept |
| skills/rust-domain-embedded/SKILL.md | `Timer::after_millis(..)`, `Timer::after(Duration::..)` | embassy-time 0.5.1 src/timer.rs:127, :166 | kept |
| skills/rust-domain-embedded/SKILL.md | embassy-rp features `rp2040`, `time-driver`, `critical-section-impl`, `defmt` | embassy-rp 0.10.0 Cargo.toml | kept |
| skills/rust-domain-embedded/SKILL.md | `embassy_rp::init(Config)` returns `Peripherals` | embassy-rp 0.10.0 src/lib.rs:625 | kept |
| skills/rust-domain-embedded/SKILL.md | `Output::new(pin, Level::Low)` + `toggle()`, `Input::new(pin, Pull::Up)` + `is_low()`, `wait_for_falling_edge().await`, `Peri<'_, impl Pin>` | embassy-rp 0.10.0 src/gpio.rs:125, 146, 182, 377, 444 | kept |
| skills/rust-domain-embedded/SKILL.md | `link-rp.x` emitted by build script only with `rp2040` feature; places `.boot2`; BOOT2 region 256 bytes | embassy-rp 0.10.0 build.rs:8–19 (`CARGO_FEATURE_RP2040`), link-rp.x.in (`.boot2 > BOOT2`); 0x100 in the RP2040 boot2 layout used by embassy-rp examples | kept |
| skills/rust-domain-embedded/SKILL.md | cortex-m-rt `-Tlink.x`, reads `memory.x` from linker search path | cortex-m-rt 0.7.7 build.rs:21–41 (writes `link.x`; link.x.in includes memory.x) | kept |
| skills/rust-domain-embedded/SKILL.md | `defmt::info!/warn!/error!`, `defmt::Format` derive, defmt `unwrap!`, `-Tdefmt.x`, `DEFMT_LOG` compile-time filter | defmt 1.2.0 src/lib.rs (macro re-exports, `unwrap!` docs at :165), tests/ui_logs_off.rs (`DEFMT_LOG`) | kept |
| skills/rust-domain-embedded/SKILL.md | `use defmt_rtt as _;` transport | defmt-rtt 1.3.1 src/lib.rs:85 (`#[defmt::global_logger]`, registered by linking the crate) | kept |
| skills/rust-domain-embedded/SKILL.md | panic-probe `print-defmt` feature | panic-probe 1.0.0 Cargo.toml:43 | kept |
| skills/rust-domain-embedded/SKILL.md | `probe-rs run --chip <CHIP>`, `probe-rs chip list` | probe-rs-tools 0.32.0 src/bin/probe-rs/main.rs:176 (`Run`), cmd/chip.rs:18 (`List`) | kept |
| skills/rust-domain-embedded/SKILL.md | `cargo size` from cargo-binutils | cargo-binutils 0.4.0 src/bin/cargo-size.rs | kept |
| skills/rust-domain-embedded/SKILL.md | targets thumbv6m (M0+), thumbv7m (M3), thumbv7em-none-eabihf (M4F/M7F), thumbv8m.main-none-eabihf (M33F) | `rustc --print target-list` (all four triples present) | kept |
| evals/domain-embedded/scaffold.sh | dependency versions/features (embassy-executor 0.10.0, embassy-rp 0.10.0, embassy-time 0.5.1, defmt 1.2.0, defmt-rtt 1.3.1, cortex-m 0.7.10, cortex-m-rt 0.7.7, panic-probe 1.0.0) | all tarballs downloaded at those versions; features present in each Cargo.toml | kept |

## Fixes made
- None in the skill, eval or code: every checked claim holds for the stated versions.
- Added `tools/forge-tools/tests/v_embedded.rs`. It covers PRD 08 behaviour that only the README/eval text claimed before: prompt and rubric text, scaffold versions and the empty starting state, skill rules, the verified API names, and the README Domains and Evals rows. The mutation check above confirms that it fails when the behaviour is broken.

## Remaining risks
- The thumbv6m firmware build, flashing and RTT are not exercised by `cargo test` (PRD 08 out of scope). The API claims were checked against source, not compiled.
- Advice quality and the `llm` grader's judgement are only covered by the single README eval run ($0.36). This validation did not re-run it.
- BOOT2 = 256 bytes comes from the RP2040 boot2 layout, not from a symbol in embassy-rp 0.10.0's source.
- `forge-verified` will drift as embassy releases; the later drift-check stage is meant to catch that.
