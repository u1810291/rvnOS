# Kernel architecture

Status: milestones K0–K8 implemented and passing in QEMU, TCG and HVF (2026-12-21). Everything described as
"planned" is design, not code. Hardware facts cite the Track 1/Track 2 reports
(`docs/research/reports/`); evidence classes A–H as there.

## 1. Shape: a framekernel

One address space, one privilege level for the kernel (EL1), but **`unsafe` is confined to two
small crates**. Track 2 §7.2 recommended this over a microkernel: without SysMMU v8 / S2MPU
control, a driver with DMA is in the trusted computing base no matter which address space it
runs in. So the first job is to keep the unsafe surface small and auditable. Driver interfaces
stay narrow, so a driver can move into its own address space once its device's DMA is
confined. K8 does that in QEMU with an SMMUv3 (§3e); on GS101 it needs SysMMU v8 / S2MPU
drivers (V8, E4).

```
            ┌──────────────────────────────────────────────────────────────┐
  safe Rust │ kernel  (deny(unsafe_code); one allow: the kernel_main symbol)│
            │   boot phases · console · devices (DT binding) · interrupts  │
            │   tick · timeline · selftest · shell · power · processes     │
            │   disk(s) · display(s) · input(s) · wait (sleep lock, waiter)│
            │   pci (host bridge) · iommu (domains, faults) · dma          │
            ├──────────────────────────────────────────────────────────────┤
  safe Rust │ drivers (forbid(unsafe_code)): pl011 · samsung-uart · gic-v3 │
            │   · amba · pl031 · pl061 · pci · smmu-v3 · virtio (queues,   │
            │   mmio + pci transports) · virtio-blk · virtio-gpu · -input  │
            │ fdt · hal · mm (plan, allocators, page tables) · devgraph    │
            │ sched (scheduler policy) · elf (load plans)                  │
            │ blockdev · displaydev · inputdev (device classes)            │
            │ vfs (files) · ext2 (read-only filesystem)                    │
            ├──────────────────────────────────────────────────────────────┤
  unsafe    │ kcore: entry.s, vectors.s, sysregs, exceptions, PSCI, timer, │
  (audited) │        GIC CPU iface, BootCell/IrqCell, MMIO claim registry, │
            │        mm glue (tables, MMU on, D-cache, frames, allocator), │
            │        SMP bring-up, thread contexts and context switch,     │
            │        address spaces, EL0 entry, checked user copies,       │
            │        DMA buffers                                           │
            │ mmio:  Io trait, MmioRegion (ldr/str asm), MockIo (host);    │
            │        DmaMemory trait, DMA barriers, MockRam (host)         │
            └──────────────────────────────────────────────────────────────┘
```

The rules are enforced by the compiler, not by convention. `forbid(unsafe_code)` cannot be
overridden inside a crate, and `clippy::undocumented_unsafe_blocks = deny` applies to the whole
workspace.

## 2. Boot path (implemented)

| Step | Where | What |
|---|---|---|
| Image header | `kcore/src/entry.s` | Linux arm64 `Image` header (booting.rst): `text_offset 0`, `flags 0xa` (LE, 4K, any 2 MiB base), `image_size` = full footprint incl. BSS and stack. QEMU `-kernel` and Pixel ABL both load this format. |
| T0 | entry.s, 1st insn after `isb` | `CNTVCT_EL0` captured before anything else. On QEMU the counter starts at VM start. On the Pixel, whether it starts at SoC reset is G; if it does, T0 measures the whole pre-kernel chain (M1) for free. |
| EL handling | entry.s | Entry EL is recorded. At **EL2**: HCR_EL2.RW, counter/timer access for EL1, CNTVOFF=0, no FP traps, ICC_SRE_EL2.{SRE,Enable}, then eret to EL1. At **EL1**: continue. Anything else: park. The Pixel's handoff EL is unknown (Track 2 §12), so both paths are tested in QEMU (`--el2`). |
| SCTLR_EL1 | entry.s | MMU and D-cache off, **I-cache on** (the only cache usable before the MMU; free speed), SP alignment check on. |
| Stack, BSS | entry.s | 64 KiB boot stack (NOLOAD, not zeroed); BSS zeroed with 16-byte stores. |
| Self-relocation | entry.s | Linked at 0 as a PIE. Applies `R_AARCH64_RELATIVE` entries; **any other relocation type parks the CPU** rather than running a mis-linked image. `tools/check-image.py` rejects such builds at build time. |
| Vectors | entry.s → `vectors.s` | VBAR_EL1 set; 16 entries → `exception_common` → 288-byte `TrapFrame` → `kcore_exception_entry`. |
| Hand-off | `kcore/src/boot.rs` | DTB validated (8-byte aligned, magic, ≤ 2 MiB, not overlapping the image), `BootInfo` built once, `kernel_main(&'static BootInfo)`. |
| Phases | `kernel/src/main.rs` | DT → RAM ranges registered → console from `/chosen/stdout-path` → banner → PSCI → GIC → timer → IRQs on → `ready`. Each boundary is timestamped (`timeline`). |

