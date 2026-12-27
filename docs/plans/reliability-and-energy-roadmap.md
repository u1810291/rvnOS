# Reliability and energy roadmap (phase 1: proposals only)

Companion to `../research/reliability-and-energy-analysis.md` (evidence classes E1-E5, source IDs, risk IDs R1-R15).
Status (2026-12-26): **nothing here has been implemented or run.** Every test below is a proposal;
no result is reported. Scenario IDs that already exist in `../testing/test-plan.md` keep their IDs.

Constraint stated by the project owner: the phone's hardware cannot be modified (software-only
investigation). This limits what can be *measured* on the device, and the
energy plan says so where it matters.

## 1. Deliverable C: energy-efficiency roadmap

Benefits are qualitative; no energy figure for our kernel exists, and none is promised. QEMU can
measure **proxies** (wakeups, instruction counts, idle residency); it cannot measure joules or
battery drain (QEMU timing is wall-clock or instruction-count based, not a power model).

| Phase | Where | Prerequisite | Mechanism | Evidence | Hardware / firmware dependency |
|---|---|---|---|---|---|
| E0 baseline proxies | QEMU | PR #8 merged (counter-deadline sleeps) | Count timer interrupts per second on an idle CPU, instructions per operation (TCG instruction plugin), time in WFI | Q1, Q2 (E3 tooling); S21 (why controls matter) | none |
| E1 tickless idle | QEMU | E0 | Idle CPUs arm the timer for the earliest sleeper only (no periodic tick while idle); tick resumes when a thread runs | D05 (E3: Linux dyntick-idle); Apple guidance that every wakeup costs energy (X2, E3) | none |
| E2 timer tolerance | QEMU | E1 | Optional slack per sleep so near deadlines share one wakeup | D21, X2 (E3 guidance only) | none |
| E3 stock reference | phone, stock Android | none; read-only | Record idle and fixed-load power of the **stock** system with Android's own telemetry, as the comparison floor | AN3, AN4, AN5 (E3) | availability of rail counters on this phone: **unknown** |
| E4 deeper idle | phone | V3 booted, E1, PSCI conduit known | `CPU_SUSPEND` to the idle states the DT describes, chosen from the known next deadline and each state's exit latency and minimum residency | D01, A01 (E3) | firmware must accept the states for a RAM-booted kernel: **unverified** |
| E5 frequency control | phone | V9 (ACPM client), license decision R9 | Start at a fixed operating point; later step it by measured load, with temperature read-back | D02, D04 (E3); ACPM per project notes | ACPM IPC protocol; no register or voltage procedure is assumed here |
| E6 thermal | phone | E5 | Read temperature through ACPM; cap the operating point before limits | D06 (E3) | ACPM / TMU access: unverified |
| E7 memory and cache | QEMU then phone | PMU access verified | Reduce memory traffic in hot paths using cycle and cache-refill counters; correct cache maintenance for DMA buffers | A03, A04 (PMU), A06 (E3) | PMU events are mostly not modelled in TCG |

| Phase | Expected benefit | Potential regressions | Measurement | Acceptance | Rollback |
|---|---|---|---|---|---|
| E0 | none (it measures) | none | ENR-001, ENR-002 | counts reproducible within run-to-run spread over 10 boots | n/a |
| E1 | fewer idle wakeups; lower idle energy *expected*, unproven | missed wakeups; late sleepers; broken accounting | ENR-001; `TMR-001` strict row; `sched-*` rows | every wakeup is explained by an armed deadline, an IPI or a device interrupt; TMR-001 strict still passes | boot argument `tick=periodic` restores the old behaviour |
| E2 | fewer wakeups when many sleepers | added latency up to the slack | ENR-003 | observed latency never exceeds the requested slack; wakeups drop as slack grows | slack defaults to zero |
| E3 | reference only | none | ENR-004 | 10 or more runs per state; median and spread reported | n/a |
| E4 | lower idle power *if* deeper states are usable | resume bugs, lost interrupts, longer wake latency | ENR-006, ENR-005 | N suspend/resume cycles with no lost interrupt and a correct timer after resume; latency within each state's documented exit latency | policy falls back to WFI |
| E5 | energy per task can fall or rise; unknown until measured | thermal runaway if mis-set; hangs on bad transitions | ENR-007, ENR-005 | read-back equals request; temperature never exceeds a limit set from the platform's own thresholds | fixed operating point |
| E6 | sustained performance without throttling surprises | oscillation | ENR-007 | no throttling oscillation over the run; temperature bounded | policy off |
| E7 | less memory traffic per task | wrong cache maintenance corrupts DMA | ENR-002 (proxy), device PMU runs | PMU-count change explained and repeatable | revert the change |

