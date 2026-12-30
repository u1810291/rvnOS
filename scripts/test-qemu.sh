#!/usr/bin/env bash
# QEMU acceptance matrix and boot-time baseline (milestones K1-K8).
#
# For each configuration (entry EL x CPU model) boots REPEAT times with "selftest poweroff"
# and the virtio disk, GPU and keyboard attached as PCI functions behind the SMMUv3 (each run
# gets a fresh test disk, and the self-test's write must be in the image afterwards), and
# requires: QEMU exits 0 (PSCI SYSTEM_OFF), "SELFTEST: PASS" (including the DMA isolation
# tests), no panic. The same devices on virtio-mmio (direct DMA, K7) and on PCI without an
# IOMMU are checked separately. Then checks the failure path (crashtest must print
# a register dump and power off), the interactive path (shell prompt appears) and the device
# session (keys injected through the QEMU monitor reach init, which draws them; checked in a
# screenshot), which also measures metrics M2-M4. Writes logs and a summary to
# target/qemu-test/.
#
# Two tests run at once; those that measure time run alone, after the others. Settings:
#   JOBS=1         one test at a time (JOBS=2 is the default)
#   REPEAT=1       boots of each start-up configuration (default 5)
#   ONLY='fs|up'   only the jobs whose command matches this extended regular expression
#   SKIP_BUILD=1   test the Image that is there
#
# Timings are QEMU TCG wall-clock-driven numbers: use them to catch regressions between
# commits on the same host, never to compare with the Pixel or with Linux. Those of the
# start-up configurations depend on JOBS too; scripts/bench-versions.sh compares two versions.
set -euo pipefail
cd "$(dirname "$0")/.."
REPEAT="${REPEAT:-5}"
JOBS="${JOBS:-2}"
ONLY="${ONLY:-}"
OUT=target/qemu-test
WORK="$OUT/work" # one folder per job: its disks and its part of the summary
rm -rf "$WORK"
mkdir -p "$WORK"
[[ "${SKIP_BUILD:-0}" == 1 ]] || scripts/build.sh release >/dev/null

# A test is a function, registered as a job. A job runs in a subshell of its own with `DIR` (its
# folder, for disks), `summary` (its lines of the summary) and `fail` (1 once a check failed).
commands=(); modes=()
register() { # mode, function, arguments...
  local mode=$1 command; shift
  printf -v command '%q ' "$@"
  [[ -z $ONLY || $command =~ $ONLY ]] || return 0
  commands+=("$command"); modes+=("$mode")
}
job() { register shared "$@"; }
alone() { register alone "$@"; }

median() { sort -n | awk '{a[NR]=$1} END {if (NR==0) print "-"; else print a[int((NR+1)/2)]}'; }

