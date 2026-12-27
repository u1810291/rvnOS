# Reliability, energy and performance: architecture research (phase 1)

Status (2026-12-26): **analysis only.** No source code was changed and no new test was run for
this document. Facts about the kernel come from reading the source at the commit that merged
PR #8; each cites a file. The companion roadmap is `../plans/reliability-and-energy-roadmap.md`.

## How to read the evidence

| Class | Meaning here |
|---|---|
| **E1** | A formally established property (machine-checked proof). The exact theorem and its assumptions must be taken from the paper; this document does not restate them. |
| **E2** | Peer-reviewed experimental evidence. |
| **E3** | Production implementation, shown by public source or official documentation. Evidence that a technique exists, not that it is optimal. |
| **E4** | Engineering proposal derived from established principles, not validated in our kernel. |
| **E5** | Unverified hypothesis. |

Verification level of every cited source (section 6): **link** = the URL resolves and the page
title matches; **meta** = title, venue, year and first author checked against Crossref;
**read** = the specific statement quoted was read on the page in this session. **The papers'
bodies were not re-read**, so no paper's numbers, theorem statements or assumptions are quoted
here; each such item must be read before it is relied on.

## 1. Architecture inventory

Facts only from source in the repository, or from the GS101 device-tree fixture
(`crates/fdt/tests/fixtures/gs101-raven-mainline.dtb`, taken from mainline; not verified on a
phone).

### 1.1 Implemented and tested (QEMU)

- **Boot and privilege.** Entry at EL1 or EL2 with a drop to EL1 (`entry.s`; suite rows `el1`/`el2`
  for Cortex-A55 and A76), relocation, device-tree discovery (`crates/fdt`, host tests with real fixtures).
- **Memory.** Bitmap frame allocator, heap, page tables. Kernel mappings are W^X: text is
  read-only and executable, rodata read-only, data writable and not executable
  (`crates/mm/src/paging.rs`: `KERNEL_TEXT`, `KERNEL_RODATA`, `KERNEL_DATA`; `crates/kcore/src/mm.rs`).
  Invalid frees are detected and fail-stop (`mm.rs`: `dealloc` panics).
- **Exceptions.** Vectors and trap frames (`vectors.s`, `exception.rs`); user faults kill only the
  process (`process.rs::user_fault`); an unhandled kernel exception panics.
