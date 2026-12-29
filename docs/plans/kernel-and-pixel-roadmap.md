# Roadmap: QEMU → Pixel 6 Pro

K-milestones are kernel work. V-milestones and E-experiments are the Track 2 device milestones
(`docs/research/reports/track-2-boot-and-drivers.md`, §11). A milestone counts as done only when its acceptance command
passes; numbers are recorded, never estimated.

## Done

### K0 — Boots in QEMU, reproducible baseline ✅
- **Delivered:**
  - Image header and PIE self-relocation;
  - EL2→EL1 drop;
  - DT parser (no hard-coded addresses);
  - PL011 console and banner;
  - boot timeline;
  - PSCI power-off;
  - pinned toolchain (Rust 1.100.1).
- **Acceptance (met):** `scripts/build.sh` passes `tools/check-image.py`. The header is valid,
  `image_size` matches `__image_end`, and the only relocation type is `R_AARCH64_RELATIVE`.

### K1 — Exceptions, interrupt controller, timer ✅
- **Delivered:**
  - vectors and `TrapFrame`;
  - unhandled-exception report (vector, EC, ISS, ELR, FAR, SPSR);
  - GICv3 distributor, redistributor and CPU interface;
  - 100 Hz virtual-timer tick;
  - MMIO claim registry;
  - self-tests;
  - debug shell.
- **Acceptance (met 2026-12-20), `scripts/test-qemu.sh`:**
  - 5/5 boots in each of {EL1, EL2} × {Cortex-A55, Cortex-A76} print `SELFTEST: PASS`
    (`dt-memory`, `mmio-exclusive`, `mmio-not-ram`, `exception-brk`, `timer-irq`).
  - `timer-irq`: 20 ticks measure 198–200 ms against 200 ms expected, with 0 late ticks.
  - The crash path prints a register dump and powers off.
  - The shell path reaches its prompt.
  - `cargo test`: 35 host tests pass, including the raven-DT fixtures and the DTB fuzz test.
- **QEMU baseline** (TCG, this Mac, medians of 5; regression reference only):
  - console ready ≈ 4.2 ms;
  - GIC done ≈ 11.6 ms;
  - `ready` ≈ 13.3 ms after kernel entry.

  Most of the GIC time is distributor initialisation under TCG with the MMU off. K2 must show
  whether caches change this.

### K2: physical memory, MMU, heap ✅
- **Delivered:**
  - **Memory plan from the DT.** RAM minus `no-map` reservations is mapped. Mapped RAM minus
    every reservation, the image and the DTB is allocatable.
  - **Identity map with W^X.** Kernel text is RX, rodata is R, and data, BSS, stack and the
    rest of RAM are RW+XN. SCTLR_EL1.WXN is set as a backstop.
  - **Device mappings.** Claimed MMIO is Device-nGnRE, including claims made after the MMU is
    on. Everything else is unmapped.
  - **D-cache handling.** Lines written with caches off are invalidated before the cache is
    enabled.
  - **Frame allocator.** One bitmap zone per DT memory range. Zones are 2 MiB-aligned, so
    alignment up to 2 MiB is physical alignment.
  - **`OwnedFrames`.** An exclusively owned, contiguous allocation, freed on drop.
  - **4 MiB kernel heap.** A bitmap of 16-byte granules with no in-band metadata. It rejects
    double and wrong-size frees. `alloc` (`Vec`, `BTreeMap`, `Box`) now works.
  - **Safe vs. unsafe split.** All logic (range sets, plan, bitmap, heap, page tables, zone
    layout) is in the safe `mm` crate. `kcore::mm` is the unsafe glue.
- **Acceptance (met 2026-12-20), `scripts/test-qemu.sh`:**
  - 20/20 boots pass 12 self-tests, including 7 new ones:
    - `mmu-linear-map` (was `mmu-identity` before K9): hardware AT translation of text and stack;
    - `w^x`: AT S1E1W refuses kernel text and allows data and stack;
    - `mmio-mapped`;
    - `unmapped-fault`: a load from 0x1000 takes a level-2 translation fault, is caught and
      skipped;
    - `frames`: 10,000 frames written with address-derived patterns, all verified, unique,
      clear of image and DTB, with exact free-count restoration;
    - `frames-contiguous`: 64 pages aligned to 256 KiB;
    - `heap`: exact free-byte restoration.
  - Also passing:
    - 2 GiB RAM, which uses a 1 GiB block;
    - two NUMA nodes (adjacent, merged);
    - the crash path and the shell path.
  - `cargo test`: 57 host tests. They include `mm::zones` with two discontiguous banks (every
    frame allocated and checked), and the raven DT plan with all 9 `no-map` regions verified
    absent from the map.
- **QEMU baseline** (TCG, medians of 5, varies about ±0.5 ms between runs on this Mac):
  - MMU on ≈ 7.5–8.0 ms;
  - GIC ≈ 11.7–12.2 ms;
  - `ready` ≈ 12.9–13.6 ms (K1: 13.3–13.7 ms).
  - The GIC phase fell from about 8 ms to about 1.4 ms once the MMU was on, but QEMU TCG does
    not model caches. This shows how TCG handles MMU-off accesses, not what silicon will do.
    The cache-enable path (invalidate, then enable) is **only verifiable on hardware**.