CONFIGS=("el1 cortex-a55" "el1 cortex-a76" "el2 cortex-a55" "el2 cortex-a76")
# Hardware-accelerated row (Apple Silicon): real cores and caches, EL1 entry only.
[[ "$(sysctl -n kern.hv_support 2>/dev/null)" == 1 ]] && CONFIGS+=("hvf host")
start_up() { # "entry cpu"
  local el cpu ok=0
  read -r el cpu <<<"$1"
  : > "$OUT/times.$el.$cpu"
  for i in $(seq 1 "$REPEAT"); do
    log="$OUT/$el-$cpu-$i.log"
    disk="$DIR/disk.img"
    python3 tools/make-test-disk.py "$disk"
    args=(--cpu "$cpu" --smp 4 --pci --disk "$disk" --append "selftest poweroff" --timeout 60)
    [[ $el == el2 ]] && args+=(--el2)
    [[ $el == hvf ]] && args=(--hvf --smp 4 --pci --disk "$disk" --append "selftest poweroff" --timeout 60)
    status=0
    scripts/qemu.sh "${args[@]}" </dev/null >"$log" 2>&1 || status=$?
    if [[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && ! grep -q "KERNEL PANIC" "$log" && grep -q "4/4 CPUs ready" "$log" \
       && grep -q "TEST virtio-blk-write: PASS" "$log" && grep -q "TEST virtio-gpu-frame: PASS" "$log" \
       && grep -q "TEST virtio-input: PASS" "$log" && grep -q "TEST iommu-blocked: PASS" "$log" \
       && grep -q "TEST iommu-rebind: PASS" "$log" && python3 tools/check-qemu-output.py disk "$disk" \
       && { [[ $el == hvf ]] || grep -q "entry EL   : EL${el#el}" "$log"; }; then
      ok=$((ok + 1))
      awk '/^TIMELINE/ {t[$2]=$3} END {print t["console"], t["mmu-on"], t["devices"], t["ready"], t["first-frame"]}' "$log" >> "$OUT/times.$el.$cpu"
    else
      echo "FAILED: $log (exit $status)"; fail=1
    fi
  done
  c=$(cut -d' ' -f1 "$OUT/times.$el.$cpu" | median)
  m=$(cut -d' ' -f2 "$OUT/times.$el.$cpu" | median)
  g=$(cut -d' ' -f3 "$OUT/times.$el.$cpu" | median)
  r=$(cut -d' ' -f4 "$OUT/times.$el.$cpu" | median)
  f=$(cut -d' ' -f5 "$OUT/times.$el.$cpu" | median)
  res=PASS; [[ $ok -eq $REPEAT ]] || res=FAIL
  printf "%-6s %-11s %-5s %-7s %-10s %-10s %-10s %-12s %-10s\n" "$el" "$cpu" "$ok/$REPEAT" "$res" "$c" "$m" "$g" "$f" "$r" | tee -a "$summary"
}
for config in "${CONFIGS[@]}"; do job start_up "$config"; done

# Memory layouts: 2 GiB (1 GiB block descriptors, larger frame bitmap) and two DT /memory
# nodes via NUMA (adjacent, so the plan must merge them; discontiguous banks and multiple
# zones are covered by the mm::zones host test, since QEMU virt cannot make a RAM hole).
layout() { # name, qemu.sh args...
  local name=$1; shift
  local log="$OUT/mem-$name.log" status=0
  scripts/qemu.sh --timeout 60 "$@" </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log"; then
    echo "memory $name: PASS ($(grep -m1 'mm         : RAM' "$log" | sed 's/^ *mm *: //'))" | tee -a "$summary"
  else
    echo "memory $name: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
  fi
}
job layout 2g --mem 2G --append "selftest poweroff"
job layout numa2-adjacent --mem 256M --smp 2 --append "selftest poweroff" -- \
  -object memory-backend-ram,id=m0,size=128M -object memory-backend-ram,id=m1,size=128M \
  -numa node,memdev=m0,cpus=0 -numa node,memdev=m1,cpus=1

check() { # name, condition-description; reads $log and $status
  if eval "$2"; then echo "$1: PASS" | tee -a "$summary"; else echo "$1: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1; fi
}

# Device graph, failure isolation: the GPIO controller "times out"; gpio-keys (its only
# dependent) must be skipped, everything else bound, boot and self-tests unaffected.
devgraph_fault() {
  log="$OUT/devgraph-fault.log"; status=0
  scripts/qemu.sh --append "selftest poweroff devgraph.fail=arm,pl061" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
  check "devgraph fault isolation (pl061 timeout -> gpio-keys skipped)" \
    '[[ $status -eq 0 ]] && grep -q "DEV 1  TIMEOUT  pl061-gpio   /pl061@9030000" "$log" && grep -q "SKIPPED  gpio-keys    /gpio-keys.*blocked by /pl061@9030000" "$log" && grep -q "1 timed out, 1 skipped" "$log" && grep -q "SELFTEST: PASS" "$log"'
}
job devgraph_fault

# Device graph with a real virtio device in a slot.
devgraph_virtio() {
  log="$OUT/devgraph-virtio.log"; status=0
  scripts/qemu.sh --append "selftest poweroff" --timeout 30 -- -device virtio-rng-device </dev/null >"$log" 2>&1 || status=$?
  check "virtio-mmio identification (virtio-rng -> entropy device)" \
    '[[ $status -eq 0 ]] && grep -q "virtio     : .* entropy device (ID 4)" "$log" && grep -q "7 bound" "$log" && grep -q "SELFTEST: PASS" "$log"'
}
job devgraph_virtio

# virtio devices offered only through the legacy (version 1) transport are refused, and the
# rest of the system is unaffected: the only failing self-test is devgraph, which reports the
# three failed probes.
virtio_legacy() {
  log="$OUT/virtio-legacy.log"; status=0
  scripts/qemu.sh --devices --disk "$DIR/disk.img" --append "selftest poweroff" --timeout 30 -- -global virtio-mmio.force-legacy=true </dev/null >"$log" 2>&1 || status=$?
  check "virtio legacy transport refused (3 probes failed, everything else passes)" \
    '[[ $status -eq 0 ]] && [[ $(grep -c "FAILED   virtio-mmio.*legacy transport" "$log") -eq 3 ]] && grep -q "TEST virtio-blk: SKIP" "$log" && [[ $(grep -c "^TEST .*: FAIL" "$log") -eq 1 ]] && grep -q "TEST devgraph: FAIL" "$log"'
}
job virtio_legacy

# The display's removal and rebinding tests (D2.7); reads $log.
display_rebinding() {
  local test
  for test in display-rebind display-unbind-busy display-unbind-mapped display-unbind-refused display-probe-undo; do
    grep -q "TEST $test: PASS" "$log" || return 1
  done
}

# The same for the input devices; reads $log.
input_rebinding() {
  local test
  for test in input-rebind input-unbind-reader input-reader-race input-two-readers input-unbind-refused input-probe-undo; do
    grep -q "TEST $test: PASS" "$log" || return 1
  done
}

# The same devices without the SMMU: on virtio-mmio slots (K7) and as PCI functions, both
# with direct DMA (physical bus addresses). Device tests pass; the IOMMU tests skip.
direct_dma() { # config
  local config=$1
  read -r name args <<<"$config"
  log="$OUT/direct-$name.log"; status=0
  python3 tools/make-test-disk.py "$DIR/disk.img"
  # shellcheck disable=SC2086
  scripts/qemu.sh --smp 4 $args --disk "$DIR/disk.img" --append "selftest poweroff" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  check "devices with direct DMA ($name)" \
    '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && grep -q "TEST virtio-blk-write: PASS" "$log" && grep -q "TEST virtio-gpu-frame: PASS" "$log" && grep -q "TEST iommu: SKIP (no IOMMU)" "$log" && grep -q "TEST map-shared-conflict: PASS" "$log" && python3 tools/check-qemu-output.py disk "$DIR/disk.img"'
  # Removing and rebinding the disk (D2.7); only PCI has a function to remove by path.
  pci=SKIP; [[ $name == pci-* ]] && pci=PASS
  check "disk removal and rebinding ($name)" \
    'grep -q "TEST disk-rebind: PASS" "$log" && grep -q "TEST disk-unbind-busy: PASS" "$log" && grep -q "TEST disk-unbind-refused: PASS" "$log" && grep -q "TEST disk-probe-undo: PASS" "$log" && grep -q "TEST disk-shutdown: PASS" "$log" && grep -q "TEST pci-graph: $pci" "$log"'
  check "display removal and rebinding ($name)" "display_rebinding"
  check "input removal and rebinding ($name)" "input_rebinding"
}
for config in "virtio-mmio --devices" "pci-direct --pci --no-iommu"; do job direct_dma "$config"; done

# Two disks of different sizes (D2.3): two instances of one driver, on every transport. Each
# image must end up with its own identity, so a request that reached the wrong disk shows.
two_disks() { # config
  local config=$1
  read -r name args <<<"$config"
  log="$OUT/two-disks-$name.log"; status=0
  python3 tools/make-test-disk.py "$DIR/disk.img"
  python3 tools/make-test-disk.py "$DIR/disk2.img" 1024
  # shellcheck disable=SC2086
  scripts/qemu.sh --smp 4 $args --disk "$DIR/disk.img" --disk2 "$DIR/disk2.img" --append "selftest poweroff" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  check "two disks ($name)" \
    '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && grep -q "TEST virtio-blk-multi: PASS" "$log" && python3 tools/check-qemu-output.py disk-id "$DIR/disk.img" && python3 tools/check-qemu-output.py disk-id "$DIR/disk2.img"'
}
for config in "mmio --devices" "pci-direct --pci --no-iommu" "pci-smmu --pci"; do job two_disks "$config"; done

# Files and programs from disk (P1, P2): a copy of a root image with freshly built programs
# (scripts/make-root-image.sh) as the root filesystem, on every transport and, where there is
# one, with real caches (HVF). The self-test writes to every disk, so these tests have their own
# boot argument, and the image must be unchanged afterwards.
fs_image="$OUT/root.img"
fs_rows() { # reads $log
  local test
  for test in fs-read fs-errors fs-concurrent fs-close-on-exit spawn-path spawn-errors \
    spawn-from-user spawn-leak wait-status wait-sleep wait-errors wait-kill orphans spawn-storm \
    wait-race tpidr el0-counters icache exec-basic exec-state exec-files exec-errors exec-chain exec-busy exec-kill \
    exec-threads-of-others fork-basic fork-isolation fork-kernel-writes fork-files fork-exec-wait \
    fork-churn fork-oom fork-storm fork-tlb fork-cross-page kill-at-start \
    spawn-heap spawn-large map-basic map-errors map-partial map-fork map-exec map-faults \
    map-churn map-oom map-freed-at-wait thread-basic thread-memory thread-tid thread-causes \
    thread-wait thread-limits thread-errors thread-fork thread-exit-first thread-exit-last \
    thread-end-exit thread-end-fault thread-end-kill thread-exec-main thread-exec-other \
    thread-exec-race thread-end-left thread-kill thread-churn thread-system-limit futex-errors \
    futex-huge futex-order futex-apart futex-hand-over futex-one-cpu futex-race futex-mutex \
    futex-condvar futex-join futex-fork futex-end-exit futex-end-fault futex-end-exec \
    futex-end-kill futex-last futex-churn futex-gap pipe-basic pipe-dup pipe-spawn pipe-fork \
    pipe-chain pipe-chain-broken pipe-stream pipe-memory pipe-close pipe-end pipe-leak \
    signal-basic signal-registers signal-frame signal-sleep signal-ready signal-child signal-family signal-job \
    signal-threads signal-nested signal-stack signal-end signal-leak \
    user-ids user-inherit user-signal user-files user-exec user-limit user-drop user-leak \
    user-console user-recovery \
    fs-unbind; do
    grep -q "TEST $test: PASS" "$log" || return 1
  done
  # Without a display these say they were skipped.
  for test in exec-framebuffer fork-framebuffer map-framebuffer thread-framebuffer user-devices; do
    if [[ $args == *--devices* ]]; then
      grep -q "TEST $test: PASS" "$log" || return 1
    else
      grep -qE "TEST $test: (PASS|SKIP)" "$log" || return 1
    fi
  done
}
note() { echo "$1" | tee -a "$summary"; }
failure() { note "$1"; fail=1; }
root_image=1; status=0
scripts/make-root-image.sh "$fs_image" || status=$?
if [[ $status -eq 3 ]]; then
  root_image=0
  job note "files and programs from disk, init from disk: SKIP (no mke2fs: install e2fsprogs)"
elif [[ $status -ne 0 ]]; then
  root_image=0
  job failure "root filesystem image: FAIL (scripts/make-root-image.sh, exit $status)"
fi
fs_transport() { # config
  local config=$1
  read -r name args <<<"$config"
  log="$OUT/fs-$name.log"; status=0
  cp "$fs_image" "$DIR/ext2.img"
  # shellcheck disable=SC2086
  scripts/qemu.sh --smp 4 $args --disk "$DIR/ext2.img" --append "root=0 fstest poweroff" --timeout 240 </dev/null >"$log" 2>&1 || status=$?
  check "files and programs from disk ($name)" \
    '[[ $status -eq 0 ]] && grep -q "boot: root filesystem ext2 on disk 0" "$log" && grep -q "FSTEST: PASS" "$log" && ! grep -q "KERNEL PANIC" "$log" && fs_rows && cmp -s "$fs_image" "$DIR/ext2.img"'
}
# One CPU, where the threads of a program take turns, and a kernel that gives no program a
# second thread.
fs_threads() { # "name,CPUs,boot arguments"
  local config=$1 args="--devices"
  IFS=, read -r name cpus append <<<"$config"
  log="$OUT/fs-${name// /-}.log"; status=0
  cp "$fs_image" "$DIR/ext2.img"
  scripts/qemu.sh --smp "$cpus" --devices --disk "$DIR/ext2.img" --append "$append" --timeout 400 </dev/null >"$log" 2>&1 || status=$?
  check "files and programs from disk ($name)" \
    '[[ $status -eq 0 ]] && grep -q "FSTEST: PASS" "$log" && ! grep -q "KERNEL PANIC" "$log" && if [[ $cpus == 1 ]]; then fs_rows; else grep -q "TEST thread-off: PASS" "$log" && grep -q "TEST futex-off: PASS" "$log" && grep -q "threads    : at most 1 per process" "$log"; fi'
}
# A normal boot: init comes from the disk. The timeout ends it (status 142).
init_disk() {
  log="$OUT/init-disk.log"; status=0
  cp "$fs_image" "$DIR/ext2.img"
  scripts/qemu.sh --smp 4 --devices --disk "$DIR/ext2.img" --append "root=0" --timeout 15 </dev/null >"$log" 2>&1 || status=$?
  check "init from /sbin/init" \
    '[[ $status -eq 142 ]] && grep -q "boot: started init from /sbin/init (pid 1)" "$log" && grep -q "\[pid 1\] hello from user space (EL0)" "$log" && ! grep -q "KERNEL PANIC" "$log"'
}
if [[ $root_image == 1 ]]; then
  # The longest first: the others fill the time beside it.
  job fs_threads "one CPU,1,root=0 fstest poweroff"
  for config in "mmio --devices" "pci-direct --pci --no-iommu" "pci-smmu --pci"; do job fs_transport "$config"; done
  [[ "$(sysctl -n kern.hv_support 2>/dev/null)" == 1 ]] && job fs_transport "hvf --hvf --devices"
  job fs_threads "threads=1,4,root=0 fstest threads=1 poweroff"
  job init_disk
fi

# A root filesystem without /sbin/init: the embedded copy starts, and the boot says so.
init_embedded() {
  log="$OUT/init-embedded.log"; status=0
  cp crates/fs/ext2/tests/images/ext2-1k.img "$DIR/ext2.img"
  scripts/qemu.sh --smp 4 --devices --disk "$DIR/ext2.img" --append "root=0" --timeout 15 </dev/null >"$log" 2>&1 || status=$?
  check "embedded init without /sbin/init" \
    '[[ $status -eq 142 ]] && grep -q "boot: cannot start /sbin/init: no such file or directory; using the embedded init" "$log" && grep -q "boot: started init (embedded, pid 1)" "$log" && grep -q "\[pid 1\] hello from user space (EL0)" "$log" && ! grep -q "KERNEL PANIC" "$log"'
}
job init_embedded

# A root= disk that is not ext2 is reported, and boot goes on.
not_ext2() {
  log="$OUT/fs-not-ext2.log"; status=0
  python3 tools/make-test-disk.py "$DIR/disk.img"
  scripts/qemu.sh --smp 4 --devices --disk "$DIR/disk.img" --append "root=0 poweroff" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  check "root= naming a disk without ext2 is reported" \
    '[[ $status -eq 0 ]] && grep -q "boot: no root filesystem: disk 0: not an ext2 filesystem" "$log" && grep -q "power: PSCI SYSTEM_OFF" "$log" && ! grep -q "KERNEL PANIC" "$log"'
}
job not_ext2

# Two displays (D2.7): a second virtio GPU, on virtio-mmio and on PCI behind the SMMU (there
# it takes the slot after the keyboard, whose INTx line no other driven function uses).
two_displays() { # config
  local config=$1
  read -r name args gpu <<<"$config"
  log="$OUT/two-displays-$name.log"; status=0
  python3 tools/make-test-disk.py "$DIR/disk.img"
  scripts/qemu.sh --smp 4 "$args" --disk "$DIR/disk.img" --append "selftest poweroff" --timeout 60 -- -device "$gpu" </dev/null >"$log" 2>&1 || status=$?
  check "two displays ($name)" \
    '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && grep -q "TEST virtio-gpu-multi: PASS" "$log" && display_rebinding'
}
for config in "mmio --devices virtio-gpu-device" "pci-smmu --pci virtio-gpu-pci,disable-legacy=on,romfile=,iommu_platform=on"; do job two_displays "$config"; done

# PCI functions are nodes of the device graph (D2.6): each claimed function has its own path
# and is probed after its host bridge and its IOMMU.
pci_graph() {
  log="$OUT/pci-graph.log"; status=0
  python3 tools/make-test-disk.py "$DIR/disk.img"
  scripts/qemu.sh --smp 4 --pci --disk "$DIR/disk.img" --append "selftest poweroff devgraph.verbose" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  check "PCI functions are in the device graph" \
    '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && [[ $(grep -E "DEV [0-9]+ +bound +virtio-pci +/pcie@10000000/00:0[0-9]\.0 " "$log" | grep -E "<-.* /pcie@10000000([[:space:]]|$)" | grep -Ec "<-.* /smmuv3@9050000([[:space:]]|$)") -eq 3 ]]'
  check "disk removal and rebinding (pci-smmu)" \
    'grep -q "TEST disk-rebind: PASS" "$log" && grep -q "TEST disk-unbind-busy: PASS" "$log" && grep -q "TEST disk-unbind-refused: PASS" "$log" && grep -q "TEST disk-probe-undo: PASS" "$log" && grep -q "TEST disk-shutdown: PASS" "$log" && grep -q "TEST pci-graph: PASS" "$log"'
  check "display removal and rebinding (pci-smmu)" "display_rebinding"
  check "input removal and rebinding (pci-smmu)" "input_rebinding"
}
job pci_graph

# Two input devices (D2.7): a second virtio keyboard, on virtio-mmio and on PCI behind the
# SMMU. The service stays while either is bound.
two_inputs() { # config
  local config=$1
  read -r name args keyboard <<<"$config"
  log="$OUT/two-inputs-$name.log"; status=0
  python3 tools/make-test-disk.py "$DIR/disk.img"
  scripts/qemu.sh --smp 4 "$args" --disk "$DIR/disk.img" --append "selftest poweroff" --timeout 60 -- -device "$keyboard" </dev/null >"$log" 2>&1 || status=$?
  check "two input devices ($name)" \
    '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && grep -q "TEST virtio-input-multi: PASS" "$log" && input_rebinding'
}
for config in "mmio --devices virtio-keyboard-device" "pci-smmu --pci virtio-keyboard-pci,disable-legacy=on,romfile=,iommu_platform=on"; do job two_inputs "$config"; done

# A device behind the SMMU that does not use it (no VIRTIO_F_ACCESS_PLATFORM: it would take
# IOVAs for physical addresses) is refused, and the rest of the system is unaffected: the only
# failing self-test is devgraph, which reports the three failed probes.
iommu_bypass() {
  log="$OUT/iommu-bypass.log"; status=0
  scripts/qemu.sh --smp 4 --pci --iommu-bypass --disk "$DIR/disk.img" --append "selftest poweroff" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  check "devices that bypass their IOMMU refused (3 functions, everything else passes)" \
    '[[ $status -eq 0 ]] && [[ $(grep -c "FAILED   virtio-pci.*device bypasses its IOMMU" "$log") -eq 3 ]] && grep -q "TEST virtio-blk: SKIP" "$log" && [[ $(grep -c "^TEST .*: FAIL" "$log") -eq 1 ]] && grep -q "TEST devgraph: FAIL" "$log"'
}
job iommu_bypass

# Device session (K7 acceptance, K8 through the IOMMU): a normal boot with the disk, GPU and keyboard. init greets,
# paints its status bar and waits for input; keys sent through the QEMU monitor must reach it
# ("key N pressed/released") and be drawn (screenshot: init's status bar, the kernel's splash,
# and the colour init gives key 30 'a'). Measures M2 (kernel entry -> init at EL0), M3
# (kernel entry -> first frame) and M4 (key press interrupt -> init's frame flushed).
session() { # name, device option, qemu.sh args...
  local name=$1 devices=$2; shift 2
  local log="$OUT/session-$name.log" shot="$OUT/session-$name.ppm" status=0
  local sock; sock="$(mktemp -u "${TMPDIR:-/tmp}/qemu-mon.XXXXXX").sock"
  python3 tools/make-test-disk.py "$DIR/disk.img"
  rm -f "$shot"
  scripts/qemu.sh "$devices" --disk "$DIR/disk.img" --timeout 60 "$@" -- -monitor "unix:$sock,server,nowait" </dev/null >"$log" 2>&1 &
  local qpid=$!
  for _ in $(seq 1 300); do grep -q "waiting for input" "$log" 2>/dev/null && break; sleep 0.1; done
  for key in b a; do
    echo "sendkey $key" | python3 tools/qmon.py "$sock" >/dev/null 2>&1 || true
    sleep 0.5
  done
  for _ in $(seq 1 50); do [[ $(grep -c "key .* released" "$log") -ge 2 ]] && break; sleep 0.1; done
  echo "screendump $shot" | python3 tools/qmon.py "$sock" >/dev/null 2>&1 || true
  for _ in $(seq 1 50); do [[ -s $shot ]] && break; sleep 0.1; done
  sleep 0.5
  echo quit | python3 tools/qmon.py "$sock" >/dev/null 2>&1 || true
  wait "$qpid" || status=$?
  rm -f "$sock"
  if grep -q "\[pid 1\] key 48 pressed" "$log" && grep -q "\[pid 1\] key 30 released" "$log" \
     && ! grep -q "KERNEL PANIC" "$log" && [[ -s $shot ]] \
     && python3 tools/check-qemu-output.py screen "$shot" 0,0=3050a0 -1,-1=101828 640,400=f0f0f0 >/dev/null; then
    awk '/\(M2\)/ {for (i=1;i<=NF;i++) if ($i=="us") m2=$(i-1)} /\(M3\)/ {for (i=1;i<=NF;i++) if ($i=="frame") m3=$(i+1)}
         /^METRIC M4/ {m4=m4 (m4==""?"":",") $(NF-1)} END {print m2, m3, m4}' "$log" >> "$OUT/metrics.$name"
    return 0
  fi
  echo "FAILED: $log (exit $status)"
  return 1
}
sessions() { # config
  local config=$1
  read -r name devices args <<<"$config"
  [[ $name == hvf* && "$(sysctl -n kern.hv_support 2>/dev/null)" != 1 ]] && return 0
  : > "$OUT/metrics.$name"; ok=0
  # shellcheck disable=SC2086
  for i in $(seq 1 3); do session "$name" "$devices" $args && ok=$((ok + 1)); done
  m2=$(cut -d' ' -f1 "$OUT/metrics.$name" | median); m3=$(cut -d' ' -f2 "$OUT/metrics.$name" | median)
  m4=$(cut -d' ' -f3 "$OUT/metrics.$name" | tr ',' '\n' | median)
  res=PASS; [[ $ok -eq 3 ]] || { res=FAIL; fail=1; }
  echo "device session $name: $res ($ok/3; keys reached init and were drawn; median M2 ${m2} us, M3 ${m3} us, M4 ${m4} us)" | tee -a "$summary"
}
for config in "tcg-pci --pci --cpu cortex-a76 --smp 4" "hvf-pci --pci --hvf --smp 4" \
              "tcg-mmio --devices --cpu cortex-a76 --smp 4" "hvf-mmio --devices --hvf --smp 4"; do alone sessions "$config"; done

# A real key after a rebind (D2.7), with two keyboards: one is removed with the shell's
# `unbind` and init reports a key from the other; it is bound again, the other is removed, and
# init reports a key that only the rebound one can have delivered. QEMU 8.2.0 gives `sendkey`
# to the keyboard whose driver became ready last and drops one that is reset to the end of its
# list (ui/input.c qemu_input_handler_activate/_deactivate, hw/input/virtio-input-hid.c).
log_has() { # fixed text, count: waits for that many lines of $log to have it
  for _ in $(seq 1 150); do
    [[ $(grep -c -- "$1" "$log" 2>/dev/null) -ge $2 ]] && return 0
    sleep 0.1
  done
  return 1
}
rebound_keys() { # name, device option, second keyboard
  local name=$1 devices=$2 keyboard=$3
  log="$OUT/rebound-keys-$name.log"; status=0
  local sock; sock="$(mktemp -u "${TMPDIR:-/tmp}/qemu-mon.XXXXXX").sock"
  local console="$sock.in" labels paths=() label
  mkfifo "$console"
  exec 3<>"$console" # the shell's input, held open
  python3 tools/make-test-disk.py "$DIR/disk.img"
  # No --timeout: qemu.sh would run QEMU in the background, without this input.
  scripts/qemu.sh "$devices" --smp 4 --disk "$DIR/disk.img" -- -device "$keyboard" -monitor "unix:$sock,server,nowait" <"$console" >"$log" 2>&1 &
  local qpid=$!
  if log_has "waiting for input" 1 && log_has "  input      : " 2; then
    printf 'devices\r' >&3 # lists the paths of the PCI functions
    # A virtio-mmio device is labelled with its path, a PCI function with its address.
    labels=$(awk '$1 == "input" && $2 == ":" {print ($3 == "pci" ? $4 : $3)}' "$log")
    for label in $labels; do
      if [[ $label != /* ]]; then
        log_has "/$label " 1 || true
        label=$(grep -m1 -o "/pcie@[0-9a-f]*/$label" "$log" || true)
      fi
      paths+=("$label")
    done
    printf 'unbind %s\r' "${paths[0]}" >&3
    log_has "^ok" 1 && echo "sendkey a" | python3 tools/qmon.py "$sock" >/dev/null 2>&1 || true
    log_has "key 30 released" 1 || true
    printf 'bind %s\r' "${paths[0]}" >&3
    log_has "^ok" 2 || true
    printf 'unbind %s\r' "${paths[1]}" >&3
    log_has "^ok" 3 && echo "sendkey b" | python3 tools/qmon.py "$sock" >/dev/null 2>&1 || true
    log_has "key 48 released" 1 || true
  fi
  echo quit | python3 tools/qmon.py "$sock" >/dev/null 2>&1 || true
  for _ in $(seq 1 100); do kill -0 "$qpid" 2>/dev/null || break; sleep 0.1; done
  kill -KILL "$qpid" 2>/dev/null || true
  wait "$qpid" || status=$?
  exec 3>&-
  rm -f "$sock" "$console"
}
keys_after_rebind() { # config
  local config=$1
  read -r name args keyboard <<<"$config"
  rebound_keys "$name" "$args" "$keyboard"
  # Each key press reaches init after the expected number of accepted shell commands.
  check "keys through a rebound input device ($name)" \
    '[[ $status -eq 0 ]] && ! grep -q -e "KERNEL PANIC" -e "^refused:" "$log" && awk "/^ok/ {ok++} /key 30 pressed/ {a = a ok} /key 48 pressed/ {b = b ok} END {exit !(a == \"1\" && b == \"3\")}" "$log"'
}
for config in "mmio --devices virtio-keyboard-device" "pci-smmu --pci virtio-keyboard-pci,disable-legacy=on,romfile=,iommu_platform=on"; do job keys_after_rebind "$config"; done

# The shell reads the root filesystem: ls and cat typed on the console.
fs_shell() {
  log="$OUT/fs-shell.log"; status=0
  shell_image=crates/fs/ext2/tests/images/ext2-1k.img
  fifo="$(mktemp -u "${TMPDIR:-/tmp}/qemu-console.XXXXXX")"
  mkfifo "$fifo"
  exec 3<>"$fifo" # the shell's input, held open
  cp "$shell_image" "$DIR/ext2.img"
  # No --timeout: qemu.sh would run QEMU in the background, without this input.
  scripts/qemu.sh --smp 4 --devices --disk "$DIR/ext2.img" --append "root=0" <"$fifo" >"$log" 2>&1 &
  qpid=$!
  if log_has "shell: type" 1; then
    printf 'ls /\r' >&3
    log_has " pattern.bin" 1 || true
    printf 'cat /hello.txt\r' >&3
    log_has "Hello from ext2!" 1 || true
    printf 'poweroff\r' >&3
  fi
  for _ in $(seq 1 100); do kill -0 "$qpid" 2>/dev/null || break; sleep 0.1; done
  kill -KILL "$qpid" 2>/dev/null || true
  wait "$qpid" || status=$?
  exec 3>&-
  rm -f "$fifo"
  check "shell ls and cat on the root filesystem" \
    '[[ $status -eq 0 ]] && grep -Eq "^d [0-7]{4} +[0-9]+ +[0-9]+ +[0-9]+ dir" "$log" && grep -Eq "^- [0-7]{4} +[0-9]+ +[0-9]+ +17 hello.txt" "$log" && grep -Eq "^- [0-7]{4} +[0-9]+ +[0-9]+ +100000 pattern.bin" "$log" && grep -Eq "^l [0-7]{4} +[0-9]+ +[0-9]+ +9 link" "$log" && grep -q "^Hello from ext2!" "$log" && cmp -s "$shell_image" "$DIR/ext2.img"'
}
job fs_shell

# `run` waits, Ctrl-C and Ctrl-\ reach its programs and all their descendants, `&` does not wait, and
# `kill`. Every program of a line has said that it runs before a key is sent to it.
shell_signals() { # qemu.sh args...
  log="$OUT/shell-signals.log"; status=0
  local fifo n pid; fifo="$(mktemp -u "${TMPDIR:-/tmp}/qemu-console.XXXXXX")"
  mkfifo "$fifo"
  exec 3<>"$fifo" # the shell's input, held open
  cp "$fs_image" "$DIR/ext2.img"
  # No --timeout: qemu.sh would run QEMU in the background, without this input.
  scripts/qemu.sh --smp 4 --devices "$@" --disk "$DIR/ext2.img" --append "root=0" <"$fifo" >"$log" 2>&1 &
  qpid=$!
  if log_has "shell: type" 1 && log_has "waiting for input" 1; then
    printf 'run /bin/signaler asleep | /bin/cat\r' >&3 # cat shows what the other says, and waits
    log_has "signaler: asleep" 1 || true
    printf '\003' >&3
    log_has "exited: Signalled(2)" 2 || true

    printf 'run /bin/signaler family-asleep\r' >&3
    log_has "a child and an orphan" 1 || true
    printf '\003' >&3
    log_has "exited: Signalled(2)" 3 || true

    printf 'run /bin/signaler stubborn\r' >&3
    log_has "signaler: stubborn" 1 || true
    for n in 1 2; do printf '\003' >&3; log_has "signal 2 does not end me" "$n" || true; done
    printf 'thrown-away-1\r\034' >&3
    log_has "exited: Killed" 1 || true

    # Typed ahead: run in turn once both have ended by themselves, the first long before the second.
    printf 'run /bin/signaler asleep 1 | /bin/signaler asleep 1000\r' >&3
    log_has "signaler: asleep" 2 || true
    printf 'run /bin/signaler asleep 100\rcat /hello.txt\r' >&3
    log_has "Hello from ext2!" 1 || true

    # Thrown away, with the command that waits behind the one that runs.
    printf 'run /bin/signaler asleep\r' >&3
    log_has "signaler: asleep" 4 || true
    printf 'run /bin/signaler asleep\rthrown-away-2\r\003' >&3
    log_has "exited: Signalled(2)" 4 || true

    printf 'thrown-away-3' >&3
    log_has "> thrown-away-3" 1 || true
    printf '\003\034unknown-1\r' >&3 # Ctrl-\ does nothing here
    log_has "unknown command: unknown-1" 1 || true

    for n in 1 2; do
      printf 'run /bin/signaler asleep &\r' >&3
      log_has "signaler: asleep" $((4 + n)) || true
      printf 'ps\r' >&3
      log_has "signaler Running" "$n" || true
      pid=$(awk '/started pid/ {pid = $NF} END {print pid + 0}' "$log")
      if [[ $n == 1 ]]; then printf 'kill %s\r' "$pid" >&3; else printf 'kill %s 9\r' "$pid" >&3; fi
      # It is reported before a prompt, so ask for one until it is.
      for _ in $(seq 1 100); do
        grep -q "pid $pid exited" "$log" && break
        printf '\r' >&3; sleep 0.1
      done
    done
    printf 'kill 99999\rkill\rkill x\rkill 1 3\rrun &\rps\runknown-2\r' >&3
    log_has "unknown command: unknown-2" 1 || true
    printf 'poweroff\r' >&3
  fi
  for _ in $(seq 1 100); do kill -0 "$qpid" 2>/dev/null || break; sleep 0.1; done
  kill -KILL "$qpid" 2>/dev/null || true
  wait "$qpid" || status=$?
  exec 3>&-
  rm -f "$fifo"
  # In the output between the last two commands `ps` shows init and nothing else.
  check "Ctrl-C, Ctrl-\\, & and kill in the shell" \
    '[[ $status -eq 0 ]] && ! grep -q -e "KERNEL PANIC" -e "command: thrown-away" "$log" &&
     [[ $(grep -c "exited: Signalled(2)" "$log") == 4 && $(grep -c "exited: Killed" "$log") == 2 &&
        $(grep -c "exited: Signalled(15)" "$log") == 1 && $(grep -c "exited: Exited(0)" "$log") == 3 &&
        $(grep -c "signaler: asleep" "$log") == 6 ]] &&
     awk "/exited: Exited\(0\)/ {ended++} /^Hello from ext2!/ {hello = ended} END {exit hello != 3}" "$log" &&
     grep -q "kill: no process 99999" "$log" && grep -q "kill: usage: kill PID" "$log" &&
     grep -q "kill: x: not a number" "$log" && grep -q "kill: no signal 3" "$log" && grep -q "run: no path" "$log" &&
     sed -n "/run: no path/,\$p" "$log" | grep -q " init .*Running" &&
     ! sed -n "/run: no path/,\$p" "$log" | grep -qE " (signaler|cat) "'
}
[[ $root_image == 1 ]] && job shell_signals

# `run` starts programs as user 1000, `as` as whoever is named and nothing for a bad number,
# `kill user` ends all of a user's at once, and `ls` shows owners.
shell_users() { # qemu.sh args...
  log="$OUT/shell-users.log"; status=0
  local fifo command bad=0 n
  fifo="$(mktemp -u "${TMPDIR:-/tmp}/qemu-console.XXXXXX")"
  mkfifo "$fifo"
  exec 3<>"$fifo" # the shell's input, held open
  cp "$fs_image" "$DIR/ext2.img"
  # No --timeout: qemu.sh would run QEMU in the background, without this input.
  scripts/qemu.sh --smp 4 --devices "$@" --disk "$DIR/ext2.img" --append "root=0" <"$fifo" >"$log" 2>&1 &
  qpid=$!
  if log_has "shell: type" 1 && log_has "waiting for input" 1; then
    printf 'run /bin/user whoami\r' >&3
    log_has "user: ids 1000 1000 groups 0" 1 || true
    printf 'as 1001 /bin/user whoami\r' >&3
    log_has "user: ids 1001 1001 groups 0" 1 || true
    printf 'as 1001:2000 /bin/user whoami\r' >&3
    log_has "user: ids 1001 2000 groups 0" 1 || true
    printf 'as 0 /bin/user whoami\r' >&3
    log_has "user: ids 0 0 groups 0" 1 || true
    printf 'as 1002:3000 /bin/user whoami | /bin/user whoami pass\r' >&3
    log_has "user: ids 1002 3000 groups 0" 2 || true

    printf 'run /perm/x-root root-spawned\ras 1000 /perm/x-root root-spawned\r' >&3
    log_has "run: /perm/x-root: " 2 || true
    printf 'as 0 /perm/x-root root-spawned\r' >&3
    log_has "exited: Exited(0)" 7 || true
    printf 'ls /perm\r' >&3
    log_has " x-root" 3 || true

    printf 'mark-a\r' >&3
    for command in 'as' 'as 5' 'as /bin/user whoami' 'as :5 /bin/user whoami' 'as 5: /bin/user whoami' \
      'as 5:6:7 /bin/user whoami' 'as +5 /bin/user whoami' 'as -1 /bin/user whoami' 'as 0x10 /bin/user whoami' \
      'as root /bin/user whoami' 'as 5 :6 /bin/user whoami' 'as 4294967295 /bin/user whoami' \
      'as 4294967296 /bin/user whoami' 'as 0:4294967295 /bin/user whoami' 'as 5 &'; do
      printf '%s\r' "$command" >&3
      bad=$((bad + 1))
    done
    printf 'mark-b\r' >&3
    log_has "unknown command: mark-b" 1 || true

    # A program that forks as fast as it can.
    printf 'as 1001 /bin/user recovery entries &\r' >&3
    for n in $(seq 1 50); do
      sleep 0.2
      printf 'mark-c%s\rps\rmark-d%s\r' "$n" "$n" >&3
      log_has "unknown command: mark-d$n" 1 || break
      [[ $(sed -n "/command: mark-c$n\b/,/command: mark-d$n\b/p" "$log" | grep -cE "^ *[0-9]+ +1001 user ") -ge 64 ]] && break
    done
    printf 'kill user 1001 9\r' >&3
    log_has "exited: Killed" 1 || true
    printf 'run /bin/user whoami\r' >&3
    log_has "user: ids 1000 1000 groups 0" 2 || true
    printf 'mark-e\rps\rmark-f\r' >&3
    printf 'kill user 1234\rkill user +5\rkill user x\rkill user 4294967295\rkill user\rmark-g\r' >&3
    log_has "unknown command: mark-g" 1 || true
    printf 'poweroff\r' >&3
  fi
  for _ in $(seq 1 100); do kill -0 "$qpid" 2>/dev/null || break; sleep 0.1; done
  kill -KILL "$qpid" 2>/dev/null || true
  wait "$qpid" || status=$?
  exec 3>&-
  rm -f "$fifo"
  check "run, as, kill user and ls in the shell" \
    '[[ $status -eq 0 ]] && ! grep -q "KERNEL PANIC" "$log" &&
     [[ $(grep -c "user: ids 1000 1000 groups 0" "$log") == 2 && $(grep -c "user: ids 1001 1001 groups 0" "$log") == 1 &&
        $(grep -c "user: ids 1001 2000 groups 0" "$log") == 1 && $(grep -c "user: ids 0 0 groups 0" "$log") == 1 &&
        $(grep -c "user: ids 1002 3000 groups 0" "$log") == 2 ]] &&
     [[ $(grep -c "run: /perm/x-root: permission denied" "$log") == 2 && $(grep -c "exited: Exited(0)" "$log") -ge 8 ]] &&
     grep -Eq "^- 0700 +0 +0 +[0-9]+ x-root" "$log" && grep -Eq "^- 0400 +1000 +0 +[0-9]+ owner" "$log" &&
     grep -Eq "^- 0400 70000 80000 +[0-9]+ big" "$log" &&
     ! sed -n "/command: mark-a/,/command: mark-b/p" "$log" | grep -q "started pid" &&
     [[ $(sed -n "/command: mark-a/,/command: mark-b/p" "$log" | grep -cE "^(as|run): ") == "$bad" ]] &&
     [[ $(grep -cE "^ *[0-9]+ +1001 user " "$log") -ge 64 ]] && grep -q "kill: signalled 64 processes of user 1001" "$log" &&
     sed -n "/command: mark-e/,/command: mark-f/p" "$log" | grep -q " init " &&
     ! sed -n "/command: mark-e/,/command: mark-f/p" "$log" | grep -qE "^ *[0-9]+ +1001 " &&
     grep -q "kill: no process of user 1234" "$log" && [[ $(grep -c "not a user number" "$log") == 3 ]] &&
     grep -q "kill: usage: kill PID" "$log"'
}
[[ $root_image == 1 ]] && job shell_users

# SPI interrupt path end to end: PL031 alarm (SPI) -> GIC distributor -> handler; the same
# slow run does the 1,000,000-round lost-wake-up test (K5 acceptance).
rtc_alarm() {
  log="$OUT/rtc-alarm.log"; status=0
  scripts/qemu.sh --smp 4 --append "selftest selftest.slow poweroff" --timeout 180 </dev/null >"$log" 2>&1 || status=$?
  check "rtc alarm interrupt (SPI)" '[[ $status -eq 0 ]] && grep -q "TEST rtc-alarm-irq: PASS" "$log" && grep -q "SELFTEST: PASS" "$log"'
  check "no lost wake-ups across 1,000,000 cross-CPU park/unpark hand-offs" '[[ $status -eq 0 ]] && grep -q "TEST sched-wakeup: PASS (1000000 park/unpark hand-offs .*none lost" "$log"'
}
job rtc_alarm

# Power button: QEMU system_powerdown pulses PL061 GPIO 3 -> gpio-keys -> the power thread, which
# flushes the disks and stops the drivers before PSCI (D2.5). The second run presses it after the
# self-test removed and rebound both drivers (D2.4).
power_key() { # name, append, text to wait for before a second press ("" = one press), qemu.sh args...
  local name=$1 append=$2 second=$3; shift 3
  log="$OUT/$name.log"; status=0
  local sock; sock="$(mktemp -u "${TMPDIR:-/tmp}/qemu-mon.XXXXXX").sock"
  scripts/qemu.sh --smp 4 --timeout 60 "$@" --append "$append" -- -monitor "unix:$sock,server,nowait" </dev/null >"$log" 2>&1 &
  local qpid=$!
  for _ in $(seq 1 400); do grep -q "shell: type" "$log" 2>/dev/null && break; sleep 0.1; done
  echo system_powerdown | python3 tools/qmon.py "$sock" >/dev/null 2>&1 || true
  if [[ -n $second ]]; then
    for _ in $(seq 1 100); do grep -q "$second" "$log" 2>/dev/null && break; sleep 0.1; done
    # At once: a repeat that must be ignored. After the repeat window: the real second press.
    echo system_powerdown | python3 tools/qmon.py "$sock" >/dev/null 2>&1 || true
    sleep 1.5
    echo system_powerdown | python3 tools/qmon.py "$sock" >/dev/null 2>&1 || true
  fi
  wait "$qpid" || status=$?
  rm -f "$sock"
}
power_off() {
  power_key power-key "" ""
  check "power key (system_powerdown -> GPIO 3 -> PSCI off)" \
    '[[ $status -eq 0 ]] && grep -q "gpio-keys: power key pressed (GPIO 3)" "$log" && grep -q "power: shutting down" "$log" && grep -q "power: PSCI SYSTEM_OFF" "$log"'
}
job power_off

power_off_rebound() {
  power_key power-key-rebound "selftest" ""
  check "power key after its drivers were removed and bound again" \
    '[[ $status -eq 0 ]] && grep -q "TEST driver-rebind: PASS" "$log" && grep -q "TEST driver-suppliers: PASS" "$log" && grep -q "gpio-keys: power key pressed (GPIO 3)" "$log" && grep -q "power: PSCI SYSTEM_OFF" "$log"'
}
job power_off_rebound

# Both disks are flushed and taken out of service before the machine is switched off.
power_off_disks() {
  python3 tools/make-test-disk.py "$DIR/disk.img"
  python3 tools/make-test-disk.py "$DIR/disk2.img" 1024
  power_key power-key-disks "" "" --pci --disk "$DIR/disk.img" --disk2 "$DIR/disk2.img"
  check "power key flushes the disks" \
    '[[ $status -eq 0 ]] && [[ $(grep -c "safe to power off" "$log") -eq 2 ]] && [[ $(awk "/safe to power off/ {n++} /power: PSCI SYSTEM_OFF/ {if (n == 2) ok = 1} END {print ok + 0}" "$log") -eq 1 ]]'
}
job power_off_disks

# A device that never finishes shutting down must not trap the machine on: a second press
# powers off at once, but not one so soon that it is the button bouncing.
power_off_stalled() {
  power_key power-key-stalled "shutdown.stall" "power: stalled"
  check "second power key press does not wait, a bounce is ignored" \
    '[[ $status -eq 0 ]] && grep -q "power: stalled (shutdown.stall)" "$log" && grep -q "power: already shutting down" "$log" && grep -q "power: second request, not waiting for devices" "$log" && grep -q "power: PSCI SYSTEM_OFF" "$log"'
}
job power_off_stalled

# Uniprocessor path still works: one CPU, and SMP disabled on four.
one_cpu() {
  log="$OUT/up.log"; status=0
  scripts/qemu.sh --smp 1 --append "selftest poweroff" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
  check "uniprocessor (-smp 1)" '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && grep -q "TEST smp: SKIP" "$log"'
}
job one_cpu

no_smp() {
  log="$OUT/nosmp.log"; status=0
  scripts/qemu.sh --smp 4 --append "selftest poweroff nosmp" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
  check "nosmp on 4 CPUs" '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && ! grep -q "CPUs ready" "$log"'
}
job no_smp

# Tickless idle (F2): idle CPUs take (almost) no timer interrupts; tick=periodic is the rollback
# and must keep the old rate (the row then only reports the baseline).
tickless() {
  log="$OUT/tickless.log"; status=0
  scripts/qemu.sh --smp 4 --append "selftest poweroff" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  check "tickless idle (-smp 4)" '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && grep -q "idle-wakeups: PASS.*(tickless)" "$log"'
}
alone tickless

tick_periodic() {
  log="$OUT/tickperiodic.log"; status=0
  scripts/qemu.sh --smp 4 --append "selftest poweroff tick=periodic" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  check "tick=periodic rollback (-smp 4)" '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && grep -q "idle-wakeups: PASS.*(periodic)" "$log"'
}
alone tick_periodic

# Failure path: an unhandled exception must be reported and must not hang.
crash_report() {
  log="$OUT/crashtest.log"; status=0
  scripts/qemu.sh --append "crashtest poweroff" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -eq 0 ]] && grep -q "KERNEL PANIC" "$log" && grep -q "BRK (AArch64)" "$log" && grep -q "ELR 0x" "$log"; then
    echo "crashtest: PASS (unhandled BRK reported with register dump, powered off)" | tee -a "$summary"
  else
    echo "crashtest: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
  fi
}
job crash_report

# F3 (docs/design/kernel-stack-guards.md): a kernel thread that overflows its stack must end in a
# classified report from the guard page, on its own emergency stack, not corrupt a neighbour.
stack_overflow() {
  log="$OUT/stackcrash.log"; status=0
  scripts/qemu.sh --smp 2 --append "stackcrash poweroff" --timeout 40 </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -eq 0 ]] && grep -q "KERNEL STACK OVERFLOW on cpu" "$log" && grep -q "data abort (EC 0x25" "$log" && ! grep -q "unhandled exception" "$log"; then
    echo "stack-overflow: PASS (guard page fault reported with SP, ELR and FAR, powered off)" | tee -a "$summary"
  else
    echo "stack-overflow: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
  fi
}
job stack_overflow

