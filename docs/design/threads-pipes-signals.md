# Threads, futexes, pipes and signals (P3)

Status: approved on 2026-12-27 with the recommendations below; P3.0 to P3.3 implemented. Plan step P3 in
[`driver-and-linux-parity-plan.md`](../plans/driver-and-linux-parity-plan.md). Builds on
[`processes-from-disk.md`](processes-from-disk.md).

## Goal

A process can have several threads on several CPUs, threads can sleep until another wakes them,
processes can be connected with pipes, and a process can be asked to stop.

## Decisions (2026-12-27: all as recommended)

| # | Question | Recommendation | Alternative |
|---|---|---|---|
| 1 | Load programs piece by piece first (P3.0)? | Yes. Large programs can be refused once the heap is cut up, and threads use more of it | Leave it as a known limit |
| 2 | Signal handlers in programs, or only default actions? | Handlers. Ported programs expect them | Default actions only: much smaller, handlers later |
| 3 | Who may signal whom before users exist (P4)? | A process may signal itself and its descendants; the kernel shell may signal any | Anyone may signal anyone |
| 4 | Shell: does `run` wait for the program? | Yes, and Ctrl-C interrupts it; `run ... &` does not wait. This changes today's `run` | Keep `run` as it is, add a second command |

## What breaks with a second thread

P2 relies on "a process has one thread" in these places. Each must change before the first
second thread can exist.

| Place | Why it breaks | Change |
|---|---|---|
| `make_writable` (`kcore::mm`) copies the page, then removes the old translation | A thread on another CPU with an old writable translation writes to the old page after the copy: its write is lost | Remove the page's translation on all CPUs first, then copy, then break-before-make |
| The moment in which an entry is invalid | Another thread takes a translation fault on a valid page and would be killed | A translation fault on a page in the list takes the lock, finds the entry valid and tries again; also in the kernel's user copies |
| `fork`, `exec` and new mappings at the same time | They change or walk one page list | One sleeping lock per address space for these three |
| `exec` | The other threads still run in the old memory | Load first; then end the other threads and wait until they are gone; then switch |
| `finish` releases the framebuffer | Other threads still have it mapped | The claim is held by the address space and released when that is dropped, after its translations are gone |
| `wait` copies the status out, then removes the child | Two threads can take the same child | The child is marked as taken in the same step that finds it, and given back if the copy fails |
| One waiter per process | Two threads can wait | A list of waiters |

The missing-invalidation mistake that no P2 test could catch (see that document) becomes visible here, and
gets a test.

## P3.0: load programs piece by piece

Done. `elf::parse` reads an `elf::Source`, the headers through small buffers on the stack.
Segments and relocations are read through one buffer of fixed size (64 KiB) and written to the new
user pages. No heap buffer depends on the file's size, so the 4 MiB limit on files is gone; the
64 MiB limit on mapped memory stays.

- With no file size limit a crafted dynamic table could keep the kernel reading for long: at most
  4096 entries are looked at, a longer one without `DT_NULL` is refused.
- Each relocation is checked in the same step that reads it for use, as two reads of a file need
  not agree. A bad one is found after the pages are mapped, and the address space is dropped.
- Buffer size: see `LOAD_BUFFER` in `kernel/src/process.rs` for the measured load times.
- Tests: `crates/elf` host tests, `fstest` rows `spawn-heap` and `spawn-large`.

## P3.1: address space for several threads

The changes of the table above in `kcore::mm`, and two calls, as thread stacks and heaps need memory:

- `map(len)`: zeroed, private, writable, not executable pages. The kernel chooses the address and
  leaves an unmapped page on both sides. At most 32 MiB per process: records of the pages take kernel heap.
- `unmap(addr, len)`: whole pages of such mappings, else `EINVAL` with nothing changed. Translations go on
  all CPUs before the frames are freed.

How:

- **One lock for tables and list.** Every change of a page table happens under the lock of the page list.
- **The list is always sorted** while the lock is free, so that a fault of another thread finds a page that is
  there. Pages are prepared outside the lock and put in their place in batches of 16, together with their table
  entries.
