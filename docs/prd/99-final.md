# PRD 99: rust-forge — final integration validation

All stages (`00-core-tools.md`, `00-core.md`, `01`–`08`, `09-automation.md`, `10-journal.md` in `docs/prd/`) are
implemented and each has a validation report in `docs/validation/`. This run checks the plugin as a whole, fixes only
real defects, and writes the final report.

## Do

1. Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`.
2. Re-check every acceptance criterion of `00-core-tools.md`, `00-core.md`, `09-automation.md` and `10-journal.md`
   against the final tree; later stages may have broken earlier ones.
3. Add these whole-plugin tests if they do not exist:
   - F-1 there is exactly one `skills/rust-domain-<d>` for each domain in the `forge-tools domains` mapping
     (cli, game, ffi-mobile, ml, web, desktop, wasm, embedded), and no other `rust-domain-*` directory;
   - F-2 `evals/` has the 2 core cases, at least 5 trigger cases, and one `domain-<d>` case per domain whose scaffold
     is detected as that domain;
   - F-3 the README "Domains" section lists exactly the 8 domain skills, and the README "Evals" table has a row for
     every case.
4. Rewrite the exact-phrase checks in `tools/forge-tools/tests/v_*.rs`. A check that a skill contains a fixed
   sentence blocks every retro and drift change that rewords it (`09-automation.md` §5), because those changes may
   not edit tests. Keep each check's intent: replace "contains this sentence" with checks that survive rewording
   (key API names, versions, section topics), and keep every regression check for a defect a validation fixed as a
   check that the wrong statement is absent. Do not drop a check without saying in the report what replaced it.
5. Read all `docs/validation/*.md`. Any row not PASS, or any listed risk that a test could cover, gets a fix or a
   test now. This includes the owner-review gaps at the end of `docs/validation/v-tools.md`.
6. Check the skill set as a whole: descriptions do not overlap so much that two skills would trigger on the same
   request (a domain skill and the core skill complementing each other is intended); the core skill points to
   domain skills through `forge-tools domains`, not by listing them.
7. Install check: `cargo install --path tools/forge-tools --root target/forge-install` succeeds, and the installed
   binary answers `--version`.
8. Do not run `scripts/plugin-eval.sh` or `claude plugin eval` in this stage. The full suite (15 cases, about
   $13–20 and 35–45 minutes at 3 runs) does not fit the implement time limit and is paid outside `--max-cost`; the
   owner runs it after acceptance, together with the trigger hit rates, and records the results in
   `docs/validation/final.md` and README "Evals".
9. Write `docs/validation/final.md` in the report format of `docs/prd/validate.md`, plus:
   - a section "Eval suite" that says the suite is run by the owner after acceptance (step 8) and lists the command
     `FORGE_EVAL_MAX_COST=30 scripts/plugin-eval.sh . --ablation none --json target/forge/final-eval.json` and the
     trigger-only command `scripts/plugin-eval.sh . --tag trigger --ablation none --runs 5`; no numbers;
   - a section "Manual steps for the owner": add the repo as a marketplace and install the plugin; enable marketplace
     auto-update; install `forge-tools` with `cargo install --path tools/forge-tools --locked`; the
     `ANTHROPIC_API_KEY` secret with a spend limit, the `FORGE_AUTOMERGE` variable and the three labels from
     `09-automation.md`; re-enabling `drift.yml` (`gh workflow enable drift.yml`) after a first manual run; how to stop
     automerge and how to revert an automerged change; turning the journal off (`FORGE_JOURNAL=0`); Fable fallback
     via `models set --strong opus`.
   Commit.

## Acceptance criteria

- FV-1 fmt, clippy with `-D warnings` and `cargo test --workspace` pass.
- FV-2 Tests for F-1, F-2 and F-3 exist and pass.
- FV-3 Every acceptance criterion of the PRDs listed in step 2 has a PASS row with a named test in
  `docs/validation/final.md`.
- FV-4 The install check in step 7 passes.
- FV-5 `docs/validation/final.md` has the "Eval suite" and "Manual steps for the owner" sections of step 9, and no
  `target/plugin-eval/` or `target/forge/final-eval.json` output was created by this run.
- FV-6 No test was deleted or ignored by this run, except exact-phrase checks replaced under step 4, each named in
  the report with its replacement.

## After acceptance (owner, not this stage)

Run the full suite and the trigger cases with the commands in `final.md`. Target: every case at or above the
threshold; positive trigger hit rate at least 0.8 and negative false-positive rate at most 0.2 (`trigger-rust-positive-2`
scored 0 on `main` before this stage, see README "Automation"). A miss is fixed in the description of the skill that
should fire, never in the case, and only the trigger cases are rerun. Record scores, hit rates and cost in `final.md`
and README "Evals".