# Rollback: kstack=linear keeps contiguous unguarded stacks and the selftest still passes.
stack_linear() {
  log="$OUT/kstack-linear.log"; status=0
  scripts/qemu.sh --smp 4 --append "selftest poweroff kstack=linear" --timeout 150 </dev/null >"$log" 2>&1 || status=$?
  check "kstack=linear rollback (-smp 4)" '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && grep -q "kstack-guard: PASS.*kstack=linear" "$log"'
}
job stack_linear

# Fatal-fault policy (F1, docs/design/fatal-faults.md, test REL-001): each kind of fatal fault, on
# four CPUs, produces exactly one complete report, stops the other CPUs (except the one that hangs
# on purpose in peer-hang), and powers off.
fatal_case() { # kind, then fixed strings the report must contain
  local kind="$1"; shift
  local log="$OUT/fatal-$kind.log" status=0 ok=1 missing=""
  scripts/qemu.sh --smp 4 --append "crashtest=$kind poweroff" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  [[ $status -eq 0 && $(grep -c "KERNEL PANIC" "$log") -eq 1 ]] || ok=0
  for pat in "build   : " "where   : " "cpus    :" "trace   :" "end of panic report" "$@"; do
    grep -qF -- "$pat" "$log" || { ok=0; missing="$missing [$pat]"; }
  done
  if [[ $kind != peer-hang ]] && grep -q "NOT STOPPED" "$log"; then ok=0; missing="$missing [a CPU was not stopped]"; fi
  if [[ $ok == 1 ]]; then
    echo "fatal-fault $kind: PASS (one report on 4 CPUs, powered off)" | tee -a "$summary"
  else
    echo "fatal-fault $kind: FAIL ($log, exit $status, missing:$missing)" | tee -a "$summary"; fail=1
  fi
}
job fatal_case brk "BRK (AArch64)" "ELR 0x" "x30 " "exception frame"
job fatal_case dabt "data abort (EC 0x25" "FAR 0xffffff0000000000" "x28 "
job fatal_case iabt "instruction abort (EC 0x21" "ELR 0xffffff0000000000"
job fatal_case lock "scheduler state unavailable"
job fatal_case tick "panic inside the tick handler" " irq "
job fatal_case secondary "where   : cpu1" "cpu0: stopped"
job fatal_case peer-hang "cpu0: reporting" "cpu1: NOT STOPPED"

