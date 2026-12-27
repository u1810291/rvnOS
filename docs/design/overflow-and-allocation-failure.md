# Overflow checks and allocation-failure policy (F5)

Roadmap item F5 of `../plans/reliability-and-energy-roadmap.md`, risks R9 and R10 of `../research/reliability-and-energy-analysis.md`, test REL-003.
Two silent or undefined failure modes become defined ones.

## 1. Integer overflow (R10)

Release builds wrapped on overflow, so an arithmetic bug on the phone produced a wrong value that
host tests (debug, checks on) could not see. `[profile.release]` in `Cargo.toml` now has
`overflow-checks = true`: an overflow in kernel code panics with the F1 report.

**Not enabled for user programs** (`user/Cargo.toml` is unchanged). The measurement below shows why.

### Cost

QEMU TCG, `-smp 4`, release build, `bench`, 5 interleaved runs per pair, medians (ns per iteration).
`spread` is the min to max over the 5 runs.

| Benchmark | off | kernel + user on | kernel only on |
|---|---|---|---|
| `compute_mem` (user code) | 138990 | 173250 (**+24.6 %**, spreads 138195-140415 vs 171850-179150, no overlap) | 141305 (+0.6 %, overlap) |
| `compute_int` (user code) | 2.9 | 2.9 (+1.0 %) | 2.9 (-1.3 %) |
| `compute_fp` (user code) | 894707 | 883283 (-1.3 %) | 880973 (-0.9 %) |
| `syscall_null` | 1710 | 1416 (-17.2 %, overlap) | 1459 (-16.8 %, overlap) |
| `yield_switch` | 18444 | 17477 (-5.2 %, overlap) | 17567 (-4.7 %, overlap) |
| `sleep_10ms` | 10280800 | 10305402 (+0.2 %) | 10784602 (+0.6 %) |
| `boot_to_ready` | 27932000 | 29001000 (+3.8 %, overlap) | 29218000 (+3.6 %, overlap) |
| `boot_to_first_user` | 31457000 | 32802000 (+4.3 %, overlap) | 33040000 (+4.0 %, overlap) |
| Image size | 470008 B | 498680 B | 498680 B (+28672 B, +6.1 %) |

The two "on" columns come from two different sets of runs, each against its own "off" runs, so the
"off" column shown is the first set's. The faster `syscall_null` and `yield_switch` are inside the
run-to-run spread and are noise or code layout, not a speed-up this change claims.

**Budget.** The roadmap sets the budget after the baseline exists. Chosen here, after the first
result was seen, and open to change: a benchmark fails the budget if its median is more than 5 %
slower **and** the spreads of the two configurations do not overlap. Under that rule the kernel
profile passes everything; the user profile fails on `compute_mem`. So the kernel profile is on by
default and the user profile stays off. Turning the user profile on is one line in
`user/Cargo.toml`.

### Audit

Overflow checks panic where code relied on wrapping. With the kernel profile on, the full
`scripts/test-qemu.sh` suite (which includes SYS-001, FUZ-001, SCH-001, SCH-003 and the selftests)
found **no hit**. That is evidence for the paths the suite reaches, not a proof for the rest. Wrapping
that is intended already uses `wrapping_*` explicitly (for example the heap self-test).

### Verification that the setting is live

`crashtest=overflow` adds `u64::MAX + 1` through `black_box`; the release kernel must stop with
`attempt to add with overflow` and the full report. The suite row `fatal-fault overflow` checks this.

## 2. Allocation failure (R9)

### What happens today (measured before any change)

A test hook, `kcore::mm::inject_arm(n)`, makes the Nth heap allocation of the arming CPU return null.
`crashtest=allocfail allocfail=<N>` arms it around one process start-up (load an ELF, create the
address space and thread, run to exit). That workload makes 19 to 22 heap allocations: 19 or 20
when this was written, 20 to 22 across boots once F2 to F4 were merged. The suite therefore takes N from
a counting run and sweeps 1 to count+1; a run that finishes cleanly is accepted only if its own report
says it made fewer than N allocations (so the failure could not have been injected). A hook that never
fires reports at least N allocations and is still rejected. Failing each of 1..19 in turn on the unmodified policy:

