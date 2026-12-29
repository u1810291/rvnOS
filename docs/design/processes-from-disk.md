# Programs from disk: spawn, wait, exec, fork (P2)

Status: design for plan step P2 in
[`driver-and-linux-parity-plan.md`](../plans/driver-and-linux-parity-plan.md). P2.1 to P2.5
implemented. Files are read through the layer of
[`filesystem.md`](filesystem.md).

## What was wrong before (fixed)

- **Instruction cache.** The loader wrote program text through the data cache and never told the
  instruction cache. QEMU's TCG does not model this, so no test there can fail. On a real core a
  reused frame could run old instructions. After writing executable pages the kernel must clean the
  data cache to the point of unification, invalidate the instruction cache on all CPUs, and
  synchronise (Arm ARM, "Synchronization and coherency issues between data and instruction accesses").
- **`TPIDR_EL0`** can be written at EL0 but was not saved at a context switch, so one process saw
  another's value.

## Arguments and names

Every program gets the same start: `x0` = argc, `x1` = the address of argv (argc pointers, then a
null pointer), every other register zero. argv is at `sp`, which is 16-byte aligned; padding and
the strings are above it, up to the top of the stack (`crates/proc`, `stack_image`). The kernel's
own callers pass `init` its test mode as argument strings (`[name, mode, aux]`, decimal), so there
is one convention; without a mode it runs its session mode. Limits: 64 arguments, 16 KiB in total
with the NULs.

In system calls arguments travel as one block of NUL-terminated strings (address, length). A process or thread
name is the last path component, at most 15 bytes, stored inline (`Name`, `Copy`), so
the panic report still allocates nothing.

## Loading

The file is read piece by piece (`elf::Source`), so its size has no limit and no kernel buffer
depends on it (P3.0). `elf::parse` reads the headers and the dynamic table through small buffers
on the stack. The loader maps zeroed pages and copies each segment's bytes, then the
relocations, through one 64 KiB buffer, taken before anything else (`ENOMEM` if refused). The
file is closed before the process starts. A path that is not a regular file is refused.
Nothing checks the execute permission yet (P4).

The file is untrusted. Refused before anything is mapped (`crates/elf`): more than 16 loadable
segments, segments spanning more than 64 MiB, overlapping or sharing a page, file bytes past the
end, writable and executable, an entry point outside code, a dynamic table of more than 4096
entries. A segment may not reach the page below the stack. Each relocation is read once, and
checked (type, symbol, target in a writable segment) as it is applied, so that a second read of
the file cannot differ from what was checked; a bad one is therefore found after the pages are
mapped. A load that fails part way drops the address space, which frees it. A failed disk read
gives its own errno, not `ENOEXEC`.

After the last write the loader calls `AddressSpace::sync_instructions`.

## Parents, wait and removal

- A process has a parent: another process, or the kernel (`init`, the tests).
- When a process ends its entry keeps only its status. `wait(pid or -1, status address)`
  gives the caller a finished child's status and removes the entry. With no such child: `ECHILD`.
- When a parent ends, its finished children are removed at once and running ones become orphans, removed as
  soon as they end. The kernel's children stay until `process::reap`, as tests read
  their status.
- `wait` sleeps. Looking for a finished child and registering to be woken happen under one lock, as in
  the input class. A kill wakes it: `EINTR`, then the process ends.
- If the status address is bad, `EFAULT` and the child is not removed.
- Status word: exit code (low 8 bits) << 8, or 9 for a killed process: the Linux layout.
- `init` does not adopt orphans: they are removed as they end.

As implemented (`crates/proctable`, `kernel/src/process.rs`):

- The table holds at most 256 entries, running and finished together. A process's `spawn` or
  `fork` gets `EAGAIN` once 240 exist, checked before the file is read and again at insert: the
  last 16 are for children of the kernel (the shell, boot, tests). With 255 ASIDs and at most 240
  processes started by programs, some are left for `exec`. This does not stop one program from
  keeping other programs from starting others: per-user limits are plan step P4.