### Energy measurement methodology

| Quantity | In QEMU (proxy, not energy) | On the Pixel 6 Pro | Limits |
|---|---|---|---|
| Idle power | idle wakeups per second per CPU, share of time in WFI | stock Android: batterystats or power-rail counters if present; our kernel: no direct reading without a driver for the fuel gauge or rails (a V5+ task) | rail counters' presence on this phone is unknown (AN4 says it depends on the manufacturer) |
| Energy per operation | instructions per operation (TCG plugin), cycles proxy | Run a long loop of N operations; energy = (average power over the loop minus idle power) times duration, divided by N | needs a power source reading precise enough for the loop length; USB-C input power while charging is coarse and mixes battery state |
| Boot energy | instructions to first user program | same loop idea over boots, requires a power reading | UART and display state must be held constant |
| Sleep-state energy and wakeup cost | wakeups and instructions per wakeup | difference between active and suspended draw over minutes; wakeup energy from many cycles | firmware-dependent |
| Performance per watt, energy-delay | combine instruction counts and time (proxy) | time and energy per fixed task | thermal state changes the result |
| Thermal behaviour | none | temperature readings during a fixed sustained load | needs TMU access (E6) |

Rules for every energy experiment (from the measurement-bias literature, S21, and Android's own
guidance on power tracing, AN4, AN5):
1. Fix and record the state: airplane mode, brightness, battery state of charge window, ambient
   temperature, starting thermal state, build hash, kernel arguments.
2. At least 10 runs per condition, interleaved with the comparison condition; report median and a
   spread (interquartile range or a bootstrap interval), never a single run.
3. Subtract an idle baseline measured in the same session.
4. Label every figure "proxy" (QEMU) or "measured" (device) and state the instrument.
5. A faster run is not automatically cheaper: report energy and time together.

On the phone with no hardware access, the credible evidence available is: (a) stock-system
telemetry as a reference, (b) software counters from our own kernel once a fuel-gauge or power-rail
driver exists, (c) long-duration battery-charge deltas, which are coarse. A precise energy figure
for our kernel would need an external instrument at the battery, which the project excludes. This
limit stays visible in any energy claim.

## 2. Deliverable D: reliability and fault-handling roadmap

### Error classification and propagation (R8, R9)

Three classes, each tied to existing code:

| Class | Rule | Examples in the source today |
|---|---|---|
| Recoverable | Returned to the caller as a typed error; the caller decides | user-pointer faults in `copy_from_user` (EFAULT), `fb_map` busy (EBUSY), `process::spawn` failure (currently a string) |
| Contained | One object is dropped, the rest continue | a user fault kills one process (`process.rs::user_fault`); a device probe failure leaves the device unbound (`devgraph`, boot argument `devgraph.fail=`) |
| Fatal | Invariant violated or the kernel's own fault: stop, report, never continue | invalid heap free (`mm.rs::dealloc` panics), unhandled kernel exception, a lock that cannot be taken |

Proposed rules (E4): library crates keep their typed enums; the kernel boundary gets one enum per
subsystem (process, display, memory plan, PCI) replacing `&'static str`; conversions are explicit so
a recoverable error cannot silently become fatal. Syscalls map errors to the existing errno set.
Initialisation that fails halfway must release what it took (a test per step: REL-006). No universal
error trait is proposed: the control flow differs between boot, interrupt and syscall contexts.