**No board addresses in the code.** The same binary takes its console, GIC, timer, PSCI conduit
and RAM from the device tree. This is verified against the real Pixel 6 Pro mainline DT in host
tests (`crates/fdt/tests/fixtures.rs`):

- UART `0x10a00000`, reached through `soc@0` `ranges`;
- GIC `0x10400000` / `0x10440000`, with 4-cell interrupt specifiers;
- virtual timer INTID 27;
- PSCI over SMC;
- `bootargs = ""`;
- no `/memory` node, which ABL must inject.

## 3. Memory management (K2, implemented)

**Plan** (`mm::plan`, computed by `kernel/src/memory.rs` from the DT):

| Set | Contents | Why |
|---|---|---|
| `ram` | every `/memory` range, page-aligned inward | Frame zones, one per range |
| `map` | `ram` minus `/reserved-memory` regions marked `no-map` | Firmware and secure memory must not appear in the tables at all. Speculative accesses could reach it. On raven: GSA, TPU firmware, AoC, ABL, the splash framebuffer and bootloader logs (9 regions, host-tested). |
| `usable` | `map` minus every other reservation, `/memreserve/`, the kernel image and the DTB | What the frame allocator may hand out |

**Address space.** The kernel lives in the upper half, in TTBR1: a linear map where
VA = PA + `0xffff_0000_0000_0000` (`kcore::mm::PHYS_OFFSET`, `phys_to_virt`, `virt_to_phys`).
TTBR0 belongs to user space (K9). The image is linked at 0 as a PIE and relocated with that
base, so every pointer in the kernel is a high-half address. `entry.s` builds a few early
1 GiB-block tables in BSS and turns the MMU on before any Rust runs (GiB 0 as device for the
UART, the image's GiB and the DTB's GiB as normal memory, caches still off); `mm::enable`
replaces TTBR1 with the real tables below. The configuration is a 4 KiB
granule, 48-bit VA, and IPS from ID_AA64MMFR0_EL1.PARange (40 bits on A55/A76). MAIR has
Attr0 = Normal WB RA/WA and Attr1 = Device-nGnRE.

| Region | Attributes |
|---|---|
| kernel text | RX |
| rodata, incl. relocation tables | R, XN |
| data, BSS, boot stack | RW, XN |
| rest of `map` | RW, XN (1 GiB / 2 MiB blocks where aligned) |
| claimed MMIO | Device-nGnRE, RW, XN |
| anything else | unmapped: faults |

W^X is enforced three ways: by the mapping API (an RWX request is an error), by the
descriptors, and by SCTLR_EL1.WXN. The self-test verifies it with the hardware's own AT
instruction, not with our bookkeeping.

**Enable sequence** (`kcore::mm::enable`, once, IRQs masked):
1. Build the tables from a 64-page early pool. No allocator exists yet, and the linear map
   for QEMU's 128 MiB uses 6 tables.
