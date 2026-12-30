# Users and permissions (P4)

Status: **approved on 2026-12-29** after one revision, with the decisions below. Plan step P4 in
[`driver-and-linux-parity-plan.md`](../plans/driver-and-linux-parity-plan.md); how far it is: [`progress.md`](../plans/progress.md).
Builds on [`filesystem.md`](filesystem.md), [`processes-from-disk.md`](processes-from-disk.md) and
[`threads-pipes-signals.md`](threads-pipes-signals.md). Linux is quoted from v6.12. "Ordinary" means any user but 0.

## Goal

Every process belongs to a user. The kernel uses that to decide which files it may open, which programs it may start,
which processes it may signal, who may use the screen and the input devices, and how many processes one user may have.

A process that has given up user 0 can never get it back, and neither can any process it makes afterwards.

## Decisions

| # | Question | Decided | Not chosen |
|---|---|---|---|
| 1 | One user ID per process, or three (real, effective, saved)? | One. Giving up rights is one step and final | Three: needed to switch back and forth, or for 2 |
| 2 | Programs that run as the owner of their file (set-user-ID)? | No, the bits are ignored. Who needs more rights asks a service started by user 0 | Yes: every such program must withstand a hostile caller |
| 3 | Who may use the screen and the input? | User 0; the owner of the screen may also read the input | Anyone |
| 4 | Whom may a program signal? | Every process of its own user; user 0 all | Only its descendants |
| 5 | As which user does the shell's `run` start programs? | 1000; `as USER[:GROUP]` chooses | User 0 |
| 6 | May ordinary programs print only plain ASCII to the console? | Yes | Everything: a terminal's replies would be typed into the shell |
| 7 | `kill user USER` in the shell? | Yes | One pid at a time: a program that keeps forking outruns it |
| 8 | A close-on-exec flag? | No, a helper in `ulib` | A flag for each descriptor |
| 9 | What may it cost? | 5%, and `getpid` on four CPUs at least 3.0 times one CPU | |
| 10 | The serial shell on the phone? | Stays for development. **To be decided before the phone holds real data** | |

## The IDs

`crates/cred`, new, pure code without `unsafe`:

- `Credentials`: user (u32), group (u32) and up to 16 further groups, stored inline, no heap. `u32::MAX` is no ID.
- `may_access(&Credentials, owner, group, mode, Access)`, with `Access` being read, execute (a file) or search (a directory).
- `may_signal(from, to)`.

They belong to the process and lie in its entry in `crates/proctable`, with a counter of changes, under the lock of the
table (`PROCS`). They are never cached in a thread, so there is no stale copy.

The kernel knows numbers only. Names and passwords are a matter for programs, later.

### System calls

| Number | Call | Result |
|---|---|---|
| 34 | `get_ids(buf)` | writes the record below; 0 or `EFAULT` |
| 35 | `set_ids(buf)` | sets all IDs in one step; 0, `EFAULT`, `EINVAL`, `EPERM` unless the caller is user 0, `EINTR` if the thread must leave |

The record is 80 bytes, little-endian u32s: user, group, number of further groups, 0, then 16 places for groups. `EINVAL`: more
than 16 groups, an ID of `u32::MAX`, or anything but 0 in the fourth word. Places beyond the number are not looked at.

- One call instead of `setgroups`, `setgid` and `setuid`: with three, the order matters, and forgetting the first one
  leaves the groups of user 0.
- An ordinary user may change nothing, not even leave a group: a file can be closed to a group and open to all others,
  so leaving can give rights. Linux restricts `setgroups` too (`may_setgroups` in `kernel/groups.c`).
- `set_ids` does not fail because the new user has too many processes. Linux leaves that error to the next `execve`, as
  too many programs do not look at the result and would go on as root (`flag_nproc_exceeded` in `kernel/sys.c`).

## 1. Who may choose IDs

**Threat:** an ordinary user obtains user 0 or another user's IDs.

**Rule:** only two things choose IDs: `set_ids` called by user 0, and the kernel itself when it starts a process.

