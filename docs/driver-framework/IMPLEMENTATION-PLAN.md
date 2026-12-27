# Driver framework and Linux-parity plan

Status key: done, in progress, planned. Each step is one branch from `main`, with host tests,
`cargo kclippy` and `scripts/test-qemu.sh` before commit. Nothing is pushed without approval.

## D1: a documented driver contract and a template (in progress)

- `DRIVER-GUIDE.md`: the rules, the two-piece structure, a step-by-step recipe, a checklist.
- `crates/drivers/template`: a worked example (a made-up countdown timer) with host tests,
  including a device-behaviour model (write-1-to-clear) in the mock.
- `crates/drivers/template/tests/conventions.rs`: for every crate under `crates/drivers/`,
  checks `#![forbid(unsafe_code)]`, workspace lints, no `kcore` dependency, at least one
  test, and workspace membership. Runs in `cargo test` (CI host job).
- Acceptance: all host tests pass; breaking a rule in any driver fails the check (verified
  by removing `forbid(unsafe_code)` from `pl031` and seeing the test fail).
- Does not change kernel behaviour, so no QEMU change is expected.

## D2: kernel-side driver API (in progress)

- Done: D2.1 block class and registry (`crates/blockdev`); D2.2 interrupt handlers that carry
  their device instance (`interrupts::IrqHandler`, `register_handler`, `release`; `TEST irq-context`); D2.3 one `Disk` instance per virtio block
  device (`kernel/src/block.rs`), so any number of disks bind. The suite runs two disks on
  virtio-mmio, PCI and PCI behind the SMMU (`TEST virtio-blk-multi`).
- Limit: shared interrupt lines are refused, so a PCI disk whose INTx line is already taken
  stays unbound (QEMU `virt` routes four lines, by slot).
- Done: D2.4 the `Driver` trait (`kernel/src/devices.rs`): `probe` returns an instance that
  holds all of the device's state, `remove` stops it. `devices::unbind` / `bind` (shell:
  `unbind PATH`, `bind PATH`) use the device graph to refuse removing a supplier in use or
  binding before a supplier. `interrupts::release` disables an SPI and waits for a running
  handler; `OwnedMmio` gives the register claim back. PL031, PL061 and `gpio-keys` use it
  (`TEST driver-rebind`, `driver-suppliers`, `irq-release`).
- Done: D2.6 PCI functions are nodes of the device graph. The host bridge enumerates the bus;
  each function a driver claims gets a node with its own path (`/pcie@10000000/00:02.0`). It
  is probed after its host bridge, IOMMU and interrupt controller, and a refused function
  shows as FAILED.
- Still to do: move the other drivers in `DRIVERS` (marked `fixed`) onto the trait, the
  virtio ones included.
- Done: D2.5 orderly shutdown. `power::request` (safe in interrupt context) wakes a "power"
  thread, which calls `devices::shutdown` and then PSCI. `BlockDevice::shutdown` flushes a disk
  and takes it out of service (`disks::shutdown`, every disk, last registered first);
  `Driver::shutdown` (default: nothing; the RTC masks its alarm) runs on the bound instances,
  consumers before suppliers (`Graph::shutdown_order`). The power key, the shell's
  `poweroff` and `reboot`, and the `poweroff` boot argument use it. A second request
  more than a second after the first powers off at once, so a hung driver cannot trap the
  machine and a bouncing button cannot skip the flush; `shutdown.stall`
  tests that. Fatal paths and the bench exits still power off at once (`TEST disk-shutdown`).
- Device classes behind traits: block, character, network, input, display. Existing virtio
  drivers move onto them.
- Consumer APIs a Pixel driver needs: clock, reset, power domain, regulator, GPIO, pinctrl.
  Each needs its own investigation of the device tree bindings first (not yet read).
- Acceptance: the existing QEMU suite passes unchanged; a second device instance binds
  (met for disks by D2.3; display and input are still single-instance).

## F1: VFS and a read-only filesystem (planned)

Paths, files and directories over the virtio block disk. Needs D2's block class.

## F2: `exec` and `fork` (planned)

Load programs from the filesystem instead of the image. Then `fork`.

## F3: threads, futexes, pipes, signals (planned)

## F4: users, UIDs, permissions (planned; only useful once files exist)

## F5: networking (planned)

A virtio-net driver on the network class, then a TCP/IP stack. Prefer an existing `no_std`
stack to writing one. Largest piece; last.

## F6: Pixel hardware drivers (blocked)

UFS, display and others. Blocked on the phone to wipe, a 1.8 V UART adapter and the R9
licence decision.

## Not planned

Loadable modules (see INVESTIGATION.md), matching Linux's full syscall surface, and Linux
driver compatibility.

## Known performance debt (separate from this plan)

The bisect of 2026-12-27 found the context switch about 24% slower than before F1 (25.3 to
31.5 µs) with F1, F2 and F3 the visible steps. Nothing in D1 touches that path. Fixing it is a
separate task.