- An entry nobody can ask for is first marked dead (invisible to every lookup) and then taken out
  one at a time, so ending a process allocates nothing.
- The shell waits for the programs it started, or with `&` reaps them before each prompt and at the
  next `run`, and says once how each ended. Kernel tests and benchmarks reap what they spawn.
- `spawn` is also refused (`ENOMEM`) while less than an eighth of the kernel heap is free, as some
  of what a start allocates cannot be refused (see "Kernel heap" below).
- The scheduler's table holds only threads that exist, sorted by id (ids are never reused). It used
  to keep a slot for every thread ever made, which every timer tick walked. `Scheduler::reserve`
  makes room fallibly, also in the run queue for every thread that could be woken into it.

## Kernel heap

The heap is at most 4 MiB. These allocations of a process start cannot be refused by stable
Rust, and end in a panic when the heap is empty: the `Arc` of the thread (about 200 bytes) and of
the address space (about 100), the thread's FP state (544), nodes of the thread maps, also of the
map from thread to process (a few hundred bytes each), the entry-point list (16 bytes, once per
entry point), and, on opening a file, the `Arc`s of the file and its inode. A user page's
reference count is not among them: `kcore::try_arc::TryArc` can be refused.

To keep room for them:

- A process is started only while an eighth of the heap is free, asked before the file is read
  and again before the address space is made.
- A buffer whose size a program or a disk chooses (paths, argument blocks,
  `read` and `getdents` buffers) is made by `memory::large_buffer`: it must leave an eighth free,
  and one lock makes the check and the allocation one step among CPUs.
- Mapping pages and `fork` are refused below the same eighth. A copy on write is refused only
  below a sixteenth: a refusal there kills the writer, who may not be the one who filled the
  heap, and a copy's record is small.
- The ELF load plan has a fixed bound: relocations are read from the file, not stored. So has
  the load buffer (64 KiB), whatever the program's size; it is refused like the buffers above.

Limits: these are checks, not an account per process, so one program can still make others'
calls fail with `ENOMEM`. A large buffer needs a run of free heap, not only enough free bytes.
Until P3.0 that included the whole program file, so a program that loaded on a fresh boot could be
refused after large loads.

A kill sent before a new process's thread has run is seen by the thread before it would enter EL0,
and it ends without doing so. `sleep_ms` is cut short by a kill, also by one sent just
before the sleep begins.

## exec

`exec(path, args)` builds the complete new address space first: file, segments, stack, arguments.
Any failure up to there leaves the caller running unchanged. Then, with nothing left that can fail:

1. The thread switches to the new address space (TTBR0, under masked interrupts).
2. The old one is dropped: its TLB entries go before its frames and ASID are reused. A framebuffer
   mapped in it is released by that drop, after the mapping is gone (P3.1). Mapped ranges go with it.
3. The process and thread take the new program's name; FP/SIMD registers, FPSR, FPCR and
   `TPIDR_EL0` are zeroed.
4. The trap frame is replaced: entry, stack, argc, argv, all other registers zero.

Open files stay open with their offsets; the pid, parent and children stay the same.

As implemented (`kernel/src/process.rs`, `crates/kcore/src/thread.rs`):

- A thread's address space is behind a lock. Only the thread itself replaces it
  (`replace_address_space`: reference and TTBR0_EL1, root and ASID in one write, then ISB, with
  IRQs masked). Nothing on the CPU uses the old tables after that, and no other CPU runs them, as
  the process's other threads have left by then (P3.2); dropping them invalidates the old ASID on all
  CPUs before reuse.
- The file is read and loaded with IRQs enabled. The caller keeps its old address space
  meanwhile, so one more ASID and its frames are needed (`EAGAIN`, `ENOMEM`). No process entry is
  made: a full table does not matter. The kernel heap reserve of `spawn` applies.