- **Not done (deferred):**
  - high-half kernel (with K6);
  - unmapping or changing live mappings (needs break-before-make plus TLBI, with K4);
  - an O(1) or slab heap front end (only if K5 measurements justify it);
  - O(n²) phandle lookups in the DT parser (index them once allocation is available).

### K3: device dependency graph ✅
- **Delivered:**
  - **`devgraph` crate (safe, `alloc`).**
    - Builds the graph from the DT. Edges come from interrupt parents, `clocks`, `resets`,
      `power-domains`, `iommus`, `dmas`, `phys`, `mboxes`, `interrupts-extended`,
      `gpios`/`*-gpios`, `*-supply`, `pinctrl-N`, the Samsung vendor phandles, and the
      parent bus.
    - Lookups use a phandle index.
    - Probes run in (wave, DT) order, each timed against a 50 ms budget.
    - A failed, timed-out or absent supplier marks its dependents `SKIPPED` (blocked by X). Boot
      continues with a degraded set.
    - Cycles are detected and reported.
    - **Optional edges.** Each driver declares the supplier properties it can do without.
      Those edges are relaxed only when they lie on a cycle.
    - Suppliers with no driver are reported once as "left as firmware configured it".
  - **Kernel driver table** (`kernel/src/devices.rs`). The GIC and timer now probe through the
    graph. Early nodes (console, PSCI) satisfy dependents without being probed.
  - **New safe driver crates, MockIo-tested:** `amba` (PrimeCell ID check), `pl031` (RTC,
    alarm), `pl061` (GPIO, edge interrupts), `virtio-mmio` (slot identification).
  - **Kernel drivers:** RTC with wall-clock time, PL061, `gpio-keys` (power button → PSCI
    off), virtio slot probing.
  - **Fault injection:** `devgraph.fail=<compatible>`.
  - **Shell commands:** `devices`, `date`.
- **Acceptance (met 2026-12-20), `scripts/test-qemu.sh`:**
  - **Boot matrix.** All boots pass 14 self-tests (new: `devgraph`, `rtc`). QEMU builds the
    graph as 39 nodes in 3 waves: GIC → {timer, RTC, GPIO} → gpio-keys. The console and PSCI
    are early; 32 empty virtio slots are absent.
  - **Fault isolation.** With the PL061 probe made to time out, `gpio-keys` (and only it) is
    `SKIPPED (blocked by /pl061@9030000)`, and the self-tests still pass.
  - **virtio identification.** `-device virtio-rng-device` is identified as an entropy device
    (ID 4).
  - **SPI interrupt path end to end.** The PL031 alarm goes through GIC distributor routing to
    its handler (`selftest.slow`).
  - **Power button.** QEMU `system_powerdown` pulses PL061 GPIO 3, the `gpio-keys` IRQ fires,
    and the kernel does an orderly PSCI power-off.
  - **Host tests (79 pass):**
    - the graph engine: order, waves, failure propagation, absent, cycles, optional-edge
      relaxation, budgets;
    - QEMU and raven graphs from the real DTs;
    - supplier extraction on both DTs.
- **Finding: the mainline GS101 DT has CMU ⇄ sysreg cycles.**
  - Every peripheral CMU names its sysreg (`samsung,sysreg`), while that sysreg takes its clock
    from the same CMU.
  - With all edges required, the whole CMU → pinctrl → USI → UART chain is stuck behind the
    cycle (host test `raven_has_a_cmu_sysreg_cycle`).
  - Declaring `samsung,sysreg` optional for CMUs breaks it. With that, the derived order
    matches Track 2 §4.2: sysreg → USI → UART, with the UART also depending on its CMU,
    pinctrl and GIC.
  - The future GS101 CMU driver must actually cope without its sysreg at probe time. This is a
    design obligation, not yet verified.
- **Measurements.** Medians of 3; this Mac's numbers vary by up to ×2 under memory pressure.

  | Configuration | `ready` | Notes |
  |---|---|---|
  | TCG | ≈ 19.8 ms (K2: ≈ 12.6 ms) | Graph construction 3.0 ms; probes 4.4 ms for more devices than K2 probed |
  | HVF (real M1 cores and caches) | 4.6–5.5 ms isolated; ≈ 8 ms inside the suite | Graph construction 53 µs; probes ≈ 1.1 ms; printing ≈ 1.0 ms; uncached page-table build ≈ 1.7 ms |

  - Natively on the host, graph construction takes 43 µs for QEMU's DT and 135 µs for
    raven's. TCG runs this code about 70× slower.
  - **Use HVF for CPU-bound timing and TCG for EL2 coverage.** Neither models GS101 MMIO
    latency: under HVF every MMIO access is a VM exit.
- **Boot-time changes made from these measurements:**
  - **Quiet device table by default.** Only the summary and non-OK nodes are printed;
    `devgraph.verbose` prints all. Printing cost 2.2 ms of a 6.1 ms HVF boot, and on the Pixel
    each console byte is about 3 µs at 3 Mbaud.
  - **Faster DT property lookup.** A byte-compare fast path cut construction from 3.5 to 3.0 ms
    under TCG.
  - **No phandle search in IRQ registration.**
- **Deferred:**
  - Probes cannot be preempted on one CPU. The budget is checked when a probe returns
    (`OVER BUDGET`); real timeouts need kernel threads (K5).
  - Waves are computed, but probes in one wave run sequentially until SMP (K4). Whether to
    parallelise is decided per node from the recorded times.