2. Map every MMIO claim made so far.
3. `DC IVAC` over everything written with caches off (image and table pool).
4. Install the root in TTBR1 (MAIR and TCR were set by `entry.s`), then `TLBI VMALLE1`.
5. Set SCTLR_EL1.{C, I, WXN} (M has been on since the first instructions).
6. Build the frame zones with caches on, so the bitmap stores are fast.
7. Carve the 4 MiB heap and install the global allocator.

**Allocators.** Both use `mm::bitmap`: one bit per unit and no metadata inside the managed
memory, so an overrun cannot corrupt allocator state and a free can never fail for lack of
space.
- Frames: 4 KiB units, one zone per RAM range. Zone bitmaps are carved before anything is
  released, so a bitmap can never be handed out as a frame (`mm::zones`, host-tested with
  discontiguous banks).
- Heap: 16-byte units. It detects double and wrong-size frees. A slab/size-class front end comes
  only if K5 measurements demand it.
- Search: next fit, 64 units (one word of the bitmap) at a time, because it runs with interrupts
  masked. For up to 64 units it passes over the words once; for more, the search jumps past the last used
  unit of a run that does not fit.

**Ownership of physical memory.** `kcore::mm::OwnedFrames` is the only safe way to touch RAM
by physical address. It is exclusive, contiguous and freed on drop. DMA buffers build on it
(§3d), mapped into the device's IOMMU domain when it has one (§3e).

**Synchronisation.**
- Before `enable`, all data accesses are Device memory. The code uses no exclusive or LSE
  atomics there, because their behaviour on Device memory is IMPLEMENTATION DEFINED. QEMU
  tolerates them, which would hide the bug.
- `BootCell` is set once while IRQs are masked, then read-only. `IrqCell` is mutable state
  behind IRQ masking, with a re-entrancy check.
- **After the MMU is on (K4),** `IrqCell` and `SpinLock` are FIFO ticket locks:
  - they mask IRQs while held;
  - re-acquiring a lock on the CPU that holds it panics instead of deadlocking;
  - the console lock alone is re-entrant, so panics still print;
  - every `IrqCell` has cache lines of its own (128 bytes, the line of the Apple M1), as have the values each CPU writes on
    frequent paths (`CacheAligned`): CPUs that use different locks do not take lines from each other.
- `BootCell::set` refuses to run once secondaries have started.
- Self-tests check the locks with 4 CPUs × 20,000 contended increments (none lost) against an
  unlocked control that does lose updates.

**Planned.**
- High-half kernel in TTBR1, user space in TTBR0 (K6). The PIE link already allows
  re-relocating the image to a high virtual base.
- Changing or removing live mappings (break-before-make, TLBI broadcast) with K4.

## 3b. Threads and scheduling (K5, implemented)

- **Policy vs mechanism.**
  - Policy lives in the safe `sched` crate: priorities, slices, sleep, wake-ups, reaping.
  - The switch mechanism lives in `kcore::thread`. It saves AAPCS64 callee-saved registers
    and SP; the kernel is soft-float, so there is no FP state to save.
- **Safe switching.** Contexts are reference-counted, and a context is entered only after
  winning its `running` flag by compare-and-swap. The previous context is released only
  after its registers are saved, by the code that runs next on that CPU.
- **Where switches happen:**
  - voluntarily (`yield_now`, `park`, `sleep_ms`, `exit`);
  - at the end of IRQ dispatch after EOI, when a tick or a wake-up asked for it.
  - A preempted thread's interrupted state stays in the trap frame on its own stack. The
    vector code restores ELR/SPSR from that frame, so another thread's exceptions cannot
    clobber it.
  - All locks mask IRQs, so a thread is never preempted while holding one.
- **Pinning.** Threads are pinned to a CPU, and each CPU has an idle thread. A wake-up for
  another CPU sends SGI 2, which preempts that CPU's current thread when the woken thread
  should run first.

## 3c. User space (K6, implemented)

