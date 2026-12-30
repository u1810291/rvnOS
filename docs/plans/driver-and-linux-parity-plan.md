# Driver framework and Linux-parity plan

Status key: done, in progress, planned. Each step is one branch from `main`, with host tests,
`cargo kclippy` and `scripts/test-qemu.sh` before commit. Nothing is pushed without approval.

## D1: a documented driver contract and a template (done)

- `../guides/writing-a-driver.md`: the rules, the two-piece structure, a step-by-step recipe, a checklist.
- `crates/drivers/template`: a worked example (a made-up countdown timer) with host tests,
  including a device-behaviour model (write-1-to-clear) in the mock.
- `crates/drivers/template/tests/conventions.rs`: for every crate under `crates/drivers/`,
  checks `#![forbid(unsafe_code)]`, workspace lints, no `kcore` dependency, at least one
  test, and workspace membership. Runs in `cargo test` (CI host job).
- Acceptance: all host tests pass; breaking a rule in any driver fails the check (verified
  by removing `forbid(unsafe_code)` from `pl031` and seeing the test fail).
- Does not change kernel behaviour, so no QEMU change is expected.

## D2: kernel-side driver API (done)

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
- Done: D2.5 orderly shutdown. `power::request` (safe in interrupt context) wakes a "power"
  thread, which calls `devices::shutdown` and then PSCI. `BlockDevice::shutdown` flushes a disk
  and takes it out of service (`disks::shutdown`, every disk, last registered first);
  `Driver::shutdown` (default: nothing; the RTC masks its alarm) runs on the bound instances,
  consumers before suppliers (`Graph::shutdown_order`). The power key, the shell's
  `poweroff` and `reboot`, and the `poweroff` boot argument use it. A second request
  more than a second after the first powers off at once, so a hung driver cannot trap the
  machine and a bouncing button cannot skip the flush; `shutdown.stall`
  tests that. Fatal paths and the bench exits still power off at once (`TEST disk-shutdown`).
- Done: D2.7 and D2.8 below. The GIC, timer, SMMU and PCI host bridge stay `fixed` on
  purpose: everything else depends on them, and nothing needs them removed.

**Status: approved on 2026-12-27, starting with D2.7.** D3 and P3 to P5 are approved as direction
only; each gets its own detailed design to approve first. Files marked (new) do not exist yet.
Steps P1 to P6 (parity) are not the finished reliability tasks F1 to F7 in
[the reliability roadmap](reliability-and-energy-roadmap.md). Size: S = one agent task, M = two or three, L = more.

## D2.7: virtio drivers can be removed and bound again (size M, done)

Design: [`virtio-driver-rebind.md`](../design/virtio-driver-rebind.md).

Why: disk, display and input leaked their registers and state, so `unbind` refused them, and only
one display and one input device could exist.

| Task | Changes | Files |
|---|---|---|
| A. Framework and disk | Split `Driver` (remove, shutdown) from `DtDriver` (probe from the device tree), so mmio and PCI probes can both return an instance. Registers are owned and given back. A PCI function keeps its BAR addresses, so rebinding uses no new window space. The disk becomes one owned instance. | `devices.rs`, `virtio.rs`, `pci.rs`, `interrupts.rs`, `block.rs`, `iommu.rs`, `rtc.rs`, `gpio.rs` |
| B. Display | State moves from statics into an instance; the first display is the one user space sees. Removal is refused while a process has the framebuffer mapped, otherwise its frames would be freed under it. | `display.rs`, `process.rs` |
| C. Input | One instance per device, all feeding one event queue. Readers asleep in `read_input` are woken when the last device goes. | `input.rs` |

Rules the code must keep:

- Remove order: withdraw from the class, wait for the request in progress, release the interrupt,
  reset the device, stop DMA, detach the IOMMU domain, give the registers back.
- If the interrupt cannot be released, the device goes back into service and `unbind` fails.
- Someone holding an old disk handle gets `NotBound`; the handle does not keep the disk alive.

Acceptance: `unbind`/`bind` works for disk, display and input on virtio-mmio, PCI, and PCI behind
the SMMU; four cycles lose no heap, frames or window space; two displays and two input devices
bind; unbinding a mapped display is refused; the whole QEMU suite passes.

## D2.8: device classes for the rest (size S, done)

