# Validation: final

Target: docs/prd/99-final.md (re-check of 00-core-tools.md, 00-core.md, 09-automation.md, 10-journal.md) · Date: 2026-12-07 · HEAD before fixes: bd5e22f

## Gates
| Gate | Result |
|---|---|
| fmt | PASS |
| clippy -D warnings | PASS |
| cargo test | PASS (173 passed, 0 failed, 0 ignored; 159 before this run, 166 after it, 173 after the owner-review fixes) |
| install check | PASS: `cargo install --path tools/forge-tools --root target/forge-install`; `target/forge-install/bin/forge-tools --version` prints `forge-tools 0.1.0` |

## Acceptance criteria
| AC | Test proving it | Status | Note |
|---|---|---|---|
| 00-core-tools T-1 | the three gate commands, run before and after the fixes | PASS | re-run on the final tree; the tests named in `v-tools.md` still exist and pass |
| 00-core-tools T-2 | tests/diag.rs: `dedupes_orders_and_adds_help`, `renders_only_first_three_errors`, `caps_with_omitted_line`, `ignores_non_json_and_other_reasons`, `binary_exit_codes`; tests/validation.rs: `diag_dedupes_same_error_from_lib_and_test_targets` | PASS | re-run on the final tree; the tests named in `v-tools.md` still exist and pass |
| 00-core-tools T-3 | tests/gates.rs: `fmt_failure_stops_before_later_gates`, `clean_fixture_passes_fast`, `missing_tool_is_skipped_not_passed`, `not_a_cargo_project_exits_2` | PASS | re-run on the final tree; the tests named in `v-tools.md` still exist and pass |
| 00-core-tools T-4 | tests/crate_check.rs: `ok_for_recent_release`, `stale_for_old_release`, `not_found_on_404`, `unknown_on_transport_error`, `user_agent_names_tool_and_repo` | PASS | re-run on the final tree; the tests named in `v-tools.md` still exist and pass |
| 00-core-tools T-5 | tests/domains.rs: `workspace_with_clap_and_bevy`, `each_domain_from_its_key_crate` | PASS | re-run on the final tree; the tests named in `v-tools.md` still exist and pass |
| 00-core-tools T-6 | tests/hook.rs: `manifest_blocks_new_dependency`, `manifest_blocks_version_bump`, `manifest_allows_features_removal_and_other_edits`, `manifest_git_dependency_needs_marker`, `manifest_ignores_other_files` | PASS | re-run on the final tree; the tests named in `v-tools.md` still exist and pass |
| 00-core-tools T-7 | tests/hook.rs: `stop_blocks_on_failure_then_lets_through_after_three`, `stop_passes_on_clean_fixture`; tests/validation.rs: `stop_skips_gates_when_nothing_changed_since_green_head`, `stop_runs_full_gates_after_only_a_fast_green` | PASS | re-run on the final tree; the tests named in `v-tools.md` still exist and pass |
| 00-core-tools T-8 | tests/hook.rs: `handlers_silent_outside_cargo_project` | PASS | re-run on the final tree; the tests named in `v-tools.md` still exist and pass |
| 00-core-tools T-9 | tests/models.rs: `set_strong_opus_changes_only_model_lines` | PASS | re-run on the final tree; the tests named in `v-tools.md` still exist and pass |
| 00-core AC-1 | the three gate commands, run before and after this run | PASS | re-run on the final tree; the tests named in `v-core.md` still exist and pass |
| 00-core AC-2–AC-8 | tests/diag.rs, tests/gates.rs, tests/crate_check.rs, tests/domains.rs, tests/hook.rs, tests/validation.rs (see docs/validation/v-tools.md, T-2–T-8) | PASS | re-run on the final tree; the tests named in `v-core.md` still exist and pass |
| 00-core AC-9 | tests/plugin.rs `models_set_on_real_agents_changes_only_strong_model_lines` | PASS | re-run on the final tree; the tests named in `v-core.md` still exist and pass |
| 00-core AC-10 | tests/plugin.rs `manifests_parse_without_version`, `agents_have_required_frontmatter`, `skills_follow_spec`, `no_placeholders` | PASS | re-run on the final tree; the tests named in `v-core.md` still exist and pass |
| 00-core AC-11 | tests/plugin.rs `eval_suite_is_well_formed` | PASS | re-run on the final tree; the tests named in `v-core.md` still exist and pass |
| 00-core AC-12 | tests/plugin.rs `borrow_fix_scaffold_fails_with_three_error_codes`, `new_dependency_scaffold_compiles` | PASS | re-run on the final tree; the tests named in `v-core.md` still exist and pass |
| 00-core AC-13 | README.md: "Install" (cargo install --path, marketplace add, plugin install, auto-update), "Tools" (nextest, cargo-deny, cargo-audit, cargo-machete, miri with install commands), "Model tiers" (`models set`), "Components" (hooks doc read on 2026-11-04), "Evals" (wrapper usage, plugin-evals doc date, cost, spike result), "Domains" | PASS | re-run on the final tree; the tests named in `v-core.md` still exist and pass |
| 09-automation A-1 | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` | PASS | re-run on the final tree; the tests named in `v-automation.md` still exist and pass |
| 09-automation A-2 | `tests/drift.rs`: `classifies_zero_x_and_one_x`, `lines_and_breaking_exit` (CURRENT/COMPATIBLE/BREAKING for 0.x and ≥1.0, NOT_FOUND), `not_found_alone_is_not_exit_3`, `network_failure_exits_3`, `breaking_outranks_network_failure` (exit 4), `json_output`, `write_prd_fills_template`, `repository_template_has_known_placeholders_only` | PASS | re-run on the final tree; the tests named in `v-automation.md` still exist and pass |
| 09-automation A-3 | `tests/automerge.rs`: paths (`retro_path_outside_allowed`, `drift_path_outside_allowed`); one skill (`drift_two_skills`); existing cases (`retro_existing_case_modified`, `retro_case_deleted`); drift evals (`drift_other_case_file_modified`, `drift_scaffold_of_other_domain`, `drift_new_case_added`, `drift_case_deleted`); scaffold lines (`drift_scaffold_command_changed`, `drift_scaffold_line_added`, `drift_scaffold_plain_number_changed`); new case (`retro_without_new_case`); model line (`retro_model_line_changed`, `drift_model_line_changed`, `retro_agent_body_change_keeps_model`); line limit (`retro_too_many_lines`, `drift_too_many_lines`, `line_limit_from_env`); verified (`drift_verified_unchanged`, `drift_verified_changes_more_than_versions`); happy paths (`retro_happy_path`, `drift_happy_path`); git error (`bad_revision_exits_2`) | PASS | re-run on the final tree; the tests named in `v-automation.md` still exist and pass |
| 09-automation A-4 | `tests/gate.rs`: `happy_path_and_web_selection`, `agents_change_selects_core_cases_only`, `trigger_cases_run_five_times_others_default`, `new_retro_case_passing_on_base_fails`, `head_below_threshold_fails`, `head_mean_below_base_minus_tolerance_fails`, `eval_exit_2_fails_gate`, `policy_violation_stops_before_eval`, `policy_bin_is_used_instead_of_path` | PASS | re-run on the final tree; the tests named in `v-automation.md` still exist and pass |
| 09-automation A-5 | `tests/workflows.rs`: `workflows_parse_and_pin_actions`, `secrets_only_in_step_env`, `every_merge_matches_head_commit`, `forge_auto_checks_repository_and_automerge`, `checkouts_never_persist_credentials`, `drift_jobs_are_split`, `jobs_that_run_change_code_cannot_write`, `jobs_that_can_write_run_no_repository_code`, `forge_auto_publish_has_no_checkout`, `base_tools_and_policy_come_before_change_code`, `actionlint_passes_when_installed` | PASS | re-run on the final tree; the tests named in `v-automation.md` still exist and pass |
| 09-automation A-6 | README.md "Automation", cost paragraph (line ~209) | PASS | re-run on the final tree; the tests named in `v-automation.md` still exist and pass |
| 10-journal J-1 | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` | PASS | re-run on the final tree; the tests named in `v-journal.md` still exist and pass |
| 10-journal J-2 | `tests/journal.rs`: `post_edit_records_codes_without_leaks`, `stop_records_gate_fail_loop_guard_and_domains_once`, `stop_records_detected_domains`, `manifest_block_records_crate_and_reason`, `crate_check_records_verdict`, `fixer_unresolved_records_codes_only`; `tests/v_journal.rs`: `crate_check_outside_cargo_project_writes_nothing` | PASS | re-run on the final tree; the tests named in `v-journal.md` still exist and pass |
| 10-journal J-3 | `tests/v_journal.rs`: `every_source_passes_test_side_allowlist`, `writer_drops_crate_name_of_git_dependency`; `tests/journal.rs`: `manifest_block_records_crate_and_reason` | PASS | re-run on the final tree; the tests named in `v-journal.md` still exist and pass |
| 10-journal J-4 | `tests/journal.rs`: `post_edit_records_codes_without_leaks`, `manifest_decision_unchanged_without_journal`; `tests/v_journal.rs`: `stop_and_subagent_stop_unchanged_without_journal` | PASS | re-run on the final tree; the tests named in `v-journal.md` still exist and pass |
| 10-journal J-5 | `tests/journal.rs`: `rotates_at_size_limit` | PASS | re-run on the final tree; the tests named in `v-journal.md` still exist and pass |
| 10-journal J-6 | `tests/journal.rs`: `summary_counts_projects_since_and_order`, `stop_records_gate_fail_loop_guard_and_domains_once`; `tests/v_journal.rs`: `summary_keys_crate_verdict_git_and_never_empty` | PASS | re-run on the final tree; the tests named in `v-journal.md` still exist and pass |
| 10-journal J-7 | `tests/journal.rs`: `retro_command_and_readme`; `tests/v_journal.rs`: `retro_names_candidate_failure_events` | PASS | re-run on the final tree; the tests named in `v-journal.md` still exist and pass |
| 10-journal J-8 | `tests/journal.rs`: `retro_command_and_readme`; README.md "Self-improvement" read in full | PASS | re-run on the final tree; the tests named in `v-journal.md` still exist and pass |
| 00-core-tools T-6 (owner-review gap) | tests/final_gaps.rs: `manifest_blocks_workspace_dependency_add_and_bump`, `manifest_blocks_build_dependency_add_and_bump` | PASS | block cases for `[workspace.dependencies]` and `[build-dependencies]` |
| 00-core-tools T-4 (owner-review gap) | tests/crate_check.rs: `binary_exit_code_follows_verdict` | PASS | the built binary against recorded responses on a local port: exit 0 for OK and STALE, 1 for NOT_FOUND, 3 for HTTP 500 and for a closed port |
| 00-core-tools T-6 (v-core risk) | tests/hook.rs: `manifest_blocks_multiedit_with_new_dependency` | PASS | `hooks.json` PreToolUse matches MultiEdit, and the hook denies a MultiEdit that adds a dependency |
| 99 F-1 | tests/final.rs: `f1_one_domain_skill_per_mapped_domain` | PASS | |
| 99 F-2 | tests/final.rs: `f2_eval_cases_cover_core_triggers_and_every_domain` | PASS | runs each `domain-<d>/scaffold.sh`, then `forge-tools domains` |
| 99 F-3 | tests/final.rs: `f3_readme_lists_domain_skills_and_every_eval_case` | PASS | README "Evals" got rows for the 2 core and 5 trigger cases (scores pending) |
| 99 step 6 | tests/final.rs: `core_skill_points_to_domains_without_listing_them`, `domain_descriptions_do_not_claim_other_domains` | PASS | |