- **Copy on write:** allocate, make the entry invalid, invalidate it on all CPUs, copy, new entry.
- **Translation faults** of data accesses, from EL0 and in the kernel's user copies: if the page is in the list and its
  entry is valid once the lock is held, the access is tried again. Otherwise it is a fault as today.
- **`fork`** walks by address, not by index, so a list that changes in between cannot make it panic. That
  nothing changes in between is the job of a sleeping lock per process, taken by `fork`, `exec`, `map`, `unmap` and
  `fb_map`.
- **Mapping window:** 256 MiB below the stack, kept free of images and of the framebuffer. A sorted list of ranges
  (pure code in `crates/mm`, tested on the host) finds gaps. The window's size bounds the page tables, which are not
  freed before the address space.
- **Framebuffer:** the address space carries a release function for its shared mapping, called when it is dropped, after
  its translations are gone. The thread that ends a process leaves the address space before the status is published, so
  the display is free, and the memory too, when `wait` returns.

Tested before threads exist for programs: kernel threads on several CPUs can run on one address space and use the
user copies.

Done (`crates/kcore/src/mm.rs`, `crates/mm/src/window.rs`, `kernel/src/process.rs`; system calls 21 `map` and
22 `unmap`; tests in `kernel/src/selftest/aspace.rs` and `kernel/src/fstest/map.rs`). What differs or was found:

- `fb_map` also refuses the unmapped page on each side of the window.
- `map(0)` is `EINVAL`; over the limit, without a gap or without memory it is `ENOMEM`.
- An address space takes at most 4 shared mappings.
- The user copies do not promise to move a word at once, so another thread can see a word half written.
- A translation fault is resolved by trying again only if `FAR_EL1` is in the page that faulted. For an access
  that crosses into an unmapped page this was seen under TCG and HVF; that the architecture requires it is not
  verified.
- The release token of the framebuffer is the pid. P3.2 has to keep that right if an old address space can
  outlive `exec`.
- With the invalidation of `unmap` moved after the frames are freed, only `aspace-unmap-reuse` fails: the frame
  allocator goes round all free memory before it gives a frame out again, so the row leaves next to none free.

## P3.2: threads

System calls:

- 23 `thread_create(entry, stack, arg, tls, tid_address)` gives the thread's id. The caller provides the stack.
  x0 = `arg`, `TPIDR_EL0` = `tls`, all other registers zero. The id is also written to `tid_address` (0: not wanted)
  before the thread can run.
- 24 `thread_exit()` ends only the caller. The kernel writes 0 to `tid_address`; P3.3 adds the futex wake there,
  which is how `join` works (as on Linux).
- 25 `gettid()`.

How a process ends:

- `exit`, a fault or a kill ends the whole process; so does the end of its last thread (status 0). The **first cause**
  sets the status, later ones change nothing.
- The other threads are woken from sleep, or interrupted on their CPU, and leave at their next return to EL0.
  A thread looks at the flag under the table's lock before it sleeps, so none sleeps through it.
- Each thread that leaves first drops the address space, then takes itself off the list of members. The one that
  finds the list empty does the rest: files, status, waking the parent. So the memory and the display are free
  when the parent learns of the end, and it learns once.

`exec` loads the new program with the others still running. Then it asks them to leave, waits until it is alone, and
switches. A second `exec` at the same time loses and its thread leaves. A kill that comes while it waits wins.

`fork` copies only the calling thread, as POSIX says. A lock held by another thread stays locked in the child.

`wait` by several threads: a child that is found finished is marked as taken in the same step, and removed after the
status is copied out, or given back if that fails. Both wake the process's other waiting threads, which look again.
There is no list of waiters: each member has a flag, so registering cannot fail.

The members, first cause, `exec` and the taken mark are pure code in `crates/proctable`, tested on the host.

