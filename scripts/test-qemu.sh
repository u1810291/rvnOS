#!/usr/bin/env bash
# QEMU acceptance matrix and boot-time baseline (milestones K1-K6).
#
# For each configuration (entry EL x CPU model) boots REPEAT times with "selftest poweroff"
# and requires: QEMU exits 0 (PSCI SYSTEM_OFF), "SELFTEST: PASS", no panic. Then checks the
# failure path (crashtest must print a register dump and power off) and the interactive path
# (shell prompt appears). Writes logs and a summary to target/qemu-test/.
#
# Timings are QEMU TCG wall-clock-driven numbers: use them to catch regressions between
# commits on the same host, never to compare with the Pixel or with Linux.
set -euo pipefail
cd "$(dirname "$0")/.."
REPEAT="${REPEAT:-5}"
OUT=target/qemu-test
mkdir -p "$OUT"
[[ "${SKIP_BUILD:-0}" == 1 ]] || scripts/build.sh release >/dev/null

fail=0
summary="$OUT/summary.txt"
: > "$summary"
printf "%-6s %-11s %-5s %-7s %-10s %-10s %-10s %-10s\n" entry cpu runs result console_us mmu_on_us devices_us ready_us | tee -a "$summary"

median() { sort -n | awk '{a[NR]=$1} END {if (NR==0) print "-"; else print a[int((NR+1)/2)]}'; }