### Panic and fatal-fault policy (R1, R2)

1. First panicking CPU wins; others arriving later halt silently.
2. It stops the other CPUs with an IPI and waits for acknowledgements for a bounded time derived from
   the tick period.
3. It prints one bounded dump: CPU, thread, trap frame (all registers), ESR/FAR/ELR/SPSR, scheduler
   state of at most a fixed number of threads, the last events of each CPU's ring, the build hash.
4. Final action by policy: `halt` (default while a UART is attached), `poweroff` (tests), `reset`
   through PSCI `SYSTEM_RESET`. A reset policy must bound reboot loops; whether a counter can survive a
   reset is unknown (section 5), so automatic reset stays off until it is.
Never continue after a fatal fault. Evidence: Linux `panic=` (D16, E3), ramoops (D08, E3).

### Invariants and cleanup

- Reuse the scheduler invariant checker (`crates/sched/src/model_tests.rs`) as a debug-build runtime
  check behind a cargo feature, so QEMU soak runs check every state change.
- Add the equivalent for the frame allocator (free plus used equals total) and the process table
  (every thread belongs to a live process, ASIDs unique).
- Every `OwnedFrames`-style owner already frees on drop; add a leak check at the end of each soak.

### Watchdog and hung-task detection (R4)

- Soft: each CPU's tick advances a heartbeat; a peer CPU (or the tick handler for the single-CPU
  case) panics, using the policy above, if a heartbeat stops advancing for longer than a threshold.
  A runnable thread unscheduled for longer than a second threshold is reported (starvation).
  Thresholds come from the measured maximum interrupts-masked interval (TMR-002) times a stated margin,
  not from a guess.
- Hard: the `google,gs101-wdt` nodes in the fixture suggest a hardware watchdog; whether the
  bootloader leaves one running or accepts our programming is unknown. Investigate on the device
  after V3. Evidence: Linux watchdog framework (D07, E3).

### Diagnostics without worsening timing (R13)

- Per-CPU fixed-size ring buffer in `.bss`: each event is a few words (counter, CPU, event id, two
  arguments), written with relaxed atomics, no formatting, no locks, no allocation. It is formatted
  only at panic or on demand. Overflow overwrites the oldest entry.
- Measure the per-event cost (REL-007) before enabling it by default; compile it out of release
  builds if the measured cost is not acceptable.
- Reset reason and persistence: only if the platform exposes a register and memory that survives a
  warm reset (unknown). Precedent: ramoops (D08).

### Fault injection

Existing: `devgraph.fail=` (device probe failure). Proposed: an allocation-failure counter (fail the
N-th allocation), a lost-wake-up mutation switch in debug builds, an IRQ-storm generator in QEMU, a
forced-hang switch for the watchdog test.

## 3. Deliverable E: test plan

All tests are proposals. "Env." = QEMU TCG, QEMU deterministic (`-icount`), HVF (this Mac), or phone.
Where a test already exists in `../testing/test-plan.md` the full procedure is there.