Limits: 64 threads per process, 512 in the system (every timer tick walks the thread table), and the heap
reserve. `EAGAIN` beyond. Boot argument `threads=N`: the most threads of one process, 1 to 64. `threads=1`
turns multithreading off, to tell whether a fault comes from it.

Threads stay on the CPU they start on; the CPUs take turns.

Done (`crates/proctable/src/members.rs`, `kernel/src/process.rs`, `ulib::thread`; tests in
`crates/proctable/src/interleaving_tests.rs`, `kernel/src/fstest/thread.rs`, `user/progs/src/bin/threader.rs`).
What differs or was found:

- **Finding its place.** A thread can run before its creator knows its id, so it gets a key that names its place
  in the list of members. First threads and forked ones take the same path.
- **The id first.** The scheduler gives out an id before the thread exists, so that it can be written to
  `tid_address` before anything runs. A thread that cannot be made leaves 0 there.
- **The word is cleared before the place is free.** A program at the limit that sees 0 in `tid_address` can get
  `EAGAIN` once more for a moment.
- **`thread_create`** gives `EINVAL` for an entry or a stack outside user space, a stack not 16-byte aligned or a
  `tid_address` not 4-byte aligned, `EFAULT` if the id cannot be written, `ENOMEM` for the heap reserve, and
  `EINTR`, never seen by the program, if the process is ending.
- **The 512** may be passed by one thread per CPU that asks at the same moment, and by first threads of
  processes, which it does not refuse.
- **Leaving with interrupts on.** A thread closes files and frees memory with interrupts enabled on all ways out, also
  from the hook after an interrupt: by then the interrupt controller has been told that all of them are over.
- **A killed process** reports ELR 0: `kill` ends the process, not one of its threads.
- **`SleepLock` is fair now**: threads get it in the order they came. Before, a thread that read a file in a loop
  could keep another from the disk for as long as it went on. With one CPU that was seen: an `open` did not finish in 8 s.
  Its queue can be refused memory; then the thread looks again every millisecond.
- **`exec` beside busy threads is slow on few CPUs.** Loading sleeps for each disk read and then waits for its
  turn, 20 ms for each thread that is ready on the CPU.
- **`write`** goes out in pieces of 256 bytes, so lines of two threads can mix.
- **Deliberate mistakes** and the rows that failed: `exec` does not wait for the others: `thread-exec-*`,
  `thread-kill`, `thread-churn`, `thread-framebuffer`. The first thread to leave publishes the status:
  `thread-exit-*`, `thread-end-*` and those before. `wait` sleeps without asking whether to leave:
  `thread-end-*`, `thread-exec-*`. Nobody is woken: `thread-causes`, `thread-wait`. A found child is not marked as
  taken: `thread-wait`, `thread-churn`. Host tests catch the second, third and fifth too.

## P3.3: futexes

System calls:

- 26 `futex_wait(address, expected, timeout_ms)` sleeps if the 32-bit word still has the expected value. 0: woken.
  `EAGAIN`: another value. `ETIMEDOUT`: at least that many milliseconds have passed (`u64::MAX`: no limit). `EINVAL`:
  not 4-byte aligned. `EFAULT`: not readable. A program must look at its word again after every return.
- 27 `futex_wake(address, count)` wakes up to `count` threads, the longest waiting first, and gives how many.

There is no queue of its own. The key is (process, address): a pid is never reused, a process has one address space
at a time, `exec` leaves no other thread behind, and no memory is shared between processes. So each member in
`crates/proctable` records the address it waits at and its place in the order. Waiting allocates nothing and cannot be
refused, a wake looks at 64 members at most for each one it chooses, and "enter the queue, unless I must leave" is one step.

No lost wake-up: the waiter first enters the queue, then reads the word, then sleeps. The waker first changes the word,
then looks at the queue. Both take the table's lock, so one of them sees what the other did; a full barrier (`DMB ISH`)
on each side keeps that true if the lock ever changes. The word cannot be read under the lock, as reading user memory
may fault. A waiter that finds another value, or runs
out of time, may have been chosen by a waker meanwhile. It then returns 0, or that wake would be lost.