* all 19 ended in one `KERNEL PANIC` report with `memory allocation of N bytes failed` (raised from
  `library/alloc/src/alloc.rs`, Rust's default handler on this target, which calls our panic handler),
  then power-off. No hang, no second panic.

So the default for a failed kernel allocation is a fail-stop with a message, through the F1 path. The
repository defines no `alloc_error_handler` and none is needed for that.

### Policy

| Where the allocation happens | Result |
|---|---|
| Inside the kernel (process and thread creation, device probe, page-table growth through the heap) | **Fail-stop** with the F1 report and `memory allocation of N bytes failed`. Not made recoverable: the collections used (`BTreeMap`, `Vec` growth, `Box`) cannot report failure on stable Rust, and a half-built process or device is harder to unwind than to stop. |
| The system-call path | **`ENOMEM` (-12)** to the caller, and nothing is lost. |

The only system call that allocates is `read_input`. Changes:

* `take_input` reserves both buffers with `try_reserve` **before** the first event leaves the queue,
  and outside the queue lock. A failure therefore returns `ENOMEM` with every event still queued.
  Before, the event vector grew while the queue lock was held and the encoding buffer could panic
  after the events were already taken.
* The input queue is reserved once, at device bind, so the interrupt handler's `push_back` never
  allocates. Before, the first events grew the `VecDeque` inside the interrupt handler.
* `ENOMEM` is added to the kernel's `sys` constants and to `user/ulib`.

## Verification

All on QEMU TCG. Commands are in `scripts/test-qemu.sh`.

| Check | Result |
|---|---|
| Before: fail each of 19 allocations of a process start-up | 19 of 19 end in one fail-stop report |
| After, kernel-internal sweep (suite row) | each of the 19 allocations (and the one past the end) ends in one report with `memory allocation ... failed`, or, past the end, in a normal exit; none hangs or double-panics |
| Since plan step P2.1 (loading and arguments use fallible allocation) | 58 runs: 49 refuse the start with an error, lose no frames, and the next start works; 7 end in one panic report; 2 made too few allocations to fail one |
| Since plan step P2.5 (user pages counted by `TryArc`, which can be refused) | 88 runs: 84 refuse the start with nothing lost, 3 end in one panic report, 1 made too few allocations to fail one. With the pages in `Arc` it was 39 panics of 89 |
| After, syscall path (selftest row `alloc-failure-input`, run with the input device) | `read_input` makes 2 allocations; failing each in turn gives `ENOMEM`, the 8 queued events stay queued, and the heap's free bytes are unchanged (4158288 before and after) |
| Overflow (suite row `fatal-fault overflow`) | `attempt to add with overflow`, one report |
| Host tests, fmt, clippy | see the pull request |

### Planted-bug controls

Each bug was planted, the build confirmed to have changed, the rows run, and the bug reverted.

| Planted bug | Result |
|---|---|
| `read_input` reserves with the panicking `reserve_exact` | the syscall row FAILS (the selftest dies in a fail-stop) |
| The output buffer is reserved after the events are taken | the syscall row FAILS: `(nth 2, fired, ENOMEM, queued 0)`, 8 events lost |
| `overflow-checks = false` | the overflow row FAILS: no `attempt to add with overflow` |
| The injection hook never fires | the sweep and the syscall row FAIL |

## Limits

* Only heap allocations are injected. Frame allocator and page-table failures already return `Result`
  (spawn returns an error string) and are not part of this sweep.
* The sweep counts the arming CPU's allocations only; allocations made later on another CPU (the user
  process running) are not injected.
* The workload is one process start-up and one system call. Other kernel paths are fail-stop by policy
  but their every allocation index has not been swept.
* Overflow checks were audited by running the suite, not by reading every arithmetic expression.
* All measurements are QEMU. The phone's heap size and exhaustion behaviour are unmeasured.
* The user profile is left unchecked because of the `compute_mem` cost; user-space overflow remains
  silent wrapping, confined to that process.
