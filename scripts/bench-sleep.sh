#!/usr/bin/env bash
# TMR-001 (docs/testing/test-plan.md): the sleep-latency sweep, analysed against the tick model.
# Usage: scripts/bench-sleep.sh [--samples N] [--icount] [--hvf] [--no-build]
#   --samples N  samples per (length, variant) case, 1-120 (default 100)
#   --icount     QEMU deterministic instruction-counted time: host timing cannot move a sample,
#                so the model is checked strictly (default: reported, not enforced). Needs TCG.
#   --hvf        run on the host's cores (Apple Silicon); not combinable with --icount
# Wall-clock runs take about 1 minute per 50 samples; --icount is faster. Output:
# target/bench/sleep-<mode>.log and the analysis on stdout.
set -euo pipefail
cd "$(dirname "$0")/.."
SAMPLES=100; MODE=tcg; EXTRA=(); ACCEL=(); BUILD=1; STRICT=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --samples) SAMPLES="$2"; shift 2 ;;
    --icount) MODE=icount; EXTRA=(-- -icount shift=0,sleep=off); STRICT=(--strict-model); shift ;;
    --hvf) MODE=hvf; ACCEL=(--hvf); shift ;;
    --no-build) BUILD=0; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
[[ ${#ACCEL[@]} -gt 0 && ${#STRICT[@]} -gt 0 ]] && { echo "--icount and --hvf cannot be combined" >&2; exit 2; }
mkdir -p target/bench
[[ $BUILD == 1 ]] && scripts/build.sh release >/dev/null
LOG="target/bench/sleep-$MODE.log"
scripts/qemu.sh ${ACCEL[@]+"${ACCEL[@]}"} --append "benchsleep=$SAMPLES" --timeout 1800 \
  ${EXTRA[@]+"${EXTRA[@]}"} > "$LOG" 2>&1 || { echo "QEMU run failed, see $LOG" >&2; exit 1; }
grep -q '^bench: done' "$LOG" || { echo "sweep did not finish, see $LOG" >&2; exit 1; }
python3 tools/sleep-analyze.py ${STRICT[@]+"${STRICT[@]}"} "$LOG"
