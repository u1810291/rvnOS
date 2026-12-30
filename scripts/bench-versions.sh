#!/usr/bin/env bash
# Compares two versions of this kernel with the benchmark scenarios, to see whether a change made
# it slower. Builds each version in a temporary git worktree (committed code only; the current
# checkout is not touched), then boots them in turn, in the order A B B A, so that a change in host
# load falls on both. Same machine as scripts/bench-qemu.sh.
# The second disk is the ext2 root made by scripts/make-bench-root.sh of this checkout, for the
# path scenarios; without e2fsprogs they are skipped.
# Usage: scripts/bench-versions.sh [--runs N] [--hvf] [--smp N] BASE NEW    (git revisions)
#   --smp N   CPUs of the guest (default 1).
#   --hvf     run on the host's cores (Apple Silicon); default is TCG.
# There is no instruction-count mode: with `-icount sleep=off` virtual time jumps to the next timer
# while the disk works, so every disk request runs into its timeout.
# Output: target/bench-versions/{base,new}-N.log and report.md. How to read it:
# docs/testing/benchmarks.md.
set -euo pipefail
cd "$(dirname "$0")/.."
RUNS=10; SMP=1; ACCEL=(); REVS=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --runs) RUNS="$2"; shift 2 ;;
    --smp) SMP="$2"; shift 2 ;;
    --hvf) ACCEL=(--hvf); shift ;;
    -*) echo "unknown option $1" >&2; exit 2 ;;
    *) REVS+=("$1"); shift ;;
  esac
done
[[ ${#REVS[@]} -eq 2 ]] || { echo "usage: $0 [--runs N] [--hvf] [--smp N] BASE NEW" >&2; exit 2; }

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
# One root image for both versions; the kernel only reads it.
ROOT_ARGS=(); APPEND="bench"; status=0
scripts/make-bench-root.sh "$OUT/root.img" || status=$?
case $status in
  0) ROOT_ARGS=(--disk2 "$OUT/root.img"); APPEND="bench root=1" ;;
  3) echo "no e2fsprogs: running without the root disk, the path scenarios are skipped" >&2 ;;
  *) echo "making the root image failed" >&2; exit 1 ;;
esac
boot() { # tag, run
  local log="$OUT/$1-$2.log"
  cp "$OUT/disk.base" "$DISK"
  scripts/qemu.sh --smp "$SMP" --mem 512M --pci --no-iommu --disk "$DISK" ${ROOT_ARGS[@]+"${ROOT_ARGS[@]}"} \
    ${ACCEL[@]+"${ACCEL[@]}"} --image "$OUT/$1.Image" --append "$APPEND" --timeout 300 >"$log" 2>&1 \
    && grep -q '^bench: done' "$log" || { echo "$1: run $2 failed (see $log)" >&2; exit 1; }
}
for i in $(seq 1 "$RUNS"); do
  echo "run $i/$RUNS"
  if ((i % 2)); then boot base "$i"; boot new "$i"; else boot new "$i"; boot base "$i"; fi
done
{
  echo "Base: $(git log -1 --format='%h %s' "${REVS[0]}")"
  echo "New: $(git log -1 --format='%h %s' "${REVS[1]}")"
  echo "Runs: $RUNS per version, alternating${ACCEL[*]:+, HVF}, CPUs: $SMP"
  echo
  python3 tools/bench-compare.py --base "$OUT"/base-*.log --new "$OUT"/new-*.log
} | tee "$OUT/report.md"