# Soft watchdog (F4, docs/design/soft-watchdog.md, test REL-002): both induced hangs end in one complete
# report, and the stall it reports is no shorter than the limit and at most three ticks longer.
watchdog_case() { # name, qemu cpus, watchdog argument, crash kind, limit in ms, then required strings
  local name="$1" cpus="$2" arg="$3" kind="$4" limit="$5"; shift 5
  local log="$OUT/watchdog-$name.log" status=0 ok=1 missing="" age
  scripts/qemu.sh --smp "$cpus" --append "crashtest=$kind $arg poweroff" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  [[ $status -eq 0 && $(grep -c "KERNEL PANIC" "$log") -eq 1 ]] || ok=0
  for pat in "WATCHDOG: " "(limit $limit ms)" "trace   :" "end of panic report" "$@"; do
    grep -qF -- "$pat" "$log" || { ok=0; missing="$missing [$pat]"; }
  done
  age=$(grep -oE '(no timer interrupt for|waited) [0-9]+ ms' "$log" | head -1 | grep -oE '[0-9]+')
  if [[ -z $age || $age -lt $limit || $age -gt $((limit + 30)) ]]; then ok=0; missing="$missing [stall ${age:-?} ms not in $limit..$((limit + 30))]"; fi
  if [[ $ok == 1 ]]; then
    echo "watchdog $name: PASS (stopped after $age ms, limit $limit ms, one report)" | tee -a "$summary"
  else
    echo "watchdog $name: FAIL ($log, exit $status, missing:$missing)" | tee -a "$summary"; fail=1
  fi
}
alone watchdog_case masked-loop 2 "watchdog=200" hang-masked 200 "detected on cpu0" "cpu1: NOT STOPPED"
alone watchdog_case lock-deadlock 2 "watchdog=200" hang-deadlock 200 "ms for lock" "held by cpu"
alone watchdog_case default-limit 4 "" hang-masked 1000 "detected on cpu" "NOT STOPPED"