The word is read with one 32-bit load, and the kernel writes `tid_address` with one 32-bit store: the byte-wise user
copy could show half a change. At a thread's end a barrier comes before that store, so that whoever sees the 0 also sees all
the thread wrote; then everyone who waits at the address is woken.

`user/ulib`: mutex, condition variable, spawn and join on top. They guard no data themselves, so they need no `unsafe`.

Done (`crates/proctable/src/members.rs`, `kernel/src/process.rs`, `kcore::user::{load_u32, store_u32}`, `ulib::sync`,
`ulib::thread::{spawn_joinable, join}`; tests in `crates/proctable/src/interleaving_tests.rs`,
`kernel/src/fstest/futex.rs`, `user/progs/src/bin/futexer.rs`). What differs or was found:

- **The barriers around the queue are not strictly needed** as long as both sides take the table's lock. If the waiter has
  it first, the waker finds the entry. If the waker has it first, its unlock comes after the change of the word, and the
  waiter's read cannot move above its own lock. They stay, so that the rule does not depend on the lock. The barrier before
  `tid_address` is cleared is needed.
- **`EINVAL`** also for an expected value of more than 32 bits. `futex_wake` gives `EFAULT` outside user space, and 0 for an
  address that is not mapped, as it does not look at the word.
- **A thread that cannot be made** after its id was written leaves 0 in `tid_address` and wakes who waits there, as if it had
  ended.
- **A wake that has been counted** is never lost: the numbers `futex_wake` gives add up to the waits that return 0
  (`futex-race`), unless the process is ending.
- **The mutex is not fair**, and locking it twice in one thread sleeps for ever.
- **The counter of the condition variable** wraps: a waiter held up for exactly 2^32 notifications between reading it and
  sleeping would miss them.
- **Deliberate mistakes** and the rows that failed: the word is read before entering the queue: `futex-fork`, in the second run
  of two. A waiter that finds another value drops its wake: `futex-race`, `futex-churn`. Nobody asks whether to leave before
  sleeping: `futex-end-*`, `futex-last`, `futex-churn`. No wake at `tid_address`: `futex-hand-over` and every row that joins.
  `count` is ignored: `futex-order`, `futex-race`, `futex-churn`. Without the two barriers around the queue nothing failed, in
  three runs each under TCG and HVF, as the first point explains.

## P3.4: pipes

System calls:

- 28 `pipe(fds)` writes two u32 descriptors: the end to read, the end to write.
- 29 `dup(old, new)` makes `new` (0 to 63) the same object as `old` and gives `new`. What was there is closed.
- `read` and `write` work on every descriptor whose object allows it, otherwise `EBADF`. `lseek` on a pipe or the
  console gives `ESPIPE`, `getdents` `ENOTDIR`.

**Descriptors.** An object is a file, a pipe end or the console. 0 to 2 are ordinary descriptors that start as the
console, so they can be closed and replaced. Reading the console gives end of file for now. `fork` copies the table,
`exec` keeps it, and a program made with `spawn` gets the caller's 0 to 2 and nothing else.

**The pipe.** A ring of 16 KiB in page frames, not in the heap. The state (position, length, which ends are open, who
sleeps) is pure code in `crates/pipe`, behind a spinlock. Each end is one counted object, shared by `dup` and `fork`;
dropping the last reference closes that end and wakes the other side. Ends are dropped with no lock held.

- **Reading** gives what is there, at least one byte, or 0 once it is empty and the end to write is closed. A sleeping lock
  on the reading side is held while bytes are copied out, and they leave the ring only after that, so a bad address
  loses nothing and two readers never get the same bytes.
- **Writing** goes in pieces of up to 4096 bytes. A piece is copied in from the program first, then enters the ring whole
  as soon as there is room for all of it. So writes of up to 4096 bytes are never mixed with others. With the
  end to read closed: `EPIPE`, or the number of bytes written before that.
