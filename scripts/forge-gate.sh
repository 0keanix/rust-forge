#!/usr/bin/env bash
# Eval gate for automatic (`forge-auto`) changes, used by CI and by retro.
# Usage: scripts/forge-gate.sh <base-rev> <head-rev> <retro|drift>
# Runs in a checkout of the head revision. Exit 0 eligible, 1 not eligible, 2 infrastructure error.
#
# Environment:
#   FORGE_POLICY_BIN      forge-tools binary that runs automerge-check (CI builds it from base: the policy that
#                         judges a change must not come from that change). Default: forge-tools on PATH.
#   FORGE_EVAL_THRESHOLD  score every selected case must reach on head (default 0.8, as scripts/plugin-eval.sh).
#   FORGE_GATE_TOLERANCE  allowed drop of the mean head score below the base mean (default 0.05: three runs with
#                         2-of-3 judge votes make single scores noisy, and a small allowance stops noise from
#                         blocking every change; a larger drop is a real regression).
#   FORGE_GATE_TRIGGER_RUNS runs per trigger-* case (default 5). A trigger case scores the share of runs in which the
#                         skill fired, so at 3 runs one flip moves it by 0.33 and the mean over a typical selection
#                         by more than the tolerance (the first live gate run saw exactly that); at 5 runs one flip
#                         moves the mean by less, and one miss in 5 still meets the 0.8 threshold.
set -uo pipefail

if [[ $# -ne 3 ]]; then
  echo "usage: scripts/forge-gate.sh <base-rev> <head-rev> <retro|drift>" >&2
  exit 2
fi
base=$1
head=$2
kind=$3
case $kind in retro | drift) ;; *)
  echo "forge-gate: kind must be retro or drift" >&2
  exit 2
  ;;
esac

root=$(git rev-parse --show-toplevel) || exit 2
cd "$root" || exit 2
threshold=${FORGE_EVAL_THRESHOLD:-0.8}
tolerance=${FORGE_GATE_TOLERANCE:-0.05}
policy_bin=${FORGE_POLICY_BIN:-forge-tools}
trigger_runs=${FORGE_GATE_TRIGGER_RUNS:-5}
gate_dir="$root/target/forge/gate"
mkdir -p "$gate_dir" || exit 2
summary_file="$gate_dir/summary.md"
summary="# forge-gate: $kind ${base} -> ${head}"$'\n'
total_cost=0
worktrees=()

cleanup() {
  for wt in "${worktrees[@]+"${worktrees[@]}"}"; do
    git worktree remove --force "$wt" >/dev/null 2>&1
  done
}
trap cleanup EXIT

add() { summary+="$1"$'\n'; }

finish() {
  local code=$1 verdict=$2
  add ""
  add "Total eval cost: \$${total_cost}"
  add ""
  add "**Result: ${verdict}** (exit ${code})"
  printf '%s' "$summary" | tee "$summary_file"
  exit "$code"
}

# Read score and cost from a `claude plugin eval --json` file (schemaVersion 1, the shape of aggregate-result.json:
# `aggregates.overallScore`, `costUsd`). Each call runs one case, so the overall score is that case's score.
# A file without a score is an infrastructure error.
read_score() {
  jq -r '.aggregates.overallScore // empty' "$1" 2>/dev/null
}
read_cost() {
  jq -r '.costUsd // 0' "$1" 2>/dev/null || echo 0
}

# run_eval <plugin-dir> <case> <json-file>: sets eval_score; returns 0 ok, 1 eval exit 2 (partial), 2 infra error.
run_eval() {
  local plugin=$1 name=$2 out=$3 code cost runs=()
  rm -f "$out"
  [[ $name == trigger-* ]] && runs=(--runs "$trigger_runs")
  "$root/scripts/plugin-eval.sh" "$plugin" --case "$name" "${runs[@]+"${runs[@]}"}" --ablation none --json "$out" \
    >"$out.log" 2>&1
  code=$?
  if [[ $code -eq 2 ]]; then
    return 1
  fi
  eval_score=$(read_score "$out")
  if [[ -z $eval_score ]]; then
    return 2
  fi
  cost=$(read_cost "$out")
  total_cost=$(awk -v a="$total_cost" -v b="${cost:-0}" 'BEGIN { printf "%.2f", a + b }')
  return 0
}

ge() { awk -v a="$1" -v b="$2" 'BEGIN { exit !(a + 1e-9 >= b) }'; }

new_worktree() {
  local path=$1
  git worktree remove --force "$path" >/dev/null 2>&1
  rm -rf "$path"
  git worktree add --detach "$path" "$base" >/dev/null 2>&1 || return 1
  worktrees+=("$path")
}

# 1. Policy.
add "## Policy (automerge-check --kind $kind)"
policy_out=$("$policy_bin" automerge-check --base "$base" --head "$head" --kind "$kind" 2>&1)
policy_code=$?
add '```'
add "$policy_out"
add '```'
if [[ $policy_code -eq 1 ]]; then
  finish 1 "not eligible: policy"
elif [[ $policy_code -ne 0 ]]; then
  finish 2 "infrastructure error: automerge-check exit $policy_code"
fi

# 2. Cargo gates.
add "## Cargo gates"
for gate in "fmt --all -- --check" "clippy --workspace --all-targets -- -D warnings" "test --workspace"; do
  # shellcheck disable=SC2086
  if cargo $gate >"$gate_dir/cargo.log" 2>&1; then
    add "- cargo $gate: PASS"
  else
    add "- cargo $gate: FAIL"
    finish 1 "not eligible: cargo $gate failed"
  fi