```
 TTBR0 (user, per process, ASID-tagged)        TTBR1 (kernel, shared, global)
 VA 0x80_0000_0000 .. 0x100_0000_0000          VA 0xffff_0000_0000_0000 + PA
 level-0 entry 1 only: program, stack          image (RX / R / RW), RAM, claimed MMIO
 (PXN, W^X, EL0-accessible)                    (EL1-only)
```
A user root table has no entry besides its own user range, so no kernel address is
reachable through it (self-test `user-no-kernel-map`). Kernel threads run on an all-zero
TTBR0 root. PAN (K9) makes a stray privileged access to a user page fault; the user-copy
routines use `LDTR`/`STTR`, which PAN does not affect.

- **Address spaces and switching.**
  - A process's address space is its own TTBR0 root table with private tables for its user
    region and nothing else. Its pages are private, or shared copy-on-write after `fork`.
  - Threads hold their address space by `Arc`. The context switch loads TTBR0 (root plus
    ASID) when it differs; the kernel's TTBR1 entries are global, so no flush is needed.
  - FP/SIMD state (q0-q31, FPSR, FPCR) and `TPIDR_EL0` are per user thread and swapped in
    `switch_to`; the kernel is soft-float and uses none of them. `TPIDRRO_EL0` is zero.
  - `exec` gives a running thread another address space: reference and TTBR0 change together
    with IRQs masked, then the old one is dropped.
  - `fork` maps the parent's frames into the child, read-only in both where writable by
    intent, and invalidates the parent's ASID on all CPUs before the child can run.
  - Teardown broadcasts `TLBI ASIDE1IS` before anything is reused. A shared mapping (the
    framebuffer) carries a function that releases it, called after that.
  - Page tables and the list of pages change under one lock, so several CPUs can run on one
    address space. `map` and `unmap` give and take back pages in a window below the stack;
    translations are invalidated before frames are freed
    ([`threads-pipes-signals.md`](threads-pipes-signals.md)).
- **Loader and process start** ([`processes-from-disk.md`](processes-from-disk.md)).
  - A program is an ELF held by the kernel (the embedded `init`) or a file read whole from the
    root filesystem. It is untrusted: `crates/elf` refuses unsafe layouts before anything is
    mapped, and writable and executable segments among them.
  - After the last write, the executable pages are cleaned to the point of unification and all
    instruction caches invalidated (`AddressSpace::sync_instructions`).
  - Every program starts with `x0` = argc, `x1` = argv (on its stack, at `sp`), every other
    register zero.
- **Kernel/user boundary.**
  - EL0 enters the kernel only through exceptions. `SVC` is a syscall (number in x8, args in
    x0–x3, result in x0).
  - A write refused by the permissions of a page shared after `fork` gives the writer its own
    copy and retries, at EL0 and in `copy_to_user` at EL1 (`AddressSpace::resolve_write`).
  - A translation fault on a page that is mapped by the time the lock is held (another CPU was
    changing its entry) is tried again (`AddressSpace::resolve_translation`).
  - Every other synchronous EL0 exception kills only the faulting process, as does a write
    that needs a copy when there is no memory.
  - IRQs from EL0 preempt like any other. A pending kill is applied just before returning to
    EL0.
  - The trap frame saves `SP_EL0`, because user threads can be preempted mid-instruction
    stream.
- **User pointers** are never dereferenced. `copy_from_user`/`copy_to_user` use
  `LDTR`/`STTR` (8 bytes at a time) and `LDTRB`/`STTRB`, which are checked with EL0 permissions, with a fault fix-up. A kernel or
  unmapped pointer therefore yields `EFAULT` instead of a kernel fault or an information
  leak.
- **Loading.**
  - The safe `elf` crate validates a program and produces a load plan.
  - `process.rs` maps the segments with W^X permissions, copies the file bytes through the
    kernel's view of the frames, applies RELATIVE relocations, and maps a stack under a guard
    region.
  - User programs live in the separate `user/` workspace and are embedded by
    `kernel/build.rs`.
- **Planned:**
  - multiple threads per process.

## 3d. Devices and DMA (K7, implemented)

```
  user: init ──read_input──► kernel input queue ◄── IRQ: drain eventq ◄── virtio-input
        init ──fb_map/fb_flush► display (SleepLock) ── controlq ──────────► virtio-gpu
  selftest/kernel ─────────► disk (SleepLock) ──── requestq ──────────► virtio-blk
                                  │ waits: Waiter.step (park until IRQ)    ▲
                                  └── IRQ handler: ack via registers, wake ┘
```