- **Candidate optimisation (measured, not done):** enable the MMU earlier, with a minimal map
  built in `entry.s`. Under HVF, the 1.7 ms page-table build runs with caches off; on real
  silicon, uncached execution is the dominant cost of that phase.

### K4: SMP ✅
- **Delivered:**
  - **Secondary bring-up** through PSCI `CPU_ON`, in `entry.s` + `kcore::smp`:
    1. The CPU drops from EL2 using the same code as the boot CPU.
    2. It turns on the MMU with the boot CPU's identity map, from a record cleaned to the
       point of coherency, because it reads that record with caches off.
    3. It sets its own stack (64 KiB) and its logical ID in `TPIDR_EL1`.
  - **CPUs from `/cpus`:**
    - the boot CPU is matched by MPIDR, the others are numbered in DT order;
    - QEMU numbers CPUs in Aff0, GS101 in Aff1; both are handled and host-tested on the real
      raven DT (A55 ×4, A76 ×2, X1 ×2).
  - **Locks.** `IrqCell` is a ticket spinlock with IRQ masking and same-CPU re-entry
    detection once atomics are legal (after the MMU is on). Before that it is still the
    plain-store single-CPU version.
    - The console output lock is re-entrant, so a panic while printing still gets its
      message out.
    - `BootCell::set` refuses to run once secondaries have started.
  - **GIC:**
    - per-CPU redistributor frames (`MmioRegion::view`);
    - SGIs and PPIs recorded on the boot CPU are re-enabled on each secondary;
    - distributor read-modify-writes are serialised;
    - SGIs are sent through `ICC_SGI1R_EL1` (encoding host-tested for both affinity layouts).
  - **Kernel:**
    - per-CPU timer ticks (the banked PPI);
    - a cross-CPU call mailbox: the call runs in the target's idle loop with IRQs on, so it
      may wait for its own interrupts;
    - an IPI ping used for round-trip measurement;
    - the `cpus` shell command and the `nosmp` boot flag.
- **Acceptance (met 2026-12-20), `scripts/test-qemu.sh`, with all boots at `-smp 4`:**
  - **Boot matrix.** All 4 CPUs are ready and 19 self-tests pass in every configuration
    (TCG EL1/EL2 × A55/A76, plus HVF). New tests:
    - `smp-online`;
    - `smp-percpu`: on each CPU, in its own context: identity/MPIDR, MMU, W^X through AT,
      BRK exception entry and return, its own timer ticking, heap use;
    - `smp-ipi`;
    - `smp-spinlock`: 4 × 20,000 contended increments, none lost;
    - `smp-heap`: concurrent alloc/verify/free with exact free-byte restoration.
  - **Proof of real parallelism.** The same increments without the lock lose updates, e.g.
    47,642 of 80,000 lost under HVF. This is what makes the spinlock result meaningful.
  - **Other paths.** The uniprocessor (`-smp 1`) and `nosmp` boots still pass. Host tests:
    82 pass.
- **Measurements** (QEMU; none of them is a GS101 number):

  | Metric | TCG | HVF (real M1 cores) |
  |---|---|---|
  | Bring-up per secondary | 70–650 µs | about 90 µs |
  | Whole SMP phase | 1.8 ms | 1.0 ms |
  | Contended lock/unlock | 80 ns | about 50 ns |
  | IPI round trip, median | 8–10 µs | 7–10 µs |

  The IPI figure is QEMU's userspace GIC emulation: every SGI is a VM exit.
- **Deferred, with reasons:**
  - **Parallel probing of graph waves.** Wave 1 on QEMU is three devices whose probes total
    under 1 ms, mostly MMIO VM exits, so the dispatch overhead would not pay off. Revisit when
    GS101 drivers bring slow I²C/SPI probes (Track 2 T2-B02).
  - **Per-CPU idle states, CPU hotplug, stopping other CPUs on panic.**
- **Pixel risks this milestone creates:**
  - Track 1 Q6-22 records a "Non compliant PSCI firmware" report for GS101; whether
    `CPU_ON` works as specified is unknown (G).
  - Which EL the secondaries enter at is unknown (both are handled).
  - Big-core MIDRs and their errata are not looked at yet.

### K5: scheduler ✅
- **Delivered:**
  - **`sched` crate (safe, host-tested policy):**
    - per-CPU run queues for 4 priorities: round robin within a level, preemption on
      slice expiry (2 ticks = 20 ms) or on a higher-priority arrival; since 2026-12-29 a thread that
      was woken goes before the busy ones of its level, for at most about half of the ticks;
    - idle threads;
    - sleep until a tick;
    - block/wake without lost wake-ups: a wake that precedes the block is remembered;
    - exit and reaping.
  - **`kcore::thread`:**
    - a callee-saved register switch in assembly;
    - `Arc`-counted contexts with their own stacks;
    - a running flag taken by compare-and-swap, so a thread never runs on two CPUs;
    - the previous thread is released only after its registers are saved;
    - new threads start through a trampoline that enables IRQs.
    - `switch_to` is a safe function.
  - **Kernel (`kernel/src/sched.rs`):**
    - The boot context becomes the `boot` thread (it runs the shell). CPU 0 gets an idle
      thread; each secondary adopts its own context as its idle thread.
    - Preemption only at the end of IRQ dispatch, after EOI. Spinlocks mask IRQs, so a
      thread is never preempted while holding one.
    - `spawn`, `yield_now`, `park`/`unpark` (cross-CPU via SGI 2), `sleep_ms`, `exit`.
    - The `threads` shell command.