# Rollback: with watchdog=off the same hang goes unnoticed (the harness timeout ends it).
watchdog_off() {
  log="$OUT/watchdog-off.log"; status=0
  scripts/qemu.sh --smp 2 --append "crashtest=hang-masked watchdog=off poweroff" --timeout 8 </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -ne 0 ]] && ! grep -q "KERNEL PANIC" "$log" && grep -q "watchdog   : off" "$log"; then
    echo "watchdog=off rollback: PASS (the hang is not reported, as intended)" | tee -a "$summary"
  else
    echo "watchdog=off rollback: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
  fi
}
job watchdog_off

# False positives: four CPUs under lock contention, sleeps and non-yielding work for 20 s with the
# default limit. The 1-hour run of REL-002 is documented in docs/design/soft-watchdog.md.
watchdog_soak() {
  log="$OUT/watchdog-soak.log"; status=0
  scripts/qemu.sh --smp 4 --append "crashtest=soak soak=20 poweroff" --timeout 90 </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -eq 0 ]] && grep -q "crashtest: soak done" "$log" && ! grep -q "KERNEL PANIC" "$log"; then
    echo "watchdog soak: PASS ($(grep -o 'longest timer gap per CPU (us) \[[0-9, ]*\]' "$log"), no false positive)" | tee -a "$summary"
  else
    echo "watchdog soak: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
  fi
}
alone watchdog_soak