- A process killed during the load does not switch: it ends on the way back to EL0.
- Arguments and errnos are those of `spawn`.

Difference from the design above: none in behaviour.

## fork

- Each user page is a reference-counted `UserPage` that frees its frame when the last address space
  drops it. An address space keeps a sorted list of (address, page, intended attributes).
- `fork` gives the child the same pages. Pages meant to be writable become read-only in both. The
  parent's TLB entries are removed before `fork` returns.
- A write fault on such a page: if this address space is the only holder, the page becomes
  writable again. Otherwise it is copied. Replacing a frame changes the output address, so the entry is
  first made invalid and its TLB entry removed on all CPUs (break-before-make, Arm ARM).
- The kernel's own copies to user memory (`copy_to_user`) meet the same fault at EL1. The same function
  resolves it before the copy's fix-up gives `EFAULT`.
- Out of memory while copying: the process is killed ("out of memory"); a kernel copy gives `EFAULT`.
- The child gets the parent's registers with `x0` = 0, its FP state and `TPIDR_EL0`, and shares the
  open files including their offsets. Its descriptor table is its own.
- A mapped framebuffer is not inherited: shared mappings are not in the page list.

Since P3.2 a process can have several threads ([`threads-pipes-signals.md`](threads-pipes-signals.md)).
`fork` copies only the caller; the others run on, and the process's sleeping lock keeps `map`, `unmap` and
`fb_map` out meanwhile. `exec` makes them leave before it switches.

As implemented (`crates/kcore/src/mm.rs`, `kernel/src/process.rs`):

- Memory is overcommitted: `fork` needs frames only for the child's tables and kernel stack, so a
  later write, of the parent or of the child, can find none. The writer is killed; there is no
  other choice of victim.
- A write fault is a data abort with a permission fault status, `WnR` = 1 and `CM` = 0
  (`crates/mm/src/fault.rs`). TBI is off for TTBR0, so `FAR_EL1` needs no masking.
- The sole-holder test is `TryArc::get_mut`. No second holder can appear while the writer runs:
  only `fork` of the same address space clones from its list.
- A store can cross into a second shared page. `FAR_EL1` then holds an address in the page that
  faulted: Arm's description of the register (release 2026-03, in a note) says it is the lowest
  address that gave rise to the reported fault, and QEMU TCG and an Apple core under HVF do so. As
  a precaution a fault on a page already writable also resolves the next page if that one needs it;
  no test reaches this.
- Another CPU running on the same address space could go on reading the old frame if the TLB
  invalidation between the invalid and the new entry of a copy were missing. The self-test row
  `aspace-cow-threads` fails without it.
- `fork` takes the address space's lock for 16 pages at a time and serves IRQs in between. It
  invalidates the parent's ASID on all CPUs also when it fails; pages left read-only are made
  writable again by the fault path.
- The page list costs 24 bytes of kernel heap per page and address space, and a page's record a
  few tens of bytes. Both can be refused (`ENOMEM`, or the kill above); `fork` reserves the whole
  list first.
- The descriptor table is cloned fallibly (`Descriptors::try_clone`). A parent killed during `fork`
  gets no child if the kill is seen, else the child lives on as an orphan.

## Placement

A process started by `spawn` or the shell goes to the online CPUs in turn; callers in the kernel
that name a CPU keep doing so. Threads stay pinned to their CPU.

## System calls

| Number | Call | Result |
|---|---|---|
| 17 | `spawn(path, len, args, args_len)` | pid |
| 18 | `wait(pid, status, flags)` | pid; flag 1 = do not sleep, 0 if none has finished |
| 19 | `exec(path, len, args, args_len)` | does not return on success |
| 20 | `fork()` | pid in the parent, 0 in the child |