## Claims checked in skill and agent text
| File | Claim | Source checked | Verdict (kept/fixed/removed) |
|---|---|---|---|
| skills/rust-forge/SKILL.md | domain skills are found through `forge-tools domains` (`skill=rust-domain-<domain>`); no domain skill is listed by name | tools/forge-tools/src/domains.rs `MAPPING` and its output line | kept |
| skills/rust-domain-*/SKILL.md | each description names only its own domain's key crates and mentions the core skill | tools/forge-tools/src/domains.rs `MAPPING` | kept |

No skill or agent text was changed in this run; the per-domain API claims were checked in the domain validation reports.

## Fixes made
- Exact-phrase checks in `tools/forge-tools/tests/v_*.rs` replaced (step 4). A local helper (`chunks`, `says_together`) checks that terms appear in one bullet or paragraph, so rewrapping or rewording keeps passing. Each replaced check and its replacement:
  - `v_desktop.rs` "A second `invoke_handler` call replaces the first" -> a bullet naming `invoke_handler` and `generate_handler!` that says one list / replace; plus absence of a clause claiming that `invoke_handler` calls add up; a negated clause, or these words about something else, is allowed (`invoke_handler_check_flags_the_wrong_claim_not_the_words`).
  - `v_desktop.rs` "camelCase by default" -> `camelCase` and "argument" in one bullet; absence of "snake_case by default".
  - `v_embedded.rs` "`platform-cortex-m` and `executor-thread`" -> both feature names, in one bullet; every mention of `arch-cortex-m` must call it older or 0.9 (regression).
  - `v_embedded.rs` "`rp2040` feature" -> `rp2040` and "feature" in one bullet.
  - `v_game.rs` "must not reach a release" -> in section 7, a bullet naming `dynamic_linking` and "release".
  - `v_game.rs` "one minor version at a time" -> "migration guide" and "minor" in one bullet.
  - `v_game.rs` reference line "before writing" -> the bullet or paragraph naming `references/bevy-testing.md` gives a reading condition (before / when / if) and mentions tests; the file name itself does not count (`reference_condition_is_not_satisfied_by_the_file_name`).
  - `v_ml.rs` "Metal on Apple Silicon", "CPU fallback" -> "Metal" + "Apple Silicon" and "CPU" + "fall" in one bullet each.
  - `v_ml.rs` "burn's default features enable no backend" -> a bullet naming burn and defaults that says "no backend" or "explicit"; plus absence of the pre-64c8add text "The defaults build CPU only." (regression).
  - `v_wasm.rs` "`wasm_js` crate feature alone" -> `getrandom`, `wasm_js` and "feature" in one bullet; no clause tells the reader to pass `--cfg getrandom_backend=...`, while naming the flag as not needed or as what older versions used is allowed (`getrandom_cfg_check_flags_the_instruction_not_the_mention`); the regression absence check "plus the backend selection" is kept.
  - `v_wasm.rs` `function_component` regression absence check kept, plus: every mention of `function_component` must call it older or an alias.
  - `v_ffi_mobile.rs` "own unit tests" -> "core crate" and "unit test" in one bullet.
  - `v_web.rs` "tower layers", "without binding a port", "version drift" -> "middleware", "tower" and "layer" in one bullet or heading; `oneshot` and "port" in one bullet; "version" and "drift" in the first section.
  - Kept as they are: API names, commands, versions, and the absence checks in `v_web.rs` (`.sqlx` at the workspace root) and `v_embedded.rs` (pre-0.10 spawn form).
  - The helpers `chunks`, `says_together` and `clauses` live in `tests/common/mod.rs`.
