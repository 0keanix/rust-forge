# PRD 09: rust-forge — self-update: drift check, eval gate, CI and automerge

Builds on `00-core-tools.md`, `00-core.md` and the domain stages `01`–`08` (all implemented). Read `00-core.md`
§4, §7, §8 and §10 first.

## 1. Goal

Keep the plugin current without the owner doing the routine work, while making it impossible for an automatic
change to weaken the checks that judge it:

- a deterministic drift check finds domain skills whose verified crate versions fell behind a breaking release;
- a weekly GitHub Actions job turns one drift finding into a change and a pull request;
- every `forge-auto` pull request goes through a deterministic policy check and the eval gate, and is merged
  automatically when both pass and automerge is switched on;
- because the plugin has no `version` field (`00-core.md` §4), each merge to `main` reaches installs through
  marketplace auto-update.

The next stage (`10-journal.md`) adds a second source of `forge-auto` pull requests (retro). Build the gate so it
serves both kinds.

## 2. Deliver

```
tools/forge-tools/src/...            # drift, automerge-check
docs/prd/templates/drift-update.md   # PRD template filled by `drift --write-prd`
scripts/forge-gate.sh                # the eval gate, used by CI and by retro
.github/workflows/ci.yml
.github/workflows/forge-auto.yml
.github/workflows/drift.yml
README.md                            # "Automation" section
```

## 3. `forge-tools drift [--json] [--write-prd <dir>]`

- Reads `metadata.forge-verified` from every `skills/rust-domain-*/SKILL.md` (format from `00-core.md` AC-10).
- For each crate, gets the newest stable version from crates.io through the same HTTP trait as `crate-check`
  (recorded responses in tests, no network).
- Classifies each pair: `CURRENT`; `COMPATIBLE` (newer, semver-compatible: same major for ≥1.0, same minor for
  0.x); `BREAKING` (newer and not compatible); `UNKNOWN` (crate not found or network failure).
- Prints one line per pair: `<skill> <crate> <verified> -> <newest> <class>`; `--json` prints the same as a JSON
  array.
- `--write-prd <dir>` writes one PRD per `BREAKING` pair, `<dir>/drift-<skill>-<crate>-<newest>.md`, from
  `docs/prd/templates/drift-update.md` with the skill, crate, old and new version filled in.
- Exit codes: 4 at least one `BREAKING` (even when other crates failed on the network: a found break must not hide
  behind an unrelated failure); otherwise 3 any `UNKNOWN` caused by a network failure; otherwise 0.

`docs/prd/templates/drift-update.md`: a PRD for one skill and one crate. It asks to update the skill text to the new
version using the crate's official changelog or migration guide (one version step at a time when several were
skipped), set `metadata.forge-verified` to the new version, update the version (and the `Cargo.lock` checksum) pinned by that domain's
eval case `scaffold.sh`, and change nothing outside that skill directory and that one file (§4 enforces this).
Its acceptance criteria are the domain criteria D-1–D-4 plus: the new `metadata.forge-verified` version equals the
target version.

## 4. `forge-tools automerge-check --base <rev> --head <rev> --kind <retro|drift>`

Deterministic policy over `git diff --name-status base...head`. Prints every violated rule; exits 0 when eligible,
1 when not, 2 on git errors.

| Rule | retro | drift |
|---|---|---|
| Changed paths are only under `skills/`, `agents/` and `evals/` | ✓ | ✓ |
| Changes under `skills/` touch exactly one skill directory | — | ✓ |
| No file of an existing case is modified or deleted, and no case directory is deleted | ✓ | — |
| Under `evals/` only `scaffold.sh` of the existing `domain-<d>` case changes, where `<d>` is the touched skill's domain; no case is added or deleted | — | ✓ |
| In that `scaffold.sh` every changed line differs from its old line only in version numbers or a `checksum = "…"` value | — | ✓ |
| At least one new case directory is added under `evals/` | ✓ | — |
| The `model:` line of every agent is unchanged | ✓ | ✓ |
| Total added plus deleted lines ≤ `FORGE_AUTOMERGE_MAX_LINES` (default 200) | ✓ | ✓ |
| For drift: the touched skill's `metadata.forge-verified` changed, and only versions changed | — | ✓ |

