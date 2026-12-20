#!/usr/bin/env bash
# Boots the kernel Image on QEMU virt (GICv3).
# Usage: scripts/qemu.sh [--el2 | --hvf] [--cpu cortex-a76] [--smp 1] [--mem 128M]
#                        [--devices] [--disk PATH] [--append "args"] [--timeout SEC]
#                        [--image PATH] [-- extra QEMU args]
# --devices attaches a virtio disk (--disk, default target/qemu-disk.img, created with the
# self-test pattern by tools/make-test-disk.py if missing), a virtio GPU and a virtio keyboard.
# virtio-mmio slots always use the version 2 transport (the kernel has no legacy support).
# --hvf runs the guest on the host's own cores through macOS Hypervisor.framework (EL1 only,
# real caches; MMIO accesses become VM exits). Default is TCG emulation.
# --el2 enables EL2 so the kernel is entered at EL2 (exercises the EL2->EL1 drop that the
# Pixel may need). Exit: QEMU's status (0 after PSCI SYSTEM_OFF); 142 on timeout.
set -euo pipefail
cd "$(dirname "$0")/.."
EL2=""; ACCEL=(); CPU=cortex-a76; SMP=1; MEM=128M; APPEND=""; TIMEOUT=0; IMAGE=target/kernel/release/Image; EXTRA=()
DEVICES=(); DISK=target/qemu-disk.img; WANT_DEVICES=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --el2) EL2=",virtualization=on"; shift ;;
    --hvf) ACCEL=(-accel hvf); CPU=host; shift ;;
    --cpu) CPU="$2"; shift 2 ;;
    --smp) SMP="$2"; shift 2 ;;
    --append) APPEND="$2"; shift 2 ;;
    --timeout) TIMEOUT="$2"; shift 2 ;;
    --image) IMAGE="$2"; shift 2 ;;
    --mem) MEM="$2"; shift 2 ;;
    --devices) WANT_DEVICES=1; shift ;;
    --disk) DISK="$2"; shift 2 ;;
    --) shift; EXTRA=("$@"); break ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
if [[ $WANT_DEVICES == 1 ]]; then
  [[ -f $DISK ]] || python3 tools/make-test-disk.py "$DISK"
  DEVICES=(-drive "file=$DISK,if=none,format=raw,id=disk0" -device virtio-blk-device,drive=disk0
           -device virtio-gpu-device -device virtio-keyboard-device)
fi
CMD=(qemu-system-aarch64 -M "virt,gic-version=3$EL2" ${ACCEL[@]+"${ACCEL[@]}"} -cpu "$CPU" -smp "$SMP" -m "$MEM"
     -nographic -no-reboot -global virtio-mmio.force-legacy=false ${DEVICES[@]+"${DEVICES[@]}"}
     -kernel "$IMAGE" -append "$APPEND" ${EXTRA[@]+"${EXTRA[@]}"})
[[ $TIMEOUT -gt 0 ]] || exec "${CMD[@]}"

# Watchdog: QEMU ignores SIGALRM-style timeouts, so kill it outright after TIMEOUT seconds.
flag="$(mktemp -t qemu-timeout)"; rm -f "$flag"
"${CMD[@]}" & pid=$!
# The watchdog must not hold the caller's stdout/stderr (a pipe would stay open until the
# sleep ends) and must not leave its sleep behind when cancelled.
(
  trap 'kill "$sp" 2>/dev/null; exit 0' TERM
  sleep "$TIMEOUT" & sp=$!
  wait "$sp"
  kill -0 "$pid" 2>/dev/null && touch "$flag" && kill -KILL "$pid"
) >/dev/null 2>&1 &
watchdog=$!
status=0; wait "$pid" || status=$?
kill "$watchdog" 2>/dev/null || true; wait "$watchdog" 2>/dev/null || true
if [[ -f $flag ]]; then rm -f "$flag"; echo "[qemu.sh] timeout after ${TIMEOUT}s" >&2; exit 142; fi
exit "$status"