| Path | Code | IDs of the result |
|---|---|---|
| `fork`, `spawn` | `sys_fork`, `sys_spawn`, `Table::insert` | The parent's; the call has no argument for them |
| `exec`, `thread_create` | `sys_exec`, `Table::add` | Unchanged |
| `set_ids` | `sys_set_ids` | Any, if the caller is user 0; otherwise `EPERM`, even for its own IDs |
| Boot, tests | `process::spawn`, `spawn_path` | User 0, passed explicitly |
| Shell `run` | `shell::start_stage`, `spawn_in_job` | 1000 |
| Shell `as USER[:GROUP]` | the same | As typed; the group is the same number unless given |

- **The serial console is equivalent to root.** `as`, `run`, `kill`, `bind` and `poweroff` are kernel code that reads the
  UART. No system call reaches them. The kernel command line and the root disk are trusted in the same way.
- `as` takes decimal numbers only. A missing or bad number starts nothing, and never falls back to user 0.
- The path of the program is checked with the rights of the user it is started for.
- **Console output.** Terminals answer some sequences, and the answer arrives as if typed
  ([xterm control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html): reports of the cursor and the window). So
  for an ordinary caller `write_console` replaces everything but printable ASCII, newline and tab with `.`, as the
  shell's `cat` does. The IDs of the writer count, not of whoever opened the descriptor.

**Accepted when**

- [x] every path above is tested from an ordinary user, and none gives other IDs;
- [x] in the random test of the process table an ordinary process never changes its IDs, and every process it makes has the same ones
  (a child made before the change keeps user 0, see section 2);
- [x] bad arguments of `as` start nothing;
- [x] no escape byte of an ordinary program reaches the UART.

## 2. One step for all threads

**Threat:** a thread uses old rights after another thread has given them up.

`set_ids`, in this order:

1. Copy all 80 bytes once into an array of the kernel (`EFAULT`). The program's memory is not read again.
2. Check that copy (`EINVAL`). If another thread writes the record meanwhile the copy may be a mix, but what was checked is
   what is applied.
3. Take the sleeping lock of the process (`Process.lock`).
4. Under one hold of `PROCS`: `EINTR` if the thread must leave, `EPERM` if the caller is not user 0; otherwise replace all IDs and
   raise the counter. Nothing here allocates or can fail half way.

The change takes effect in step 4.

| Call | Takes effect | If a `set_ids` comes first |
|---|---|---|
| `open` | The descriptor is added, under `PROCS`, if the counter is as it was | Starts again with the new IDs |
| `spawn` | The child is added, the same condition | Starts again, descriptors 0 to 2 included |
| `exec` | `begin_exec`, the same condition | Starts again. A `set_ids` after it gets `EINTR` |
| `fork` | The child is added; the process's lock is held from the copy of the memory to here | Wholly before or after |
| `fb_map` | Under the process's lock | Wholly before or after |
| `kill` | One hold of `PROCS` looks at both processes and delivers | The new IDs count |
| `read_input` | Rights are asked before each look at the queue, and again before the copy to the program | `EPERM`; events already taken are lost |
| `fill_rect` | At its check | One rectangle that was allowed may still appear |
| `read`, `getdents`, `fb_flush` | No look at the IDs; they use a right already held | Go on |

- So an operation that began earlier has either finished before the change, or is judged by the new IDs.
- A child added before the change keeps user 0. A program that wants none gives up its rights before it makes processes.
- Starting again ends: each time needs another successful `set_ids`, and after giving up user 0 there is none. It also looks
  whether the thread must leave.
- Lock order: the process's lock, then `PROCS`. `exec` does not take the process's lock, as the threads it waits for may need it.

**Accepted when**

- [x] host tests pass for all orders of `set_ids` with adding a child, a descriptor or a thread, and with `begin_exec`, `end` and `kill`;
- [x] in 10,000 rounds on four CPUs no child with the new IDs has a descriptor that was closed, or memory that was wiped, before the
  change;