- New `tools/forge-tools/tests/final.rs`: F-1, F-2, F-3 and the step 6 skill-set checks.
- New `tools/forge-tools/tests/final_gaps.rs`: the v-tools owner-review gap for `[workspace.dependencies]` and `[build-dependencies]` block cases.
- README "Evals": rows for `core-borrow-fix`, `core-new-dependency` and the five trigger cases, marked pending (F-3).
- No test was deleted or ignored.
- After owner review (one commit on top of the stage run):
  - `hooks/hooks.json`: the PreToolUse matcher is `Edit|Write|MultiEdit`, so a manifest edit through MultiEdit reaches `pre-edit-manifest` (the handler already applied MultiEdit edits).
  - `forge-tools crate-check`: `FORGE_CRATES_IO_URL` replaces the `https://crates.io` base URL, which lets a test run the binary against recorded responses. `drift-check` builds its own URL and does not read the variable.
  - New tests for risks listed in earlier reports; see "Remaining risks".

## Eval suite
Not run in this stage (PRD 99 step 8): the full suite does not fit the implement time limit and is paid outside `--max-cost`. The owner runs it after acceptance and records scores, trigger hit rates and cost here and in README "Evals":

```sh
FORGE_EVAL_MAX_COST=30 scripts/plugin-eval.sh . --ablation none --json target/forge/final-eval.json
scripts/plugin-eval.sh . --tag trigger --ablation none --runs 5
```