# Overflow checks (F5, docs/design/overflow-and-allocation-failure.md, risk R10): integer overflow in the release
# kernel is a panic with the full report, not a silent wrap.
job fatal_case overflow "attempt to add with overflow"

# Allocation failure (F5, test REL-003). Kernel-internal allocations are fail-stop: failing each
# heap allocation of one process start-up in turn must end in one report that says the allocation
# failed, never in a hang, a second panic or a silent success after the injection fired.
allocation_failures() {
  log="$OUT/allocfail-count.log"; status=0
  scripts/qemu.sh --smp 2 --append "crashtest=allocfail allocfail=0 poweroff" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
  count=$(grep -o 'nth=0: [0-9]* allocations' "$log" | grep -o '[0-9]*' | tail -1)
  if [[ $status -ne 0 || -z $count || $count -lt 5 ]]; then
    echo "allocation failure sweep: FAIL (could not count the allocations: $log, exit $status)" | tee -a "$summary"; fail=1
  else
    bad=""; refused=0; fatal=0
    for n in $(seq 1 $((count + 1))); do
      log="$OUT/allocfail-$n.log"; status=0
      scripts/qemu.sh --smp 2 --append "crashtest=allocfail allocfail=$n poweroff" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
      if [[ $status -eq 0 ]] && [[ $(grep -c "KERNEL PANIC" "$log") -eq 1 ]] && grep -q "memory allocation of [0-9]* bytes failed" "$log" && grep -q "end of panic report" "$log"; then
        fatal=$((fatal + 1))
      elif [[ $status -eq 0 ]] && ! grep -q "KERNEL PANIC" "$log" && grep -q "failure injected true, workload ok false" "$log" \
           && grep -q "allocfail refused: .*; frames lost 0, next start ok true" "$log"; then
        refused=$((refused + 1))  # the start was refused with an error, nothing was lost
      elif [[ $status -eq 0 ]] && ! grep -q "KERNEL PANIC" "$log" && grep -q "failure injected false, workload ok true" "$log" \
           && [[ $(grep -o "nth=$n: [0-9]* allocations" "$log" | grep -o "[0-9]* allocations" | grep -o "[0-9]*" | tail -1) -lt $n ]]; then
        :  # this run made fewer than n allocations (the count varies from boot to boot): nothing to fail
      else
        bad="$bad $n"
      fi
    done
    if [[ -z $bad ]]; then
      echo "allocation failure sweep (REL-003, kernel-internal): PASS ($((count + 1)) runs, the N-th heap allocation failing in run N: $refused refused the start with nothing lost, $fatal ended in one panic report, $((count + 1 - refused - fatal)) made fewer than N)" | tee -a "$summary"
    else
      echo "allocation failure sweep (REL-003, kernel-internal): FAIL (indices:$bad; logs in $OUT/allocfail-*.log)" | tee -a "$summary"; fail=1
    fi
  fi
}
job allocation_failures