- [x] after `set_ids` has returned, the number of protected files that are open never grows;
- [x] no program from a file of user 0 alone ever runs as the ordinary user;
- [x] without the look at the counter, or without the longer hold in `fork`, a test fails. The gap in `fork` was never hit by chance in
  5,000 rounds, so the tests can make the kernel wait in it (`process::RACE_PAUSE_US`).

## 3. What stays and what is handed on

**Threat:** rights that stay unnoticed after a change of IDs.

| Right | `set_ids` | `fork` | `spawn` | `exec` | Ends |
|---|---|---|---|---|---|
| Descriptors 0 to 2 | Kept | Shared, with offset | Shared, with offset | Kept | Last copy closed |
| Descriptors 3 and up | Kept | Shared, with offset | **Not handed on** | **Kept** | Last copy closed |
| Mapped screen | Kept | No | No | Lost | Address space dropped |
| Input, as user 0 | Lost | By the child's IDs | By the child's IDs | Kept | With the IDs |
| Input, as owner of the screen | Kept | No | No | Lost | With the screen |

- A descriptor is a right in itself: that is how a service hands over one file.
- There is no close-on-exec. `ulib` has a helper that closes everything from a number up, for use before `set_ids` and `exec`.
- The screen belongs to a pid (`displays::claim`) and is released by the address space once its translations are gone. It is
  taken away by ending the owner. A display in use cannot be unbound (`Busy`).
- The next owner of the screen sees the old pixels. Only user 0 can map it, so that is accepted.

**Accepted when** (`user-inherit`, `user-devices`)

- [x] every cell of the table has a check;
- [x] a file of user 0 opened before the change stays readable, in a forked child too, while opening it again gives `EACCES`;
- [x] an owner of the screen that gave up user 0 can flush and read input; after `exec`, exit or kill it can do neither, and
  another process can claim the screen;
- [x] a reader asleep in `read_input` while its process gives up user 0 gets no event.

## 4. Threat model and exhaustion

**Trusted:** the console, the kernel's command line, the root disk and user 0. **Not trusted:** ordinary programs, also several
users working together.

P4 protects the contents of files, IDs, processes of other users, input and the screen. **It does not guarantee that the system
stays available.** For every ordinary user:

| Limit | Value | Beyond it |
|---|---|---|
| Processes, finished ones not yet waited for included | 64 | `EAGAIN` from `fork` and `spawn` |
| Threads in all its processes | 256 of the system's 512 | `EAGAIN` from `thread_create` |
| Table entries only user 0 and the kernel may use | the last 32 of 256, of which 16 stay for the kernel alone | `EAGAIN` |

The numbers are choices, not measurements. The exact check is made in the step that adds the process or thread.

These limits do **not** keep a user from using up physical memory (32 MiB of mappings per process), the kernel's heap (4 MiB in all),
pipes, open files, or the time of disk, CPUs and console. Others then get `ENOMEM`, or are ended when a shared page cannot be
copied. Accounts of memory per user are not needed for what P4 protects, so they are not part of it.

**What is kept free**

- **Entries:** the last 16 for the kernel (`spawn-storm` tests it), the 16 before them for user 0.
- **ASIDs:** there are 255. Programs may hold 240 entries, and each thread that loads a program for `exec` or `spawn` holds one more
  address space. So the entries of the kernel can become useless. Programs are refused the last 8.
- **Heap and frames:** the entries do not help there; the shell's `run` is refused as well (`heap_reserve`).
- **The heap's reserve counts whole free blocks of 2 KiB**, not free bytes. An address space, a thread and map nodes are allocated
  without a way to be refused, and each fits a block (checked when the kernel is built). Measured before that: users who only
  made pipes and forked left 531 KiB free, more than the reserve, but no piece larger than 512 bytes, and the kernel panicked.
- **Who asks the reserve, and when.** Lists that grow ask for 1/8 of the heap to be left, before they take the memory. What cannot be
  refused asks again after the last sleep before it. ext2, whose buffers are held while the disk works, stops at 1/16. Without this,
  readers of a large file took the usable reserve down to 0 bytes in one of three boots (without a panic); with it about 250 KiB stayed.
  Small buffers of a single call that can be refused do not ask: the registers and descriptors of `fork`, arguments, paths, waiters.

