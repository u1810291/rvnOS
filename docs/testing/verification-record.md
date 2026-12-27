# Verification record: sleep deadlines, SYS-001, SCH-003, FUZ-001, SCH-001

These are the first tests from the plan in `docs/testing/test-plan.md` (scenario IDs match it),
plus the sleep fix its analysis led to. Dated 2026-12-26, measured on the development Mac.

## What was found

| Area | Finding |
|---|---|
| `sleep_ms` | **Defects fixed.** Sleeps were counted in 10 ms ticks: `sleep_ms(0)` and `(1)` took 10-20 ms, and with wall-clock time 11 of 2,800 sleeps returned up to 1.58 ms **early**. Now absolute counter deadlines with the timer armed for the earliest sleeper: 0 early returns, `ms` + 2 us under deterministic time (details in `benchmarks.md`). |
| Syscall interface (SYS-001) | **No defect found.** 171,806 hostile calls: every result was in its documented set, no register but x0 changed, the self-test-only probe stayed refused, the kernel stayed intact. |
| Scheduler policy (SCH-003) | **No defect found** in 60,000 random sequences (about 12 million operations) of 1-4 CPUs. |
| ELF and device-tree parsers (FUZ-001) | **No defect found**: 9 million ELF mutants in release and 1.2 million with overflow checks; 60,000 DTB mutants in release and 9,000 with overflow checks. The earlier fixed-seed tests already covered the basics; these add structure-aware mutation and, for ELF, a safety oracle on every accepted image. |
| Register integrity under preemption (SCH-001) | **No defect found**: 4 processes on one CPU, 104 timer preemptions in 2 s, 0 changes. |

A passing test is weak evidence unless it can fail, so each was run against deliberately planted
bugs (reverted afterwards; nothing planted is in the tree):

| Test | Planted bug | Result |
|---|---|---|
| SCH-003 | sleepers woken one time unit late | caught on seed 1; minimal sequence of 4 operations |
| SCH-003 | a wake-up of a running thread not remembered | caught on seed 1; minimal sequence of 1 operation |
| FUZ-001 ELF | the end-of-file check removed | caught at iteration 24 (`filesz > memsz` accepted) |
| FUZ-001 ELF | the writable-and-executable check removed | caught at iteration 172 |
| FUZ-001 DTB | an unchecked slice of the structure block | caught at iteration 6, input saved |
| SYS-001 | the syscall handler clobbers x2 | caught ("a register changed") |
| SYS-001 | the self-test probe syscall always enabled | caught (result 1 instead of ENOSYS) |
| SYS-001 | the software user-range check accepts any address | **not** caught, and correctly: the copy routine uses unprivileged loads, so the hardware still refuses kernel addresses (a second layer; the result is unchanged) |
| SCH-001 | q10/q11 restored from the wrong slot on a switch | caught, class "vector" |
| SCH-001 | FPCR not restored on a switch | caught, class "fpcr" |

## The tests

- **SYS-001** (`user-syscall-sweep` self-test row; user mode `SYS_SWEEP` in `user/init`): numbers
  11-255 with 4 values per argument, every power of two and its predecessor and the top of the
  range with 11 values per argument, side-effect-free calls with every combination, `write`
  against valid, unmapped, boundary and kernel ranges (the stack ends are derived from
  `STACK_TOP` and `STACK_PAGES` in `process.rs`; keep them in sync), the display calls with
  extreme rectangles, and `fb_map`/`fb_flush`. Not covered: `read_input` with a non-zero
  length (it can block while an input device exists), `exit`, and long sleeps.
- **SCH-003** (`crates/sched/src/model_tests.rs`, in `cargo test`): random sequences of add,
  tick, schedule, block, sleep, wake, exit and reap that respect the kernel's order (only a
  wake-up may arrive between a block and its schedule). After every step: each queued thread is
  runnable and in the right queue exactly once, every runnable thread is queued, only the
  current thread is running, idle threads behave, `next_wake` equals the earliest sleeper, no
  due sleeper is left after a tick. Failing sequences are shrunk and printed with the seed.
  `SCHED_MODEL_SEQS=n` runs n sequences. Not covered: SMP locking and interrupt masking
  (that is SCH-002), and the order of threads within a priority (only that none are lost).
- **FUZ-001** (`crates/elf/tests/parse.rs`, `crates/fdt/tests/robustness.rs`, in `cargo test`):
  mutation that writes boundary values (zero, page edges, the sign bit, the top of u64, the
  image limit) into whole fields, edits tokens and header fields, deletes, inserts and splices;
  a watchdog fails if there is no progress for 30 s; a panic saves the input under
  `target/tmp/`. `FUZZ_ITERS=n` sets the iterations (use `--release` for long runs, and a debug
  build to get overflow checks). This is not coverage-guided: it is not libFuzzer. `cargo-fuzz`
  was not installed here and its build is heavy for this machine; it would find deeper paths.
- **SCH-001** (`user-preempt-registers` row; user mode `REGS_SPIN`): 4 processes on one CPU
  re-verify x0-x18, x20-x23, q0-q28, NZCV and FPCR in a long loop with no system call, for 2 s.
  Requires at least 50 switch-ins in total and 5 per process (the 20 ms slice gives about 100).
  Not covered: x19, x24-x30 and sp (x19 is reserved by LLVM, the others are the checker's own
  or cannot be asm operands), q29-q31, and interrupts landing in the middle of a QEMU TCG
  translation block (TCG delivers them between blocks; HVF delivers them anywhere, and the
  suite's HVF row runs this test on this Mac).

## Limits of this evidence

All of it is QEMU, not the Pixel. None of it shows correctness of SMP locking (SCH-002), memory
allocation under churn (MEM-001) or fault handling beyond the three classes already tested
(EXC-001); those remain in the plan.