- **DMA memory.** Drivers see device-shared memory only through `mmio::dma::DmaMemory`:
  checked, volatile fixed-width accesses at offsets plus the bus address. The real
  implementation, `kcore::dma::DmaBuffer`, owns zeroed contiguous frames for its whole life.
  The bus address is the physical address, or an IOVA when the device is behind an IOMMU
  (`kernel/src/dma.rs` chooses; §3e). Only devices the DT marks `dma-coherent` are driven:
  there is no cache maintenance. Ordering uses
  outer-shareable barriers (`dmb oshst`/`oshld`/`osh`, as Linux's arm64 `dma_wmb`/`dma_rmb`).
- **Transports.** The drivers are written against `virtio::Transport`, which two transports
  implement (K8): virtio-mmio and modern virtio-pci (capabilities in the BARs, every field at
  its natural width, notification offsets per queue). Both reset the device on drop.
- **virtio-mmio** (version 2 transport only; legacy devices are refused):
  - feature negotiation as in the spec (VERSION_1 required);
  - split virtqueues whose free list and chain lengths live in driver memory. A used entry
    that does not name an outstanding request is an error, not a corrupted free list.
- **No use-after-free by the device.** Dropping a `Transport` resets the device, and every
  driver keeps its transport as its first field, so the reset happens before the DMA
  buffers are freed. A request that times out resets the device and takes the driver out of
  service, so a late completion cannot land in a reused buffer.
- **Testing.** `virtio_mmio::mock::MockDevice` is a device model behind `MockIo`. It walks the
  driver's real rings in `MockRam` and hands each chain to a test handler. The block, GPU and
  input tests run against small models of a disk, a GPU with a screen, and a keyboard.
- **Waiting.** Block and GPU operations sleep, so those drivers live in a `SleepLock`, not
  a spinlock. The holder starts a request, then `Waiter::step` parks with a deadline until
  the device interrupt wakes it. The interrupt handler acknowledges the device through its
  registers alone (the line is level-triggered), so it never needs the driver. Before the
  scheduler runs (boot probes) waiting spins. Input stays behind a spinlock: its interrupt
  handler drains events into the input class's timestamped queue.
- **Device classes.** Each kind of device has a crate with a trait and a registry
  (`blockdev`, `displaydev`, `inputdev`) and a kernel module that holds the registry
  (`disks`, `displays`, `inputs`). The virtio drivers (`block.rs`, `display.rs`, `input.rs`)
  register there, and the system calls use only the classes. `displaydev` also keeps who owns
  each framebuffer; `inputdev` keeps the event queue and the sleeping reader with its registry.
- **Display.** One framebuffer in guest memory, attached to host resource 1 and shown on
  scanout 0. The display probe draws the boot splash; when that flush completes, the
  timeline records `first-frame` (M3).
- **User interface.** System calls:
  - files (read-only, [`filesystem.md`](filesystem.md)): `open`, `read`, `close`, `lseek`,
    `fstat`, `getdents`, with a descriptor table per process;
  - `spawn(path, len, args, args_len)`: starts a program from disk and returns its pid;
  - `exec(path, len, args, args_len)`: replaces the caller's program; open files and the pid
    stay, and it returns only on failure;
  - `wait(pid, status, flags)`: takes the status of a finished child and removes it
    ([`processes-from-disk.md`](processes-from-disk.md); the table is `crates/proctable`);
  - `thread_create(entry, stack, arg, tls, tid_address)`, `thread_exit` and `gettid`: up to 64
    threads in a process, or `threads=N` on the command line
    ([`threads-pipes-signals.md`](threads-pipes-signals.md)). `exit`, a fault or a kill ends all;
  - `futex_wait(address, expected, timeout_ms)` and `futex_wake(address, count)`: sleep until another
    thread of the process has changed a word; `ulib` has a mutex, a condition variable and `join` on
    them;
  - `pipe(fds)` and `dup(old, new)`: a pipe of 16 KiB with an end to read and one to write, and a
    second number for an open object. Descriptors 0 to 2 are ordinary and start as the console;
  - `kill(pid, signal)`, `signal_action(signal, handler, restorer)`, `signal_mask(how, set)` and
    `signal_return()`: signals 2, 9, 15 and 17, to the caller and its descendants. A handler runs on
    the thread's stack, above a frame with all its registers (`crates/signal`);
  - `map(len)` and `unmap(addr, len)`: zeroed pages at an address the kernel chooses;
  - `read_input`: blocking, evdev-style events stamped in µs since kernel entry;
  - `display_info`;
  - `fb_map(va)`: maps the framebuffer read-write into the caller, which becomes the
    compositor (exclusive: `EBUSY` for anyone else; released when the address space that maps it is
    dropped, at the end of the process or at `exec`);
  - `fb_flush(rect)`: shows a rectangle the compositor has drawn;
  - `fill_rect`: kernel-side fill and flush, kept for processes that are not the compositor
    and refused with `EBUSY` while one exists.

  At boot, `init` is the compositor: it maps the framebuffer, draws the status bar and a
  coloured square per key press straight into the pixels, and flushes. The mapping is plain
  normal memory shared with the GPU's DMA, so on hardware that is not DMA-coherent a flush
  would need cache maintenance first (not needed in QEMU; open for the Pixel, V8).
- **Metrics in QEMU** (regressions only, Track 2 §9):
  - M2: kernel entry → `init` entering EL0 (`first-user`);
  - M3: kernel entry → first frame;
  - M4: key-press interrupt → the frame `init` flushes in response (`METRIC M4`).

## 3e. DMA isolation (K8, implemented)

```
  PCIe root bus ─ 00:02.0 disk ──┐ stream 0x10 ─► STE ─► CD (ASID 1) ─► page table: disk buffers only
                 00:03.0 GPU  ───┼ stream 0x18 ─► STE ─► CD (ASID 2) ─► page table: GPU buffers only
                 00:04.0 keys ───┘ stream 0x20 ─► STE ─► CD (ASID 3) ─► page table: input buffers only
                 any other stream ─────────────► STE: abort
  SMMUv3 event queue ─IRQ─► kernel: "iommu: blocked DMA by pci 00:02.0 (stream 0x10): …"
```

- **Where it applies.** QEMU's SMMUv3 (`-M virt,iommu=smmuv3`) sits in front of the PCIe host
  bridge only (`iommu-map` on the bridge; the virtio-mmio slots have no `iommus`). So K8 added
  a PCI host bridge driver and the virtio-pci transport, and the same three devices run as
  PCI functions. A device the DT does not put behind an IOMMU keeps direct DMA, as in K7.
- **PCI** (`crates/drivers/pci`, `kernel/src/pci.rs`):
  - ECAM configuration space for the root bus;
  - BARs sized and placed in the bridge's 32-bit window (QEMU `virt`'s 64-bit window overlaps
    the user address range);
  - INTx routed through `interrupt-map` to a GIC SPI no other device uses;
  - Requester ID → stream through `iommu-map`;
  - bus mastering only while a driver is bound. MSI is not used (no ITS driver).
