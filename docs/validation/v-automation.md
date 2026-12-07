# Validation: v-automation

Target: docs/prd/09-automation.md · Date: 2026-12-07 · HEAD before fixes: fc3bf33

## Gates
| Gate | Result |
|---|---|
| fmt | PASS |
| clippy -D warnings | PASS |
| cargo test | PASS (135 passed; before fixes: FAIL, `workflows::actionlint_passes_when_installed`) |

## Acceptance criteria
| AC | Test proving it | Status | Note |
|---|---|---|---|
| A-1 | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` | PASS | Failed before this run: actionlint (installed locally, 1.7.12) reported SC2337 in `forge-auto.yml`; fixed. Core and eval suite tests unchanged since 6ecf96f (`git diff --stat` on `tests/` shows only new files plus `v_cli.rs`, see Fixes). |
| A-2 | `tests/drift.rs`: `classifies_zero_x_and_one_x`, `lines_and_breaking_exit` (CURRENT/COMPATIBLE/BREAKING for 0.x and ≥1.0, NOT_FOUND), `not_found_alone_is_not_exit_3`, `network_failure_exits_3`, `breaking_outranks_network_failure` (exit 4), `json_output`, `write_prd_fills_template`, `repository_template_has_known_placeholders_only` | PASS | Recorded `HttpClient`, no network. PRD asserted to contain skill, crate, both versions, scaffold path and no `{{`. |
| A-3 | `tests/automerge.rs`: paths (`retro_path_outside_allowed`, `drift_path_outside_allowed`); one skill (`drift_two_skills`); existing cases (`retro_existing_case_modified`, `retro_case_deleted`); drift evals (`drift_other_case_file_modified`, `drift_scaffold_of_other_domain`, `drift_new_case_added`, `drift_case_deleted`); scaffold lines (`drift_scaffold_command_changed`, `drift_scaffold_line_added`, `drift_scaffold_plain_number_changed`); new case (`retro_without_new_case`); model line (`retro_model_line_changed`, `drift_model_line_changed`, `retro_agent_body_change_keeps_model`); line limit (`retro_too_many_lines`, `drift_too_many_lines`, `line_limit_from_env`); verified (`drift_verified_unchanged`, `drift_verified_changes_more_than_versions`); happy paths (`retro_happy_path`, `drift_happy_path`); git error (`bad_revision_exits_2`) | PASS | Every rule × kind of the §4 table has a test on a temporary git repository; each asserts exit 1 and the named `VIOLATION: <rule>`. |
| A-4 | `tests/gate.rs`: `happy_path_and_web_selection`, `agents_change_selects_core_cases_only`, `trigger_cases_run_five_times_others_default`, `new_retro_case_passing_on_base_fails`, `head_below_threshold_fails`, `head_mean_below_base_minus_tolerance_fails`, `eval_exit_2_fails_gate`, `policy_violation_stops_before_eval`, `policy_bin_is_used_instead_of_path` | PASS | Real `scripts/forge-gate.sh` and `scripts/plugin-eval.sh` with stub `claude`, `cargo`, `forge-tools` first on `PATH`; selection asserted as the exact sorted list of evaluated cases, so an extra case fails the test. |
| A-5 | `tests/workflows.rs`: `workflows_parse_and_pin_actions`, `secrets_only_in_step_env`, `every_merge_matches_head_commit`, `forge_auto_checks_repository_and_automerge`, `checkouts_never_persist_credentials`, `drift_jobs_are_split`, `jobs_that_run_change_code_cannot_write`, `jobs_that_can_write_run_no_repository_code`, `forge_auto_publish_has_no_checkout`, `base_tools_and_policy_come_before_change_code`, `actionlint_passes_when_installed` | PASS | actionlint failed at HEAD fc3bf33; passes after the fix. |
| A-6 | README.md "Automation", cost paragraph (line ~209) | PASS | Text-only, owner run: README records the 2026-12-06 local gate run and its cost; not re-run here (paid). |

Behaviour from PRD §6 outside A-5, newly covered by `tests/v_automation.rs`: ci.yml triggers and the three gate
commands (`ci_runs_gates_on_pull_requests_and_main`), `ubuntu-latest` everywhere (`every_job_runs_on_ubuntu_latest`),
bubblewrap/socat/Tauri packages and the `FORGE_EVAL_MODEL` default in gate jobs
(`gate_jobs_install_linux_packages_and_pin_eval_model`), `labeled`/`synchronize` and weekly cron + dispatch
(`triggers_match_prd`), squash merge with `[forge-auto]` subject, summary body, 24-hour window and `needs-review`
fallback (`publish_squashes_with_forge_auto_subject_and_merge_window`).

## Claims checked in skill and agent text
PRD 09 changes no file under `skills/` or `agents/` (`git diff --stat 6ecf96f..HEAD -- skills agents` is empty) and
adds no eval case. The concrete claims it introduced live in workflows and README:

| File | Claim | Source checked | Verdict (kept/fixed/removed) |
|---|---|---|---|
| .github/workflows/*.yml | `actions/checkout@3d3c42e5…` is v7.0.1 | `git ls-remote https://github.com/actions/checkout refs/tags/v7.0.1` | kept |
| .github/workflows/drift.yml, forge-auto.yml | `actions/setup-node@8fccf151…` is v7.2.0 | `git ls-remote` on actions/setup-node | kept |
| .github/workflows/drift.yml, forge-auto.yml | `actions/upload-artifact@cf430e03…` is v7.0.2 | `git ls-remote` on actions/upload-artifact | kept |
| .github/workflows/drift.yml, forge-auto.yml | `actions/download-artifact@9000827c…` is v8.0.2 | `git ls-remote` on actions/download-artifact | kept |
| .github/workflows/*.yml | `dtolnay/rust-toolchain@39008827…` is `stable` | `git ls-remote` on dtolnay/rust-toolchain `refs/heads/stable` | kept |
| .github/workflows/drift.yml, forge-auto.yml | `@anthropic-ai/claude-code@2.1.337` exists | `npm view @anthropic-ai/claude-code@2.1.337 version` | kept |
| .github/workflows/drift.yml | `claude -p … --plugin-dir . --permission-mode acceptEdits --allowedTools …` | `claude --help` of Claude Code 2.1.337 | kept |
| .github/workflows/drift.yml, forge-auto.yml | Tauri 2 Linux packages `libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev` | tauri-apps/tauri-docs `v2/src/content/docs/start/prerequisites.mdx` | kept |
| README.md "Automation" | `ANTHROPIC_API_KEY` authenticates headless Claude Code | https://code.claude.com/docs/en/authentication | kept |
| .github/workflows/forge-auto.yml | label detection `echo "$LABELS" \| grep -q` | actionlint 1.7.12 / shellcheck SC2337 (race under pipefail) | fixed |

## Fixes made
- `.github/workflows/forge-auto.yml` "Kind from label": `echo "$LABELS" | grep -q …` replaced by
  `grep -q … <<< "$LABELS"`. Under `pipefail` an early `grep -q` exit can make `echo` fail with SIGPIPE and flip the
  kind; actionlint flagged it (SC2337) and A-5 requires actionlint to pass. Covered by
  `workflows::actionlint_passes_when_installed` (failed before, passes after).
- Added `tools/forge-tools/tests/v_automation.rs` for the §6 workflow behaviours listed above, which no test checked.
- Reviewed the only change to a pre-existing test since 6ecf96f: `v_cli.rs::lib_crate_still_runs_doctests`
  (commit 928c76d) now also accepts `FAIL G3-test` naming the doctest `src/lib.rs - add_one` when cargo-nextest is
  absent. It still requires a non-zero exit, the failing doctest by name and no `SKIPPED G4-doctest`, so it still
  fails if doctests stop running; kept. No `#[ignore]`, no `#[allow]` without a reason, no fixture edits found.

## Remaining risks
- Workflows were checked statically only; nothing here ran them on GitHub. The first Linux gate run is still the first
  check of hook-driven builds on Linux (README says so).
- `drift.yml` `change` job checks remote branches with `git ls-remote origin` after a checkout without persisted
  credentials; this works for a public repository, not proven for a private one.
- `forge-gate.sh` step 2 (cargo gates) is stubbed in `gate.rs`; no test makes a stub `cargo` fail to prove the gate
  stops there (the script's `finish 1 "not eligible: cargo … failed"` was read, not tested).
- Gate quality (threshold 0.8, tolerance 0.05, 5 trigger runs) rests on the owner's live measurements in README, not
  on tests.