**So recovery means ending processes, not starting one.** Ending one allocates nothing.

- Ctrl-\ ends a whole job in the foreground in one step. `kill user USER [SIGNAL]` does the same for all processes of a user, under
  one hold of `PROCS`, as `signal_job` does. A process that is ending gets no child, so none escapes.
- `ps` made its list with an allocation that cannot be refused, under the lock (`process::list`). Now `ps` and `threads` look up one
  entry after the other and allocate nothing.
- What the kernel starts for a user counts for the limit but is not refused by it.

**Accepted when** (`user-limit`, `user-recovery`)

- [x] ordinary users use up entries, threads, ASIDs, heap, frames and pipes, one at a time. Each time `kill user` ends them all within
  5 seconds, `ps` does not panic, and `run` works afterwards;
- [x] with only entries or ASIDs used up the kernel can start a program without ending any;
- [x] the limits are exact with four CPUs competing.

## 5. Files and ext2

As on Linux (`acl_permission_check` and `generic_permission` in `fs/namei.c`), without ACLs:

1. The owner is judged by the owner's three bits only, a member of the file's group by the group's only, everybody else by the
   last three. So an owner without the read bit is refused, even if all others may read.
2. User 0 may read every file and search every directory. It may execute a file only if at least one of the three execute bits
   is set.

| Call | Needs |
|---|---|
| Every path | Search (x) on each directory in which a name is looked up, `.` and `..` included, the root too |
| `open` | Read on the file or directory |
| `spawn`, `exec` | Execute on the file. Not read: a program may be startable and yet not readable |
| `read`, `lseek`, `fstat`, `getdents` | Nothing: the descriptor is the right |

- Refused: `EACCES` (-13), a new `vfs::Error::Denied`. "Not a directory" comes before it, and so do the kinds that `spawn` and
  `exec` refuse.
- `vfs::walk`, `fs::open` and `fs::lookup` take the credentials as an argument, so a new caller in the kernel has to say on
  whose behalf it asks. The kernel's own reads pass `Credentials::ROOT`.
- The check uses the inode that is then opened, so nothing can be exchanged in between. No further disk request is needed.

**ext2. Threat:** a wrong owner gives access.