- **SMMU** (`crates/drivers/smmu-v3`):
  - a linear stream table for bus 0, every entry *abort* until a device is attached;
  - one stage-1 context per device: its own ASID and VMSAv8-64 page table, 4 KiB granule,
    39-bit IOVAs;
  - a command queue with `CMD_SYNC` after every batch, an event queue for faults, and global
    errors reported;
  - a command error stops the driver: from then on nothing it might still translate to is
    ever freed.
- **Domains** (`kernel/src/iommu.rs`). A device's driver gets its buffers from its own domain
  (`dma::Allocator::Mapped`). IOVAs come from one global range starting at 64 GiB and are
  never reused, so an IOVA names one buffer for the whole boot, and an IOVA from one domain
  means nothing in any other.
- **Teardown, not trust in `Drop` alone** (Track 2 §7.1). The mappings live in kernel-owned
  state, not in the buffers:
  - dropping a buffer unmaps it and invalidates the SMMU's TLB before its frames are freed;
  - unbinding a device resets it, drops its driver, and detaches its domain (STE back to
    abort, ASID invalidated) whatever buffers still exist, so a leaked buffer is out of the
    device's reach;
  - when the SMMU cannot confirm an unmap or detach, the memory is leaked and counted, never
    reused.
- **Devices that ignore the IOMMU are refused.** Behind an IOMMU a virtio device must offer
  `VIRTIO_F_ACCESS_PLATFORM`; one that does not would take IOVAs for physical addresses.