The path of `spawn` follows `open`'s rules and errnos (the path need not end in a
NUL; `args` is not looked at when `args_len` is 0). Its own errnos: `ENOEXEC` (not a loadable
program or a bad segment), `E2BIG` (too many or too long arguments), `EINVAL`
(an argument block that does not end with a NUL), `EAGAIN` (no ASID, no thread or no table
entry), `ENOMEM`, and `EINTR`, never seen, if the caller is ending. The shell's
`run PATH [ARGS...]` does the same as the call, and waits for the program.

`wait`: `pid` is -1 (any child) or a child's pid; `flags` is 0 or 1; `status` is the address of a
u32 (any alignment) or 0. `EINVAL` (other pid or flags), `ECHILD` (no such child, which includes
every process that is not the caller's child), `EFAULT` (the child stays), `EINTR` (killed while
asleep; the process then ends).

## init

After mounting, the kernel starts `/sbin/init` from the disk, with argv `["/sbin/init"]`. With no
root filesystem it starts the embedded copy without comment; if `/sbin/init` does not load, it
says why first. The `boot: started init ...` line says which one runs.

## Tests

- Host (`crates/elf`): hostile files, a source that fails at any read, each relocation read
  once, the bound of the dynamic table.
- Host: argument block parsing and the stack image; the parent and wait table as a pure structure
  (`crates/proctable`); copy-on-write decisions; page table permission changes in `crates/mm`.
- QEMU, implemented (`fstest` rows `spawn-path`, `spawn-errors`, `spawn-from-user`,
  `spawn-leak`, `wait-status`, `wait-sleep`, `wait-errors`, `wait-kill`, `orphans`, `spawn-storm`,
  `wait-race`, `tpidr`, `icache`, and boots with and without `/sbin/init`). `icache` cannot fail
  under TCG, which models no instruction cache.
- QEMU, implemented for `exec` (`kernel/src/fstest/exec.rs`): `exec-basic`, `exec-state`,
  `exec-files`, `exec-errors`, `exec-chain`, `exec-kill`, `exec-threads-of-others` (stale TLB
  entries can only show with real TLBs, under HVF) and `exec-framebuffer` (skipped without a
  display).
- QEMU, implemented for `fork` (`kernel/src/fstest/fork.rs`, `user/progs/src/bin/forker.rs`):
  `fork-basic`, `fork-isolation`, `fork-kernel-writes`, `fork-files`, `fork-exec-wait`,
  `fork-churn`, `fork-framebuffer` (skipped without a display), `fork-oom`, `fork-storm` and
  `fork-tlb`. A missing TLB invalidation between the invalid and the new entry of a copy shows in
  none of them: the stale entry is read-only, so the next write faults again and is resolved. The
  self-test row `aspace-cow-threads` catches it (P3.1).
- QEMU, limits: `spawn-heap` (large files from two CPUs; runs first), `spawn-large` (a 6 MiB
  program that checks its own contents, `user/progs/src/bin/large.rs`; one cut short and one with
  a bad relocation lose nothing), `fork-cross-page` (stores
  across a page boundary, exclusives and LSE on shared pages), `kill-at-start`, and in
  `spawn-storm` and `fork-storm` a kernel `spawn` while a program holds all the entries it may.
  The self-test row `try-arc` checks the counted pointer.
- QEMU (`fstest` with a disk holding freshly built programs, made by `scripts/make-root-image.sh`): `init` from disk;
  spawn and wait with exit status; every error of each call; exec failure leaves the caller running;
  1000 rounds of fork, exec and wait lose no frames, heap or ASIDs; parent and child do not see each
  other's writes, also when the kernel does the writing; framebuffer not inherited; kill of a waiting parent.
- HVF runs the same, as it has real caches and TLBs.

## Tasks

1. `kcore`: instruction-cache maintenance, `TPIDR_EL0`. Names, arguments, `spawn` from a path, `/sbin/init` (P2.1, P2.3). Done.
2. Parents, `wait`, removal (P2.2). Done.
3. `exec` (P2.4). Done.
4. `fork` (P2.5). Done.