The path and case rows exist so an automatic change can never edit the gate that judges it: CI, hooks, tools,
scripts, PRDs and existing cases are out of reach (a reworded `prompt.md` could make a case easier as surely as an
edited grader). Drift must update the version its domain case's scaffold pins, so that one file is the exception, and only in
versions and checksums: the gate executes every scaffold it selects, so a scaffold an agent wrote must not carry
anything else. The line
limit keeps automatic changes small enough to read in the history. Explain each default in a comment where it is defined.

## 5. `scripts/forge-gate.sh <base-rev> <head-rev> <retro|drift>`

Runs in a checkout of the head revision. Steps, stopping at the first failure:

1. `automerge-check --base <base> --head <head> --kind <kind>`, run by the binary in `FORGE_POLICY_BIN` when set,
   otherwise `forge-tools` on `PATH`. The workflows set it to a `forge-tools` built from base: the policy that
   judges a change must not come from that change. Once the base policy passes, tools, scripts and CI are unchanged
   on head, so the remaining steps may run from the head checkout.
2. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
3. Retro only: for each new case directory, create a worktree of base under `target/forge/gate/`, copy the new case
   into its `evals/`, and run `scripts/plugin-eval.sh <worktree> --case <name> --ablation none --json <file>`. Each
   new case must score below the threshold on base. A case that already passes on base does not show a gap, so the
   change is not proven.
4. Run the affected cases on head and on base with `--ablation none --json`, one `scripts/plugin-eval.sh` call per
   case. Affected cases, from `git diff --name-status base...head`:
   - a change under `skills/rust-domain-<d>/` selects `domain-<d>`;
   - a change under `skills/rust-forge/` or `agents/` selects every `core-*` case;
   - any change under `skills/` also selects every `trigger-*` case, since a description may change;
   - every case directory added under `evals/` is selected on head (step 3 already ran it on base).
   The full suite is not run: 15 cases at the default 3 runs cost about $13 per revision, twice per gate, and the
   wrapper's per-call ceiling (`FORGE_EVAL_MAX_COST`, default 15) would turn that into exit 2 and a failed gate.
   Explain this where the selection is defined. Trigger cases run `FORGE_GATE_TRIGGER_RUNS` times (default 5), the
   others at their default: a trigger case scores the share of runs in which the skill fired, and the first live gate
   run (README "Automation") saw one flip at 3 runs move the mean by more than the tolerance. Every selected case
   must reach the threshold on head, and the mean
   head score over the cases that exist on both revisions must be at least the base mean minus
   `FORGE_GATE_TOLERANCE` (default 0.05: three runs with 2-of-3 judge votes make single scores noisy, and a small
   allowance stops noise from blocking every change; a larger drop is a real regression).
5. Any `claude plugin eval` exit code 2 (partial: cost ceiling or credentials) fails the gate.

Until the final stage (`99-final.md`) replaces the exact-phrase checks in `tools/forge-tools/tests/v_*.rs`, a retro or
drift change that rewords skill text can fail step 2. The gate then reports not eligible and the pull request goes to
`needs-review`. That is expected: do not widen the allowed paths in §4 to let automatic changes edit tests.

Scores and cost come from the `claude plugin eval` result file: `.aggregates.overallScore` per call (one case per
call) and `.costUsd`. Test fixtures use that real shape.

Prints a markdown summary (rule results, per-case scores on base and head, overall scores, cost) to stdout and to
`target/forge/gate/summary.md`. Exit 0 eligible, 1 not eligible, 2 infrastructure error.

## 6. Workflows