Display and input get a trait and a registry, as disks have (`crates/blockdev`), so a second
kind of display (the Pixel's) needs no change in `process.rs`. The network class waits for P5 and
the character class for a second UART user: a trait with no consumer would be a guess.

- New crates `crates/displaydev` and `crates/inputdev`, with host tests on fake devices.
- Acceptance: `process.rs` names no virtio type; host tests and the QEMU suite pass.

## D3: clock, reset, regulator, GPIO, pinctrl and power-domain APIs (size L)

Needed only by Pixel drivers. Not ready to approve in detail: the bindings have not been read.

- D3.1 (S, no code): read the bindings and the GS101 device tree, and write down which calls the
  first Pixel drivers need. Its output is a design to approve.
- D3.2 onward: one API per step, tested on the host. QEMU `virt` has GPIO and a fixed clock only,
  so the rest cannot be tested on a machine until the phone is available.

## P1: files from disk, read-only (size L, done)

| Step | What | Where |
|---|---|---|
| P1.1 | Read-only ext2 parser over `BlockDevice`: superblock, groups, inodes, direct and indirect blocks, directories. Every on-disk number is checked; a corrupt image gives an error, never a panic or an endless loop. | `crates/fs/ext2` (new), `forbid(unsafe_code)` |
| P1.2 | VFS: `FileSystem` and `Inode` traits, path lookup (`.`, `..`, length limits), one mount at `/`. No symbolic links at first. | `crates/vfs` (new) |
| P1.3 | Mount the disk named by `root=` on the command line. The shell gets `ls` and `cat`. An unmountable disk is reported and boot continues. | `kernel/src/fs.rs` (new), `shell.rs` |
| P1.4 | System calls `open`, `read`, `close`, `lseek`, `fstat`, `getdents`, and a descriptor table per process; 0 to 2 stay the console. | `process.rs`, `user/ulib` |

Design: [`filesystem.md`](../design/filesystem.md).

There is no block cache at first: measure, then decide. Writing files is a later step.

Acceptance: host tests read images made by the real `mke2fs`, including large files and damaged
images; in QEMU a user program reads a file whose checksum matches; a bad descriptor, pointer or
path returns an errno; unbinding a mounted disk gives I/O errors, not a crash.

## P2: programs from disk (size L)

Status: P2.1 to P2.5 done.

| Step | What |
|---|---|
| P2.1 | `spawn(path, args)` loads an ELF through the VFS; arguments on the user stack; process names are stored inline (`proc::Name`). Done. |
| P2.2 | `wait` and exit status for a parent, and removal of finished processes from the table. Done. |
| P2.3 | `init` starts from `/sbin/init`; the embedded copy stays as the fallback. Done. |
| P2.4 | `exec`: replaces the address space of the caller. A failure leaves the caller running. Done. |
| P2.5 | `fork`: copies the address space on write. Needs reference-counted user frames and a write-fault path in `kcore::mm`. Open files are shared with the child. Done. |

Acceptance: `init` from disk starts a second program and gets its exit status; 1000 rounds of fork,
exec and wait lose no frames; parent and child do not see each other's writes; the framebuffer
mapping is not inherited.

## P3: threads, futexes, pipes, signals (size L)

Design, approved on 2026-12-27: [`threads-pipes-signals.md`](../design/threads-pipes-signals.md).

Status: all steps are implemented. P3.0 (programs are loaded piece by piece), P3.1 (address spaces shared by CPUs, `map`,
`unmap`), P3.2 (threads: `thread_create`, `thread_exit`, `gettid`) and P3.3 (futexes: `futex_wait`,
`futex_wake`; mutex, condition variable and `join` in `ulib`), P3.4 (pipes) and P3.5 (signals). What is
left before the pull request is in [`progress.md`](progress.md).

Order: threads in one process, futex wait and wake, pipes (they need
P1's descriptors), then signals limited to kill, terminate, interrupt and child-exit. Detailed when
P2 is done, because `exec` and `fork` fix the process structure it builds on. Threads also require framebuffer ownership to end with the
address space, not with the first thread to finish (`process::finish`).

## P4: users and permissions (size M)

User and group IDs per process, permission checks in `open` and `exec`, set-ID calls. After P2.
Design: [`users-and-permissions.md`](../design/users-and-permissions.md), approved on 2026-12-29.

## P5: networking (size L)

A virtio-net driver and network class, then an existing `no_std` TCP/IP stack behind socket calls.
Before any code: compare stacks (licence, `unsafe` use, memory), as `smoltcp` is only a candidate
that has not been evaluated.

## Order

D2.7, D2.8, P1, P2, P3, P4, P5. D3 starts when the phone is available. Reason: D2.7 finishes work
that is half done, and P1 and P2 are what let the kernel run real programs from storage.

## How each step is done

1. One branch per step. The orchestrator (Opus) writes the design; `implementer` agents (Opus)
   do the tasks one at a time, since they share a working tree.
2. The orchestrator reviews each diff and reruns the checks: `cargo test`, `cargo kclippy`,
   `scripts/test-qemu.sh`.
3. Commit after review. Push only when approved.

## Decisions (2026-12-27)

1. **Order:** D2.7 and D2.8 come before the filesystem.
2. **Filesystem:** ext2. It is simple, standard tools create it, and it can become writable later.
   FAT32 has no permissions (P4 needs them); EROFS is read-only for good.
3. **`fork`:** kept, last in P2. Unix shells and many ported programs expect it.

## P6: Pixel hardware drivers (blocked)

UFS, display and others. Blocked on the phone to wipe, a 1.8 V UART adapter and the R9
licence decision.

## Not planned

Loadable modules (see ../research/driver-framework-gap-analysis.md), matching Linux's full syscall surface, and Linux
driver compatibility.

## Known performance debt (separate from this plan)

The bisect of 2026-12-27 found the context switch about 24% slower than before reliability task F1 (25.3 to
31.5 µs) with F1, F2 and F3 the visible steps. Nothing in D1 touches that path. Fixing it is a
separate task.

Measured again on 2026-12-29, after the audit's F3 made switches faster and with processes that can have several
threads: 15% slower than before F1 on real cores (268 to 308 ns), 33% under TCG (16.7 to 22.2 µs). Left as it is; see
[progress](progress.md).
