#!/usr/bin/env bash
# Compares two versions of this kernel with the benchmark scenarios, to see whether a change made
# it slower. Builds each version in a temporary git worktree (committed code only; the current
# checkout is not touched), then boots them in turn, in the order A B B A, so that a change in host
# load falls on both. Same machine as scripts/bench-qemu.sh.
# Usage: scripts/bench-versions.sh [--runs N] [--hvf] BASE NEW    (git revisions)
#   --hvf     run on the host's cores (Apple Silicon); default is TCG.
# There is no instruction-count mode: with `-icount sleep=off` virtual time jumps to the next timer
# while the disk works, so every disk request runs into its timeout.
# Output: target/bench-versions/{base,new}-N.log and report.md. How to read it:
# docs/testing/benchmarks.md.
set -euo pipefail
cd "$(dirname "$0")/.."
RUNS=10; ACCEL=(); REVS=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --runs) RUNS="$2"; shift 2 ;;
    --hvf) ACCEL=(--hvf); shift ;;
    -*) echo "unknown option $1" >&2; exit 2 ;;
    *) REVS+=("$1"); shift ;;
  esac
done
[[ ${#REVS[@]} -eq 2 ]] || { echo "usage: $0 [--runs N] [--hvf] BASE NEW" >&2; exit 2; }

OUT="$PWD/target/bench-versions"; TREE="$OUT/tree"
mkdir -p "$OUT"
rm -f "$OUT"/base-*.log "$OUT"/new-*.log "$OUT/report.md"
remove_tree() { git worktree remove --force "$TREE" >/dev/null 2>&1 || true; }
trap remove_tree EXIT
remove_tree

build() { # tag, revision
  local commit; commit="$(git rev-parse --verify "$2^{commit}")"
  # Hooks off: a checkout hook has no business in a throw-away tree.
  git -c core.hooksPath=/dev/null worktree add --quiet --detach "$TREE" "$commit"
  # One build directory for both, outside the tree: the second build reuses the first.
  (cd "$TREE" && ln -s "$OUT/build" target && mkdir -p "$OUT/build" && scripts/build.sh release) >"$OUT/build-$1.log" 2>&1 \
    || { echo "building $2 failed (see $OUT/build-$1.log)" >&2; exit 1; }
  cp "$OUT/build/kernel/release/Image" "$OUT/$1.Image"
  remove_tree
  echo "$1: $2 = $(git log -1 --format='%h %s' "$commit")"
}
build base "${REVS[0]}"
build new "${REVS[1]}"

SECTORS=73728 # crates/benchcore `blk::DISK_SECTORS`
DISK="$OUT/disk.img"
python3 tools/make-test-disk.py "$OUT/disk.base" "$SECTORS"
boot() { # tag, run
  local log="$OUT/$1-$2.log"
  cp "$OUT/disk.base" "$DISK"
  scripts/qemu.sh --smp 1 --mem 512M --pci --no-iommu --disk "$DISK" ${ACCEL[@]+"${ACCEL[@]}"} \
    --image "$OUT/$1.Image" --append "bench" --timeout 300 >"$log" 2>&1 \
    && grep -q '^bench: done' "$log" || { echo "$1: run $2 failed (see $log)" >&2; exit 1; }
}
for i in $(seq 1 "$RUNS"); do
  echo "run $i/$RUNS"
  if ((i % 2)); then boot base "$i"; boot new "$i"; else boot new "$i"; boot base "$i"; fi
done
{
  echo "Base: $(git log -1 --format='%h %s' "${REVS[0]}")"
  echo "New: $(git log -1 --format='%h %s' "${REVS[1]}")"
  echo "Runs: $RUNS per version, alternating${ACCEL[*]:+, HVF}"
  echo
  python3 tools/bench-compare.py --base "$OUT"/base-*.log --new "$OUT"/new-*.log
} | tee "$OUT/report.md"
