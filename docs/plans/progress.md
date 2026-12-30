# Progress

What is done, what is left and how to continue. **Start here when picking the work up again**, and update this file
whenever a step ends. Details are in the linked documents.

**Last updated:** 2026-12-30, morning.

## Where we are right now

**P3 is finished and in `main`** (#41, #42), and so are the faster `exec` and the system calls without shared locks (#43).

**Working on:** P4, users and permissions, on `feat/p4-users`. The
[design](../design/users-and-permissions.md) is approved and all 5 steps are done, on the local branch. The push and the pull
request are left.

- **Full suite:** 69 of 71 jobs passed in one run at 078fd53. The other two failed because of a test that did not fill the heap,
  since corrected, and a disk request that took over 1 s while macOS was short of memory; both pass since. No single run had all 71.
- **Speed:** all within the limits. A futex turn with two CPUs at once is 22% slower, which has no limit; the cause is not proven
  ([benchmarks](../testing/benchmarks.md)).
- **Found on the way, older than P4:** a pipe's `read` or `write` could give `EINTR` although its byte or room had come before the
  signal. Fixed in 078fd53.

| Work | Branch | State |
|---|---|---|
| Pipes (P3.4) | `feat/p3-pipes` | In `main` (#41) |
| Signals, known limits, parallel tests, memory review and its fixes | `feat/p3-signals` | In `main` (#42) |
| Slow `exec` beside busy threads: **23.5 s before, 0.17 s now** | `perf/exec-wakeup` | In `main` (#43) |
| System calls without shared locks (F8): four CPUs do **3.8 times** the work of one, before 0.2 | `perf/exec-wakeup` | In `main` (#43) |
| P4, users and permissions | `feat/p4-users` | All 5 steps done, not pushed |

**Next, in this order**

| # | What | Rough time | Needs the owner |
|---|---|---|---|
| 1 | **Finish P3:** signals step 4 and its review | Done | No |
| 2 | **Finish P3:** full suite with 5 repeats, independent review, pull request | Done | No |
| 3 | Slow `exec` beside busy threads; measure how long CPUs wait for each other's locks (F8 of the audit) | Done | No |
| 4 | P4, users and permissions: 5 steps | Done, not pushed | To approve the push |
| 5 | P5, networking: comparison and design only | 30 to 60 minutes | To approve the design |
| 6 | D3.1, the Pixel part that needs no phone | not estimated | No |

The times are estimates of 2026-12-29, about 10:00. The code of P4 and P5 is not in them.

**Waiting for the owner:** the push of P4. Before the phone holds real data: whether its serial shell stays (decision 10 of the
[P4 design](../design/users-and-permissions.md)).

**How steps are tested from item 3 on:** each step gets the host tests and one fast run with four CPUs. One CPU, emulation
and the full suite run once, at the end of a feature. Deliberate mistakes are only for timing and security code.

## Finished: known limits and parallel tests

Branch `chore/known-limits`, on top of `feat/p3-pipes`, which is in `main` (#41).

| # | Step | State |
|---|---|---|
| 1 | Look up two facts in the Arm manual that the code relies on | Done: both hold |
| 2 | Compare the context switch with the version before reliability task F1 | Done: 15% slower on real cores |
| 3 | Test a sleeping lock whose queue is refused memory | Done: no mistake found |
| 4 | `ulib::mem::Mapping` without `unsafe` | Done |
| 5 | `scripts/test-qemu.sh` runs two QEMU tests at once | Done: 12 minutes instead of 22 |
| 6 | Review, tests, commit | Done |
| 7 | Push and pull request | Done, in `main` (#42) |

- **Tests:** the ones that measure time still run alone, after the others. `JOBS=1` runs one at a time, `ONLY='...'` only some.
  If macOS runs short of memory, the script goes back to one at a time by itself.
- The script did not require the 12 newest pipe and futex rows to have run. Now it does. They had run and passed.
- **Memory from `map`:** programs now read and write it through a pipe, so the kernel does the access. It is slower, but only
  test programs do it. Threads that use such memory as their stack check that programs reach it themselves.
- **`unsafe` that is left in test programs:** `mapper`, `forker`, `threader`, `fresh`, `tpidr`, `init` and the signal programs use it to look at
  registers, for unaligned and exclusive accesses, and to fault at an exact address. Safe Rust has no way to do that.

**Checks:** 414 host tests, format, lint, and the shorter suite: 79 checks, no failure, 712 s.

**The context switch since before F1** (`50afedc` against `9f10dbc`, two processes, one CPU, there and back):

| Where | Before F1 | Now | Change |
|---|---|---|---|
| The Mac's own cores (HVF), 12 boots each | 268 ns | 308 ns | +15% |
| Emulated (TCG), 6 boots each | 16.7 us | 22.2 us | +33% |

- In between came the event trace, crash reports, idle without ticks, stack guards, the watchdog, and processes with threads.
  Which of them costs how much was not measured this time.
- Linux takes 816 ns for the same on the same Mac, so this is left as it is.
- A sleep of 10 ms now takes 12.3 ms instead of 10.0. That is not the kernel: an idle CPU now really sleeps, and the Mac
  wakes an idle guest late. Linux as a guest shows the same 12 ms.

## Finished: faster large reads

Branch `perf/disk-read-size`, on top of `perf/user-copy`. Reading 1 MiB from the disk took about twice as long as on Linux. A
request costs about the same whatever its size, and this kernel sent 16 small ones where Linux sends one.

| # | Step | State |
|---|---|---|
| 1 | Measure where the time goes, on both systems | Done |
| 2 | Up to 256 KiB per disk request, file system read and `read` call, instead of 64 KiB | Done |
| 3 | Smaller buffers when memory is short, and for small files | Done |
| 4 | Tests and measurements | Done |
| 5 | Commit | Done |
| 6 | Push and pull request into `main`, with the copies of the next section | Done |
| 7 | Full test suite | Done with P3.4: the shorter suite passed |

**Results** on the Mac's own cores (HVF):

| What | Before | Now | Linux |
|---|---|---|---|
| Read 1 MiB from the disk | 1,132 us | 576 us | 481 to 536 us |
| A program reads 6.2 MiB, asking for 256 KiB at a time | 9.7 ms | 6.1 ms | not measured |
| Read 4 KiB from the disk | 165.5 us | 166.7 us | not repeated |
| Write 4 KiB to the disk | 59.1 us | 61.6 us | not repeated |

- Programs that ask for 64 KiB or less at a time are as fast as before.
- With requests of the same size this kernel is faster than Linux.
- Writing 4 KiB became about 4% slower; the cause is not known.
- Each disk takes 192 KiB more memory. If there is no free run that long, it uses the old size.

**Checks:** 405 host tests, format and lint; the self-test with four CPUs on HVF and TCG; the disk and program checks on HVF.

## Finished: faster copies to and from programs

Branch `perf/user-copy`, on top of `perf/memory-search`. It fixes F5 of the
[performance audit](../research/algorithm-and-performance-audit.md): the kernel copied data to and from programs one byte at
a time.

| # | Step | State |
|---|---|---|
| 1 | Copy 8 bytes at a time | Done |
| 2 | Kernel test `user-copy`: every alignment, and copies that run into an unmapped page | Done |
| 3 | Measurements inside the kernel | Done |
| 4 | Commit | Done |
| 5 | Push and pull request | Done, but #39 went into `perf/memory-search` after that was merged; it reaches `main` with `perf/disk-read-size` |

**Results** inside the kernel on the Mac's own cores (HVF), medians of 5 boots:

| Copy | Before | Now |
|---|---|---|
| 4 KiB | 2,115 ns | 300 ns |
| 64 bytes | 35.8 ns | 7.2 ns |
| 4 bytes, to a program | 5.1 ns | 5.6 ns |

How much faster whole programs become was not measured.

**Checks:** 404 host tests, format and lint; the self-test with four CPUs on HVF (twice) and TCG; the disk and program checks
on HVF with four CPUs and with one. The new test fails when a mistake is put into the copy on purpose. The full suite passed
on this branch, which includes the memory search (`REPEAT=1`, 79 checks, 23 minutes).

## Finished: faster search for free memory

Branch `perf/memory-search`, on top of `perf/context-switch`. It fixes F4 and F11 of the
[performance audit](../research/algorithm-and-performance-audit.md): with memory nearly full, a search looked at used units
one by one, with interrupts off.

| # | Step | State |
|---|---|---|
| 1 | Search 64 units at a time | Done |
| 2 | Look for double frees 64 units at a time | Done |
| 3 | Tests against a plain one-by-one search; measurements | Done |
| 4 | Commit | Done |
| 5 | Push and pull request | Done |

**Results** for the allocator alone on the Mac, with the size of the 4 MiB heap:

| What | Before | Now |
|---|---|---|
| Worst case: only the last unit is free | 1,520 us | 3.3 us |
| Free space in single units, two wanted, refused | 738 us | 12 us |
| Allocate and free 4 KiB (256 units) | 295 ns | 27 ns |
| Allocate and free 1 unit | 9.2 ns | 10.4 ns |

- It picks the same addresses as before: compared in 2,000,000 random searches.
- One pattern is slower: many free runs that are all just too short for the request (30 to 50 us).
- In the kernel, switches and system calls take the same time as before.

**Checks:** 404 host tests, format and lint; the self-test with four CPUs on HVF (twice) and TCG; the disk and program
checks on HVF. The full suite passed on the branch of the next change, which includes this one.

## Finished: faster context switch

Branch `perf/context-switch`, pull request #37. It fixes F3 of the
[performance audit](../research/algorithm-and-performance-audit.md): switching became slower when processes and threads were
added.

| # | Step | State |
|---|---|---|
| 1 | Benchmark that shows what other sleeping threads cost | Done |
| 2 | Find each thread once per switch, not up to seven times | Done |
| 3 | Look for ended threads only when there are some, not after every switch | Done |
| 4 | Keep a thread's saved state in the scheduler: one lock and one search less | Done |
| 5 | Tests, review, measurements | Done |
| 6 | Commit | Done |
| 7 | Push and pull request into `main` | Done |
| 8 | Full test suite before the merge (each start-up configuration once) | Done: 79 checks passed |

**Results** on the Mac's own cores (HVF), medians of 12 boots, ns for a switch there and back:

| What | Before threads were added | Before the fix | Now |
|---|---|---|---|
| Two processes | 283 | 332 | 292 |
| Two threads | - | 284 | 254 |
| Two processes, 200 other threads asleep | - | 550 | 321 |

- About 3% is left of the slowdown. That is as much as unchanged code differs between builds, so it is not worth chasing.
- The new decision code was compared with the old in 20,000 random sequences: same choices, same state.

**Checks:** 401 host tests, format and lint; the self-test with four CPUs on HVF (3 times) and TCG; the 88 disk and program checks
on HVF (twice) and with one CPU; 1,000,000 wake-ups between CPUs, none lost. The full
`scripts/test-qemu.sh` passed with `REPEAT=1` (23 minutes).

## Finished: corrected benchmarks

In `main` (#36). It fixes D1 and D2 of the
[performance audit](../research/algorithm-and-performance-audit.md): two benchmarks did not measure what they claimed.

| # | Step | State |
|---|---|---|
| 1 | Waiting for a process sleeps until it ends, instead of looking every millisecond | Done |
| 2 | Compare process switches with process switches, and thread switches with thread switches, on both systems | Done |
| 3 | Test that no wake-up is lost; repair the unreliable check `thread-kill` | Done |
| 4 | Measure again, against the old kernel and against Linux; correct the documents | Done |
| 5 | Commit | Done |
| 6 | Push | Done |

**Results** on the Mac's own cores (HVF), medians of 10 boots:

| What | Shown before | Now | Linux |
|---|---|---|---|
| Start a small process and wait for it | 1,065 us | 71 us | 56 us |
| Switch between two processes and back | 1.62 times Linux (under TCG) | 343 ns | 816 ns |
| Switch between two threads and back | not measured | 291 ns | 699 ns |

- The kernel is not slower than Linux at switching: that was a fault of the comparison. Measured alike, it takes less than
  half the time.
- A process that faults costs 422 us, of which about 350 are the line printed about it on the serial port.
- What is still slower than Linux: reading 1 MiB from the disk at once (1.9 times). Cause not measured.
- `thread-kill` failed now and then because it counted threads while one was still leaving. It now waits first.

**Checks:** 400 host tests, format and lint; the self-test five times on HVF and once under TCG; the 88 disk and program
checks four times. With one CPU the self-test's `input-reader-race` fails, also on the old kernel: the normal suite always
uses four. The full `scripts/test-qemu.sh` was not run.

## Finished: faster folder listing and file reads

In `main` (#35). It fixes findings F1 and F2 of the audit: the kernel asked
the disk for the same blocks again and again.

| # | Step | State |
|---|---|---|
| 1 | Design | Done |
| 2 | List all entries of a folder block with one disk request | Done |
| 3 | Keep the block tables of an open file between reads | Done |
| 4 | Remember where each inode table is, so opening a path asks less | Done |
| 5 | Read up to 64 KiB at a time when a program asks for that much | Done |
| 6 | Tests that count disk requests, and tests of the error cases | Done |
| 7 | Review, QEMU tests, measurements before and after | Done |
| 8 | Commit | Done |
| 9 | Push | Done |

**Results.** Old is `2b31d8d`. Both versions gave the same bytes in every case. The disk has 1 KiB blocks. Times are
medians of 10 boots with one CPU on the Mac's own cores (HVF), alternating old and new; the ranges never overlap.

| Operation | Requests, old | Requests, new | Time, old | Time, new | Faster |
|---|---|---|---|---|---|
| List 12 entries | 12 | 1 | 0.78 ms | 0.07 ms | 11 times |
| List 102 entries | 102 | 2 | 6.5 ms | 0.13 ms | 49 times |
| List 1,002 entries | 1,245 | 24 | 78.7 ms | 1.6 ms | 50 times |
| Read 6 MiB, 4 KiB at a time | 4,538 | 1,561 | 292 ms | 106 ms | 2.8 times |
| Read 6 MiB, 64 KiB at a time | 4,538 | 145 | 287 ms | 14.4 ms | 20 times |
| Open `/a/b/c/d/leaf` | 17 | 11 (12 the first time) | 1.07 ms | 0.70 ms | 1.5 times |

Under QEMU's emulator (TCG, 5 boots each) the same work was 1.5 to 44 times faster. Nothing was measured on the Pixel.

**Checks:** 397 host tests, format and lint; the 88 disk and program checks on virtio-mmio with one CPU, on PCI behind the
SMMU and on HVF with four CPUs; `ls` and `cat` in the shell. The full `scripts/test-qemu.sh` was not run.

**Decisions**

- File data and folder contents are never kept between calls, so a removed disk still gives an error at once. Only the
  tables that say where the blocks are stay in memory.
- At most 16 open files keep such tables (at most 192 KiB of the heap). The others work as before, only slower.
- No general disk cache yet: measure first.

## All phases

| Phase | What it gives | State |
|---|---|---|
| K0 to K9 | Kernel base: memory, several CPUs, scheduler, user programs, devices, DMA isolation | Done |
| F1 to F7 | Reliability: crash reports, idle without ticks, stack guards, watchdog, typed errors | Done |
| D1, D2 | Drivers that can be removed and bound again, device classes | Done, in `main` |
| P1 | Reading files from an ext2 disk | Done, in `main` (#31) |
| P2 | Programs from disk: `spawn`, `wait`, `exec`, `fork` | Done, in `main` (#32) |
| P3 | Threads, futexes, pipes, signals | Done, in `main` (#33, #41, #42) |
| P4 | Users and permissions | Done on `feat/p4-users`, not pushed |
| P5 | Networking | Not designed |
| D3, P6 | Pixel 6 Pro drivers | Blocked: needs the phone |

## P3 step by step

All steps are in `main` (#33, #41, #42).
Design: [`threads-pipes-signals.md`](../design/threads-pipes-signals.md).

| Step | What | State | Commit |
|---|---|---|---|
| P3.0 | Programs are loaded piece by piece | Done | `c82d12b` |
| P3.1 | Memory shared safely by several threads; `map`, `unmap` | Done | `bc48695` |
| P3.2 | Up to 64 threads per program; boot option `threads=N` | Done | `c175467` |
| P3.3 | Futexes; lock, condition variable and `join` for programs | Done | `19e268d` |
| P3.4 | Pipes | Done | `9d22cb7` |
| P3.5 | Signals | Done | `2515782`, `2e12a9b`, `c3127f9`, `3fd6cf9` |

Also on the branch: `1c70494` fixes an idle CPU that could sleep through a call from another CPU.

**Last test results**

| Step | Checks |
|---|---|
| P3.2 | Full suite passed: 79 lines, no failure. Start-up tests ran 2 times instead of 5. |
| P3.3 | Shorter suite passed: 49 lines, no failure; 384 host tests. The disk, display, input and power-key checks were not rerun, as their drivers did not change. |
| P3.4 | Shorter suite passed: 79 checks, no failure; 414 host tests. |
| P3.5, steps 1 to 3 | 447 host tests; the disk and program tests on PCI, with one CPU and on HVF; the shell tests. |
| P3.5, step 4 | 447 host tests; self-test; 112 disk and program tests with four CPUs and with one, on HVF and TCG, and with `threads=1`. |
| P3, whole | 449 host tests; the full suite with 5 repeats: 78 of 79 checks passed at once, the last one after a mistake in a test was fixed. |

## What is left

### 1. P3.4, pipes (done, in `main`)

One program's output becomes another's input, as in `run cat file | wc`. The design is decided. Two parts:

**Part 1, the feature** (done 2026-12-29)

- [x] `crates/pipe`: the state of a pipe as pure code, with host tests
- [x] `kernel/src/pipe.rs`: the two ends, reading, writing, sleeping
- [x] Descriptors 0 to 2 become ordinary ones (`crates/vfs/src/table.rs`, `kernel/src/files.rs`)
- [x] System calls 28 `pipe` and 29 `dup`; `spawn` passes on the caller's 0 to 2
- [x] `ulib` wrappers, programs `cat` and `wc`, `run a | b` in the shell
- [x] Extend `sys_sweep` in `user/init`
- [x] Basic `fstest` rows, also with one CPU

Checked: 414 host tests, `fstest` 95 of 95 with four CPUs and with one, self-test 89 of 89 with and without hardware
acceleration.

**Part 2, proof** (done 2026-12-29)

- [x] 100 MB through a pipe with a checksum; ends closed at every moment
- [x] Exit, fault, kill and `exec` while a thread sleeps in a pipe
- [x] Refused memory: `pipe` without memory, and a sleeper whose place on the list is refused
- [x] Deliberate mistakes put into the code, to see which rows catch them
- [x] A stronger test for a futex waiter that reads the word before it enters the queue. The new row
      `futex-gap` catches that mistake in 5 of 5 boots.
- [x] Documents

The new tests found no mistake in the pipes, and each of 12 deliberate mistakes was caught
([test plan](../testing/test-plan.md)). 100 MB go through a pipe in 0.5 s on the Mac's own cores (195 MB/s, with making and
checking the bytes).

Checked: 414 host tests; `fstest` 100 of 100 with four CPUs and with one on HVF, and with four on TCG. The new rows add
about 8 s.

- [x] Shorter full suite (`REPEAT=1 scripts/test-qemu.sh`), which also covers the disk reads of #40: 79 checks, no failure,
      22 minutes
- [x] Push and pull request into `main`: #41

### 2. P3.5, signals

- [x] Write the detailed design ([P3.5](../design/threads-pipes-signals.md))
- [x] Get it approved, with its three questions
- [x] Step 1: `kill`, `signal_action`, `signal_mask`, `signal_return`; signals 2, 9, 15 and 17
- [x] Step 2: sleeping calls return `EINTR`; the signal for an ended child
- [x] Step 3: shell: `run` waits, Ctrl-C interrupts, `run ... &` does not wait
- [x] Step 4: remaining tests, deliberate mistakes, measurements

Decided on the way:

- Each `run` command is a job with a number that all its descendants keep, so Ctrl-C reaches programs whose parent has ended.
- A program that is ending can start no other. Otherwise the new one could escape Ctrl-C and even signal 9.
- Ctrl-C and Ctrl-\ throw away what was typed ahead, as a Linux terminal does.
- Until P4 a program could signal only itself and its descendants; since then, the programs of its user. The shell may signal
  any program.

**Result of step 4:** the new tests found no mistake in the kernel. All 12 deliberate mistakes of steps 1 to 3 and all 10 of
step 4 were caught. The two that only the host tests caught before are now caught on the kernel too, in 5 and in 4 of 5 boots.

| Cost of signals (one CPU, HVF, 6 boots each) | Before | Now |
|---|---|---|
| Smallest system call | 92.4 ns | 91.9 ns |
| `yield` between two programs | 474.7 ns | 469.1 ns |
| `yield` between two threads of a program | 404.7 ns | 414.7 ns |
| Start a small program and wait for it | 100.0 us | 103.0 us |

- The last two are about 3% slower; the cause was not looked for.
- The Mac was slower than in earlier measurements (a system call took 56 ns then), so only compare the two columns.
- A signal reaches a handler in 14 us if the program is computing on another CPU, and in 22 us if it sleeps.
- **Known limit:** if one thread calls `exec` just when another is about to run a handler, that signal is lost with the old
  program. No test covers this.

### 3. Finish P3

- [x] Full `scripts/test-qemu.sh` with its default 5 repeats, 20 minutes. One of 25 start-up runs failed at first, because of a
      test: `irq-release` did not wait until its helper thread was cleaned up, and the next test counted 208 bytes that came
      back meanwhile. On a busy Mac that happened in 16 of 200 tries, after the fix in 0 of 200. All checks that use the
      self-test were then run again.
- [x] Independent review: can a process reach another's memory?
- [x] Fix the four mistakes it found, each with a test

| Found | What could happen | Fix |
|---|---|---|
| No memory barrier between clearing a new page table and linking it | On real hardware with several cores, a program could for a moment reach any memory. Never seen, only possible by the rules of the processor | A barrier before every new entry, in one place for all callers |
| The same between copying a page after `fork` and mapping the copy | Another thread could read what the page held before, perhaps another program's data. Never seen either | The same barrier |
| Pipes did not leave the last eighth of the kernel's heap free | One program with many children could fill the heap and stop the whole system | `pipe` gives `ENOMEM` first; filling a rectangle needs no heap any more |
| A child that could not be started did not wake a thread waiting for it | That thread could sleep until a signal came | It is woken |

- The first two were there before P3 had threads, but only threads make them matter.
- Also: programs are now kept from the processor's counters on every CPU, whatever the firmware left. Before, that relied on the
  state after a reset.
- For D3, on the phone: debug (`MDSCR_EL1`) and performance counter access (`PMUSERENR_EL0`) are not set by the kernel yet.
- Not looked at in the review: the insides of ext2, drivers with DMA and the IOMMU, and how deep the kernel's stacks get.

- [x] Push and pull request, approved on 2026-12-29

After P3, before P4:

- [x] `exec` beside busy threads: a thread that has just been woken runs first (`a2939cf`). A program from disk and 5 `exec`s of
      it beside 8 busy threads on one CPU: 23.5 s before, 0.17 s now. Woken threads get at most about half of the time while
      busy ones wait, so nobody starves. A switch between threads takes 2 to 4% longer. The disk and program tests with one CPU
      take 79 s instead of 171 s. Checks: 458 host tests, self-test, 114 disk and program tests with one CPU and with four.
- [x] Measure how long CPUs wait for each other's locks (F8 of the audit). Limit for a change: four CPUs do less than 3 times
      the work of one. Measured 0.2 for simple system calls. Now each thread carries its own answers to "who am I" and "is a
      signal waiting", so such a call takes no shared lock: 3.8 times, and 18% faster on one CPU.
      Full suite: 75 of 80 checks passed at first. Three failures were wrong assumptions of tests about the order in which
      threads run, now corrected; two were a stall of the Mac. All affected checks then passed twice.

### 4. P4, users and permissions (medium)

Design: [`users-and-permissions.md`](../design/users-and-permissions.md).

- [x] Write the design
- [x] Get it approved: 2026-12-29, after one revision
- [x] Step 1: benchmarks only, so that both versions can run them (`open_nested`, `spawn_path`)
- [x] Step 2: IDs for each process, two calls, who may signal whom, limits per user, tests of the races
- [x] Step 3: owners from ext2; checks in `open`, `spawn`, `exec` and on every directory of a path; owners on the test disk
- [x] Step 4: screen and input, output of ordinary programs, shell (`as`, `kill user`), recovery when something is used up
- [x] Step 5: deliberate mistakes, full suite, measurements, independent review

Left open: no test notices if `fork` no longer asks for the heap's reserve again after it has waited for the process's lock, and
the futex turn above.

### 5. P5, networking (large)

- [ ] Compare TCP/IP libraries: licence, `unsafe` code, memory. `smoltcp` is only a candidate.
- [ ] Design, to be approved before any code
- [ ] virtio-net driver and a network device class
- [ ] Socket system calls

### 6. Pixel 6 Pro: D3, P6 and V3 to V10

Blocked until these are there ([roadmap](kernel-and-pixel-roadmap.md)):

- [ ] A Pixel 6 Pro that may be wiped
- [ ] A 1.8 V UART adapter; without it the first boot shows nothing
- [ ] A decision on the kernel's licence (risk R9), before step V5

Then: first boot over UART, clocks and pins, storage and USB, touch, display, power management.
D3.1, reading the device tree and bindings, needs no phone.

## Questions the owner has answered

1. May the rule in `CLAUDE.md` on where `unsafe` is allowed also name `ulib::mem::Mapping`, the wrapper for memory from
   `map`? It has been in use since P3.1.
   Answer: Please use only safe, unsafe is not allowed.
2. May two QEMU tests run at once on the Mac? The suite takes 23 to 27 minutes and keeps few cores busy.
   Running tests in parallel would shorten it, on the Mac or on a rented server. The script cannot do that yet.
   Answer: yes they can run in parallel

## Known limits and debts

- Files are read-only. There is no disk cache.
- Threads stay on the CPU they start on.
- All CPUs share one scheduler lock. Programs that do nothing but switch gain nothing from more CPUs: four do 1.05 times
  the work of one, with futexes 0.56 times. That matters from about a million switches a second on. One lock per CPU comes
  together with moving threads between CPUs, as the audit recommends: both change the same code.
- The context switch is about 15% slower than before reliability task F1 on real cores, and 33% under emulation.

## How to continue

1. Read this file, then the design of the next step.
2. Start a new branch from `main`, and check that `git status` is clean.
3. One step at a time: design, code, review, tests, commit. **Ask the owner before each push.** After a push, rebuild the graph
   (`graphify update .`) and push it as its own commit.
4. Checks before a commit: `cargo test`, `cargo fmt --all --check`, `cargo kclippy`, `scripts/test-qemu.sh`. Run
   new kernel and program tests with one CPU too (`--smp 1`): that has found mistakes twice.
5. After a small fix, rerun only the checks that failed or have not run.
6. Update this file.
