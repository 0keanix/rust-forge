# rust-forge

A Claude Code plugin that makes Claude reliable at developing Rust: cargo quality gates enforced by hooks, compiler
diagnostics compressed for the model, a crate-verification policy against hallucinated crates and APIs,
Rust-specialised subagents and a core skill (`rust-forge`) that domain skills plug into.

## Install

1. Install the helper binary (hooks, commands and agents call it):

   ```sh
   cargo install --path tools/forge-tools
   ```

   It goes to `~/.cargo/bin`; make sure that directory is on `PATH`. If `forge-tools` is not on `PATH`, every hook
   exits 0 without output, so nothing is blocked, but no gates run either.

2. Add this repository as a marketplace and install the plugin, in Claude Code:

   ```
   /plugin marketplace add 0keanix/rust-forge
   /plugin install rust-forge@rust-forge
   ```

3. Enable marketplace auto-update: run `/plugin`, open **Marketplaces**, select `rust-forge` and enable
   auto-update. The plugin sets no `version`, so Claude Code versions it by commit SHA and every commit on `main`
   is delivered as an update.

## Tools

Required: a Rust toolchain via rustup (`cargo`, `rustfmt`, `clippy`) and `forge-tools`.

Optional, used by the gates; a missing tool makes its gate `SKIPPED`, never passed:

| Tool | Gate | Install |
|---|---|---|
| cargo-nextest | `full` (G3; falls back to `cargo test`) | `cargo install cargo-nextest --locked` |
| cargo-deny | `deps` (G7) | `cargo install cargo-deny --locked` |
| cargo-audit | `deps` (G7) | `cargo install cargo-audit --locked` |
| cargo-machete | `deps` (G7) | `cargo install cargo-machete --locked` |
| miri | `unsafe` (G6) | `rustup toolchain install nightly && rustup +nightly component add miri` |

## Components