Read the current GitHub Actions docs and the Claude Code docs for CI install, authentication
(https://code.claude.com/docs/en/authentication) and headless mode before writing them. Pin action versions.
All workflows run on `ubuntu-latest`. Linux runners need `bubblewrap` and `socat` for the eval sandbox (per the
plugin-evals docs); install them. Jobs that run the gate also install the Linux system packages from the Tauri 2
prerequisites guide (WebKitGTK 4.1 and the rest), because the `domain-desktop` case grades a build of a Tauri app
crate, and `forge-tools` from the checked-out head with `cargo install --path tools/forge-tools --locked`, because
the plugin's hooks call `forge-tools` from `PATH` (README "Evals"). Hook-driven builds inside `claude plugin eval` were
measured on macOS only; the first gate run on the runner is their first check on Linux, and README "Automation" says
so. The gate jobs set `FORGE_EVAL_MODEL` from a repository variable of that name, defaulting to `claude-opus-5-5`:
without a pin CI ran on a different model than the local measurements in README "Evals".

- `ci.yml`: on pull requests and pushes to `main`: fmt, clippy with `-D warnings`, `cargo test --workspace`.
Every job that runs code coming with a change (cargo, plugin hooks, case scaffolds, the agent) has a read-only token
and publishes nothing; every job that holds a write token runs nothing from the change. Code run by the gate could
otherwise leave a git hook or a fake `git`/`gh` on `PATH` for a later step that holds the token.

- `forge-auto.yml`: on `pull_request` (labeled, synchronize) when the PR has label `forge-auto:retro` or
  `forge-auto:drift` and its head branch is in this repository (never forks). Two jobs.
  - `gate` (`contents: read`): checks out base and head, builds `forge-tools` from base for `FORGE_POLICY_BIN`, runs
    the base policy before anything of head is built, then installs Rust, Claude Code and `forge-tools` from head (for
    the hooks) and runs the base checkout's `scripts/forge-gate.sh` from the head directory. Outputs the verdict and
    the head commit it judged, and uploads the summary.
  - `publish` (`contents: write`, `pull-requests: write`): no checkout, `gh` only. Posts the summary as a PR comment
    and merges with squash when all of these hold: gate exit 0; repository variable `FORGE_AUTOMERGE` is `on`; no
    other `forge-auto` PR was merged in the last 24 hours. The merge passes `--match-head-commit` with the commit the
    gate judged. The squash commit subject starts with `[forge-auto]` and the body carries the gate summary.
    Otherwise it adds label `needs-review` and leaves the PR open.
- `drift.yml`: weekly cron plus `workflow_dispatch`, in three jobs, so the agent that reads outside text (changelogs,
  migration guides) never holds a write token and never runs in the job that judges it.
  - `change` (`contents: read`): runs `forge-tools drift --write-prd target/forge/drift`. When exit code is 4, takes
    the first PRD whose branch `forge-auto/drift-<skill>-<crate>-<version>` does not exist and has no open PR (one
    change per week keeps cost and review load bounded; a pair already in flight would be paid for twice). Runs
    Claude Code headless on that PRD with the plugin loaded and a step timeout. Uploads the `git diff` and the branch
    name as an artifact.
  - `gate` (`contents: read`): checks out main, builds the policy binary and installs `forge-tools` from main before
    applying the patch, applies it, runs the base policy and `scripts/forge-gate.sh main HEAD drift`. Outputs the
    verdict and the sha256 of the patch it judged.
  - `publish` (`contents: write`, `pull-requests: write`), only on gate exit 0: fresh checkout of main, checks the
    patch against the judged sha256, applies it, commits, pushes, opens the PR with label `forge-auto:drift` and the
    summary, and applies the merge conditions of `forge-auto.yml`, including `--match-head-commit`. git and gh only.
    It merges itself because pull requests opened with the default `GITHUB_TOKEN` do not start other workflows.
- In every workflow: pin each action to a full commit SHA with the version in a comment (a tag can be moved), pin
  the Claude Code npm package to an exact version, check out with `persist-credentials: false` (a push passes the
  token in that one command), and put each secret only in the `env` of the steps that use it, never at job or
  workflow level.
- The labels `forge-auto:retro`, `forge-auto:drift` and `needs-review` are created once by the owner; README says so.
- Secrets and variables, documented in README: `ANTHROPIC_API_KEY` (a key with a spend limit set in the Console: the
  drift agent holds it while reading outside text), `FORGE_AUTOMERGE`
  (`on` to enable, anything else disables automerge), optional `FORGE_EVAL_MODEL`, `FORGE_EVAL_JUDGE_MODEL`,
  `FORGE_EVAL_MAX_COST`.

## 7. README "Automation"

What runs when; secrets and the variable; how to turn automerge off (`FORGE_AUTOMERGE` to `off`); how to revert an
automerged change (`git revert` the `[forge-auto]` commit; the revert is itself a release); that installs receive a
merge only when marketplace auto-update is enabled; a line "Cost per gate run: not measured yet" that the owner
replaces after the first live run (A-6).

## 8. Acceptance criteria

All verified by `cargo test --workspace`, offline, unless stated. Tests never call the real `claude`.

- A-1 fmt, clippy with `-D warnings`, `cargo test --workspace` pass; the core structure and eval suite tests pass
  unchanged.
- A-2 `drift`: recorded responses cover CURRENT, COMPATIBLE and BREAKING for a 0.x crate and a ≥1.0 crate,
  NOT_FOUND, a network failure (exit 3), and a BREAKING pair together with a network failure (exit 4); `--write-prd` writes a PRD containing the skill, crate, old and new
  version, and no `{{` placeholders remain.
- A-3 `automerge-check`: one test per rule in §4 for each kind it applies to, on temporary git repositories, plus a
  happy path for each kind; for drift also a new case added under `evals/` and a scaffold line changed beyond a
  version or checksum.
- A-4 `forge-gate.sh` on a temporary git repository, with a stub `claude` placed first on `PATH` (returns canned JSON and exit codes) covers: happy
  path (exit 0); case selection per §5 step 4 (a change under `skills/rust-domain-web/` runs `domain-web` and the
  trigger cases only, a change under `agents/` runs the core cases, and no other case is run); a new retro case that already passes on base (exit 1); head below threshold (exit 1); head overall
  score below base minus tolerance (exit 1); eval exit 2 (gate exit 1); a policy violation stops before any eval;
  with `FORGE_POLICY_BIN` set, the policy step runs that binary and not `forge-tools` from `PATH`;
  trigger cases are run with `--runs 5` and the others without `--runs`.
- A-5 Workflow files parse as YAML; `forge-auto.yml` checks that the head repository equals the base repository and
  reads `FORGE_AUTOMERGE`; every `uses:` names a 40-character commit SHA; no `secrets.` reference sits in a job- or
  workflow-level `env`; every `gh pr merge` passes `--match-head-commit`; `drift.yml` has separate `change` and
  `gate` jobs and the `change` job has no write permission; every job that runs `forge-gate.sh`, `cargo`, a scaffold
  or Claude Code has no write permission, and every job with write permission runs none of them; in `drift.yml` the
  `forge-tools` install comes before `git apply`; `forge-auto.yml` runs `forge-gate.sh` from the base checkout; `actionlint` passes on all workflows when installed, otherwise the test prints SKIPPED.
- A-6 Not part of the stage run (it is a paid eval run outside `--max-cost`): after acceptance the owner runs
  `scripts/forge-gate.sh` once locally on a throwaway branch that adds a trivial retro case and a one-line skill
  edit, and records the outcome and cost in README "Automation". Do not run `scripts/plugin-eval.sh` or
  `claude plugin eval` in this stage.

## 9. Out of scope

The journal and retro (`10-journal.md`); checking Rust toolchain or Claude Code releases; publishing to any public
marketplace.