| ID | What it establishes | Procedure (summary) | Pass/fail criterion | Env. | Evidence |
|---|---|---|---|---|---|
| ENR-001 idle wakeups | unexplained wakeups on an idle system | boot, idle 10 s with no sleepers; count timer and other interrupts per CPU, and classify each (armed deadline, IPI, device) | every interrupt is classified; zero unexplained; report the baseline count | QEMU icount, TCG | D05, X2 |
| ENR-002 instructions per operation | cost of syscall, switch, wakeup in instructions | QEMU TCG instruction plugin around the PRF-001 loops | counts stable across 10 boots; regressions flagged by comparing with the baseline's own spread | QEMU TCG | Q1 |
| ENR-003 slack trade-off | wakeups saved versus added latency | N sleepers with random deadlines and slack s; count wakeups, record latency | latency is never above s; wakeups fall monotonically with s | QEMU icount | D21, X2 |
| ENR-004 stock reference | the floor to compare against | idle and fixed-load runs of stock Android, 10 or more runs, controlled state | median and spread reported; instrument named | phone (stock) | AN3-AN5 |
| ENR-005 idle power, our kernel | our kernel versus stock, same state | after V3: idle in WFI vs stock; after E4: idle in suspend | reported with spread; labelled with the instrument and its limits | phone | S19 as method precedent |
| ENR-006 suspend/resume loop | deeper idle is correct | 1,000 `CPU_SUSPEND` cycles with timer wake and IPI wake | zero lost interrupts; timer correct after each resume | phone | A01, D01 |
| ENR-007 sustained load | thermal and frequency behaviour | fixed workload for a long period, temperature and operating point logged | no unbounded temperature rise; no oscillation | phone | D06 |
| REL-001 panic policy | the fatal-fault policy works | five injected faults: kernel data abort, instruction abort, panic on a secondary CPU, panic with IRQs masked, panic in the tick handler | all CPUs acknowledge stop; every dump field present; one panic only | QEMU `-smp 4` | D16 |
| REL-002 watchdog | hangs are detected | spin with IRQs masked on one CPU; take two locks in opposite order on two CPUs; plus a 1-hour loaded run for false positives | detection within the threshold; zero false positives | QEMU `-smp 4` | D07, D19 |
| REL-003 allocation failure | no corruption or hang when memory runs out | fail the N-th allocation for every N reached in a fixed workload | each run ends with a typed error to the caller or a fail-stop with a message; the heap invariants hold afterwards | QEMU | RS1 (default handling to be confirmed by this test) |
| REL-004 stack overflow | stack overflow faults | recurse in a user process and in a kernel thread | fault at the guard; classified; neighbours intact | QEMU | proposal E4 |
| REL-005 lock order | deadlock risk is found without a hang | debug-build checker; opposite-order acquisition on two CPUs | the checker reports the cycle | QEMU `-smp 4` | D09 |
| REL-006 init rollback | partial initialisation releases resources | fail each probe step in turn (`devgraph.fail=` generalised) | all resources of the failed device released; other devices bound | QEMU | existing mechanism |
| REL-007 ring cost and integrity | diagnostics do not perturb timing | counter reads around event writes; panic with the ring full | per-event cost reported; the dump shows the last events in order | QEMU icount | proposal E4 |
| REL-008 soak | no leaks, no drift | 1 hour mixed workload with printed seeds; checkpoints of frames, heap, threads, ASIDs | slopes of all resource counts are zero within one allocation unit; zero unexplained failures | QEMU | S21 for method |
| SYS-001, SCH-003, FUZ-001, SCH-001 | done (PR #8) | see `../testing/verification-record.md` | | | |
| MEM-001, MEM-002, MEM-003, SCH-002, EXC-001, EXC-002, TMR-002, HW-001, HW-002, PRF-001 | proposed in `../testing/test-plan.md`, not run | | | | |

## 4. Deliverable F: the first five engineering tasks

Chosen by risk reduced per effort and by dependencies: each is possible in QEMU today and several
make later work measurable.

### F1. Fatal-fault policy, full dump and event ring (R1, R2, R13)
1. **Why:** the panic path loses evidence and leaves other CPUs running; every later failure on the phone
   depends on a readable UART dump.
2. **Uncertainty addressed:** what a fatal fault leaves behind. **Evidence:** D16, D08 (E3); proposal E4.
3. **Files:** `kernel/src/main.rs` (`panic`), `kernel/src/power.rs` (`panic_action`),
   `crates/kcore/src/exception.rs` (the unhandled-exception message), `kernel/src/smp.rs` and
   `interrupts.rs` (a stop IPI), `kernel/src/console.rs`, a new `kernel/src/trace.rs`; a build hash
   from `kernel/build.rs`.
4. **Proposal:** section 2 policy and ring.
5. **Tests:** before: capture the current dump of EXC-002's five cases (shows what is missing). After:
   REL-001, REL-007, existing `crashtest` row.
6. **Acceptance:** all online CPUs stopped before the last dump line; every field in the list present in
   all five cases; no second panic; the ring's measured per-event cost recorded.
7. **Risks and rollback:** a stop IPI can hang if a CPU has interrupts masked (bounded wait, then
   continue the dump); boot argument `panic=legacy` restores the old message.

### F2. Tickless idle (R5)
1. **Why:** idle CPUs take 100 interrupts per second for nothing; deadline sleeps now make it safe.
2. **Addresses:** the unmeasured idle wakeup cost. **Evidence:** D05, X2 (E3); the energy effect on this
   phone is E5 until measured.
3. **Files:** `kernel/src/tick.rs` (`on_tick`, `arm_wake`, `State`), `kernel/src/sched.rs`
   (`idle_main`, `on_timer`, `next_wake`), `crates/sched/src/lib.rs` (`next_wake`).
4. **Proposal:** when the idle thread runs and nothing is runnable, program the compare register for
   the next sleeper (or leave it unarmed); resume periodic ticks when a thread runs. Accounting uses
   the counter already.
5. **Tests:** before: ENR-001 (expected about 100 per second per CPU from `HZ`; to be confirmed).
   After: ENR-001, TMR-001 strict row, `sched-*` and `timer-irq` rows, SCH-003 with a new tick-skipping
   operation, PRF-001 for the benchmark rows.
6. **Acceptance:** zero unexplained wakeups; the strict sleep sweep unchanged; no fairness or
   preemption row regresses; null-syscall and switch medians within their run-to-run spread.
7. **Risks and rollback:** a missed wake-up when the next deadline changes while idle (covered by the
   model test and TMR-001); `tick=periodic` boot argument.

### F3. Guard pages under kernel stacks (R3)
1. **Why:** a stack overflow today corrupts a neighbour silently; this is the cheapest hard containment
   of a memory-safety failure.
2. **Addresses:** no detection of kernel stack overflow. **Evidence:** E4 (standard technique; precedent
   not cited because it was not confirmed in this session).
3. **Files:** `crates/kcore/src/thread.rs` (`create`, `_stack`), `kernel/src/sched.rs` (`STACK_PAGES`),
   `crates/kcore/src/mm.rs` and `crates/mm/src/paging.rs` (page-granular unmap, or a stack region in
   the high half created for K9.3).
4. **Proposal:** map each stack with an unmapped page below it; report an overflow fault with its
   class. First step: check whether the page tables can unmap one page of the linear map without
   splitting blocks; if not, place stacks in a separate virtual range.
5. **Tests:** before: a kernel thread recursing to the limit corrupts a canary page placed below
   (demonstrates R3). After: REL-004 and a 1,000-thread create/exit leak check.
6. **Acceptance:** the overflow produces a fault in the guard with a classified report; neighbour
   frames unchanged; frames return to baseline.
7. **Risks and rollback:** extra page-table memory and TLB entries per thread (measure with PRF-001); a
   feature flag keeps contiguous stacks.

### F4. Soft watchdog and hung-task detection (R4, R7)
1. **Why:** without it a deadlock is silent; with F1 it becomes a diagnosed stop.
2. **Addresses:** hangs. **Evidence:** D07, D19 (E3).
3. **Files:** `kernel/src/tick.rs` (heartbeat in `on_tick`), a new `kernel/src/watchdog.rs`,
   `crates/kcore/src/sync.rs` (optionally a bounded spin in `SpinLock` for debug builds), the F1 panic path.
4. **Proposal:** section 2 soft watchdog with thresholds derived from the measured masked-interval
   maximum (TMR-002).
5. **Tests:** REL-002 (induced hangs, plus a 1-hour false-positive soak), REL-005.
6. **Acceptance:** both induced hangs detected within the threshold with a full dump; zero false
   positives in the soak.
7. **Risks and rollback:** a false positive during legitimate long masked sections: thresholds are
   set from measurement; boot argument `watchdog=off`.

### F5. Overflow checks and allocation-failure policy (R9, R10)
1. **Why:** two silent failure modes become defined ones; both are cheap to explore.
2. **Addresses:** wrapping arithmetic in release builds; an unknown reaction to heap exhaustion.
   **Evidence:** Rust's overflow semantics (RS1, RS2), E4; the heap-failure default is unverified
   and is the first thing REL-003 settles.
3. **Files:** `Cargo.toml` and `user/Cargo.toml` (`[profile.release]`), `crates/kcore/src/mm.rs`
   (`KernelAllocator`), `kernel/src/process.rs` (syscall allocations, `read_input`), `kernel/src/sched.rs`.
4. **Proposal:** measure `overflow-checks = true` for the kernel and user profiles; add an allocation
   failure injection switch (debug feature); make syscall-path allocations fallible with ENOMEM.
5. **Tests:** before: PRF-001 baseline and one REL-003 run to see what happens today. After: REL-003 for
   every allocation index, SYS-001 and FUZ-001 with checks on in release, PRF-001 again.
6. **Acceptance:** every injected failure ends in a typed error or a fail-stop with a message, with
   heap invariants intact; the cost of overflow checks is reported, and they are enabled by default
   only if the measured change is within the agreed budget (set after the baseline exists).
7. **Risks and rollback:** a panic where wrapping was intended (audit each hit and use `wrapping_*`
   explicitly); profile setting reverts in one line.

Typed kernel errors (R8) follow as task 6, after F1 gives them a place to be reported.

## 5. Acceptance criteria (measurable)

Numeric thresholds are left open where the baseline does not exist yet; each says what sets it.

1. Every defined invalid syscall input produces a documented result: already shown (SYS-001); the
   sweep stays in the suite.
2. Every injected fatal fault produces a dump containing the listed fields and stops all CPUs (REL-001).
3. Every injected allocation failure ends in a typed error or a diagnosed stop, and heap invariants hold
   (REL-003).
4. Timer behaviour: sleeps never shorter than requested and within a latency bound taken from the
   measured wake latency (TMR-001, TMR-002); no unexplained wakeups at idle (ENR-001).
5. Recoverable subsystem failures leave unrelated state intact (REL-006).
6. Resource counts show zero slope in the 1-hour soak (REL-008).
7. No benchmark regression beyond the baseline's own run-to-run spread under the controlled
   configuration (PRF-001); the budget for added safety checks is stated before they are enabled.
8. Energy: any claim names its instrument and spread; QEMU numbers are called proxies.

## 6. Performance and Linux comparison policy

- A kernel that does less work finishing sooner is not evidence of superiority. Comparisons are
  limited to scenarios whose semantics match (SYS compute rows, sleep contract) and say so.
- Every optimisation states its bottleneck, mechanism, evidence class, expected overhead, a controlled
  experiment and a rollback; safety checks (overflow checks, guard pages, watchdog) are accepted at a
  cost budget, not removed for a score.
- Ratios above or below 1.0 are reported with spread from at least 10 boots (S21), and with the
  environment (TCG, icount, HVF, phone).

## 7. Unknowns and what resolves them

| Unknown | Resolved by |
|---|---|
| Default handling of allocation failure in this build | REL-003 (first run) |
| Idle wakeups per second today | ENR-001 |
| Whether stacks can be guarded without splitting block mappings | reading `crates/mm/src/paging.rs` and `kcore/src/mm.rs` mapping code, then a small experiment |
| Maximum interrupts-masked interval | TMR-002 |
| Whether the bootloader leaves a watchdog running; whether memory survives a warm reset; which reset-reason register exists | V3 device experiments (read-only) |
| Whether firmware accepts `CPU_SUSPEND` states for a RAM-booted kernel | E4 on the device |
| Whether this phone exposes power-rail counters | ENR-004 on stock Android |
| ACPM protocol and licence implications for a client | V9 and decision R9 |
| What the cited papers assume and prove | reading them before any claim that depends on a theorem or a number |
