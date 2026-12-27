# Programs from disk: spawn, wait, exec, fork (P2)

Status: design for plan step P2 in
[`driver-and-linux-parity-plan.md`](../plans/driver-and-linux-parity-plan.md). P2.1 and P2.3
implemented; `wait`, `exec` and `fork` are not. Files are read through the layer of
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

The whole file is read into the heap (at most 4 MiB, `try_reserve`), then mapped by the loader.
The buffer is freed before the process starts. A path that is not a regular file is refused.
Nothing checks the execute permission yet (P4). The kernel heap is itself at most 4 MiB, so the
real limit is lower and a file close to it gets `ENOMEM`.

The file is untrusted. Refused before anything is mapped (`crates/elf`): segments spanning more
than 64 MiB, overlapping or sharing a page, file bytes past the end, writable and executable, an
entry point outside code, relocations outside a writable segment. A segment may not reach the
page below the stack. A load that fails part way drops the address space, which frees it.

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

## exec

`exec(path, args)` builds the complete new address space first: file, segments, stack, arguments.
Any failure up to there leaves the caller running unchanged. Then, with nothing left that can fail:

1. The thread switches to the new address space (TTBR0, under masked interrupts).
2. The old one is dropped: its TLB entries go before its frames and ASID are reused.
3. A framebuffer the process owned is released. Only now, as the old mapping must be gone.
4. The trap frame is replaced: entry, stack, argc, argv, all other registers zero; FP registers and
   `TPIDR_EL0` zero.

Open files stay open, the pid and parent stay the same.

## fork

- Each user page is a reference-counted `UserPage` that frees its frame when the last address space
  drops it. An address space keeps a sorted list of (address, page, intended attributes).
- `fork` gives the child the same pages. Pages meant to be writable become read-only in both. The
  parent's TLB entries are removed before `fork` returns.
- A write fault on such a page: if this address space is the only holder, the page becomes
  writable again. Otherwise it is copied. Replacing a frame changes the output address, so the entry is
  first made invalid and its TLB entry removed on all CPUs (break-before-make, Arm ARM D8).
- The kernel's own copies to user memory (`copy_to_user`) meet the same fault at EL1. The same function
  resolves it before the copy's fix-up gives `EFAULT`.
- Out of memory while copying: the process is killed ("out of memory"); a kernel copy gives `EFAULT`.
- The child gets the parent's registers with `x0` = 0, its FP state and `TPIDR_EL0`, and shares the
  open files including their offsets. Its descriptor table is its own.
- A mapped framebuffer is not inherited: shared mappings are not in the page list.

A process still has one thread, so nothing else of the caller runs during `exec` or `fork`.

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

Only 17 exists so far. Its path follows `open`'s rules and errnos (the path need not end in a
NUL; `args` is not looked at when `args_len` is 0). Its own errnos: `ENOEXEC` (not a loadable
program, a bad segment, or a file over 4 MiB), `E2BIG` (arguments), `EAGAIN` (no ASID or no
thread), `ENOMEM`. The shell's `run PATH [ARGS...]` does the same as the call.

Until P2.2 nothing removes a finished process's table entry, so a program that spawns without
end grows the kernel heap until an allocation in the kernel fails.

## init

After mounting, the kernel starts `/sbin/init` from the disk, with argv `["/sbin/init"]`. With no
root filesystem it starts the embedded copy without comment; if `/sbin/init` does not load, it
says why first. The `boot: started init ...` line says which one runs.

## Tests

- Host: argument block parsing and the stack image; the parent and wait table as a pure structure
  (`crates/proctable`); copy-on-write decisions; page table permission changes in `crates/mm`.
- QEMU, implemented (`fstest` rows `spawn-path`, `spawn-errors`, `spawn-from-user`,
  `spawn-leak`, `tpidr`, `icache`, and boots with and without `/sbin/init`). `icache` cannot fail
  under TCG, which models no instruction cache.
- QEMU (`fstest` with a disk holding freshly built programs, made by `scripts/make-root-image.sh`): `init` from disk;
  spawn and wait with exit status; every error of each call; exec failure leaves the caller running;
  1000 rounds of fork, exec and wait lose no frames, heap or ASIDs; parent and child do not see each
  other's writes, also when the kernel does the writing; framebuffer not inherited; kill of a waiting parent.
- HVF runs the same, as it has real caches and TLBs.

## Tasks

1. `kcore`: instruction-cache maintenance, `TPIDR_EL0`. Names, arguments, `spawn` from a path, `/sbin/init` (P2.1, P2.3). Done.
2. Parents, `wait`, removal (P2.2).
3. `exec` (P2.4).
4. `fork` (P2.5).