- **Acceptance (met 2026-12-20).** 25 self-tests (26 with `selftest.slow`) on 4 CPUs under
  TCG EL1/EL2 and HVF; host tests: 93. New tests:

  | Test | What it checks | Result |
  |---|---|---|
  | `sched-switch` | yield ping-pong cost, scheduler + switch | 52–234 ns on real M1 cores (HVF; varies with host load); 717–976 ns under TCG |
  | `sched-preempt` | 4 threads that never yield share one CPU for 1 s by timer slices alone | 24–26 ticks each of ~100, 12–13 switch-ins each |
  | `sched-sleep` | `sleep_ms(50)` lasts at least 50 ms | 58–60 ms |
  | `sched-priority` | latency of a high-priority thread spawned onto a CPU busy with a low-priority spinner | 20 µs (HVF), 106 µs (TCG) |
  | `sched-wakeup` | cross-CPU park/unpark hand-offs | **1,000,000 with none lost** under HVF (34–41k/s) and TCG EL2/A55 (58–61k/s); 10,000 in the default run |
  | `sched-reap` | every test thread reaped, every stack frame returned | pass |
- **Bug found and fixed** (`fix(sched)` commit, with a regression test that fails without
  the fix):
  1. A thread blocks itself.
  2. Before its CPU reschedules, another CPU wakes it, putting it back in its own queue.
  3. `schedule()` then picks it as "next", returns "no switch", but leaves it marked Runnable
     while it is current.
  4. At its next switch it was dropped from every queue: a lost thread.
- **Tooling fix.** The QEMU watchdog's `sleep` held piped output open, so
  `qemu.sh … | grep` waited the full timeout after the guest had powered off.
- **Deferred:**
  - **Thread migration and load balancing.** Threads are pinned to the CPU they are spawned
    on.
  - **Preemptive driver-probe timeouts.** Probes run before the scheduler starts, and
    `BootCell::set` requires the single-CPU boot phase; moving probes into threads needs
    those cells to become locks first.
  - **Priority inheritance and real-time classes.**
  - **Per-thread CPU time from the counter** rather than whole ticks.

### K6: user space ✅
- **Delivered:**
  - **Address spaces (`kcore::mm::AddressSpace`):**
    - user mappings in 512 GiB–1 TiB (level-0 entry 1);
    - the kernel identity map shared from level-0 entry 0, EL1-only and global;
    - 8-bit ASIDs, with `TTBR0` loaded on context switch and no TLB flush;
    - on teardown, `TLBI ASIDE1IS` before frames and the ASID are reused.
  - **User mappings (`mm`):** EL0-accessible, ASID-tagged, never executable at EL1 (PXN).
    W^X still holds, and device memory is never mapped to EL0.
  - **EL0 entry and exceptions:**
    - every register is cleared or set for the program before `ERET`;
    - the trap frame carries `SP_EL0`;
    - `SVC` goes to syscalls, any other EL0 exception kills only that process, and IRQs from
      EL0 preempt as usual;
    - a hook before every return to EL0 makes `kill()` take effect.
  - **User memory access.** Only through `copy_from_user` / `copy_to_user`, which use
    `LDTR(B)`/`STTR(B)` (EL0 permission checks) plus a fault fix-up. Bad or kernel pointers return
    `EFAULT` instead of a kernel fault.
  - **`elf` crate (safe):** load plans for static and PIE AArch64 executables with RELATIVE
    relocations. Rejects W+X segments, shared pages, entry points outside code, out-of-image
    relocations and oversized images; fuzzed.
  - **Processes (`kernel/src/process.rs`):**
    - ELF loading into a fresh address space, with a 64 KiB stack under an unmapped guard;
    - one kernel thread per process;
    - syscalls `exit`, `write`, `yield`, `sleep_ms`, `getpid`;
    - the `ps` shell command.
  - **User programs.** The `user/` workspace (`ulib` runtime, `init`) is built by
    `kernel/build.rs` and embedded in the kernel image. `init` starts at boot.
- **Acceptance (met 2026-12-20).** A normal boot prints `[pid 1] hello from user space (EL0)`
  via the `write` syscall. 34 self-tests pass on 4 CPUs (TCG EL1/EL2 × A55/A76 and HVF), and
  the full suite passed 3 consecutive times. New tests:

  | Test | What it shows |
  |---|---|
  | `user-hello` | an EL0 program prints through a syscall and exits 0 |
  | `user-isolation` | two processes use the same virtual address on one CPU, through 200 yields each, without interference |
  | `user-fault-unmapped` | a load from an unmapped address kills that process with a data abort at that exact FAR |
  | `user-fault-kernel-write` | a store to a kernel address is killed at that FAR, and the kernel canary is unchanged |
  | `user-efault` | `write()` given a kernel pointer returns `EFAULT`; the kernel never prints its own memory |
  | `user-privileged` | `MSR DAIFSet` at EL0 traps (EC 0x18) and the process is killed |
  | `user-preempt-kill` | a process spinning at EL0 is preempted (IRQs from EL0) and `kill()` ends it |
  | `user-survivor` | a process sleeping through all the faults above finishes normally |
  | `user-cleanup` | after 9 processes, every page, table and ASID is returned (free frames identical) |
