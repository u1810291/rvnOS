# Driver framework: investigation

Goal (user request, 2026-12-27): bring this kernel closer to Linux's feature set, with the
ability to write drivers. This document records what exists today. The plan is in
`../plans/driver-and-linux-parity-plan.md`; how to write a driver today is in `../guides/writing-a-driver.md`.

## What was read

`kernel/src/devices.rs`, `kernel/src/rtc.rs`, `kernel/src/interrupts.rs` (`register_irq`),
`crates/mmio/src/lib.rs` and `mock.rs`, `crates/devgraph/src/lib.rs`,
`crates/drivers/pl031`, the crate list under `crates/drivers/`, `docs/design/kernel-architecture.md`
§3d. **Not read in detail:** `kernel/src/block.rs`, `virtio.rs`, `pci.rs`, `iommu.rs`, the
clock, reset, power-domain and pinctrl handling in `devgraph`. Statements about those are
marked as not verified.

## How a driver works today

A driver is two pieces.

1. **A driver crate** under `crates/drivers/<name>/`:
   - `#![forbid(unsafe_code)]`; all 12 existing driver crates have it (checked by grep).
   - Written against `mmio::Io`, so it never sees a raw pointer. Real registers are
     `mmio::MmioRegion`, created only in `kcore::resources`, which hands out each physical
     range at most once.
   - Host-tested against `mmio::mock::MockIo`, which records accesses and can model device
     behaviour through `on_write`.
2. **Kernel glue** in `kernel/src/<name>.rs`: a `probe(&Probe) -> Result<(), ProbeError>` that
   claims the register window (`Probe::claim(index)`), builds the driver, stores it in a
   static (`BootCell`, `IrqCell`) and registers an interrupt (`interrupts::register_irq(node,
   index, handler: fn())`). Example: `kernel/src/rtc.rs` (about 40 lines).

The driver is made known to the kernel by one line in the `DRIVERS` table in `devices.rs`:
a name, the device-tree `compatible` strings it handles, and the probe function.

`devgraph` builds the device dependency graph from the device tree (interrupt parents,
clocks, resets, power domains, IOMMUs, GPIOs, supplies, pinctrl, parent bus), then probes each
device once, after its suppliers. A failed supplier marks its dependents skipped. There is no
retry. Each probe is timed against a 50 ms budget.

Device memory shared with hardware goes through `mmio::dma::DmaMemory`; the kernel picks
physical or IOVA addresses (`kernel/src/dma.rs`). Only `dma-coherent` devices are driven (no
cache maintenance).

## What is good

- Unsafe code is confined to the trusted core; drivers cannot cause memory unsafety.
- Every driver is unit-testable on the host with no emulator.
- Probe order is explicit and measured; no deferred-probe retry loop.

## Gaps against Linux's driver model

| Gap | Today | Consequence |
|---|---|---|
| No documented driver API | The model lives in the code of existing drivers | A new author must reverse-engineer it |
| Nothing enforces the rules | Convention only | A new crate could omit `forbid(unsafe_code)` unnoticed |
| One instance per driver | State lives in a `static` | A second device of the same kind cannot bind |
| Interrupt handlers are `fn()` | No context pointer | Handlers find their device through a static |
| No lifecycle beyond probe | No remove, shutdown, suspend or resume hooks | No orderly shutdown or power management |
| No device classes | Block, display and input are concrete kernel modules | A filesystem or network stack cannot sit on an abstract device |
| No consumer APIs (verified absent: none found in the files read) | No clock, regulator, reset or GPIO-consumer interface a driver can call | Real Pixel peripherals need these |
| Drivers are compiled in | No loadable modules | Adding a driver means rebuilding the kernel |

## Decision on loadable modules

Not planned. Rust has no stable ABI, and a module loader would need one, plus a way to keep
`unsafe` out of third-party code. Compile-time drivers with a clear trait API keep the
project's safety rules and give most of the benefit.

## Beyond drivers

The wider gap to Linux (filesystem, `exec`/`fork`, users, threads, IPC, networking, `mmap`) is
listed in the earlier comparison and is ordered in the plan. It is not a single piece of work,
and matching Linux feature for feature is not a realistic goal. The aim is a kernel that runs
real programs from storage and lets someone add a driver without reading the kernel.