# The system call path is not fail-stop: read_input returns ENOMEM for each failed allocation and
# keeps the queued events (selftest row alloc-failure-input; needs the input device).
allocation_failure_input() {
  log="$OUT/allocfail-syscall.log"; status=0
  scripts/qemu.sh --smp 4 --devices --append "selftest poweroff" --timeout 60 </dev/null >"$log" 2>&1 || status=$?
  check "read_input allocation failure gives ENOMEM, queue and heap intact (REL-003, syscall path)" \
    '[[ $status -eq 0 ]] && grep -q "TEST alloc-failure-input: PASS" "$log"'
}
job allocation_failure_input

# The policies: halt keeps the report and stays up, reset asks PSCI, legacy is the rollback.
policy_halt() {
  log="$OUT/fatal-halt.log"; status=0
  scripts/qemu.sh --smp 4 --append "crashtest=dabt panic=halt" --timeout 10 </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -eq 142 ]] && grep -q "end of panic report" "$log" && ! grep -q "^power:" "$log"; then
    echo "fatal-fault policy halt: PASS (report printed, machine left halted)" | tee -a "$summary"
  else
    echo "fatal-fault policy halt: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
  fi
}
job policy_halt

policy_reset() {
  log="$OUT/fatal-reset.log"; status=0
  scripts/qemu.sh --smp 4 --append "crashtest=dabt panic=reset" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -eq 0 ]] && grep -q "end of panic report" "$log" && grep -q "PSCI SYSTEM_RESET" "$log"; then
    echo "fatal-fault policy reset: PASS (report printed, PSCI SYSTEM_RESET)" | tee -a "$summary"
  else
    echo "fatal-fault policy reset: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
  fi
}
job policy_reset