- **Fixed on the way:**
  - The `timer-irq` and `smp-ipi` tests had measurement races that preemption (K5) and host
    load exposed: the tick count and counter were read separately, and the per-ping deadline
    was 10 ms. The tests are fixed; the kernel was not at fault.
  - Exception class 0x18 now has a name, and FAR is reported only where the architecture
    defines it.
- **Known limits and next steps:**
  - **Kernel mapped in every address space.** It is EL1-only, but with no KPTI-style
    separation. Whether GS101's cores are affected by speculative-access issues against this
    layout must be checked against Arm's published vulnerability list before relying on it.
    A high-half kernel in TTBR1, with user tables that do not map it, remains the planned
    end state.
  - **PAN** (Privileged Access Never) is not enabled yet. User copies already use unprivileged
    instructions, so enabling it is mostly a guard against kernel bugs.
  - **One thread per process.** No `fork`/`exec` or file system yet; programs are embedded.
    (Since then: file system, `fork`, `exec` and threads, steps P1 to P3 of
    [`driver-and-linux-parity-plan.md`](driver-and-linux-parity-plan.md).)
  - **No user FP/SIMD.** User code is built soft-float, like the kernel. Adding FP context
    switching is required before ordinary applications.

### K7: QEMU devices ✅
- **Delivered:**
  - **DMA memory.**
    - `mmio::dma::DmaMemory`: checked, volatile accesses at offsets plus a bus address, and
      outer-shareable barriers (`dmb oshst`/`oshld`/`osh`, as Linux's arm64
      `dma_wmb`/`dma_rmb`).
    - `kcore::dma::DmaBuffer`: owned, zeroed, contiguous frames; `Send` but not `Sync`.
    - `mmio::mock::MockRam`: fake physical memory that device models read by bus address.
    - Only `dma-coherent` devices are driven, and bus address = physical address until K8.
  - **`virtio-mmio` (safe):**
    - version 2 transport, with feature negotiation as VIRTIO 1.2 §3.1.1 prescribes;
    - split virtqueues whose bookkeeping never trusts device-writable memory;
    - `MockDevice`, a device model that walks the driver's real rings.

    Dropping a transport resets the device, and each driver keeps its transport as its first
    field. The device is therefore stopped before its DMA buffers are freed, on failure and
    after a timeout alike.
  - **Drivers (safe, host-tested against device models):**
    - **`virtio-blk`:** one request in flight, a 64 KiB bounce buffer, read/write/flush, and
      range and length checks before anything reaches the device.
    - **`virtio-gpu`:** 2D: display info, a B8G8R8X8 resource backed by a guest framebuffer,
      scanout, then transfer and flush per rectangle. The caller supplies the waiting policy.
    - **`virtio-input`:** a full event queue, recycled buffers, and malformed completions
      dropped and counted.
  - **Kernel:**
    - `block`, `display`, `input` services and the `wait` module. A `SleepLock` lets a thread
      sleep holding a driver; `Waiter` parks until the device interrupt. Interrupts are
      acknowledged through the registers alone.
    - The display probe draws the boot splash: timeline `first-frame` (M3).
    - `first-user` marks the first process entering EL0 (M2).
    - New system calls `read_input`, `display_info`, `fill_rect`.
    - `init` now boots in a session mode: it draws a status bar and answers each key press
      with a coloured square.
    - `scripts/qemu.sh --devices` attaches a test disk, a GPU and a keyboard.
- **Acceptance (met 2026-12-21).** Self-tests: 39 on 4 CPUs with the devices attached, TCG
  EL1/EL2 × A55/A76 and HVF. Host tests: 138. New checks:

  | Check | What it shows | Result |
  |---|---|---|
  | `virtio-blk-read` | 256 sectors in two requests match the pattern `tools/make-test-disk.py` wrote | 128 KiB in 1.3 ms (TCG), 270 µs (HVF) |
  | `virtio-blk-write` | the last sector is written, flushed and read back; the host then finds it in the image file | pass in every matrix run |
  | `virtio-blk-refusals` | reads past the end and partial sectors are refused | pass |
  | `virtio-gpu-frame` | the first frame was shown; an 8×8 fill + flush reads back from the framebuffer | 504 µs (TCG), 85 µs (HVF) |
  | `virtio-input` | 64 event buffers posted, none dropped | pass |
  | `user-cleanup` (extended) | also: no thread context outlives its scheduler entry | 0 orphans |
  | legacy transport | QEMU forced to virtio-mmio v1: all 3 probes fail with the reason; every other self-test passes | pass |
  | **device session** | normal boot; `sendkey b`, `sendkey a` through the QEMU monitor reach `init` ("key 48 pressed … key 30 released"); a `screendump` shows init's status bar, the kernel's splash and key 30's colour | 3/3 TCG, 3/3 HVF |

- **Metrics** (QEMU only, for regressions: never compare them with the Pixel or with Linux).
  Each value is the range of the session medians over 3 full suite runs, 3 sessions each;
  the last two runs passed back to back:

  | Metric | TCG (A76, 4 CPUs) | HVF (real M1 cores) |
  |---|---|---|
  | M2: kernel entry → `init` entering EL0 | 35.3–37.3 ms | 13.0–14.0 ms |
  | M3: kernel entry → first frame | 22.5–23.7 ms | 7.3–8.0 ms |
  | M4: key-press interrupt → `init`'s answering frame flushed | 0.4–1.1 ms | 0.34–0.38 ms |

  **Boot cost of the devices.** The first frame is drawn inside the device-probe phase.
  Under TCG the probes total about 11.5 ms, 9.5 ms of it the GPU (a 4 MB framebuffer and a
  full-screen transfer). `ready` is 32.3–33.3 ms with the devices attached, against
  21.1–23.0 ms without them (5 boots each, TCG A76, 4 CPUs).