This run created no `target/plugin-eval/` or `target/forge/final-eval.json` output (the only `target/plugin-eval/` entry, `20261106T023802`, predates this stage).

## Manual steps for the owner
1. Add the repository as a marketplace and install the plugin, in Claude Code: `/plugin marketplace add 0keanix/rust-forge`, then `/plugin install rust-forge@rust-forge`.
2. Enable marketplace auto-update: `/plugin` -> **Marketplaces** -> `rust-forge` -> enable auto-update.
3. Install the tool: `cargo install --path tools/forge-tools --locked`.
4. In the GitHub repository settings: secret `ANTHROPIC_API_KEY`, created with a spend limit in the Console; variable `FORGE_AUTOMERGE` (`on` enables automerge, anything else disables it); the three labels from `09-automation.md`: `forge-auto:retro`, `forge-auto:drift`, `needs-review`.
5. Run `drift.yml` once by hand (`gh workflow run drift.yml`), check the result, then re-enable its schedule with `gh workflow enable drift.yml`.
6. Stop automerge: set `FORGE_AUTOMERGE` to anything but `on`. Revert an automerged change: `git revert <sha>` of its `[forge-auto]` squash commit, through a normal pull request.
7. Turn the journal off: set `FORGE_JOURNAL=0` in the environment Claude Code runs in.
8. Fable fallback: if Fable is not available, switch the strong tier to Opus with `forge-tools models set --strong opus --plugin-root <path to the installed plugin>`.