CONFIGS=("el1 cortex-a55" "el1 cortex-a76" "el2 cortex-a55" "el2 cortex-a76")
# Hardware-accelerated row (Apple Silicon): real cores and caches, EL1 entry only.
[[ "$(sysctl -n kern.hv_support 2>/dev/null)" == 1 ]] && CONFIGS+=("hvf host")
for config in "${CONFIGS[@]}"; do
  read -r el cpu <<<"$config"
  {
    ok=0
    : > "$OUT/times.$el.$cpu"
    for i in $(seq 1 "$REPEAT"); do
      log="$OUT/$el-$cpu-$i.log"
      args=(--cpu "$cpu" --smp 4 --append "selftest poweroff" --timeout 60)
      [[ $el == el2 ]] && args+=(--el2)
      [[ $el == hvf ]] && args=(--hvf --smp 4 --append "selftest poweroff" --timeout 60)
      status=0
      scripts/qemu.sh "${args[@]}" </dev/null >"$log" 2>&1 || status=$?
      if [[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && ! grep -q "KERNEL PANIC" "$log" && grep -q "4/4 CPUs ready" "$log" \
         && { [[ $el == hvf ]] || grep -q "entry EL   : EL${el#el}" "$log"; }; then
        ok=$((ok + 1))
        awk '/^TIMELINE/ {t[$2]=$3} END {print t["console"], t["mmu-on"], t["devices"], t["ready"]}' "$log" >> "$OUT/times.$el.$cpu"
      else
        echo "FAILED: $log (exit $status)"; fail=1
      fi
    done
    c=$(cut -d' ' -f1 "$OUT/times.$el.$cpu" | median)
    m=$(cut -d' ' -f2 "$OUT/times.$el.$cpu" | median)
    g=$(cut -d' ' -f3 "$OUT/times.$el.$cpu" | median)
    r=$(cut -d' ' -f4 "$OUT/times.$el.$cpu" | median)
    res=PASS; [[ $ok -eq $REPEAT ]] || res=FAIL
    printf "%-6s %-11s %-5s %-7s %-10s %-10s %-10s %-10s\n" "$el" "$cpu" "$ok/$REPEAT" "$res" "$c" "$m" "$g" "$r" | tee -a "$summary"
  }
done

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
layout 2g --mem 2G --append "selftest poweroff"
layout numa2-adjacent --mem 256M --smp 2 --append "selftest poweroff" -- \
  -object memory-backend-ram,id=m0,size=128M -object memory-backend-ram,id=m1,size=128M \
  -numa node,memdev=m0,cpus=0 -numa node,memdev=m1,cpus=1

check() { # name, condition-description; reads $log and $status
  if eval "$2"; then echo "$1: PASS" | tee -a "$summary"; else echo "$1: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1; fi
}

# Device graph, failure isolation: the GPIO controller "times out"; gpio-keys (its only
# dependent) must be skipped, everything else bound, boot and self-tests unaffected.
log="$OUT/devgraph-fault.log"; status=0
scripts/qemu.sh --append "selftest poweroff devgraph.fail=arm,pl061" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
check "devgraph fault isolation (pl061 timeout -> gpio-keys skipped)" \
  '[[ $status -eq 0 ]] && grep -q "DEV 1  TIMEOUT  pl061-gpio   /pl061@9030000" "$log" && grep -q "SKIPPED  gpio-keys    /gpio-keys.*blocked by /pl061@9030000" "$log" && grep -q "1 timed out, 1 skipped" "$log" && grep -q "SELFTEST: PASS" "$log"'

# Device graph with a real virtio device in a slot.
log="$OUT/devgraph-virtio.log"; status=0
scripts/qemu.sh --append "selftest poweroff" --timeout 30 -- -device virtio-rng-device </dev/null >"$log" 2>&1 || status=$?
check "virtio-mmio identification (virtio-rng -> entropy device)" \
  '[[ $status -eq 0 ]] && grep -q "virtio     : .* entropy device (ID 4)" "$log" && grep -q "6 bound" "$log" && grep -q "SELFTEST: PASS" "$log"'

# SPI interrupt path end to end: PL031 alarm (SPI) -> GIC distributor -> handler; the same
# slow run does the 1,000,000-round lost-wake-up test (K5 acceptance).
log="$OUT/rtc-alarm.log"; status=0
scripts/qemu.sh --smp 4 --append "selftest selftest.slow poweroff" --timeout 180 </dev/null >"$log" 2>&1 || status=$?
check "rtc alarm interrupt (SPI)" '[[ $status -eq 0 ]] && grep -q "TEST rtc-alarm-irq: PASS" "$log" && grep -q "SELFTEST: PASS" "$log"'
check "no lost wake-ups across 1,000,000 cross-CPU park/unpark hand-offs" '[[ $status -eq 0 ]] && grep -q "TEST sched-wakeup: PASS (1000000 park/unpark hand-offs .*none lost" "$log"'

# Power button: QEMU system_powerdown pulses PL061 GPIO 3 -> gpio-keys -> orderly power-off.
log="$OUT/power-key.log"; status=0
sock="$(mktemp -u -t qemu-mon).sock"
scripts/qemu.sh --timeout 30 -- -monitor "unix:$sock,server,nowait" </dev/null >"$log" 2>&1 &
qpid=$!
for _ in $(seq 1 100); do grep -q "shell: type" "$log" 2>/dev/null && break; sleep 0.1; done
echo system_powerdown | nc -U "$sock" >/dev/null 2>&1 || true
wait "$qpid" || status=$?
rm -f "$sock"
check "power key (system_powerdown -> GPIO 3 -> PSCI off)" \
  '[[ $status -eq 0 ]] && grep -q "gpio-keys: power key pressed (GPIO 3)" "$log" && grep -q "power: PSCI SYSTEM_OFF" "$log"'

# Uniprocessor path still works: one CPU, and SMP disabled on four.
log="$OUT/up.log"; status=0
scripts/qemu.sh --smp 1 --append "selftest poweroff" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
check "uniprocessor (-smp 1)" '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && grep -q "TEST smp: SKIP" "$log"'
log="$OUT/nosmp.log"; status=0
scripts/qemu.sh --smp 4 --append "selftest poweroff nosmp" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
check "nosmp on 4 CPUs" '[[ $status -eq 0 ]] && grep -q "SELFTEST: PASS" "$log" && ! grep -q "CPUs ready" "$log"'

# Failure path: an unhandled exception must be reported and must not hang.
log="$OUT/crashtest.log"; status=0
scripts/qemu.sh --append "crashtest poweroff" --timeout 30 </dev/null >"$log" 2>&1 || status=$?
if [[ $status -eq 0 ]] && grep -q "KERNEL PANIC" "$log" && grep -q "BRK (AArch64)" "$log" && grep -q "ELR 0x" "$log"; then
  echo "crashtest: PASS (unhandled BRK reported with register dump, powered off)" | tee -a "$summary"
else
  echo "crashtest: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
fi

# Interactive path: no flags -> shell prompt; QEMU is stopped by the timeout (exit 142).
log="$OUT/shell.log"; status=0
scripts/qemu.sh --timeout 5 </dev/null >"$log" 2>&1 || status=$?
if [[ $status -eq 142 ]] && grep -q "shell: type 'help'" "$log" && grep -q "\[pid 1\] hello from user space (EL0)" "$log"; then
  echo "shell: PASS (prompt reached; init ran at EL0 and printed via a syscall)" | tee -a "$summary"
else
  echo "shell: FAIL ($log, exit $status)" | tee -a "$summary"; fail=1
fi

exit $fail