done

changes=$(git diff --name-status --no-renames "$base...$head") || finish 2 "infrastructure error: git diff"
merge_base=$(git merge-base "$base" "$head") || finish 2 "infrastructure error: git merge-base"
base_cases=$(git ls-tree -d --name-only "$merge_base" evals/ | sed 's|^evals/||')
head_cases=$(git ls-tree -d --name-only "$head" evals/ | sed 's|^evals/||')
new_cases=$(comm -13 <(printf '%s\n' "$base_cases" | sort) <(printf '%s\n' "$head_cases" | sort) | sed '/^$/d')

# 3. Retro: every new case must fail on base, otherwise it shows no gap.
if [[ $kind == retro ]]; then
  add "## New cases on base (must score below $threshold)"
  for name in $new_cases; do
    wt="$gate_dir/base-new-$name"
    new_worktree "$wt" || finish 2 "infrastructure error: worktree for $name"
    cp -R "$root/evals/$name" "$wt/evals/$name" || finish 2 "infrastructure error: copying $name"
    run_eval "$wt" "$name" "$gate_dir/new-$name.json"
    rc=$?
    [[ $rc -eq 1 ]] && finish 1 "not eligible: eval of $name on base exited 2 (partial)"
    [[ $rc -eq 2 ]] && finish 2 "infrastructure error: no score for $name on base"
    add "- $name: base $eval_score"
    if ge "$eval_score" "$threshold"; then
      finish 1 "not eligible: new case $name already passes on base"
    fi
  done
fi

# 4. Affected cases. The full suite is not run: 15 cases at the default 3 runs cost about $13 per revision, twice
# per gate, and the wrapper's per-call ceiling (FORGE_EVAL_MAX_COST, default 15) would turn that into exit 2 and a
# failed gate. Only the cases a change can affect are run:
#   skills/rust-domain-<d>/ -> domain-<d>; skills/rust-forge/ or agents/ -> every core-*;
#   anything under skills/ -> every trigger-* (a description may change); new case directories -> on head only.
paths=$(printf '%s\n' "$changes" | cut -f2-)
selected=""
select_case() { [[ -n $1 ]] && selected+="$1"$'\n'; }
while IFS= read -r p; do
  case $p in
    skills/rust-domain-*/*)
      d=${p#skills/rust-domain-}
      select_case "domain-${d%%/*}"
      ;;
  esac
  case $p in
    skills/rust-forge/* | agents/*)
      for c in $head_cases; do [[ $c == core-* ]] && select_case "$c"; done
      ;;
  esac
  case $p in
    skills/*)
      for c in $head_cases; do [[ $c == trigger-* ]] && select_case "$c"; done
      ;;
  esac
done <<<"$paths"
for c in $new_cases; do select_case "$c"; done
selected=$(printf '%s' "$selected" | sed '/^$/d' | sort -u)

add "## Affected cases (threshold $threshold, tolerance $tolerance)"
add "| Case | Base | Head |"
add "|---|---|---|"
base_wt="$gate_dir/base"
if [[ -n $selected ]]; then
  new_worktree "$base_wt" || finish 2 "infrastructure error: base worktree"
fi
fail_reason=""
base_sum=0
head_sum=0
both_n=0
for name in $selected; do
  if ! printf '%s\n' "$head_cases" | grep -qx "$name"; then
    continue
  fi
  run_eval "$root" "$name" "$gate_dir/head-$name.json"
  rc=$?
  [[ $rc -eq 1 ]] && finish 1 "not eligible: eval of $name on head exited 2 (partial)"
  [[ $rc -eq 2 ]] && finish 2 "infrastructure error: no score for $name on head"
  hs=$eval_score
  bs="-"
  if printf '%s\n' "$base_cases" | grep -qx "$name"; then
    run_eval "$base_wt" "$name" "$gate_dir/base-$name.json"
    rc=$?
    [[ $rc -eq 1 ]] && finish 1 "not eligible: eval of $name on base exited 2 (partial)"
    [[ $rc -eq 2 ]] && finish 2 "infrastructure error: no score for $name on base"
    bs=$eval_score
    base_sum=$(awk -v a="$base_sum" -v b="$bs" 'BEGIN { print a + b }')
    head_sum=$(awk -v a="$head_sum" -v b="$hs" 'BEGIN { print a + b }')
    both_n=$((both_n + 1))
  fi
  add "| $name | $bs | $hs |"
  if ! ge "$hs" "$threshold" && [[ -z $fail_reason ]]; then
    fail_reason="case $name scored $hs on head, below $threshold"
  fi
done

if [[ $both_n -gt 0 ]]; then
  base_mean=$(awk -v s="$base_sum" -v n="$both_n" 'BEGIN { printf "%.3f", s / n }')
  head_mean=$(awk -v s="$head_sum" -v n="$both_n" 'BEGIN { printf "%.3f", s / n }')
  add ""
  add "Overall (cases on both revisions): base $base_mean, head $head_mean"
  floor=$(awk -v m="$base_mean" -v t="$tolerance" 'BEGIN { printf "%.3f", m - t }')
  if ! ge "$head_mean" "$floor" && [[ -z $fail_reason ]]; then
    fail_reason="head mean $head_mean below base mean $base_mean minus tolerance $tolerance"
  fi
fi

if [[ -n $fail_reason ]]; then
  finish 1 "not eligible: $fail_reason"
fi
finish 0 "eligible"