- **Cost.** Programming the SMMU is cheap: the 1,022 pages of the three devices (mostly the
  4 MB framebuffer) are mapped in 29 µs on real M1 cores (HVF) and about 0.9 ms under TCG.
  The larger boot-time difference in QEMU comes from QEMU translating every device access
  through its SMMU model; it says nothing about GS101.

## 4. Hardware abstraction and drivers

- **`mmio::Io`.** Bounds- and alignment-checked 32/64-bit register access. A bad offset
  panics with the offset instead of writing to a neighbouring device.
  - `MmioRegion` uses single `ldr`/`str` instructions. LLVM's `read_volatile` may emit
    writeback forms, which a hypervisor cannot emulate (ESR.ISV = 0).
- **Capability issuance.** `kcore::resources::claim_mmio` is the only way to obtain an
  `MmioRegion`. It refuses ranges that overlap RAM or an earlier claim, and both refusals are
  self-tests (`mmio-exclusive`, `mmio-not-ram`). Sub-windows (for example, one CPU's GICR
  frame) are carved out by consuming the parent region.
- **Driver pattern.**
  - Each driver is a crate generic over `I: Io`, with `forbid(unsafe_code)`.
  - It is unit-tested on the host against `mmio::mock::MockIo`, which provides scripted
    reads, write hooks that model hardware side effects, and an exact access log.
  - Polling loops are bounded. A wedged UART drops output, and a GIC that never wakes returns
    `Error::Timeout` instead of hanging boot.
- **Binding: the device graph (K3).**
  - **Early binding.** Only the boot console (from `stdout-path`) and PSCI are bound before
    the graph, because they are needed to report anything at all.
  - **Building the graph.** `devgraph::dt::build` binds every available node whose most
    specific `compatible` is in the driver table. It adds an edge per supplier reference and
    one to the nearest bound ancestor (the parent bus).
  - **PCI functions.** The host bridge's probe enumerates the bus. Each function a driver claims
    is then added to the graph, under the path `<bridge path>/<address>`. It depends on the
    bridge, its IOMMU and its interrupt controller, and the graph runs again to probe it.
  - **Optional edges.** A driver may declare supplier properties optional. Those edges order
    probes when possible and are relaxed only to break a cycle. The mainline GS101 DT needs
    this for its CMU ⇄ sysreg pairs.
  - **Probing.** Probes run once each, in (wave, DT) order. There are no retries: a failed,
    timed-out or absent supplier marks its dependents skipped. Linux's deferred-probe
    fragility on GS101 (`deferred_probe_timeout=60`, Q6-19) cannot occur by construction.
  - **Timing.** Each probe is timed; a 50 ms budget flags slow drivers.
  - **Unmanaged suppliers.** Suppliers with no driver (fixed clocks now; CMUs, pinctrl and
    regulators on GS101 until V5) are listed as "left as firmware configured it". That makes
    the inherit-from-bootloader policy visible instead of implicit.
  - **Waves.** Nodes in one wave have no path between them. Parallel probing (K4) is a
    per-node decision based on the recorded times, because Track 2 warns that async probe is
    not free.
- **Interrupts.** GICv3 with affinity routing, all interrupts Non-secure Group 1.
  - Handlers are `fn()` stored in an `IrqCell` table.
  - The dispatcher acknowledges, copies the handler out, calls it, then sends EOI.
