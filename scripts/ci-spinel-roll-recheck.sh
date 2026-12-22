#!/usr/bin/env bash
# usage: ci-spinel-roll-recheck.sh toolchain|framework SHARD RECORDS < the shard's planned tests
set -uo pipefail
kind=$1 shard=$2 records=$3
out=${CI_SPINEL_ROLL_OUT:?}
candidate=${CI_SPINEL_ROLL_CANDIDATE:?}
baseline=${CI_SPINEL_ROLL_BASELINE:?}
work=${RUNNER_TEMP:-${TMPDIR:-/tmp}}/spinel-roll-work
summary="$out/$kind-$shard.json"
mkdir -p "$out" "$work"

python3 scripts/ci-spinel-roll.py plan --kind "$kind" --shard "$shard" --records "$records" --out "$summary"
# Not read as a shard with nothing to run again: without its summary the verdict counts this shard as undecided.
[ -s "$summary" ] || exit 1
limit=${CI_SPINEL_ROLL_LIMIT:-$(python3 scripts/ci-spinel-roll.py limit --summary "$summary")}

names_for() {
  python3 scripts/ci-spinel-roll.py names --summary "$summary" --revision "$1" --baseline-records "$out/$kind-$shard-baseline.jsonl" > "$work/names-$1.txt"
  [ -s "$work/names-$1.txt" ]
}

if ! names_for baseline; then
  echo "every planned $kind test passed: nothing runs again"
  exit 0
fi

# Not the bare compiler: the job put the candidate behind the slots wrapper, and the pinned one must wait its turn the same way.
chmod +x "$baseline/spinel" "$baseline/spin" "$baseline/spinel_rbs_extract" "$baseline/spinel-cext-build" || exit 1
if [ ! -e "$baseline/spinel-real" ]; then
  mv "$baseline/spinel" "$baseline/spinel-real" && cp scripts/spinel-slots "$baseline/spinel" || exit 1
fi

# Not the job's PATH: its candidate compiler and -O0 shim would answer for the pinned revision too.
rest=$(printf '%s' "$PATH" | tr ':' '\n' | grep -v -x -F -e "$candidate" -e "${RUNNER_TEMP:-}/spinel-shim" | paste -sd: -)

run_on() {
  local revision=$1 dist=$2 path
  path="$dist:$rest"
  if [ "$kind" = toolchain ]; then
    mkdir -p "$work/shim-$revision"
    printf '#!/bin/sh\nexec "%s" -O0 "$@"\n' "$dist/spinel" > "$work/shim-$revision/spinel"
    chmod +x "$work/shim-$revision/spinel"
    path="$work/shim-$revision:$path"
  fi
  echo "::group::$kind on the $revision ($(cat "$dist/revision.txt" 2> /dev/null)), ${limit}s: $(tr '\n' ' ' < "$work/names-$revision.txt")"
  (
    export PATH="$path" SPINEL_SLOTS_REAL="$dist/spinel-real" CI_SPINEL_TIMINGS_OUT="$out/$kind-$shard-$revision.jsonl"
    unset RH_SPINEL_BUNDLE RH_SPINEL_BUNDLE_COLLECT RH_SPINEL_BUNDLE_OUT
    echo "spinel is $(command -v spinel), and compiles with $SPINEL_SLOTS_REAL"
    if [ "$kind" = toolchain ]; then
      export CI_SPINEL_DEADLINE=$(( $(date +%s) + limit ))
      tiny=
      # Not after the others: one long compile before it used up the limit, and tiny_api never started.
      if grep -q -x tiny_api "$work/names-$revision.txt"; then
        # Not through the suite binary: tiny_api is another binary, and --exact with a name it lacks runs nothing and passes.
        python3 scripts/ci-plan.py timed --kind toolchain --name tiny_api -- \
          "$TINY_API_BIN" --ignored --nocapture spinel_gate_ &
        tiny=$!
      fi
      grep -v -x tiny_api "$work/names-$revision.txt" > "$work/suite-$revision.txt"
      if [ -s "$work/suite-$revision.txt" ]; then
        python3 scripts/ci-plan.py run-tests --kind toolchain --parallel "$(getconf _NPROCESSORS_ONLN)" -- \
          "$SPINEL_TOOLCHAIN_BIN" --ignored --nocapture --exact < "$work/suite-$revision.txt"
      fi
      [ -z "$tiny" ] || wait "$tiny"
    else
      # Not the job's RUNNER_TEMP: the script keeps its shared builds there, and the other revision's would be reused.
      mkdir -p "$work/tmp-$revision"
      RUNNER_TEMP="$work/tmp-$revision" TESTS="$(tr '\n' ' ' < "$work/names-$revision.txt")" CI_SPINEL_FRAMEWORK_BUDGET="$limit" scripts/ci-spinel-framework.sh
    fi
  ) || true
  echo "::endgroup::"
}

# Not the candidate first: which failures it runs again depends on what the pinned revision answered.
run_on baseline "$baseline"
if names_for candidate; then
  run_on candidate "$candidate"
fi