- **Interrupts and time.** GICv3, EL1 virtual timer, a 100 Hz scheduling tick on every CPU
  (`tick.rs`), sleeps with absolute counter deadlines and a timer armed for the earliest sleeper
  (PR #8).
- **Scheduling.** Per-CPU priority run queues, round-robin 20 ms slices, timer preemption,
  park/unpark without lost wake-ups, `sleep_ms`/`park_timeout`; threads are pinned to a CPU
  (`crates/sched`, `kernel/src/sched.rs`). Verified by 21 host tests including 60,000 random
  operation sequences (SCH-003) and self-test rows.
- **SMP.** Up to 8 CPUs through PSCI `CPU_ON` (`smp.rs`), IPIs, per-CPU data, spinlocks that mask
  IRQs (`sync.rs`).
- **User space.** EL0 processes with separate address spaces and ASIDs, PAN, per-thread FP state,
  a syscall interface (171,806 hostile calls, 0 failures: SYS-001), an ELF loader (fuzzed, FUZ-001).
- **Devices.** virtio block, GPU and input with an SMMUv3 in QEMU, DMA isolation tests (K8).

### 1.2 Implemented but insufficiently tested

- Spinlock behaviour under SMP stress (SCH-002 in `../testing/test-plan.md`: not run).
- Allocator and process lifecycle under churn, ASID reuse and rollover (MEM-001: not run).
- Exception classes other than the three covered (EXC-001), and the panic path beyond one `brk`
  (EXC-002).
- Heap exhaustion and allocation-failure behaviour (no test).
- Long-duration soak (none beyond 5 boots per configuration).
- Memory ordering and cache behaviour (TCG does not model them; the HVF row ran on Apple cores,
  not on Cortex).

### 1.3 Designed but not implemented

- Everything in the Pixel track V3-V10 (`../plans/kernel-and-pixel-roadmap.md`): UFS, USB console, display, touch, camera,
  ACPM client, cpufreq, thermal, suspend.
- SysMMU v8 and S2MPU support (the kernel's IOMMU code targets SMMUv3 only).

### 1.4 Hardware-dependent and unverified

- ABL handoff: exception level, state of the MMU and caches, device-tree contents, whether a
  watchdog is left running (kernel roadmap E3).
- The Samsung UART driver (host-tested only), GIC and timer wiring on GS101, the real
  `CNTFRQ_EL0`.
- PSCI conduit and the idle states the firmware accepts. The fixture device tree describes
  `arm,idle-state` entries with entry and exit latency and minimum residency, a PSCI 1.0 node with
  suspend parameters, `google,gs101-wdt` watchdog nodes and a `google,gs101-acpm-ipc` mailbox;
  whether they work for a RAM-booted kernel is unknown.
- Frequency, voltage and thermal control: the project's own research notes (Track 2 notes `t2-3`)
  record that ACPM firmware owns DVFS, regulators and thermal through mailbox IPC, so a custom
  kernel needs an ACPM client (kernel roadmap V9). Not verified on a phone.
- CPU topology: the fixture lists 4x Cortex-A55, 2x Cortex-A76 and 2x Cortex-X1 with
  `capacity-dmips-mhz`, an asymmetric system.

### 1.5 Unknown for lack of evidence

- Whether memory survives a warm reset (needed for a persistent crash log), and which reset-reason
  register exists and works for our boot path.
- Idle power and wakeup cost of the phone under our kernel; thermal behaviour.
- Whether the Pixel 6 Pro exposes on-device power-rail counters. Perfetto documents them as
  present only on devices whose manufacturer provides them (source AN4, read); nothing here
  establishes it for this phone.
- Whether `alloc` failure handling is a panic in this build: the allocator returns null
  (`mm.rs::KernelAllocator::alloc`), no `alloc_error_handler` is defined, and Rust's default for
  such targets was not verified here (to be tested, REL-003).

## 2. The baseline: which comparisons mean something

The benchmark source is `crates/benchcore`, `user/init`, `kernel/src/bench.rs`, `tools/linux-bench`.
Method: QEMU TCG on a shared runner, one CPU, same machine for both systems, medians over boots.
The two CI runs differ by 30-50% in absolute time for the same kernel (for example the null system
call, 1.20-1.63 us), which is the noise floor of the environment, not a property of the kernel.

| Row | What it supports | What it does not |
|---|---|---|
| Integer hash, matrix, sieve (about 1.0 ratio) | The harness is fair: same code, same compiler settings, same checksums. | Says nothing about either kernel's speed. |
| Null syscall (0.07-0.09), context switch (0.28-0.29) | Our path executes far fewer emulated instructions per operation. TCG time follows instruction count. | The true cycle cost on a Cortex core; whether the gap survives real hardware; any claim about functionality, since Linux does more per call. Needs per-operation instruction counts (PRF-001) and a device run. |
| Sleep 10 ms (10.1-19.7 vs 10.5) | The 19.7 ms was the old tick-counted sleep (fixed in PR #8). After the fix a 10 ms sleep takes about 10.1-10.3 ms, in line with Linux. | Wake-up precision on hardware; behaviour of long sleeps; Linux comparison of the new sweep (not implemented). |
| Boot to first user program (0.06) | Order of magnitude of our own boot path. | Any comparison: start points differ and Linux initialises a defconfig's drivers. |
| (none) | | **No row measures energy, memory use, tail latency or behaviour under failure.** |

Measurements still needed before any performance claim: spread and tail latency (PRF-001),
instruction counts per operation (QEMU TCG plugins, source Q1), a Linux sweep equal to TMR-001,
idle-wakeup counts (ENR-001), and everything on the device.

## 3. Deliverable A: the 15 most important architectural risks

"Confirmed" means the source shows it. "Hypothetical" means the failure scenario is plausible but no
test has triggered it. Severity and likelihood are my assessment, not measurements.

**R1. Panic stops only the panicking CPU and loses its evidence.** *Confirmed.*
`main.rs:246` prints the message and calls `power::panic_action`, which powers off in test runs and
otherwise `cpu::halt()` (a WFE loop on this CPU only, `cpu.rs:50`). Other CPUs keep running;
nothing is stored; there is no reset policy.
Failure: a fault on CPU 0 while CPU 2 keeps scheduling and printing, interleaving with the dump or
corrupting state further; on the phone the UART log is the only evidence and it is lost if not
captured. Severity high, likelihood certain once any fatal fault occurs. Mitigation: re-entrant
console lock so the message prints. Missing: stop other CPUs, bounded dump, an explicit reset or
halt policy. Precedent: Linux `panic=` and `ramoops` (D16, D08, E3). Next: REL-001, task F1.

**R2. Fatal-exception report is incomplete.** *Confirmed.* `exception.rs:183` prints ESR class,
ELR, FAR, SPSR and only x0, x1, x29, x30; no CPU number, thread or scheduler state.
Failure: a kernel data abort cannot be tied to a thread or a stack. Severity medium-high,
likelihood certain. Missing: full trap frame, CPU id, current thread, last events. Next: task F1.

**R3. No guard pages under kernel stacks.** *Confirmed by search: none found.* Kernel stacks are 8
pages (`sched.rs: STACK_PAGES`) of ordinary frames in the linear map (`thread.rs: _stack:
OwnedFrames`).
Failure: a deep call chain or large local array (formatting code runs on these stacks) overwrites a
neighbouring frame silently. Severity high, likelihood low-moderate (unmeasured: no stack
high-water mark exists). Mitigation: user stacks have guard regions; kernel stacks are 32 KiB.
Missing: guard page or a low-water check. Precedent: guard pages are a standard technique
(not cited here: the Linux page checked did not contain the statement). Next: MEM-002, task F3.

**R4. No watchdog or hung-task detection.** *Confirmed: none in source.* A deadlock or a
masked-IRQ loop is a silent hang; the phone needs a manual power cycle and keeps no evidence.
The fixture device tree contains `google,gs101-wdt` nodes (unverified on device). Severity high,
likelihood unknown (no deadlock seen; no SMP stress run). Precedent: Linux watchdog framework (D07),
hung-task parameters (D19, D16), E3. Next: REL-002, task F4.

**R5. Periodic tick on idle CPUs.** *Confirmed.* `tick.rs::on_tick` re-arms every period on every CPU,
including idle ones, whose idle loop is only `wfi` (`sched.rs::idle_main`). With a 100 Hz tick that
is 100 wakeups per second per CPU while doing nothing; each wakeup costs energy (Apple's own guidance
says waking from an idle state "incurs an energy cost", X2, read). Severity medium (energy, not
correctness), likelihood certain; magnitude unmeasured (ENR-001). Counter-deadline sleeps (PR #8) now
make tickless idle feasible. Precedent: Linux NO_HZ_IDLE (D05, read: "dyntick-idle", the default).
Next: task F2.

**R6. No control of idle depth, frequency, voltage or temperature.** *Hardware-dependent.* Idle is
WFI only (`cpu.rs:44`); PSCI use is limited to version, `CPU_ON`, off and reset (`psci.rs`); no
`CPU_SUSPEND`, no cpufreq, no thermal. On GS101 DVFS and thermal sit behind ACPM IPC (project notes;
`google,gs101-acpm-ipc` in the fixture). Failure: the phone runs at whatever the firmware left,
which may be too hot or too slow and cannot be improved from our side until V9. Severity medium,
likelihood certain. Precedent: Linux cpuidle, cpufreq, thermal (D01, D02, D06, E3). Next: phases E4-E6
of the roadmap (device required).

**R7. Locks have no deadlock detection, ordering or timeout.** *Confirmed.* `sync.rs::SpinLock` and
`IrqCell` mask IRQs and spin; only the console has a re-entrant path. Failure: two CPUs taking two
locks in opposite order hang with interrupts masked, and R4 provides no detection. Severity high,
likelihood unknown (SCH-002 not run). Precedent: Linux lockdep (D09, E3), KCSAN for races (D22). Next: REL-005; detector first, in debug builds.

**R8. Kernel errors are partly untyped strings.** *Confirmed.* 32 functions in `kernel/src` return
`Result<_, &'static str>` (for example `process::spawn`, `display::flush`, `memory::plan`), while
the library crates define 16 typed error enums. A caller cannot distinguish a recoverable failure
(no memory for a process) from a fatal one without comparing text. Severity medium, likelihood
certain; harm appears when recovery policies (R9) are added. Next: task F5 (type the process,
display and memory boundaries first).

**R9. Allocation failure falls into the panic path.** *Partly confirmed.* The allocator returns
null on failure (`mm.rs:487`); the repository defines no `alloc_error_handler`, and Rust's default
for this target was not verified. Syscall paths allocate (`read_input` builds a `Vec`). Failure: a
process that exhausts the heap could take the whole kernel down instead of getting ENOMEM.
Severity medium-high, likelihood unknown (heap size, per-process limits and exhaustion behaviour
untested). Next: REL-003, task F5.

**R10. Release builds do not check integer overflow.** *Confirmed.* No `overflow-checks` setting in
`Cargo.toml`, `user/Cargo.toml` or `.cargo/config.toml`; the release profile has `panic = "abort"`
and LTO. Overflow wraps silently on the phone while host tests (debug, checks on) cannot see
target-only paths. Severity medium, likelihood low (host tests, SYS-001 and the fuzzers ran with
checks on). The cost of enabling checks is unmeasured. Next: task F5 (measure with PRF-001).

**R11. All drivers run at EL1 in one address space.** *Confirmed by design.* A fault in any driver is a
kernel fault (R1). Today the drivers are few; the Pixel track adds UFS, USB, DSIM/DECON, touch and
camera. Containment exists only for user processes. Severity high at the V6-V10 scale, likelihood
rises with driver count. Options in section 5. Next: keep as is; revisit before V8.

**R12. DMA isolation is built for a different IOMMU than the phone has.** *Hardware-dependent.* The
kernel's IOMMU code is SMMUv3 (K8, tested in QEMU); the Pixel uses SysMMU v8 and S2MPU
(`../plans/kernel-and-pixel-roadmap.md`, E4). Failure: DMA-capable drivers (UFS, display) would run without confinement or
need a new driver stack. Severity high, likelihood certain for V6+. Next: E4 read-only dump first.

**R13. Diagnostics are synchronous console printing.** *Confirmed.* `console.rs::print` formats and
writes under the output lock with IRQs masked; there is no bounded event ring. Failure: heavy printing
perturbs timing and holds off interrupts; after a hang there is no recent history. Severity medium,
likelihood certain. Precedent: Linux ring-buffered logging and `ramoops` (D08). Next: task F1 (ring).

**R14. `unsafe` is concentrated but not machine-checked.** *Confirmed.* About 83 `unsafe` lines in
`kcore`, 52 in `mmio`, 4 in `kernel`, 7 in `user/init` and 4 in `ulib` (my count of lines containing
the word, excluding attributes and comments). The workspace denies undocumented unsafe blocks
(`Cargo.toml: undocumented_unsafe_blocks = "deny"`), which checks that a comment exists, not that it is
true. No Miri, Kani or sanitizer run covers the host-testable parts. Studies of real Rust show
unsafe code is a major source of memory-safety bugs (S10, S11, E2). Severity medium, likelihood
unknown. Next: Miri and `cargo-geiger` on the host crates (MEM-003).

**R15. Memory ordering and cache behaviour untested on target cores.** *Hardware-dependent.* TCG does
not model weak ordering or caches; no litmus test has run. Failure: a missing barrier shows only on a
Cortex core (spinlocks, per-CPU data, DMA buffers shared with a device). Severity high, likelihood
unknown. Precedent: the Linux-kernel memory model work (S17, E2). Next: HW-002, then the device.

## 4. Deliverable B: comparison of techniques

Decisions: **adopt** (do it), **investigate** (prototype and measure first), **defer** (needs the
device or a prerequisite), **reject** (does not fit now). Source IDs are in section 6.

| Technique | Evidence | Reliability | Energy | Performance | Cost | Hardware dependency | Decision and reason |
|---|---|---|---|---|---|---|---|
| Dyntick-idle (NO_HZ_IDLE) | E3 D05 | neutral; timekeeping must not rely on ticks (ours is counter-based) | fewer idle wakeups | small gain on idle paths | medium | none | **Adopt** (F2); direct measured benefit in QEMU as wakeups/s |
| Deadline timers for sleepers | E3 D05, D20 | removes early/late rounding | more precise, can add wakeups | better latency | done | none | **Adopted** (PR #8); tune with slack later |
| Timer tolerance / coalescing | E3 X2 (Apple guidance on tolerances), D21 (Linux timer slack) | none | fewer wakeups | adds bounded latency | low-medium | none | **Investigate** after F2: opt-in tolerance, measure wakeups vs latency |
| cpuidle with PSCI `CPU_SUSPEND` | E3 D01, A01 | deeper states need correct resume | main idle saving | exit latency | medium | firmware must allow states; DT lists them | **Defer** to device (phase E4) |
| cpufreq / DVFS | E3 D02, D04 | misprogramming risks hang or thermal damage | large | large | high | ACPM IPC client on GS101 | **Defer** to V9; fixed frequency until then |
| Energy Aware Scheduling | E3 D03 (read: asymmetric topologies only) | none | claims depend on EM | needs migration | high | asymmetric CPUs (GS101 has them) | **Defer**: threads are pinned, no migration, no energy model |
| Thermal framework | E3 D06 | prevents damage | indirect | throttling | high | TMU via ACPM | **Defer** with V9 |
| Runtime PM of devices | E3 D17 | needs correct resume of each driver | idle savings | resume latency | medium | per device | **Defer** until drivers exist |
| Soft watchdog / hung-task detection | E3 D07, D19 | turns silent hangs into diagnosed stops | none | tiny | low | none | **Adopt** (F4) |
| Hardware watchdog | E3 D07 | resets a wedged phone | none | none | medium | `gs101-wdt` in DT; ABL state unknown | **Investigate** on device |
| Persistent crash log (ramoops/pstore) | E3 D08 | evidence across reset | none | none | medium | reserved RAM that survives warm reset: unknown | **Investigate** on device |
| Panic policy (`panic=` reboot, all CPUs stopped) | E3 D16 | bounded recovery, no reboot loops if limited | halt vs reset trade | none | low | PSCI reset | **Adopt** (F1) |
| Lock-order checking (lockdep-like) | E3 D09 | finds deadlocks before they happen | none | debug only | medium | none | **Investigate**: debug builds, ordering classes |
| Guard pages for kernel stacks | E4 | contains stack overflow | none | page-table cost | medium | none | **Adopt** (F3); precedent not cited |
| KASAN/KFENCE-style sanitizing | E3 D10, D11 | finds use-after-free | none | KASAN heavy | high | KASAN needs compiler support | **Reject** KASAN; **investigate** a cheap heap redzone in debug |
| Miri, Kani, Verus on host crates | E2 S15, S14; tools T1, T2 | finds UB, proves bounded properties | none | none | low-medium | none | **Adopt** Miri; **investigate** Kani/Verus on `mm`, `sched`, `elf` |
| Randomised and model-based testing | E2 (ours: SCH-003) | found no defect so far | none | none | done | none | **Adopted** |
| Concurrency checkers (loom, shuttle) | tools T3, T4 | find interleaving bugs in host abstractions | none | none | medium | pure logic only | **Investigate** for `sched` locking model |
| Whole-kernel formal verification (seL4 style) | E1 S01, S02, S04, S05 | strongest | none | none | very high | architecture: small C kernel, specific configurations | **Reject** for this kernel; borrow ideas below |
| Capability / handle-based access | E1 (seL4), E3 (Zircon F1: handles and rights) | least privilege, clear ownership | none | small | medium | none | **Investigate** for new kernel objects; do not retrofit syscalls |
| Microkernel with user-space drivers | E2 S03, E3 seL4/Zircon | contains driver faults | IPC wakeups | IPC cost | very high | IOMMU per driver | **Defer**: revisit at V8 for one high-risk driver |
| Language-based isolation (Theseus, RedLeaf) | E2 S07, S08 | fault isolation without hardware | n/a | low overhead reported by authors (not re-read) | very high | none | **Reject** now: requires a different kernel design |
| MPU/MMU-protected tasks (Tock) | E2 S09 | small TCB for tiny systems | n/a | low | n/a | MPU | **Reject**: we already have MMU processes |
| Android GKI / vendor module boundary | E3 AN2 | separates SoC code from the core | n/a | n/a | n/a | requires the Linux ABI | **Reject**: solves Linux's problem, not ours |

### What seL4 teaches us, and what it does not

- seL4 is a small kernel whose functional correctness was machine-checked (S01) and later extended
  (S02, S04), with a translation-validation approach for the compiled code (S05). The documentation
  lists the architecture and platform configurations that carry proofs (SEL2, read); AArch64
  configurations appear, **no configuration is for GS101**, and the page does not say which proof
  level each has.
- The proofs cover seL4's own code under stated assumptions (hardware, firmware and boot code, DMA
  and device behaviour are typical items; confirm against the papers). They say nothing about our
  kernel. Rust's guarantees (no data races or use-after-free in safe code) are weaker and
  different: they do not cover `unsafe`, hardware, logic errors, or liveness (S12, S10).
- What transfers without rewriting: small, stateless-looking interfaces; explicit ownership of
  kernel objects; keeping the trusted core small; verifying pure components. What needs a different
  architecture: a proof of the whole kernel, and capability-based isolation of drivers.

## 5. Architecture options against our requirements

Qualitative ratings from the evidence above; "?" means no evidence available for this project.

| Approach | Reliability | Fault containment | Memory safety | Perf. overhead | Energy | Effort | Driver compatibility | Verification effort | GS101 fit |
|---|---|---|---|---|---|---|---|---|---|
| 1 Monolithic with strong internal invariants (today) | good with R1-R4 fixed | process level only | Rust + unsafe audit | lowest | no IPC wakeups | lowest | direct | selective | proven path (Linux, Android) |
| 2 Microkernel + isolated services | strong | strong | same as 1 | IPC cost (S03) | extra wakeups possible | very high | needs new drivers | high | no Pixel evidence |
| 3 Hybrid (one or two isolated drivers) | good | targeted | same | small | small | medium | direct for the rest | selective | plausible at V8 |
| 4 Capability-based resource access | better ownership | by rights | unchanged | small | none | medium | n/a | moderate | fits new objects |
| 5 Verified critical components | strong for those | none by itself | proof-backed | none | none | high | n/a | high | `mm`, `sched`, `elf` candidates |
| 6 Minimal TCB | helps all | helps | helps | none | none | ongoing | n/a | lower | already a goal |
| 7 Selective isolation of high-risk subsystems | good | targeted | same | small | ? | medium | per driver | per driver | camera, GPU, modem excluded already |
| 8 Hardware-assisted protection | depends | possible | possible | low | none | medium | n/a | n/a | S2MPU/SysMMU: unverified; PAN already used |

**Recommendation (smallest change that addresses demonstrated risks).** Keep the monolithic kernel.
First make failures defined (R1-R4, R7-R10), then reduce idle wakeups (R5), then stage selective
verification (R14) and handle-style ownership for *new* kernel objects. Reconsider isolating a driver
only when the first driver with a demonstrated fault history is written. No evidence here supports a
rewrite.

## 6. Source register

Levels: **link**, **meta**, **read** as defined above. IDs are used throughout both documents.

### Peer-reviewed research
| ID | Reference | Level | Used for |
|---|---|---|---|
| S01 | G. Klein et al., "seL4: Formal Verification of an OS Kernel", SOSP 2009, doi 10.1145/1629575.1629596 | meta | E1 functional-correctness proof; assumptions to be read in the paper |
| S02 | G. Klein et al., "Comprehensive formal verification of an OS microkernel", ACM TOCS 2014, doi 10.1145/2560537 | meta | extended verification |
| S03 | K. Elphinstone, G. Heiser, "From L3 to seL4: what have we learnt in 20 years of L4 microkernels?", SOSP 2013, doi 10.1145/2517349.2522720 | meta | microkernel cost and design lessons |
| S04 | T. Murray et al., "seL4: From General Purpose to a Proof of Information Flow Enforcement", IEEE S&P 2013, doi 10.1109/SP.2013.35 | meta | security properties |
| S05 | T. Sewell et al., "Translation validation for a verified OS kernel", PLDI 2013, doi 10.1145/2491956.2462183 | meta | compiler/binary assurance |
| S06 | L. Nelson et al., "Hyperkernel: Push-Button Verification of an OS Kernel", SOSP 2017, doi 10.1145/3132747.3132748 | meta | automated verification of a kernel interface |
| S07 | K. Boos et al., "Theseus: an Experiment in Operating System Structure and State Management", OSDI 2020, https://www.usenix.org/conference/osdi20/presentation/boos | link | language-based OS structure |
| S08 | V. Narayanan et al., "RedLeaf: Isolation and Communication in a Safe Operating System", OSDI 2020, https://www.usenix.org/conference/osdi20/presentation/narayanan-vikram | link (title read) | isolation in safe Rust |
| S09 | A. Levy et al., "Multiprogramming a 64kB Computer Safely and Efficiently", SOSP 2017, doi 10.1145/3132747.3132786 | meta | Tock |
| S10 | B. Qin et al., "Understanding memory and thread safety practices and issues in real-world Rust programs", PLDI 2020, doi 10.1145/3385412.3386036 | meta | where Rust programs still have bugs |
| S11 | V. Astrauskas et al., "How do programmers use unsafe Rust?", OOPSLA 2020, doi 10.1145/3428204 | meta | how unsafe is used |
| S12 | R. Jung et al., "RustBelt: securing the foundations of the Rust programming language", POPL 2018, doi 10.1145/3158154 | meta | formal basis of Rust's safe subset |
| S13 | A. Evans et al., "Is Rust used safely by software developers?", ICSE 2020, doi 10.1145/3377811.3380413 | meta | unsafe usage study |
| S14 | A. Lattuada et al., "Verus: A Practical Foundation for Systems Verification", SOSP 2024, doi 10.1145/3694715.3695952 | meta | verification of Rust systems code |
| S15 | M. VanHattum et al., "Verifying dynamic trait objects in Rust", ICSE-SEIP 2022, doi 10.1145/3510457.3513031 | meta | Kani applied to Rust |
| S16 | H. Li et al., "An Empirical Study of Rust-for-Linux: The Success, Dissatisfaction, and Compromise", USENIX ATC 2024, https://www.usenix.org/conference/atc24/presentation/li-hongyu | link (title read) | Rust in a production kernel |
| S17 | J. Alglave et al., "Frightening Small Children and Disconcerting Grown-ups: Concurrency in the Linux Kernel", ASPLOS 2018, doi 10.1145/3173162.3177156 | meta | memory ordering in a kernel |
| S18 | L. Barroso, U. Hoelzle, "The Case for Energy-Proportional Computing", IEEE Computer 2007, doi 10.1109/MC.2007.443 | meta | energy proportionality |
| S19 | A. Carroll, G. Heiser, "An Analysis of Power Consumption in a Smartphone", USENIX ATC 2010, https://www.usenix.org/conference/usenix-atc-10/analysis-power-consumption-smartphone | link (title read) | where phone energy goes |
| S20 | A. Pathak et al., "Where is the energy spent inside my app?", EuroSys 2012, doi 10.1145/2168836.2168841 | meta | energy attribution method |
| S21 | T. Mytkowicz et al., "Producing wrong data without doing anything obviously wrong!", ASPLOS 2009, doi 10.1145/1508244.1508275 | meta | measurement bias |

### Official documentation and source
| ID | Source | Level |
|---|---|---|
| D01 | Linux, CPU idle time management, https://docs.kernel.org/admin-guide/pm/cpuidle.html | read (governor chooses an idle state) |
| D02 | Linux, CPU performance scaling, https://docs.kernel.org/admin-guide/pm/cpufreq.html | link |
| D03 | Linux, Energy Aware Scheduling, https://docs.kernel.org/scheduler/sched-energy.html | read (asymmetric topologies only) |
| D04 | Linux, Energy Model, https://docs.kernel.org/power/energy-model.html | link |
| D05 | Linux, NO_HZ, https://docs.kernel.org/timers/no_hz.html | read (dyntick-idle; NO_HZ_IDLE is the common default) |
| D06 | Linux, Thermal, https://docs.kernel.org/driver-api/thermal/index.html | link |
| D07 | Linux, Watchdog support, https://docs.kernel.org/watchdog/index.html | link |
| D08 | Linux, Ramoops oops/panic logger, https://docs.kernel.org/admin-guide/ramoops.html | link |
| D09 | Linux, lockdep design, https://docs.kernel.org/locking/lockdep-design.html | link |
| D10 | Linux, KASAN, https://docs.kernel.org/dev-tools/kasan.html | read (HW tag-based mode, arm64) |
| D11 | Linux, KFENCE, https://docs.kernel.org/dev-tools/kfence.html | link |
| D12 | Linux, kmemleak, https://docs.kernel.org/dev-tools/kmemleak.html | link |
| D13 | Linux, Booting AArch64 Linux, https://docs.kernel.org/arch/arm64/booting.html | link |
| D14 | Linux, Rust, https://docs.kernel.org/rust/index.html | link |
| D15 | Linux, memory barriers, https://docs.kernel.org/core-api/wrappers/memory-barriers.html | link |
| D16 | Linux, kernel parameters (`panic=`, hung-task panic count), https://docs.kernel.org/admin-guide/kernel-parameters.html | read |
| D17 | Linux, runtime PM, https://docs.kernel.org/power/runtime_pm.html | link |
| D18 | Linux, system sleep states, https://docs.kernel.org/admin-guide/pm/sleep-states.html | link |
| D20 | Linux, high-resolution timers, https://docs.kernel.org/timers/hrtimers.html | link |
| D21 | prctl(2) (`PR_SET_TIMERSLACK`), https://man7.org/linux/man-pages/man2/prctl.2.html | read (name present) |
| D22 | Linux, KCSAN, https://docs.kernel.org/dev-tools/kcsan.html | link |
| D19 | Linux, sysctl kernel (`hung_task_timeout_secs`), https://docs.kernel.org/admin-guide/sysctl/kernel.html | read (parameter names present) |
| A01 | Arm, Power State Coordination Interface (DEN0022), https://developer.arm.com/documentation/den0022/latest | link |
| A02 | Arm, System Control and Management Interface (DEN0056), https://developer.arm.com/documentation/den0056/latest | link |
| A03 | Arm, Cortex-A55 TRM, https://developer.arm.com/documentation/100442/latest | link |
| A04 | Arm, Cortex-A76 TRM, https://developer.arm.com/documentation/100798/latest | link |
| A05 | Arm, GIC Architecture Specification (IHI0069), https://developer.arm.com/documentation/ihi0069/latest | link |
| A06 | Arm Architecture Reference Manual (DDI 0487), https://developer.arm.com/documentation/ddi0487/latest | link |
| AN1 | Android, Kernel overview, https://source.android.com/docs/core/architecture/kernel | link |
| AN2 | Android, Generic Kernel Image, https://source.android.com/docs/core/architecture/kernel/generic-kernel-image | link |
| AN3 | Android, Power profiles, https://source.android.com/docs/core/power | link |
| AN4 | Perfetto, power data sources (battery counters, ODPM), https://perfetto.dev/docs/data-sources/battery-counters | read (ODPM depends on the manufacturer) |
| AN5 | Android Studio, Power Profiler, https://developer.android.com/studio/profile/power-profiler | link |
| F1 | Fuchsia, Zircon concepts (kernel objects, handles, rights, signals, syscalls), https://fuchsia.dev/fuchsia-src/concepts/kernel | read (navigation lists handles and rights) |
| F2 | Zircon kernel source, https://fuchsia.googlesource.com/fuchsia/+/refs/heads/main/zircon/kernel | link (tree listed) |
| X1 | Apple XNU source, https://github.com/apple-oss-distributions/xnu | link (code not read) |
| X2 | Apple, Energy Efficiency Guide, "Minimize Timer Use", https://developer.apple.com/library/archive/documentation/Performance/Conceptual/EnergyGuide-iOS/MinimizeTimerUse.html | read (wake from idle costs energy; set timer tolerances) |
| SEL1 | seL4, https://sel4.systems/ | link |
| SEL2 | seL4 docs, Verified Configurations, https://docs.sel4.systems/projects/sel4/verified-configurations.html | read (AArch64 configurations listed; no GS101) |
| RS1 | Rustonomicon, https://doc.rust-lang.org/nomicon/ | link |
| RS2 | Unsafe Code Guidelines, https://rust-lang.github.io/unsafe-code-guidelines/ | link |
| Q1 | QEMU TCG plugins, https://www.qemu.org/docs/master/devel/tcg-plugins.html | link (instruction plugins mentioned) |
| Q2 | QEMU record/replay and icount, https://www.qemu.org/docs/master/system/replay.html | link (icount mentioned) |

### Tools (repository pages)
T1 Miri https://github.com/rust-lang/miri, T2 Kani https://github.com/model-checking/kani, T3 loom
https://github.com/tokio-rs/loom, T4 shuttle https://github.com/awslabs/shuttle, T5 cargo-geiger
https://github.com/geiger-rs/cargo-geiger, T6 cargo-fuzz https://github.com/rust-fuzz/cargo-fuzz, T7
proptest https://github.com/proptest-rs/proptest, T8 syzkaller https://github.com/google/syzkaller:
all **link** only.

### Not verified, deliberately left out
The OSDI 1994 paper on scheduling for reduced CPU energy (its USENIX URL returned 404); the Linux
Symposium 2007 tickless paper (the PDF resolved but no title could be read); any statement about
what XNU's timer code does (the repository exists; its code was not read); any Pixel 6 Pro power-rail
capability; any number from a paper.