- The low halves of user and group are at bytes 2 and 24 of the inode, the high halves at 120 and 122 (ext2 specification, "Inode
  Table" and "Inode i_osd2 Structure: Linux"; Linux `ext2_iget` joins them the same way).
- **Deliberate restriction:** a disk whose creator (`s_creator_os`, byte 72 of the superblock) is not Linux (0) is refused at
  mounting, with an error of its own that shows the value. The specification defines the high halves for each system
  separately. Linux's ext2 does not look at that field. Such a disk can be made again with `mke2fs -o linux`.
- An owner of `0xFFFFFFFF` is nobody; the file can still be read through its other bits.
- `fstat`'s record stays 32 bytes: user and group take the place of the reserved u64 at its end.
- **The test disk:** `mke2fs -d` keeps the owner of the files on the Mac (501:20), so `make-root-image.sh` sets every owner and mode with
  `debugfs` and then checks them. Programs there that lacked an execute bit get one.

**Accepted when**

- [x] host tests compare all 512 modes, for owner, group, further group, others and user 0, for files and directories, with a second, plain
  version of the rule;
- [x] the IDs 0, 65535, 65536 and `0xFFFFFFFE` read back exactly, user and group separately, on disks of revision 0 and 1;
- [x] creators 1 to 4 and `0xFFFFFFFF` are refused;
- [x] the tests with damaged and random metadata also change the creator, the owners and the mode, without a panic;
- [x] two builds of the test disk are identical, and an unexpected owner fails the build.

## 6. Signals and devices

`kill` is allowed to the process itself, to user 0, and between processes of the same user; otherwise `EPERM`. With one ID
per process that is the whole of Linux's rule (`kill_ok_by_cred` in `kernel/signal.c`) but for `SIGCONT`, which does not exist here.

- A parent that gave up user 0 cannot signal children it started before as user 0. It can still `wait` for them.
- Ctrl-C, Ctrl-\, the shell's `kill` and the signal for an ended child come from the kernel and reach everyone.
- As on Linux, `kill(pid, 0)` tells anyone whether a pid exists.

| Call | Allowed to |
|---|---|
| `fb_map`, `fill_rect` | User 0 |
| `fb_flush` | The owner of the screen |
| `read_input` | User 0 and the owner of the screen |
| `display_info`, `clock` | Everyone |

Otherwise `EPERM`.

## 7. Leaks and speed

**Leaks.** Not one byte, frame, ASID, open file, pipe or table entry is lost per round, after: `EACCES` at every level of a path and from
`spawn` and `exec`; every error of `set_ids`; `EAGAIN` at each limit; calls that started again; an allocation refused at each step.

**Speed.** The first commit adds only benchmarks, so that both versions can run them.

| Measurement | Limit |
|---|---|
| `syscall_null`, one CPU | At most 5% slower |
| `scale_getpid`, four CPUs | At least 3.0 times one CPU |
| `open_nested` (five directories deep) | At most 5% slower, **and not one disk request more** |
| `proc_spawn_exit`, `spawn_path` (a program from disk) | At most 5% slower |

- `scripts/bench-versions.sh --hvf`, 20 boots of each version in turn, medians. First the base against itself: if that differs
  by more than 2%, the measurement is not used.
- It fails if a median is over 5% slower and the middle halves do not overlap, in two separate sets. Over 5% with an
  overlap: again with 40 boots.
- **Result, 2026-12-30:** all within the limits ([benchmarks](../testing/benchmarks.md), "P4"). One value without a limit became slower:
  a futex turn with two CPUs at once, by 22%; its cause is not proven.
- Unchanged code differed by about 3% between builds here, so a tighter limit would fail by chance. Nothing is measured on the phone.

## Differences from Linux

| Here | Linux v6.12 |
|---|---|
| One ID per process, shared by its threads | IDs per task (`Documentation/security/credentials.rst`), several kinds of user ID |
| Calls are judged again if the IDs change meanwhile | `fork` copies the IDs first, then files and memory (`kernel/fork.c`, lines 2238, 2362, 2374) |
| Set-user-ID bits always ignored | Used unless `nosuid` or `no_new_privs` (`bprm_fill_uid` in `fs/exec.c`) |
| One `set_ids`, for user 0 only | Separate calls, some open to ordinary users |
| Input goes with the screen | Per open device, with `EVIOCREVOKE` (`drivers/input/evdev.c`) |
| The creator of an ext2 disk is checked | Not looked at by `fs/ext2` |

**Mistakes that were there before P4, fixed with it:** ASIDs can run out for the kernel; `ps` can panic when the heap is full; the
owners on the test disk depend on the machine; programs can make the kernel panic through gaps in the heap (section 4). The first two
were found by reading, and each got a failing test first. The last was found by the test `user-recovery`.

## Shell

- `run` is `as 1000`. `as USER[:GROUP] PATH [ARGS...] [| ...] [&]`, with no further groups.
- `ls` shows mode, user and group. `ps` shows the user. `ls`, `cat` and `kill` are the kernel's own and are not restricted.

## Not included

Writing files (so no write permission, `umask`, `chmod`, `chown`), set-user-ID programs, ACLs, capabilities, login, names and
passwords, user namespaces, accounts of memory per user.

## Steps

One branch, `feat/p4-users`, a commit for each step. Host tests and one fast run with four CPUs after each; one CPU, emulation,
the full suite and an independent review once at the end.

1. Benchmarks only: `open_nested`, `spawn_path`.
2. IDs, the two calls, inheritance, signals and limits, with the race tests.
3. ext2 owners, file checks, the test disk.
4. Screen, input, console filter, shell, recovery.
5. Deliberate mistakes, full suite, measurements, review.

P4 is done when every "accepted when" item holds and the review finds no way for a user to get the rights of another.