- **Timer.** EL1 virtual timer, 100 Hz, absolute-compare deadlines (no drift), with
  late-tick accounting.
- **DMA.** Owned, coherent buffers (§3d), mapped into the device's own IOMMU domain when
  the DT puts it behind one (§3e). This follows Track 2 §7.1:
  - DMA buffers are owned objects tied to a bound device.
  - The IOMMU is programmed before any device gets a bus address: streams abort until
    attached.
  - A leak is never allowed to release a mapping still in use. Rust-for-Linux documents its
    `mem::forget` hole; ours closes it by keeping mappings in kernel-owned state that is torn
    down on device unbind, not only in the buffer's `Drop`.

## 5. Planned subsystems (order and rationale in ../plans/kernel-and-pixel-roadmap.md)

Physical memory and frame allocator (DT memory minus `/memreserve/`, `/reserved-memory`,
image, DTB) → heap → MMU → SMP via PSCI CPU_ON → scheduler (per-CPU run queues, preemptive,
timer-driven) → EL0 processes and a syscall ABI → user-space services (init, display,
input) → compositor.

Mobile UI comes after a framebuffer path exists on the device. On Pixel that is simplefb,
which is blocked by the DECON trigger (Track 1); the proper fix is a DPU driver (V8).

## 6. What runs where

| Component | QEMU `virt` now | Needs the Pixel |
|---|---|---|
| Entry, EL2→EL1, relocation, vectors | ✅ tested (EL1 and EL2, A55 and A76) | Which EL ABL uses; does ABL accept the image (E3) |
| DT discovery | ✅ QEMU DT live; ✅ raven DT in host tests | The DT ABL actually passes (memory node, patched nodes) |
| Console | ✅ PL011 | GS101 UART driver (register model only), USB-C SBU adapter at 1.8 V |
| GICv3, timer, PSCI | ✅ | GIC security config (DS bit), PSCI quirks ("Non compliant PSCI firmware", Q6-22) |
| MMU, frames, heap | ✅ tested (incl. 2 GiB, adjacent NUMA nodes; discontiguous banks in host tests); cache-enable path ✅ on real cores under HVF (Apple M1, not Cortex) | The real memory map ABL passes; Cortex-A55 cache behaviour |
| Device graph | ✅ QEMU graph live (fault isolation, SPI path, power key); raven graph host-tested incl. the CMU ⇄ sysreg cycle | Drivers for CMU, pinctrl, USI (V5) to replace "left as firmware configured it" |
| SMP (PSCI CPU_ON, per-CPU GIC frames, SGIs, spinlocks) | ✅ 4 CPUs, EL1 and EL2 entry, TCG and HVF; Aff1-numbered (GS101) SGI encoding host-tested | GS101 PSCI behaviour ("non compliant" report, Q6-22); 8 heterogeneous cores |
| Scheduler (preemptive kernel threads, sleep/wake) | ✅ 4 CPUs, TCG and HVF; 1,000,000 cross-CPU wake-ups, none lost | Timer and IPI latency on GS101; big.LITTLE placement policy |
| User space (EL0, address spaces, syscalls, ELF loading) | ✅ 4 CPUs, TCG and HVF; faults isolated; all memory returned | Speculative-execution exposure of the shared kernel mapping on A55/A76/X1 (check Arm's list); ASID/TLB behaviour on silicon |
| Block, display, input | ✅ virtio-blk/gpu/input on virtio-mmio and virtio-pci, 4 CPUs, TCG and HVF; first frame, keys reach EL0 (screenshot-checked) | UFS (+ S2MPU state, E4), DECON/DSIM/S6E3HC3 panel, `sec_ts` touch over SPI11 with the AoC bus mux (E6) |
| DMA isolation | ✅ SMMUv3 in front of PCIe: one domain per device, faults reported and attributed, teardown on unbind | SysMMU v8 and S2MPU (their state at handoff: E4) and a driver for each |
| Power, thermal | — | ACPM IPC client (closed firmware) |
| Camera | — | Separate track: sensor I²C init sequences are in the closed Lyric HAL (Track 2 §5.1) |