- **Fixed on the way:**
  - **Leak in the thread reaper (K5).** When a reap found an exited thread whose CPU was
    still switching away from it, it put the context back. By then the scheduler had already
    forgotten the thread, so no later reap found it, and its stack and address space were
    never freed. Seen once in 5 HVF runs as `user-cleanup` 35 frames short. The switching
    CPU holds its own reference, so the reaper now just drops its own. `user-cleanup` now
    also counts orphaned contexts; 20 consecutive HVF runs afterwards returned every frame.
  - **The shell held its CPU while waiting.** It waited for console input with `WFI`
    without yielding, so a thread woken on CPU 0 waited out the shell's 20 ms slice. M4 was
    48 ms before the fix and about 1 ms after (TCG). The shell now sleeps between polls.
- **Known limits and next steps:**
  - **No IOMMU.** A device can reach all of RAM (addressed by K8 for PCI devices).
  - **Coherent DMA only.** No cache maintenance yet; GS101 devices will need it unless their
    DT marks them coherent.
  - **One of each device.** The kernel binds only the first disk, display and input device.
    Each has one request in flight; block I/O goes through a bounce buffer copy.
  - **GPU:** 2D, one scanout, no fences or vsync. `fill_rect` is interim until a compositor
    maps the framebuffer.
  - **Input:** one reader. The config space (device name, capability bitmaps) is not read,
    because `mmio::Io` has no 8-bit accesses; the status queue (LEDs) is unused.
  - **Probe-phase first frame.** It delays the rest of the graph; moving it to a thread
    waits on probing in threads (K5, deferred).
  - **Legacy virtio-mmio** (version 1) is refused, not supported.

### K8: DMA isolation ✅
- **Scope found on the way.** QEMU's SMMUv3 translates only PCIe traffic: `iommu-map` is on
  the host bridge, and the virtio-mmio slots have no `iommus`. So K8 also needed a PCI host
  bridge driver and the virtio-pci transport (../design/kernel-architecture.md §3e).
- **Delivered:**
  - `pci` crate: ECAM, enumeration, BAR sizing and placement, capability lists, host bridge
    from the DT (`ranges`, `interrupt-map`, `iommu-map`).
  - `fdt`: `interrupt-map` and ID-map parsing; the PCIe bridge now depends on the SMMU and
    the GIC in the device graph.
  - `virtio` (was `virtio-mmio`): a `Transport` trait; virtio-mmio and modern virtio-pci
    transports; `VIRTIO_F_ACCESS_PLATFORM` accepted when offered.
  - `virtio-blk`: reads into a buffer the caller lends (zero copy); a device that sets
    NEEDS_RESET fails the request and is reset.
  - `smmu-v3` crate: stream table (every stream aborts until attached), stage-1 contexts,
    I/O page tables, command queue with sync, event queue, global errors. Host-tested against
    an SMMU model that caches STEs, CDs and translations until invalidated.
  - Kernel: `iommu` (a domain per device, fault reports, teardown on unbind), `pci`, `dma`
    (direct or mapped buffers), disk unbind/rebind.
- **Acceptance** (`scripts/test-qemu.sh`, one clean run on 2026-12-25, 4 CPUs, all 24 checks
  pass; host tests 167):

  | Configuration | Result |
  |---|---|
  | PCI behind the SMMU, TCG A76 and HVF | 43/43 self-tests, including the four `iommu-*` tests below |
  | PCI without an IOMMU (direct DMA) | 39/39; IOMMU tests skip |
  | virtio-mmio devices (K7 configuration) | 39/39 |
  | Devices that do not offer ACCESS_PLATFORM behind the SMMU | all 3 refused; self-test passes |
  | Key-press session over PCI behind the SMMU | keys reach `init`; screenshot correct |

  | Test | What it shows |
  |---|---|
  | `iommu-domains` | 3 domains; the framebuffer's bus address is an IOVA (64 GiB up), not physical |
  | `iommu-own-buffer` | the disk reads straight into a buffer mapped in its own domain |
  | `iommu-blocked` | the disk, told to write a buffer mapped for another stream: 129 writes blocked (F_TRANSLATION), every one attributed to the disk and inside that buffer; the buffer is untouched; the kernel and the disk carry on |
  | `iommu-rebind` | unbind frees the binding's frames, the old domain maps nothing, rebind works, frames balance exactly, nothing leaked |

- **Boot and device metrics** (medians of the suite's runs on a busy host, so compare only
  with runs on the same machine):

  | | TCG A76 | HVF (real M1 cores) |
  |---|---|---|
  | `ready` (5 boots) | 73.2 ms | 26.7 ms |
  | first frame (5 boots) | 58.5 ms | 18.2 ms |
  | M2, PCI behind the SMMU / virtio-mmio (3 boots) | 74.4 / 64.9 ms | 26.8 / 23.2 ms |
  | M3, PCI behind the SMMU / virtio-mmio | 55.5 / 40.7 ms | 17.6 / 11.9 ms |
  | M4, PCI behind the SMMU / virtio-mmio | 1.22 / 1.35 ms | 0.32 / 0.34 ms |

  The IOMMU configuration is slower to boot (QEMU translates every device access through its
  SMMU model and the PCI devices are probed through ECAM), and M4 is unchanged within the
  noise. These are QEMU numbers, not Pixel numbers.