policy_legacy() {
  log="$OUT/fatal-legacy.log"; status=0
  scripts/qemu.sh --smp 4 --append "crashtest=dabt panic=legacy poweroff" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -eq 0 ]] && grep -q "KERNEL PANIC: " "$log" && ! grep -q "build   : " "$log"; then
    echo "fatal-fault policy legacy: PASS (one-line message, as before F1)" | tee -a "$summary"
  else
    echo "fatal-fault policy legacy: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
  fi
}
job policy_legacy

# TMR-001 (docs/testing/test-plan.md): the sleep sweep under QEMU's deterministic, instruction-counted
# time, where host timing cannot move a sample. Every sleep must last at least the requested time,
# and no later than 1 ms after it (the deadline model of tools/sleep-analyze.py).
sleep_sweep() {
  log="$OUT/sleep-sweep.log"; status=0
  scripts/qemu.sh --append "benchsleep=20" --timeout 180 -- -icount shift=0,sleep=off </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -eq 0 ]] && grep -q "^bench: done" "$log" && python3 tools/sleep-analyze.py --strict-model "$log" >"$OUT/sleep-sweep.txt" 2>&1; then
    echo "sleep-sweep: PASS (560 samples within [ms, ms + 1 ms], none shorter than requested)" | tee -a "$summary"
  else
    echo "sleep-sweep: FAIL ($log, $OUT/sleep-sweep.txt, exit $status)" | tee -a "$summary"; fail=1
  fi
}
alone sleep_sweep

# Interactive path: no flags -> shell prompt; QEMU is stopped by the timeout (exit 142).
shell_prompt() {
  log="$OUT/shell.log"; status=0
  scripts/qemu.sh --timeout 5 </dev/null >"$log" 2>&1 || status=$?
  if [[ $status -eq 142 ]] && grep -q "shell: type 'help'" "$log" && grep -q "\[pid 1\] hello from user space (EL0)" "$log"; then
    echo "shell: PASS (prompt reached; init ran at EL0 and printed via a syscall)" | tee -a "$summary"
  else
    echo "shell: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
  fi
}
job shell_prompt

# --- Running the jobs ---

fail=0
started=$SECONDS
header="$(printf "%-6s %-11s %-5s %-7s %-10s %-10s %-10s %-12s %-10s" entry cpu runs result console_us mmu_on_us devices_us first_frame ready_us)"
echo "$header"
running=() # job numbers
pids=()    # by job number

# Ends a job's shell first, so that it does not go on with its next test.
kill_tree() { # pid
  local children child
  children=$(pgrep -P "$1" || true)
  kill "$1" 2>/dev/null || true
  for child in $children; do kill_tree "$child"; done
}
stop_all() {
  local i
  for i in ${running[@]+"${running[@]}"}; do kill_tree "${pids[$i]}"; done
}
trap stop_all EXIT
trap 'exit 130' INT TERM

start_job() { # number
  DIR="$WORK/$1"
  mkdir "$DIR"
  (
    trap - EXIT INT TERM
    summary="$DIR/summary"; fail=0
    : > "$summary"
    eval "${commands[$1]}"
    echo "$fail" > "$DIR/result"
  ) </dev/null >"$DIR/output" 2>&1 &
  pids[$1]=$!
  running+=("$1")
}

# Takes the jobs that have ended off the list and shows what they said.
collect() {
  local i still=()
  for i in ${running[@]+"${running[@]}"}; do
    if kill -0 "${pids[$i]}" 2>/dev/null; then still+=("$i"); continue; fi
    if [[ ! -s $WORK/$i/result ]]; then
      echo "${commands[$i]}: FAIL (the test itself stopped early; its output is in $WORK/$i/output)" | tee -a "$WORK/$i/summary" >>"$WORK/$i/output"
      echo 1 > "$WORK/$i/result"
    fi
    [[ $(<"$WORK/$i/result") == 0 ]] || fail=1
    cat "$WORK/$i/output"
    rm -f "$WORK/$i"/*.img
  done
  [[ ${#still[@]} -ne ${#running[@]} ]] || return 0
  running=(${still[@]+"${still[@]}"})
  # In the order of this script, whatever ended first; complete up to here if interrupted.
  { echo "$header"; for i in ${commands[@]+"${!commands[@]}"}; do [[ ! -s $WORK/$i/result ]] || cat "$WORK/$i/summary"; done; } > "$OUT/summary.txt"
}
wait_for_slot() { # how many may still run
  collect
  while [[ ${#running[@]} -gt $1 ]]; do sleep 0.2; collect; done
}
# Whether macOS has memory for a second QEMU (1 = normal, 2 = warning, 4 = critical).
memory_free() { [[ "$(sysctl -n kern.memorystatus_vm_pressure_level 2>/dev/null || echo 1)" == 1 ]]; }

short=0 # jobs that waited for memory
for mode in shared alone; do
  for i in ${commands[@]+"${!commands[@]}"}; do
    [[ ${modes[$i]} == "$mode" ]] || continue
    slots=$((JOBS - 1)); [[ $mode == shared ]] || slots=0
    wait_for_slot "$slots"
    if [[ ${#running[@]} -gt 0 ]] && ! memory_free; then short=$((short + 1)); wait_for_slot 0; fi
    start_job "$i"
  done
  wait_for_slot 0
done
if [[ ${#commands[@]} -eq 0 ]]; then echo "no job matches ONLY='$ONLY'" >&2; exit 2; fi
[[ $short == 0 ]] || echo "$short jobs did not run beside another one: macOS was short of memory"
echo "${#commands[@]} jobs, $JOBS at once, $((SECONDS - started)) s: $([[ $fail == 0 ]] && echo PASS || echo FAIL)"
exit $fail