- Hooks (`hooks/hooks.json`): PreToolUse on Edit|Write|MultiEdit → `forge-tools hook pre-edit-manifest` (blocks hand-added
  registry and git dependencies and version changes in `Cargo.toml`; `path` and `workspace = true` pass); PostToolUse on Edit|Write|MultiEdit →
  `forge-tools hook post-edit` (rustfmt and `cargo check` after `.rs` edits); Stop → `forge-tools hook stop`
  (`gates full` when Rust sources or manifests changed); SubagentStop → `forge-tools hook subagent-stop` (journal
  only, see "Self-improvement"). Written against the Claude Code hooks reference
  (https://code.claude.com/docs/en/hooks) as read on 2026-11-04.
- Commands: `/rust-forge:gates [fast|full|deps|unsafe]`, `/rust-forge:status`, `/rust-forge:retro`.
- Agents: crate-architect, implementer, compile-fixer, test-author, reviewer, unsafe-auditor, deps-guardian.
- Skill: `rust-forge` with references on error codes, LLM antipatterns, workspace layout, testing and crate policy.

## Model tiers

| Tier | Agents | Model |
|---|---|---|
| strong | crate-architect, reviewer, unsafe-auditor | `fable` |
| fixer | compile-fixer | `opus` |
| tests | test-author | `sonnet` |
| main session | implementer | `inherit` |
| cheap | deps-guardian | `haiku` |

If Fable is not available on your account, switch the strong tier to Opus (only the `model:` lines change):

```sh
forge-tools models set --strong opus --plugin-root <path to the installed plugin>
```

`--strong fable` switches back.

## Evals

The suite under `evals/` runs with `claude plugin eval`, following the plugin evals docs
(https://code.claude.com/docs/en/plugin-evals) as read on 2026-11-05. Run it only through the wrapper:

```sh
scripts/plugin-eval.sh                                   # whole suite
scripts/plugin-eval.sh . --case core-borrow-fix --runs 1
scripts/plugin-eval.sh . --tag trigger --ablation none   # trigger cases: single arm
```

The wrapper always passes `--trust-plugin --scaffold --threshold ${FORGE_EVAL_THRESHOLD:-0.8} --no-publish
--max-cost-usd ${FORGE_EVAL_MAX_COST:-15}`, pins `--model`/`--judge-model` from `FORGE_EVAL_MODEL` and
`FORGE_EVAL_JUDGE_MODEL` when set, grants `Bash`, `Edit`, `Write` and `WebFetch` for `index.crates.io`,
`static.crates.io` and `crates.io`, and exits with `claude plugin eval`'s exit code. Run trigger cases with
`--ablation none`: in a two-arm run, Skill graders do not count toward the score.

Cost: every run and every `llm` grader is a real model call billed to your account; the cost ceiling above stops
starting new runs once reached. Case tags are `core`, `trigger` and `domain`.

Sandbox spike (PRD §7.4), 2026-11-05, Claude Code 2.1.318, one run per case with `--ablation none`, about $0.2–0.3
per core case. Findings, and the setup the wrapper and the cases now use:

- `claude plugin eval` refuses a plugin directory that contains hard links, and cargo fills `target/` with them. The
  wrapper therefore evaluates a clean copy of the plugin without `target/`, `.git` and `.loki`, and writes results to
  `target/plugin-eval/<timestamp>/` unless `--output-dir` is given.
- Bash inside a run cannot build Rust. On macOS the sandbox blocks loading rustc's libraries from anywhere under
  `/Users` (a copy in `/Users/Shared` too), and cargo cannot write its registry cache. On a Linux runner (Ubuntu
  24.04, bubblewrap with the AppArmor profile from the sandboxing docs) the whole filesystem, including the case's
  working directory and `$TMPDIR`, was read-only for Bash, against what the docs describe. `git` is missing on macOS.
- The plugin's hooks run outside the sandbox, so they can build. The post-edit hook returns compiler diagnostics and
  the Stop hook runs `gates full` and writes `target/forge/state.json`. The wrapper puts the active toolchain's own
  `bin` directory first on `PATH`, because a run has a temporary HOME and rustup proxies find no toolchain there.
  `forge-tools` must be installed and on `PATH`.
- Compile evidence: `gates-pass` in `core-borrow-fix` reads `target/forge/state.json` and requires `"G3-test": "PASS"`
  and `"green": true`. It passed on a correct fix and failed where the code did not compile. Before this change the
  graders scored 1.00 on code that never compiled, because they counted a call to `forge-tools gates`, not a pass.
- `cargo add` cannot run in a run, so `core-new-dependency` checks the dependency policy only (crate-check before
  `cargo add`, no hand-written version) and has no compile grader.
- Cases that compile tell the agent through `append_system_prompt` that cargo cannot run in Bash and that the hooks
  report compiler results, so it does not spend turns fighting the sandbox.
- CI: `claude plugin eval` works on a GitHub runner with a `CLAUDE_CODE_OAUTH_TOKEN` from `claude setup-token`. There
  the default model was Sonnet while it was Opus locally, so set `FORGE_EVAL_MODEL` when scores must be comparable.

| Case | Date | Command | Score | Cost |
|---|---|---|---|---|
| `domain-cli` | 2026-11-06 | `scripts/plugin-eval.sh . --case domain-cli --runs 1 --ablation none` | 1.00 (skill fired; gates green; `llm` 3/3 PASS). The first run scored 0.50: G4 failed on a binary-only crate (fixed in 2c58cea) and the rubric asked for a visible gate pass | $0.38 |
| `domain-game` | 2026-11-06 | `scripts/plugin-eval.sh . --case domain-game --runs 1 --ablation none` | 1.00 (skill fired; gates green; `llm` 3/3 PASS). The stage's own run (also 1.00, $0.43) had no `gates-pass` grader, so it did not show whether the code built. Bevy 0.20.1 from a cold cache: whole run 216 s, Stop-hook `gates full` under 2 min of its 900 s timeout | $0.46 |
| `domain-ffi-mobile` | 2026-11-06 | `scripts/plugin-eval.sh . --case domain-ffi-mobile --runs 1 --ablation none` | 1.00 (skill fired; gates green on the host; `llm` 3/3 PASS). Not required by §7.1, but the `uniffi` 0.32.2 workspace builds on the host, so the case also grades the build. Fixture `Cargo.lock` pins only `uniffi`; the Stop hook resolved and built the rest within the run: whole run 171 s | $0.39 |
| `domain-ml` | 2026-11-25 | `scripts/plugin-eval.sh . --case domain-ml --runs 1 --ablation none` | 1.00 (skill fired; gates green on CPU; `llm` 3/3 PASS). Fixture `Cargo.lock` pins only `candle-core` 0.11.1; the Stop hook resolved and built the rest within the run: whole run 259 s | $0.93 |
| `domain-web` | 2026-11-25 | `scripts/plugin-eval.sh . --case domain-web --runs 1 --ablation none` | 1.00 (skill fired; gates green; `llm` 3/3 PASS). Run after the scaffold was changed to declare `sqlx`, `serde`, `serde_json`, `tower` and `http-body-util`: a run cannot add a dependency (PRD 00-core §7.1). Fixture `Cargo.lock` pins only `axum` 0.8.9; the Stop hook resolved and built the rest within the run: whole run 135 s | $0.45 |
| `domain-desktop` | 2026-11-25 | `scripts/plugin-eval.sh . --case domain-desktop --runs 1 --ablation none` | 1.00 (skill fired; gates green on macOS; `llm` 3/3 PASS), run after adding `graders/gates-pass.md`. §7.1 does not require it (the app crate needs WebKitGTK on Linux), but the fixture builds on macOS, where these runs happen. Earlier runs in the stage: 0.50 ($0.36) because the fixture had no `src-tauri/icons/icon.png`, which `generate_context!()` needs, and the tests landed in the app crate rather than the core; the scaffold now writes the icon and the skill asks for core tests; then 1.00 ($0.31, no build grader). Fixture `Cargo.lock` pins only `tauri` 2.12.7 and `tauri-build` 2.7.6: whole run 120 s | $0.32 |
| `domain-wasm` | 2026-11-26 | `scripts/plugin-eval.sh . --case domain-wasm --runs 1 --ablation none` | 1.00 (skill fired; host gates green; `llm` 3/3 PASS), rerun on the merged stage files: the stage's own run (also 1.00, $0.39, 144 s) started before implement had finished. The fixture declares `leptos` 0.8.23 (`csr`), `wasm-bindgen` 0.2.130 and `wasm-bindgen-test` 0.3.80, and its `Cargo.lock` pins only those; the Stop hook resolved and built the rest on the host. The wasm32 build and the browser test were not run: whole run 182 s | $0.43 |
| `domain-embedded` | 2026-12-06 | `scripts/plugin-eval.sh . --case domain-embedded --runs 1 --ablation none` | 1.00 (skill fired; host gates green; `llm` 3/3 PASS). The first run scored 0.50 ($0.48): the `pre-edit-manifest` hook denied adding the library as a path dependency, writing `firmware/.cargo/config.toml` was denied, and the gates compiled the firmware for the host. The scaffold now writes the empty `debounce` crate, the path dependency, the `.cargo/config.toml`, `memory.x` and `build.rs`, and gates the embedded dependencies behind `cfg(target_os = "none")` with a host stub `main`. The thumbv6m firmware build and flashing were not run. That second run (1.00, $0.25, 68 s) started before implement had finished; rerun on the merged files after `pre-edit-manifest` was changed to let `path` and `workspace = true` dependencies pass (cd55083), with `forge-tools` reinstalled from that commit: no hook denials, whole run 75 s | $0.36 |
| `core-borrow-fix` | not yet recorded | `scripts/plugin-eval.sh . --case core-borrow-fix` | pending: the owner runs the suite after the final stage (`docs/validation/final.md`, "Eval suite") | — |
| `core-new-dependency` | not yet recorded | `scripts/plugin-eval.sh . --case core-new-dependency` | pending: the owner runs the suite after the final stage (`docs/validation/final.md`, "Eval suite") | — |
| `trigger-rust-positive-1` | not yet recorded | `scripts/plugin-eval.sh . --case trigger-rust-positive-1 --ablation none --runs 5` | pending: the owner runs the suite after the final stage (`docs/validation/final.md`, "Eval suite") | — |
| `trigger-rust-positive-2` | not yet recorded | `scripts/plugin-eval.sh . --case trigger-rust-positive-2 --ablation none --runs 5` | pending: the owner runs the suite after the final stage (`docs/validation/final.md`, "Eval suite") | — |
| `trigger-rust-positive-3` | not yet recorded | `scripts/plugin-eval.sh . --case trigger-rust-positive-3 --ablation none --runs 5` | pending: the owner runs the suite after the final stage (`docs/validation/final.md`, "Eval suite") | — |
| `trigger-rust-negative-1` | not yet recorded | `scripts/plugin-eval.sh . --case trigger-rust-negative-1 --ablation none --runs 5` | pending: the owner runs the suite after the final stage (`docs/validation/final.md`, "Eval suite") | — |
| `trigger-rust-negative-2` | not yet recorded | `scripts/plugin-eval.sh . --case trigger-rust-negative-2 --ablation none --runs 5` | pending: the owner runs the suite after the final stage (`docs/validation/final.md`, "Eval suite") | — |

## Domains

Domain skills (`rust-domain-*`) are loaded by the domain that `forge-tools domains` detects.

- `rust-domain-cli` (domain `cli`, key crate `clap`): clap derive, config layering, errors and exit codes, human
  and `--json` output, binary tests with `assert_cmd` and `predicates`.
- `rust-domain-game` (domain `game`, key crate `bevy`): Bevy ECS, plugins, schedules and ordering, states, assets,
  `dynamic_linking` in dev builds, headless `App` tests, migration one version at a time.
- `rust-domain-ffi-mobile` (domain `ffi-mobile`, key crate `uniffi`): thin FFI crate over a pure core, UniFFI
  proc-macro or UDL, cbindgen headers, error and ownership mapping, cargo-ndk and XCFramework builds, host versus
  device checks.
- `rust-domain-ml` (domain `ml`, key crates `candle-core`, `burn`, `llama-cpp-2`): choosing candle, burn or
  llama.cpp, safetensors and GGUF, Metal and CUDA behind features with a CPU fallback, memory-mapped weights,
  tokenizers, batching, tests with tiny models or recorded fixtures, benchmarks outside the test suite.
- `rust-domain-web` (domain `web`, key crate `axum`): axum routing and typed extractors, shared state without
  `Arc<Mutex<_>>`, error types mapped to responses, tower layers, sqlx migrations and offline query data, graceful
  shutdown, `tracing`, router tests without binding a port.
- `rust-domain-desktop` (domain `desktop`, key crate `tauri`): Tauri 2 commands and IPC, least-privilege
  capabilities and permissions, managed state, logic in a Tauri-free core crate, platform build prerequisites, tests
  without a window.
- `rust-domain-wasm` (domain `wasm`, key crates `leptos`, `yew`, `wasm-bindgen`): `wasm32-unknown-unknown`, Leptos
  and Yew client-side rendering, trunk builds, feature-gating dependencies that do not build for wasm, logic in a
  shared crate tested on the host, `wasm-bindgen-test` for browser-only behaviour.
- `rust-domain-embedded` (domain `embedded`, key crates `embassy-executor`, `cortex-m`): `no_std` firmware, embassy tasks,
  timers and per-chip HAL crates, `.cargo/config.toml` targets and probe-rs runners, RTT and `defmt` logging,
  `memory.x` layout, logic in a `no_std` library crate tested on the host.

## Automation

What runs when:

- `ci.yml`, on every pull request and push to `main`: `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets -- -D warnings`, `cargo test --workspace`.
- `drift.yml`, weekly (Monday 06:00 UTC) and on manual dispatch, in three jobs. `change` (read-only token) runs
  `forge-tools drift --write-prd target/forge/drift`; on exit 4 it takes the first PRD whose branch
  `forge-auto/drift-<skill>-<crate>-<version>` does not exist and has no open PR, runs Claude Code headless on it
  with the plugin loaded, and uploads the diff. `gate` (read-only token) builds the policy binary and installs
  `forge-tools` from `main`, then applies the diff, runs the base policy and `scripts/forge-gate.sh`; its outputs
  are the verdict and the sha256 of the diff it judged. `publish` runs only when the gate exits 0: on a fresh
  checkout it checks that sha256, applies the diff, pushes the branch, opens a PR labelled `forge-auto:drift` with
  the gate summary, and merges it under the conditions below. A change the gate rejects is not published; the run
  fails and its summary shows why.
- `forge-auto.yml`, on pull requests labelled `forge-auto:retro` or `forge-auto:drift` from a branch of this
  repository (never forks), in two jobs. `gate` (read-only token) builds `forge-tools` from the base revision for
  `FORGE_POLICY_BIN`, runs the base policy, then the base revision's `scripts/forge-gate.sh <base> <head> <kind>` in
  the head checkout; its outputs are the verdict and the head commit it judged. `publish` checks out nothing: it
  comments the summary and merges or labels the PR.

A job that runs cargo, the gate or a case scaffold never has a write token, and a job with a write token runs only
`git` and `gh`: code an automatic change can reach never meets the token that could merge it.

A `forge-auto` PR is squash-merged (subject `[forge-auto] …`, body = gate summary, `--match-head-commit` with the
commit the gate checked) only when the gate exits 0, `FORGE_AUTOMERGE` is `on`, and no other `forge-auto` PR was
merged in the last 24 hours. Otherwise it gets the label `needs-review` and stays open.

`forge-tools automerge-check --base <rev> --head <rev> --kind <retro|drift>` is the policy: only `skills/`,
`agents/` and `evals/` may change, existing cases stay untouched (drift may change only version numbers and
`checksum = "…"` values in its domain case's `scaffold.sh`), agents' `model:` lines stay unchanged, and the diff
stays within `FORGE_AUTOMERGE_MAX_LINES` (default 200). No checkout keeps credentials; the write token exists only in
the step that pushes. Until the exact-phrase checks in `tools/forge-tools/tests/v_*.rs` are replaced, a change that
rewords skill text can fail the gate's `cargo test` and go to `needs-review`.

Secrets and variables (repository settings):

| Name | Kind | Use |
|---|---|---|
| `ANTHROPIC_API_KEY` | secret | Claude credential for headless Claude Code and `claude plugin eval`. Create it with a spend limit set in the Console: the drift agent holds this key while it reads changelogs and migration guides written by others, and the limit caps what a hijacked run can spend |
| `FORGE_AUTOMERGE` | variable | `on` enables automerge; anything else disables it |
| `FORGE_EVAL_MODEL` | variable, optional | model for eval runs (default `claude-opus-5-5`, as the local measurements) |
| `FORGE_EVAL_JUDGE_MODEL` | variable, optional | judge model for eval runs |
| `FORGE_EVAL_MAX_COST` | variable, optional | per-call cost ceiling of `scripts/plugin-eval.sh` (default 15) |

Labels, created once (`gh label create <name>`): `forge-auto:retro`, `forge-auto:drift`, `needs-review`. The
workflows add them and fail when one is missing.

Turn automerge off: set `FORGE_AUTOMERGE` to `off`. Revert an automerged change: `git revert` the `[forge-auto]`
commit and push; the revert is itself a release. Installs receive a merge to `main` only when marketplace
auto-update is enabled (the plugin has no `version` field).

Hook-driven builds inside `claude plugin eval` were measured on macOS only; the first gate run on a Linux runner is
their first check on Linux.

Cost per gate run, measured once (A-6, 2026-12-06, macOS, local `scripts/forge-gate.sh main HEAD retro`, agent and
judge `claude-opus-5-5`): $7.60 and 19 minutes for a throwaway change that added a trivial retro case and edited one
line of `rust-domain-cli`. That selected `domain-cli` and the five trigger cases on base and head plus the new case on
base, 14 eval calls at 3 runs: `domain-cli` about $1.27 per revision, each trigger case about $0.35–0.50. Outcome: not
eligible, as it should be for this change (the new case scored 0 on head as on base, so it showed no fix). The run also
showed two things that keep any skill change from passing today:

- `trigger-rust-positive-2` scores 0 on `main` (no skill fires for a "how should I add a subcommand" question), and
  every skill change selects the trigger cases, so every such gate fails the threshold. The final stage measures and
  fixes trigger hit rates.
- Trigger scores at 3 runs are noisy: `trigger-rust-positive-1` went from 1 to 0.33 between base and head with no
  related change, which moved the mean by more than `FORGE_GATE_TOLERANCE`. The gate now runs trigger cases 5 times
  (`FORGE_GATE_TRIGGER_RUNS`), which raises the cost of a gate like this one to about $10.

## Self-improvement

While the plugin works in your Rust projects, `forge-tools` appends structured signals to a journal, and
`/rust-forge:retro` turns signals that repeat across projects into small, eval-proven fixes to skill and agent text,
delivered as `forge-auto:retro` pull requests.

What it records, one JSON line per event with `v`, `ts` (UTC), `project` (a random id stored in
`target/forge/project-id` of each project) and `event`:

| event | written by | fields |
|---|---|---|
| `edit_check_fail` | post-edit hook | `codes` |
| `gate_fail` | stop hook | `gate`, `codes`, `lints` |
| `stop_loop_guard` | stop hook | `gates` |
| `manifest_block` | pre-edit-manifest hook | `reason`; `crate` except for a git dependency |
| `crate_check` | `forge-tools crate-check`, inside a cargo project only | `crate`, `verdict` |
| `fixer_unresolved` | subagent-stop hook (compile-fixer returned `UNRESOLVED`) | `codes` |
| `domains` | stop hook, once per session, when a domain is detected | `domains` |

`codes` are only error codes (`E0308`), `lints` only `clippy::<name>`, `crate` only valid crate names. It never
records messages, file paths, source code or prompts, nor the name of a git dependency. Journal writes never change a hook's decision or output, and
a failed write is ignored.

Where it lives: `$CLAUDE_PLUGIN_DATA/journal.jsonl` (the plugin's data directory, kept across plugin updates);
`FORGE_JOURNAL_PATH` overrides it. At 5 MB the file is renamed to `journal.1.jsonl` (replacing an older one) and a
new one starts.

Turn it off: set `FORGE_JOURNAL=0`. Nothing is written either when neither `CLAUDE_PLUGIN_DATA` nor
`FORGE_JOURNAL_PATH` is set.

Inspect it: `forge-tools journal summary [--since <days>] [--json]` (default 30 days) aggregates counts, distinct
projects, first and last seen per event and code, lint, gate, domain or crate (`<crate>:<verdict>` for `crate_check`).

Run retro: in a checkout of this repository on `main`, with `forge-tools` on `PATH` and the journal reachable, run
`/rust-forge:retro`. It picks failure patterns (not `domains` rows, not `crate_check` with `OK`) with count ≥ 3 seen in ≥ 2 projects, writes a reproducing case
`evals/retro-<date>-<slug>/`, edits only `skills/` or `agents/`, runs `scripts/forge-gate.sh main HEAD retro`
(about $10 per run, see "Automation") and opens the PR. Only event, key, count and project counts from the journal
appear in that PR.