- **Cost of the mappings.** Mapping the three devices' 1,022 pages: 29 µs on real M1 cores
  (HVF), about 0.9 ms under TCG (single boots from the self-test, `iommu-domains`).
- **Found on the way:** QEMU 8.2 raises GERROR.EVENTQ_ABT_ERR when its event queue is full
  (`smmuv3_record_event`); the queue is now 512 entries and fault bursts print as one line.
- **Known limits:**
  - QEMU's SMMU is the only one exercised: no stall model, no stage 2, no PRI, 4 KiB pages
    only, a linear stream table for bus 0.
  - Only the root PCI bus is scanned; INTx only (no MSI: needs an ITS driver).
  - The Pixel's DMA clients sit behind `samsung,sysmmu-v8` (28 DT nodes) and
    `google,gs101-s2mpu-v1` (33), not an Arm SMMUv3 (Track 1, IOMMU row). K8 proves the
    kernel's domain, mapping and fault design; V8 needs its own driver for that hardware.

### K9: user-space foundations ✅

- **K9.1 FP/SIMD.** `CPACR_EL1.FPEN` is set on every CPU. Each user thread owns a zeroed
  528-byte block (q0-q31, FPSR, FPCR) that `switch_to` saves and loads. The kernel stays
  soft-float and never touches those registers. User programs build for `aarch64-unknown-none`
  (hard-float). Test `user-fp-state`: two processes load different values into all 32
  registers and FPCR, yield 200 times, nothing changes; it fails with the restore disabled.
- **K9.2 PAN.** `SCTLR_EL1.SPAN` is cleared and `PSTATE.PAN` set on every CPU. The user copies
  already used `LDTR`/`STTR`, which PAN does not affect. Test `user-pan` (self-test-only
  probe syscall): a privileged read of a user page faults, the same read of kernel memory
  succeeds; it fails with PAN left off. FEAT_PAN is checked at run time (`ID_AA64MMFR1_EL1`);
  without it the test is skipped. Cortex-A55/A76/X1 are Armv8.2 and have it (unverified on the
  device until V3).
- **K9.3 High-half kernel.**
  - The kernel is linked at 0 as a PIE and relocated to load base + `0xffff_0000_0000_0000`.
    `entry.s` builds early 1 GiB-block tables in BSS and turns the MMU on before any Rust runs.
  - `mm::enable` installs the real linear map in TTBR1 (W^X as before).
  - TTBR0 is user space only. A user root holds no kernel entry, and kernel threads run on an
    all-zero root. Secondary CPUs reach the high half through the early identity map of the
    image's GiB and then drop it.
  - All physical-to-pointer conversions go through `mm::phys_to_virt` / `virt_to_phys`.
    MMIO regions keep physical addresses and `mmio` adds the offset on every access.
  - Tests: `mmu-linear-map`, `user-no-kernel-map` (no root entry outside the user range, and a
    user load from the kernel's physical address faults).
  - **Known limits of the early tables:** the UART must be in GiB 0 or in the image's or the
    DTB's GiB (true on QEMU virt; Track 1 puts GS101's UART at `0x10870000`, also in GiB 0,
    unverified on the device until V3); the image must be below 512 GiB.
- **K9.4 Compositor.** `fb_map(va)` maps the display's framebuffer frames into the caller,
  exclusively (`EBUSY` for anyone else, released when the process ends); `fb_flush(rect)` shows
  what it drew. `init` is the compositor: the status bar and the key squares are written into
  the mapped pixels. `fill_rect` is refused while a compositor exists. Test `user-compositor`:
  ownership, refusal of a second process, a pixel drawn by user space seen by the kernel,
  release on exit. The device sessions in `scripts/test-qemu.sh` still find the drawn colours
  in a screenshot. **Open:** the mapping is ordinary cacheable memory shared with the GPU's
  DMA; on hardware that is not DMA-coherent a flush needs cache maintenance first (V8).
- **Measured** (`scripts/test-qemu.sh`, 2026-12-26, median of 3, same method as K8):

  | | TCG A76 PCI | TCG A76 mmio | HVF PCI | HVF mmio |
  |---|---|---|---|---|
  | M2 (entry to `init` at EL0) | 50.8 ms (K8: 74.4) | 44.0 ms (64.9) | 17.2 ms (26.8) | 15.6 ms (23.2) |
  | M3 (entry to first frame) | 38.3 ms (55.5) | 27.9 ms (40.7) | 11.6 ms (17.6) | 8.4 ms (11.9) |
  | M4 (key to frame) | 0.40 ms (1.22) | 0.55 ms (1.35) | 0.29 ms (0.32) | 0.23 ms (0.34) |

  All numbers are lower than K8's. I have not isolated why (the early MMU means the whole
  boot runs with translation on, which may account for part of it); they are single-machine
  QEMU numbers, a regression check only. 24 of 24 suite checks pass.

## Next, in QEMU

No further QEMU milestone is proposed. What remains in the plan needs the device (below).

