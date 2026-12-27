# Threads, futexes, pipes and signals (P3)

Status: approved on 2026-12-27 with the recommendations below; P3.0 implemented. Plan step P3 in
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
- `unmap(addr, len)`: whole pages of such mappings. Translations go on all CPUs before the
  frames are freed.

## P3.2: threads

- `thread_create(entry, stack, arg, tls, tid_address)` gives the thread's id. The caller provides the stack.
  FP registers start at zero, `TPIDR_EL0` = `tls`.
- `thread_exit()` ends only the caller. The kernel then writes 0 to `tid_address` and wakes a futex there,
  which is how `join` works (as on Linux).
- A process ends when a thread calls `exit`, faults or is killed, or when its last thread ends. The first cause
  sets the status. The other threads are woken from sleep, or interrupted on their CPU, and leave at their next return
  to EL0. The last one to leave does the work of `finish`, and only then does the parent see the status.
- `fork` copies only the calling thread, as POSIX says. A lock held by another thread stays locked in the child.
- Limits: 64 threads per process, 512 in the system (every timer tick walks the thread table).
- Boot argument `threads=N`: the most threads of one process, 1 to 64. `threads=1` turns multithreading off, to
  tell whether a fault comes from it.

## P3.3: futexes

- `futex_wait(address, expected, timeout)` sleeps if the 32-bit word still has the expected value;
  `futex_wake(address, count)` gives how many it woke.
- The key is (address space, address). An address space gets a number that is never reused, unlike its
  ASID. No memory is shared between processes, so there is no shared kind.
- No lost wake-up: the waiter first enters the queue, then reads the word, then sleeps. The waker first changes the
  word, then looks at the queue. Each side needs a full barrier (`DMB ISH`) in between. The word cannot be read under the
  queue's lock, as reading user memory may fault.
- The word is read with one 32-bit load. The present user copy goes byte by byte and could see half a
  change, so `kcore::user` gets a new primitive.
- `user/ulib`: mutex, condition variable, spawn and join on top.

## P3.4: pipes

- `pipe(fds)`: 16 KiB buffer in page frames, not in the heap. Writes of up to 4096 bytes are not mixed with others.
- Reading an empty pipe sleeps; with no writer left it gives 0. Writing a full one sleeps; with no reader
  left it gives `EPIPE`.
- Descriptors 0 to 2 become ordinary ones that start as the console, so they can be closed and
  replaced. `dup(old, new)` replaces one. Reading the console gives end of file for now.
- A descriptor's object is a file, a pipe end or the console. A sleeping pipe call holds no lock.
- Shell: `run a | b`.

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
