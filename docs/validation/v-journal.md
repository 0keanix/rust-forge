# Validation: v-journal

Target: docs/prd/10-journal.md · Date: 2026-12-07 · HEAD before fixes: 08721d5b0e221c476c856ea3b284ab7b1a471ab3

The implementation (71dd6b6) predates the PRD amendment 08721d5 (no git dependency names, `<crate>:<verdict>` keys,
no empty keys, `domains` only when detected, failure-only retro candidates). Gates passed before fixes, but the code
did not meet the amended §2–§4; the stage tests pinned the old behaviour.

## Gates
| Gate | Result |
|---|---|
| fmt | PASS (before and after fixes) |
| clippy -D warnings | PASS (before and after fixes) |
| cargo test | PASS (159 passed after fixes; 153 before, all passing) |

## Acceptance criteria
| AC | Test proving it | Status | Note |
|---|---|---|---|
| J-1 | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` | PASS | no test file other than `tests/journal.rs` changed since v-automation (`git diff cd9275c 08721d5`) |
| J-2 | `tests/journal.rs`: `post_edit_records_codes_without_leaks`, `stop_records_gate_fail_loop_guard_and_domains_once`, `stop_records_detected_domains`, `manifest_block_records_crate_and_reason`, `crate_check_records_verdict`, `fixer_unresolved_records_codes_only`; `tests/v_journal.rs`: `crate_check_outside_cargo_project_writes_nothing` | PASS | each event driven through the binary or `check_and_record` with `FORGE_JOURNAL_PATH` |
| J-3 | `tests/v_journal.rs`: `every_source_passes_test_side_allowlist`, `writer_drops_crate_name_of_git_dependency`; `tests/journal.rs`: `manifest_block_records_crate_and_reason` | PASS | allowlist and value checks are written in the test, independent of `journal::line_is_valid`; leak list covers abs path, source line, message, git dep name and URL. Failed before the fix (git dep name was written) |
| J-4 | `tests/journal.rs`: `post_edit_records_codes_without_leaks`, `manifest_decision_unchanged_without_journal`; `tests/v_journal.rs`: `stop_and_subagent_stop_unchanged_without_journal` | PASS | off / unset / unwritable (`/dev/null/...`) for all four hooks; stop output compared with the gate log's timestamp normalised |
| J-5 | `tests/journal.rs`: `rotates_at_size_limit` | PASS | `Journal::at(path, 300)` injects the limit |
| J-6 | `tests/journal.rs`: `summary_counts_projects_since_and_order`, `stop_records_gate_fail_loop_guard_and_domains_once`; `tests/v_journal.rs`: `summary_keys_crate_verdict_git_and_never_empty` | PASS | `serde:OK` and `serde:STALE` are separate rows; git block keyed `git_dependency`; empty `codes`/`gates` produce no row; no `domains` line without a detected domain. Failed before the fix |
| J-7 | `tests/journal.rs`: `retro_command_and_readme`; `tests/v_journal.rs`: `retro_names_candidate_failure_events` | PASS | step 1 now lists the failure events, `crate_check` other than `OK`, and that `domains` rows are not patterns. Failed before the fix |
| J-8 | `tests/journal.rs`: `retro_command_and_readme`; README.md "Self-improvement" read in full | PASS | table updated for git dependency, `crate_check` scope, `domains` condition, `<crate>:<verdict>` key |

## Claims checked in skill and agent text
PRD 10 touches no skill or agent file and adds no eval case; the text it adds is `commands/retro.md`,
`hooks/hooks.json` and the README section.

| File | Claim | Source checked | Verdict (kept/fixed/removed) |
|---|---|---|---|
| commands/retro.md | candidates: count ≥ 3, ≥ 2 projects | PRD 10 §4 step 1 | kept |
| commands/retro.md | candidates limited to failure events; `domains` rows are context | PRD 10 §4 step 1 (amended in 08721d5) | fixed (was missing) |
| commands/retro.md | frontmatter `description`, `argument-hint`, `allowed-tools` | Claude Code slash-command frontmatter fields, same set as `commands/gates.md`; YAML parsed by `retro_command_and_readme` | kept |
| commands/retro.md | `forge-tools journal summary --json` exists with `--since` | `src/main.rs` subcommand; `summary_counts_projects_since_and_order` | kept |
| commands/retro.md | `scripts/forge-gate.sh main HEAD retro`, about $10 per run | `scripts/forge-gate.sh` argument order; README "Automation" | kept |
| commands/retro.md | `scripts/plugin-eval.sh . --case <name> --ablation none` | PRD 10 §4 step 4; flags accepted by `scripts/plugin-eval.sh` | kept |
| hooks/hooks.json | `SubagentStop` runs `forge-tools hook subagent-stop`, guarded by `command -v` | `hooks_json_wires_subagent_stop`; Claude Code hooks reference (SubagentStop event, `agent_type`, `last_assistant_message`, `agent_transcript_path` input fields) | kept |
| README.md | `manifest_block` fields `crate`, `reason` | PRD 10 §2 table | fixed: no `crate` for a git dependency |
| README.md | `crate_check` written by crate-check | PRD 10 §2; `crate_check_outside_cargo_project_writes_nothing` | fixed: inside a cargo project only |
| README.md | `domains` once per session | PRD 10 §2; `stop_records_gate_fail_loop_guard_and_domains_once` | fixed: only when a domain is detected |
| README.md | summary keys per code, lint, gate or crate | PRD 10 §3; `summary_keys_crate_verdict_git_and_never_empty` | fixed: adds domain and `<crate>:<verdict>` |
| README.md | retro picks count ≥ 3 in ≥ 2 projects | PRD 10 §4 step 1 | fixed: failure patterns only |
| README.md | location, `FORGE_JOURNAL_PATH`, `FORGE_JOURNAL=0`, 5 MB rotation | `src/journal.rs` `Journal::from_env`, `MAX_BYTES`; J-4/J-5 tests | kept |

## Fixes made
- `src/journal.rs` `sanitize`: a `manifest_block` with reason `git_dependency` never carries `crate` (PRD §2, J-3);
  `line_is_valid` rejects such a line with a crate. Covered by `writer_drops_crate_name_of_git_dependency`,
  `every_source_passes_test_side_allowlist`, `manifest_block_records_crate_and_reason`.
- `src/journal.rs` `keys`: `crate_check` key is `<crate>:<verdict>`; a `manifest_block` without crate is keyed
  `git_dependency`; empty keys are dropped instead of producing an empty-key row (PRD §3, J-6). Covered by
  `summary_keys_crate_verdict_git_and_never_empty`, `summary_counts_projects_since_and_order`.
- `src/hook.rs` `journal_domains`: no `domains` line when no domain is detected (PRD §2, J-6). Covered by
  `stop_records_gate_fail_loop_guard_and_domains_once`.
- `commands/retro.md` step 1: failure-only candidates and `domains` as context (PRD §4, J-7). Covered by
  `retro_names_candidate_failure_events`.
- README "Self-improvement": aligned with the above (J-8).
- `tests/journal.rs`: three assertions that pinned pre-amendment behaviour changed to the amended PRD
  (git dependency recorded without crate; no empty `domains` line; key `serde:STALE`). No assertion removed or
  loosened beyond that; no test ignored or deleted.
- New `tests/v_journal.rs`: test-side allowlist (J-3), J-4 for stop and subagent-stop, `crate_check` outside a
  cargo project, summary keys, retro candidate events.

## Remaining risks
- The SubagentStop input field names (`agent_type`, `last_assistant_message`, `agent_transcript_path`) and the
  command frontmatter fields could not be re-fetched from the Claude Code docs in this run (no network); they are
  checked against the repository's existing hook/command conventions and tests only.
- Retro's quality (choosing the right skill text, writing reproducing cases) is advice to Claude and is not provable
  by tests; only its wording is checked.
- `crate_check` locates the project with `cargo locate-project`; behaviour in odd layouts (nested non-workspace
  crates) is untested.
- Journal leak protection relies on allowlists of value shapes; a crate name that is itself sensitive (a private
  registry crate, not a git dependency) is still recorded by design of PRD §2.