## Where this ends

- **No date can be given.** Track 1 §7.1 found no documented single-developer timeline for
  GS101 or for a new phone kernel. Every Pixel step below waits on an experiment on the device.
- **End of this plan (V3–V10).** The same Rust kernel boots on the Pixel 6 Pro from RAM
  (nothing flashed). It drives the UART, storage (UFS), a USB console, the panel through
  DECON/DSIM with vsync, touch, cpufreq and suspend, with DMA confined by the SysMMUs, and
  optionally takes one camera frame. It is a research proof of concept, not a daily phone.
- **Out of scope** (Track 1 §7.4): modem and telephony, Wi-Fi and Bluetooth (they need PCIe
  and closed firmware), GPU acceleration, audio, and a verified-boot/update chain.

## Pixel 6 Pro track

Each step starts only when its prerequisite experiment has passed. All device work uses
`fastboot stage vendor_boot.img` + `fastboot boot boot.img` (RAM boot, nothing flashed)
until V6.

| # | Requires | Delivers | Accept when | Fallback |
|---|---|---|---|---|
| **E3 / V3** | Unlocked bootloader (**wipes the device**, Track 2 R2: use a spare phone or back up), recent bootloader (`slider-16.4-14330915` or newer), USB-C SBU UART adapter at 1.8 V | `scripts/pixel-bootimg.sh` (builds and unpacks on the host; see `../guides/pixel-first-boot.md`; **not tried on the phone**) packages this exact kernel | The banner appears on the UART: entry EL, MIDR (A55 expected: boot CPU), whether ABL inserted `/memory`, T0. From K2 on, also the `mm` lines and `TEST mmu-*`/`frames` results; this is the first real check of the cache-enable path and of keeping the 9 `no-map` regions unmapped. | Silent: check the adapter on stock first (ABL prints on the same UART at 3000000n8, Track 1). Image refused: try uncompressed `Image`, then a non-empty vendor ramdisk. |
| E4 | V3 | Read-only dump of S2MPU (`0x14480000`, from the DT) and SysMMU registers over the UART | The state at handoff is known: permissive or deny-all | Stay DMA-free (PIO, ramdisk inside boot.img) |
| E5 / V4 | V3 | Colour fill of `cont_splash_mem` (`0xfac00000`, 1440×3120 a8r8g8b8, from the DT) | Visible change on the panel | DECON trigger workaround (Track 1), else UART/USB only |
| V5 | V3 + K3 | CMU, pinctrl, USI, HSI2C/SPI drivers (from mainline GPL code as reference, subject to the license decision below) | Read a PMIC or touch ID register (E6) | Rely on bootloader-left configuration |
| V6 | E4 + K2 | UFS read-only, USB gadget console | Read a partition table; console over USB | ramdisk in boot.img |
| V7 | E6 + V5 | `sec_ts` touch (SPI11 at 10 MHz; set the AP/AoC bus mux GPP26[1] to AP) | Touch events in the shell | Physical buttons |
| V8 | SysMMU v8 + K8 | DECON/DSIM + S6E3HC3 panel driver | vsync-paced frames | Stay on simplefb |
| V9 | ACPM IPC client | cpufreq, thermal, suspend | suspend/resume loop; M7 with an external power monitor | Fixed frequencies |
| V10 | E7 + legal review | One camera sensor, RAW frames via CSIS DMA | A frame in memory | Drop camera |

### How the QEMU work transfers

- **Unchanged.** The entry path, relocation, EL handling, DT discovery, exception handling,
  GIC, timer and PSCI code are the same binary on both platforms. Only the UART driver differs,
  selected by `compatible`.
- **Already Pixel-specific in QEMU's blind spots:**
  - no atomics before the MMU (QEMU would tolerate them);
  - 32-bit-only UART accesses;
  - 4-cell GIC specifiers;
  - `soc@0` address translation;
  - EL2 entry.
- **Cannot be learned in QEMU:**
  - ABL's acceptance rules and handoff EL;
  - the IOMMU state;
  - DECON behaviour;
  - firmware quirks.

  Each of these maps to one experiment above. Experiments come before drivers.

### Boot-time measurement on the device (Track 2 §9)

- **Stock baseline (owner, read-only):**
  - `adb shell getprop ro.boot.boottime`;
  - `getprop | grep boottime`;
  - a ≥120 fps video of 20 cold boots.
- **Ours:**
  - T0 and the `TIMELINE` lines over the UART, plus video.
  - Comparison is only over the segments we control (kernel entry → first frame →
    interactive), and is labelled "unequal functionality" until the service sets match.
  - The ~10 s ORANGE unlocked-boot screen (AOSP reference flow) is ABL's and is reported
    separately.

## Decisions needed from you

1. **Kernel license (R9).** The current code is original and written from public specs, so any
   license works today. V5–V8 will lean on GPL-2.0 sources (mainline GS101 drivers, Google's
   `panel-samsung-s6e3hc3.c`, `sec_ts.c`). Choose before V5:
   - GPL-2.0 for the kernel: translate freely, the Kestrel approach;
   - a permissive license: spec-from-GPL-code clean-room, with legal review.
2. **Which phone and when.** E3 requires unlocking, which wipes the device. A spare Pixel 6 Pro
   is strongly preferred.
3. **UART adapter.** E3 is blind without one (Track 1 §3.5: USB-Cereal-type adapter, 1.8 V).