## Remaining risks
Risks from earlier reports that a test could cover, and what covers them now:

| Risk | From | Covered by |
|---|---|---|
| A MultiEdit of `Cargo.toml` bypasses the PreToolUse dependency check | v-core | fixed in `hooks/hooks.json`; tests/hook.rs `manifest_blocks_multiedit_with_new_dependency` |
| `crate-check` exit codes are tested through the library only | v-tools, owner-review gap 1 | tests/crate_check.rs `binary_exit_code_follows_verdict` (needs `FORGE_CRATES_IO_URL`) |
| `pre-edit-manifest` block cases for `[workspace.dependencies]` and `[build-dependencies]` | v-tools, owner-review gap 2 | tests/final_gaps.rs, both tests |
| The stop hook outside a git repository | v-tools | tests/validation.rs `stop_outside_git_repository_runs_gates_despite_green_state`: the gates run despite a recorded green run, the gate verdicts equal those with no recorded run, no panic |
| `crate_check` journal rows in nested crates | v-journal | tests/v_journal.rs `crate_check_in_nested_crates_records_for_the_inner_project_or_nothing`: a crate inside a non-workspace crate is its own project; a crate that a parent workspace does not list records nothing; the verdict is the same |
| `forge-gate.sh` step 2 with a failing cargo gate | v-automation | tests/gate.rs `failed_cargo_gate_stops_before_eval` |

Still open:
- Description overlap is checked by key-crate names only; whether a request fires the right skill is measured by the trigger cases the owner runs (`trigger-rust-positive-2` scored 0 before this stage).
- Risks in the earlier reports that no `cargo test` can cover stay as written there: advice quality and `llm` grader scores (paid eval runs), target builds for wasm32, thumbv6m, Android and iOS, GPU backends, workflows running on GitHub, and the post-edit 120 s budget (needs a deliberately slow build).