- **Sleeping** holds no lock. The thread puts itself on the pipe's list in the step that finds nothing to do, and asks
  whether it must leave its process before it sleeps and when it wakes. The list can be refused memory; then the
  thread looks again after a millisecond. A change wakes all sleepers of the other side, who look again.

**Details decided before the code** (2026-12-29):

- The lowest free number is given out, so 0 to 2 as well once they are closed. `dup(n, n)` gives `n`; `new` above 63 is `EBADF`.
- `write` to a file, and any call on a number that is not open, is `EBADF` (until now `write` gave `EINVAL`). A length of 0 gives 0.
- `fstat` on a pipe or the console: inode 0, size 0, mode `0o010600` or `0o020600`.
- Bytes go through a kernel buffer of 4096 in both directions, and the copy between it and the ring is made under the pipe's
  spinlock. So no program's address is touched under a spinlock.
- The lock of the reading side is never held while sleeping for data: another process may wait for it, and must stay killable.
- `write` on a pipe goes on until everything is written. It runs with interrupts on and looks before every piece whether
  the thread must leave.
- New errors: `EPIPE` (-32), `ESPIPE` (-29).
- One `read` from a pipe gives at most 256 KiB, as from a file, so that a fast writer cannot keep a reader in the kernel.
- If the shell cannot start one program of a pipeline, the one before it gets `EPIPE` and the one after it the end of the data.

**Shell:** `run a | b`, with arguments. The shell makes the pipes, gives each program its ends as 0 and 1, and keeps none.

## P3.5: signals

- Interrupt (2), kill (9), terminate (15), child-exit (17), with Linux's numbers. Kill cannot be caught. By default the first
  three end the process and child-exit is ignored. `wait` reports the signal number.
- `kill(pid, signal)`, `signal_action(signal, handler)`, `signal_mask(...)`, `signal_return()`.
- Delivery on the way back to EL0, to one thread that does not block the signal: registers and FP state
  are saved on its user stack and the handler runs. If the stack cannot be written, the process ends.
- `signal_return` takes the registers from user memory, which may hold anything: the processor state is restricted
  to EL0 with interrupts on, as `resume_user` does.
- Every sleeping call (`wait`, sleep, input, futex, pipe) can be interrupted and then gives `EINTR`. It is not
  restarted. Disk reads finish first.
- `fork` copies handlers and mask, not pending signals. `exec` sets handlers to default.

## Not included

Shared memory between processes, `poll`, signals for faults, `SIGPIPE`, job control beyond Ctrl-C, moving
threads between CPUs, priorities for programs.

## Tests

Each step gets host tests for its pure parts, `fstest` rows in QEMU, and a run on the Mac's cores (HVF), as
QEMU's emulation hides most ordering and translation mistakes. Rows that matter most:

- Threads on different CPUs write to one page while another thread forks in a loop: no write is lost, and the
  child sees nothing written after the fork returned.
- `exec`, `exit`, a fault and a kill, each while other threads run, sleep, or read the disk: all threads gone, nothing
  lost, one status.
- `unmap` while another thread uses the page: that process is killed or gets `EFAULT`, no other is touched.
- Futex: a mutex and a queue under load from 8 threads on 4 CPUs, with a deadline to catch a lost wake-up.
- Pipes: 100 MB through a pipe with a checksum, ends closed at every moment.
- Signals: at every point of a program that checks all its registers; a hostile `signal_return` frame.
- Deliberate mistakes put into the code: copy before invalidation, no invalidation, no barrier in the futex, one thread not
  waited for in `exec`. The report says which rows catch each.

P3 is done when these pass, the full suite passes, and an independent review finds no way for a process to reach
another's memory.

## Order

P3.0, P3.1, P3.2, P3.3, P3.4, P3.5: one branch, one commit per step, `fstest` after each and the full
suite before each commit. P3.1 and P3.2 carry the most risk. Threads are not offered to programs before both are in.
