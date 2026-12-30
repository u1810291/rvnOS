//! User processes: loading ELF programs into their own address space, running them at EL0
//! on a kernel thread, system calls, faults and kills.
//!
//! The kernel never dereferences user pointers: syscalls copy through
//! `kcore::user::copy_*_user`, which check EL0 permissions and turn faults into `EFAULT`. Any
//! other exception from EL0 kills only the faulting process.
//!
//! A process has up to [`MAX_THREADS`] threads in one address space (`thread_create`). `exit`, a
//! fault or a kill ends all of them, as does the end of the last one; the first cause gives the
//! status. Every thread leaves by itself, through [`leave`]: at its next return to EL0
//! ([`signals::before_user_return`]), where interrupts and wake-ups bring it soon
//! ([`wake_flagged`]). So none is stopped while it holds a lock or waits for a device. A system
//! call that may sleep for long asks whether to leave before it sleeps and when it wakes.
//!
//! A program starts with `x0` = argc and `x1` = argv on its stack (`proc::stack_image`), every
//! other register zero. It comes from bytes the kernel holds ([`spawn`]) or from a file
//! ([`spawn_path`], the `spawn` call), which is read piece by piece: no kernel buffer depends on
//! the file's size.
//!
//! `fork` makes a child that shares the caller's pages copy-on-write (`kcore::mm`), with its
//! registers, FP state and open files, and a descriptor table of its own.
//!
//! `exec` replaces the program of a running process: the new address space is built completely
//! first, so a failure leaves the caller as it was. Then the other threads leave, and the caller
//! goes on alone.
//!
//! `map` and `unmap` give a program more pages and take them back (`kcore::mm`). Each process
//! has a sleeping lock, held by the calls that change its address space (`fork`, `map`, `unmap`,
//! `fb_map`), so that nothing changes in between. `exec` has no other thread to fear by the time
//! it switches. Memory safety does not depend on the lock.
//!
//! A signal waits in the table until a thread takes it on its way to EL0, where its handler then
//! runs ([`signals`]).
//!
//! `futex_wait` and `futex_wake` let threads of a process sleep until another has changed a word of
//! their memory. The queue is in the process table; the word is read and written with one access
//! (`kcore::user::load_u32`), never under the table's lock.
//!
//! A process is a child of the process that spawned it, or of the kernel. A parent takes its
//! child's status with `wait`; the kernel's own callers with [`reap`] (`crates/proctable`).
//!
//! Files, pipes and the console are reached through descriptors (`crate::files`,
//! `crate::pipe`); each process has its own table of them, emptied when it ends.
//!
//! Devices (K7) are reached through three calls for now: `read_input` (blocking, evdev-style
//! events), `display_info` and `fill_rect`.

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering, fence};

use cred::{Access, Credentials};
use kcore::exception::{Esr, TrapFrame, UserFault};
use kcore::mm::{
    AddressSpace, MAP_BASE, MAP_END, STACK_PAGES, STACK_TOP, USER_BASE, USER_TOP, UserMapError,
};
use kcore::sync::IrqCell;
use kcore::thread::Thread;
use kcore::try_arc::TryArc;
use mm::paging::Attributes;
use proc::{ArgBlock, ArgError, Name};
pub use proctable::Job;
use proctable::{
    AddError, BeginExec, BySignal, Changes, Exec, Futex, InsertError, Key, Left, Table, Wait, Watch,
};
use signal::Signal;
use vfs::{Descriptors, OpenFile, PATH_MAX};

use crate::files::Object;
use crate::memory;
use crate::sched::{self, Tid};
use crate::wait::SleepLock;

mod ids;
mod signals;

pub use ids::RESTARTS;
pub(crate) use ids::{Refused, with_ids};

/// The first user program (user/init), built and embedded by kernel/build.rs.
pub static INIT_ELF: &[u8] = include_bytes!(env!("USER_INIT_ELF"));
/// Where boot looks for `init` on the root filesystem.
pub const INIT_PATH: &[u8] = b"/sbin/init";
/// init's mode at boot: greet, then echo input to the screen while devices exist (keep in
/// sync with user/init/src/main.rs).
pub const INIT_SESSION: u64 = 8;

pub type Pid = u64;

/// The one buffer a program's bytes and relocations go through on their way to its pages. It is
/// also the size of the disk reads: loading `/bin/large` (6 MiB) under QEMU TCG took about
/// 360 ms with 4 KiB, 106 ms with 16 KiB and 42 ms with 64 KiB (`spawn-large`).
const LOAD_BUFFER: usize = 64 << 10;
/// How long [`wait_reap`] gives a process it has to kill.
const KILL_MS: u64 = 1000;
/// Threads of one process at most, and the default of `threads=N`.
pub const MAX_THREADS: usize = 64;
/// No program gets another thread while the scheduler holds this many: every timer interrupt
/// walks them all.
const MAX_SYSTEM_THREADS: usize = 512;

pub(crate) use ids::is_root;

/// The descriptors a program made with `spawn` gets from its parent: 0 to 2.
const STANDARD: u32 = 3;

pub mod sys {
    pub const EXIT: u64 = 0;
    /// write(fd, buf, len): the bytes written, at most 4096 per call to the console; from a caller
    /// that is not user 0 the console gets `.` for every byte but printable ASCII, newline and tab,
    /// whoever opened the descriptor. To a pipe all of them, sleeping while it is full: pieces of
    /// up to 4096 bytes enter it whole, never mixed with another's. `EPIPE` if its end to read is
    /// closed; an error after some pieces gives the bytes of those instead, and so does a signal
    /// between two pieces. `EINTR` if the first one waits for room and a signal is to be handled.
    /// `EBADF` for a file or the end to read.
    pub const WRITE: u64 = 1;
    pub const YIELD: u64 = 2;
    /// sleep_ms(ms): 0 after at least `ms` milliseconds, at most a minute; `EINTR` before that if
    /// the thread has a signal to handle. 0 gives the CPU to another thread, as [`YIELD`] does.
    pub const SLEEP_MS: u64 = 3;
    pub const GETPID: u64 = 4;
    /// read_input(buf, max): up to `max` 16-byte events (le16 type, le16 code, le32 value,
    /// le64 microseconds since kernel entry); blocks while there are none. Returns the
    /// count (0 after a wake-up without events), or `EINTR` if there are none and the thread has a
    /// signal to handle. `EPERM`, also for `read_input(NULL, 0)`, unless the caller is user 0 or
    /// owns the screen: asked before each look at the queue and before the copy, so events already
    /// taken are lost.
    pub const READ_INPUT: u64 = 5;
    /// display_info(): `width << 32 | height`.
    pub const DISPLAY_INFO: u64 = 6;
    /// fill_rect(x | y << 32, width | height << 32, 0x00RRGGBB): fills and shows a rectangle.
    /// `EPERM` unless the caller is user 0.
    pub const FILL_RECT: u64 = 7;
    /// fb_map(va): maps the framebuffer read-write at page-aligned user address `va` and makes
    /// the caller the compositor. Returns the row stride in bytes; `EBUSY` if another process
    /// owns the framebuffer, `ENODEV` without a display. Pixels are 0x00RRGGBB little-endian
    /// u32s, `width * 4` bytes per row (see display_info). Released when the process ends.
    /// `EPERM`, before any other error, unless the caller is user 0; an owner that gives up user 0
    /// keeps the screen.
    pub const FB_MAP: u64 = 8;
    /// fb_flush(x | y << 32, width | height << 32): shows that rectangle of the framebuffer
    /// (compositor only, whatever its IDs; else `EBUSY`).
    pub const FB_FLUSH: u64 = 9;
    /// clock(which): 0 = the virtual counter (CNTVCT_EL0) in ticks, 1 = its frequency in Hz.
    /// EL0 cannot read the counter itself (CNTKCTL_EL1.EL0VCTEN stays 0), so benchmarks ask.
    pub const CLOCK: u64 = 10;
    /// open(path, len, flags): a descriptor. `flags` must be 0 (read-only), else `EROFS`.
    pub const OPEN: u64 = 11;
    /// read(fd, buf, len): bytes read, at most 256 KiB per call; 0 at the end of the file. From a
    /// pipe what is there, sleeping while that is nothing; 0 once its end to write is closed;
    /// `EINTR` if there is nothing and the thread has a signal to handle.
    /// The console is always at its end. `EBADF` for the end to write.
    pub const READ: u64 = 12;
    /// close(fd).
    pub const CLOSE: u64 = 13;
    /// lseek(fd, offset, whence): the new offset. `whence`: 0 start, 1 current, 2 end. `ESPIPE`
    /// for a pipe or the console.
    pub const LSEEK: u64 = 14;
    /// fstat(fd, buf): writes the 32-byte record of `vfs::abi::stat_record`.
    pub const FSTAT: u64 = 15;
    /// getdents(fd, buf, len): whole `linux_dirent64` records; the bytes written, 0 at the end.
    pub const GETDENTS: u64 = 16;
    /// spawn(path, len, args, args_len): starts the program at `path` as a new process and
    /// returns its pid. `args` is a block of NUL-terminated strings (`proc::ArgBlock`). It gets
    /// the caller's descriptors 0 to 2, as they are, and no other.
    pub const SPAWN: u64 = 17;
    /// wait(pid, status, flags): the pid of a finished child, which is then removed. `pid` -1
    /// is any child. `status` (0: not wanted) receives a u32: `(code & 0xff) << 8`, or the number
    /// of the signal that ended it, 9 for every process the kernel killed. `flags` 0 sleeps until a
    /// child finishes, or gives `EINTR` if none has and the thread has a signal to handle;
    /// [`WNOHANG`] returns 0 instead.
    pub const WAIT: u64 = 18;
    pub const WNOHANG: u64 = 1;
    /// exec(path, len, args, args_len): replaces the caller's program with the one at `path`,
    /// arguments and errnos as for [`SPAWN`]. Returns only on failure. Open files, the pid,
    /// the parent and the children stay.
    pub const EXEC: u64 = 19;
    /// fork(): a child process that goes on from this call with x0 = 0 and everything else as
    /// the caller's (memory, registers, open files and their offsets); returns its pid to the
    /// caller. A mapped framebuffer is not inherited.
    pub const FORK: u64 = 20;
    /// map(len): `len` bytes, rounded up to pages, of new zeroed memory, readable and writable
    /// and not executable; returns its address, which the kernel chooses inside
    /// `kcore::mm::MAP_BASE..MAP_END`, with an unmapped page on both sides. `EINVAL` for 0,
    /// `ENOMEM` past `kcore::mm::MAP_LIMIT` (32 MiB) per process, without room or memory.
    pub const MAP: u64 = 21;
    /// unmap(addr, len): takes back pages of `map`, the whole of a mapping or any part of it.
    /// `addr` is page aligned and `len` rounded up to pages. `EINVAL` if not all of the range
    /// is mapped by `map`, `ENOMEM` without memory to record a mapping split in two; then
    /// nothing is unmapped.
    pub const UNMAP: u64 = 22;
    /// thread_create(entry, stack, arg, tls, tid_address): a new thread of the process, which
    /// starts at `entry` with stack pointer `stack`, x0 = `arg`, TPIDR_EL0 = `tls` and every
    /// other register zero. Returns its id. The id, a u32, is also written to `tid_address` (0:
    /// not wanted) before the thread runs, and 0 when it ends, when all that wait there with
    /// [`FUTEX_WAIT`] are woken. `EINVAL` for an `entry` or `stack` outside user space, a `stack`
    /// not 16-byte or a `tid_address` not 4-byte aligned; `EFAULT` if the id cannot be written;
    /// `EAGAIN` at the limit of threads; `ENOMEM`.
    pub const THREAD_CREATE: u64 = 23;
    /// thread_exit(): ends the calling thread; the process, with status 0, if it was the last.
    pub const THREAD_EXIT: u64 = 24;
    /// gettid(): the calling thread's id.
    pub const GETTID: u64 = 25;
    /// futex_wait(address, expected, timeout_ms): sleeps if the u32 at `address` is `expected`,
    /// until a [`FUTEX_WAKE`] there chooses this thread, which gives 0. `EAGAIN` if the word is
    /// something else; `ETIMEDOUT` after at least `timeout_ms` milliseconds (0: without
    /// sleeping; `u64::MAX`: never); `EINTR` if nobody has chosen the thread and it has a signal to
    /// handle. `EINVAL` for an address not 4-byte aligned or an `expected` over 32 bits, `EFAULT`
    /// if the word cannot be read. No other wake-up shows, but the word may have changed again
    /// since: look at it after every return.
    pub const FUTEX_WAIT: u64 = 26;
    /// futex_wake(address, count): wakes up to `count` threads of the process that wait at
    /// `address`, the longest waiting first; returns how many. The word is not looked at.
    /// `EINVAL` for an address not 4-byte aligned, `EFAULT` outside user space.
    pub const FUTEX_WAKE: u64 = 27;
    /// pipe(fds): a new pipe of 16 KiB. Writes two u32 descriptors to `fds`: the end to read, then
    /// the end to write. `EMFILE`, `ENOMEM` or `EFAULT`; then there is no pipe.
    pub const PIPE: u64 = 28;
    /// dup(old, new): makes descriptor `new` (0 to 63) the same object as `old`, closing what it
    /// was, and returns `new`. `EBADF` if `old` is not open or `new` is above 63.
    pub const DUP: u64 = 29;
    /// kill(pid, signal): sends signal 2, 9, 15 or 17 to a process; 0 only asks whether it may.
    /// `EINVAL` for another number, `ESRCH` if there is no such process, `EPERM` if it is not the
    /// caller and belongs to another user, unless the caller is user 0. A finished child that was
    /// not waited for gives 0. The kernel sends 17 to the parent of a process that has ended, once
    /// `wait` finds it.
    pub const KILL: u64 = 30;
    /// signal_action(signal, handler, restorer): what the process does with signal 2, 15 or 17:
    /// `handler` is 0 for the default, 1 to ignore it, or the address of a function that is called
    /// with the number and the address of the frame that holds the interrupted state. It returns to
    /// `restorer`, which makes call [`SIGNAL_RETURN`]. Gives the `handler` before. `EINVAL` for
    /// another signal, and for an address outside user space or not a multiple of 4.
    pub const SIGNAL_ACTION: u64 = 31;
    /// signal_mask(how, set): blocks (`how` 0) or unblocks (1) the signals of `set` for the calling
    /// thread, or makes it all that is blocked (2). Bit n-1 is signal n; 9 and unknown ones are left
    /// out. Gives the set before. `EINVAL` for another `how`.
    pub const SIGNAL_MASK: u64 = 32;
    /// signal_return(): goes on as the frame at the stack pointer says (`signal::Frame`): all
    /// registers, the condition flags and the blocked signals. Ends the process if it cannot be
    /// read.
    pub const SIGNAL_RETURN: u64 = 33;
    /// get_ids(buf): writes the IDs of the process, 80 bytes (`cred::Credentials::to_record`).
    /// `EFAULT`.
    pub const GET_IDS: u64 = 34;
    /// set_ids(buf): replaces all IDs of the process, for all its threads, by the record of
    /// [`GET_IDS`] at `buf`, in one step. `EFAULT`; `EINVAL` for more than 16 further groups, an ID
    /// of `u32::MAX` or a fourth word other than 0; `EPERM` unless the caller is user 0; `EINTR` if
    /// the thread must leave. Descriptors stay open.
    pub const SET_IDS: u64 = 35;
    /// pan_probe(addr): self-test only (refused unless the self-test enabled it). Makes the
    /// kernel read `addr` with an ordinary load; returns 1 if that faulted (PAN working), 0
    /// if it succeeded.
    pub const PAN_PROBE: u64 = 0x100;
    pub const EPERM: i64 = -1;
    pub const ENOENT: i64 = -2;
    pub const ESRCH: i64 = -3;
    pub const EINTR: i64 = -4;
    pub const ECHILD: i64 = -10;
    pub const EIO: i64 = -5;
    pub const E2BIG: i64 = -7;
    pub const ENOEXEC: i64 = -8;
    pub const EAGAIN: i64 = -11;
    pub const EBADF: i64 = -9;
    pub const ENOTDIR: i64 = -20;
    pub const EISDIR: i64 = -21;
    pub const EMFILE: i64 = -24;
    pub const ESPIPE: i64 = -29;
    pub const EROFS: i64 = -30;
    pub const EPIPE: i64 = -32;
    pub const ENAMETOOLONG: i64 = -36;
    pub const EOPNOTSUPP: i64 = -95;
    pub const ENOMEM: i64 = -12;
    pub const EBUSY: i64 = -16;
    pub const EFAULT: i64 = -14;
    pub const EACCES: i64 = -13;
    pub const ENODEV: i64 = -19;
    pub const EINVAL: i64 = -22;
    pub const ENOSYS: i64 = -38;
    pub const ETIMEDOUT: i64 = -110;
}

/// Events copied out per `read_input` call at most.
const MAX_INPUT_EVENTS: usize = 32;
const INPUT_EVENT_SIZE: usize = 16;
/// Set by the self-test around the PAN check; the probe syscall is refused otherwise.
pub static PAN_PROBE_ENABLED: AtomicBool = AtomicBool::new(false);
/// The CPU `fork` puts the child on, for the tests (`usize::MAX`: the CPUs in turn).
pub static FORK_CPU: AtomicUsize = AtomicUsize::new(usize::MAX);
/// The same for `thread_create`; also [`SAME_CPU`].
pub static THREAD_CPU: AtomicUsize = AtomicUsize::new(usize::MAX);
/// In [`THREAD_CPU`]: a new thread goes to the CPU of the thread that creates it.
pub const SAME_CPU: usize = usize::MAX - 1;
/// Threads one process may have (`threads=N`).
static THREAD_LIMIT: AtomicUsize = AtomicUsize::new(MAX_THREADS);
static FIRST_USER: AtomicBool = AtomicBool::new(true);
/// Microseconds `open`, `spawn`, `fork`, `exec` and `fb_map` spin between what they take of the
/// process and the step that makes it count, and a pipe's `read` and `write` between their look at
/// the pipe and the one for a signal, for the tests (0: none): another thread then gets into that
/// gap, which is too short to hit by chance.
pub static RACE_PAUSE_US: AtomicU64 = AtomicU64::new(0);

/// Spins for [`RACE_PAUSE_US`] with IRQs enabled, so that the CPU can switch to the other thread.
/// `masked` says that the caller has them masked. No spinlock may be held.
pub(crate) fn race_pause(masked: bool) {
    let us = RACE_PAUSE_US.load(Ordering::Relaxed);
    if us == 0 {
        return;
    }
    let spin = || {
        let counts = kcore::timer::frequency() / 1_000_000 * us;
        let from = kcore::timer::counter();
        while kcore::timer::counter().wrapping_sub(from) < counts {
            core::hint::spin_loop();
        }
    };
    if masked {
        with_irqs(spin);
    } else {
        spin();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Exited(i64),
    /// Killed by the kernel: a fault (exception class of ESR) or an explicit kill.
    Killed {
        reason: &'static str,
        class: u8,
        elr: u64,
        far: u64,
    },
    /// Ended by the default of this signal, 2 or 15. Signal 9 is an explicit kill.
    Signalled(u8),
}

impl Status {
    const KILLED: Self = Self::Killed {
        reason: "killed",
        class: 0,
        elr: 0,
        far: 0,
    };
}

impl BySignal for Status {
    fn by_signal(signal: Signal) -> Self {
        match signal {
            Signal::Kill => Self::KILLED,
            other => Self::Signalled(other.number()),
        }
    }
}

/// What the kernel keeps for a process beside its place in the table.
struct Process {
    name: Name,
    bytes_written: u64,
    files: Descriptors<Object>,
    /// Held while the address space is changed. Counted, so that it is taken with no lock on
    /// the table.
    lock: TryArc<SleepLock<()>>,
}

/// A user thread's flag for the table: the one in its [`kcore::thread::Note`], which it reads in
/// [`asked`]. The table drops this in the `leave` of the thread itself, while its CPU and the
/// scheduler hold it too, so no thread is freed under the table's lock.
struct Flag(Arc<Thread>);

impl proctable::Asked for Flag {
    fn raise(&self) {
        self.0.note().flag.store(true, Ordering::Release);
    }

    /// Only the thread itself does this, so it sees its own store.
    fn clear(&self) {
        self.0.note().flag.store(false, Ordering::Relaxed);
    }
}

type Procs = Table<Process, Status, Tid, Start, Flag>;

/// Parents, statuses, threads and who must leave: every change is one call under this lock. What a
/// call removes is dropped after it, and whom it flags is woken after it ([`wake_flagged`]). No
/// other lock but the heap's is taken under it.
static PROCS: IrqCell<Procs> = IrqCell::new(Table::new());

/// A user thread's place in the table.
#[derive(Debug, Clone, Copy)]
struct Me {
    pid: Pid,
    key: Key,
}

impl Me {
    /// Makes this the place of the calling thread, `None` that it has none any more. Kept with the
    /// thread as the pid, 0 for none, and the key: only the thread itself writes and reads them.
    fn set(me: Option<Self>) {
        kcore::thread::with_current(|t| {
            let [pid, key] = &t.note().words;
            key.store(me.map_or(0, |me| me.key), Ordering::Relaxed);
            pid.store(me.map_or(0, |me| me.pid), Ordering::Relaxed);
        });
    }
}

/// Installs the syscall, user-fault and return-to-user handlers. Call before secondary CPUs
/// start (the hooks are boot-time cells).
pub fn init() {
    // Boot-time cells: set with IRQs masked (they may already be enabled here).
    kcore::irq::without_interrupts(|| {
        kcore::exception::set_syscall_handler(syscall);
        kcore::exception::set_user_fault_handler(user_fault);
        kcore::exception::set_user_return_hook(signals::before_user_return);
    });
}

/// Reads `threads=N`, the most threads of one process. With 1 no program gets a second one, to
/// tell whether a fault comes from having several.
pub fn set_thread_limit(arg: Option<&str>) {
    let Some(arg) = arg else { return };
    match arg.parse() {
        Ok(limit @ 1..=MAX_THREADS) => {
            THREAD_LIMIT.store(limit, Ordering::Relaxed);
            kprintln!("  threads    : at most {limit} per process");
        }
        _ => kprintln!(
            "  threads    : bad argument ({arg} is not 1 to {MAX_THREADS}), using {MAX_THREADS}"
        ),
    }
}

pub fn thread_limit() -> usize {
    THREAD_LIMIT.load(Ordering::Relaxed)
}

/// Where a new thread enters EL0.
#[derive(Debug)]
enum Start {
    /// At the start of a program.
    Program(Entry),
    /// Where the parent called `fork`, with these registers: a slice of one, as a `Vec` is what
    /// can be allocated with a way to be refused. It keeps every table entry small. The key is that
    /// of the thread that called.
    Forked(Box<[TrapFrame]>, Key),
    /// Where `thread_create` said.
    Thread(ThreadStart),
}

#[derive(Debug, Clone, Copy)]
struct ThreadStart {
    entry: u64,
    sp: u64,
    arg: u64,
    tls: u64,
}

impl Start {
    /// The registers with which the thread enters EL0; `None` cannot be.
    fn registers(self) -> Option<TrapFrame> {
        let mut frame = TrapFrame::default();
        match self {
            Self::Program(at) => frame.start_user(at.entry, at.sp, at.argc, at.argv),
            Self::Forked(registers, _) => frame = *registers.first()?,
            Self::Thread(at) => frame.start_user(at.entry, at.sp, at.arg, 0),
        }
        Some(frame)
    }
}

/// The start of a loaded program.
#[derive(Debug, Clone, Copy)]
struct Entry {
    entry: u64,
    sp: u64,
    argc: u64,
    argv: u64,
}

/// Why a process could not be started. Recoverable: the caller decides (boot prints it and goes
/// on to the shell; a test counts it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnError {
    /// The bytes are not a loadable AArch64 ELF.
    NotElf,
    /// Out of ASIDs or memory for a new address space.
    NoAddressSpace,
    /// A segment or relocation that must not be loaded: sizes, offsets, overlap, W+X.
    BadSegment,
    /// A segment (or the stack) would lie outside user space.
    OutsideUserSpace,
    /// Mapping or filling user memory failed.
    Map(kcore::mm::UserMapError),
    /// The scheduler could not create the thread.
    NoThread,
    /// Reading the program file failed, or the path is not a regular file.
    File(vfs::Error),
    /// More arguments than allowed, or too long.
    BadArguments,
    /// The argument block does not end with a NUL.
    MalformedArguments,
    /// No heap for the load buffer, the load plan or the arguments, or too little left for one
    /// more process.
    NoMemory,
    /// The process table is full.
    TooManyProcesses,
    /// The process that wants a child is ending.
    ParentEnding,
    /// The IDs of the parent changed during the call.
    Changed,
}

impl SpawnError {
    /// The errno of the `spawn` call. Exhaustive on purpose: a new variant must be given one.
    fn errno(self) -> i64 {
        match self {
            Self::NotElf | Self::BadSegment | Self::OutsideUserSpace => sys::ENOEXEC,
            Self::Map(UserMapError::OutOfMemory) | Self::NoMemory => sys::ENOMEM,
            Self::Map(UserMapError::NoAsid) => sys::EAGAIN,
            Self::Map(_) => sys::ENOEXEC,
            Self::NoAddressSpace | Self::NoThread | Self::TooManyProcesses => sys::EAGAIN,
            Self::File(e) => crate::files::errno(e),
            Self::BadArguments => sys::E2BIG,
            Self::MalformedArguments => sys::EINVAL,
            // Never seen: the thread ends on the way back to EL0, `spawn` starts again when the IDs
            // changed ([`Refused`]), and nothing else is refused for that.
            Self::ParentEnding | Self::Changed => sys::EINTR,
        }
    }
}

impl core::fmt::Display for SpawnError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotElf => f.write_str("not a loadable AArch64 ELF"),
            Self::NoAddressSpace => f.write_str("no address space (out of ASIDs or memory)"),
            Self::BadSegment => f.write_str("bad segment"),
            Self::OutsideUserSpace => f.write_str("segment outside user space"),
            Self::Map(e) => core::fmt::Display::fmt(e, f),
            Self::NoThread => f.write_str("cannot create the process thread"),
            Self::File(e) => core::fmt::Display::fmt(e, f),
            Self::BadArguments => f.write_str("too many or too long arguments"),
            Self::MalformedArguments => f.write_str("arguments not NUL-terminated"),
            Self::NoMemory => f.write_str("out of memory"),
            Self::TooManyProcesses => f.write_str("too many processes"),
            Self::ParentEnding => f.write_str("the parent is ending"),
            Self::Changed => f.write_str("the IDs of the parent changed"),
        }
    }
}

impl From<UserMapError> for SpawnError {
    fn from(e: UserMapError) -> Self {
        Self::Map(e)
    }
}

impl From<ArgError> for SpawnError {
    fn from(e: ArgError) -> Self {
        match e {
            ArgError::NoMemory => Self::NoMemory,
            ArgError::Unterminated => Self::MalformedArguments,
            ArgError::TooMany | ArgError::TooLong | ArgError::Nul | ArgError::DoesNotFit => {
                Self::BadArguments
            }
        }
    }
}

impl From<elf::Error> for SpawnError {
    fn from(e: elf::Error) -> Self {
        match e {
            elf::Error::NoMemory => Self::NoMemory,
            elf::Error::SegmentOutOfFile
            | elf::Error::WritableAndExecutable
            | elf::Error::SegmentsSharePage
            | elf::Error::TooLarge
            | elf::Error::TooManySegments
            | elf::Error::DynamicTooLong
            | elf::Error::RelocationOutOfImage
            | elf::Error::RelocationReadOnly => Self::BadSegment,
            _ => Self::NotElf,
        }
    }
}

impl<E> From<elf::LoadError<E>> for SpawnError
where
    SpawnError: From<E>,
{
    fn from(e: elf::LoadError<E>) -> Self {
        match e {
            elf::LoadError::Format(e) => e.into(),
            elf::LoadError::Source(e) => e.into(),
        }
    }
}

impl From<vfs::Error> for SpawnError {
    fn from(e: vfs::Error) -> Self {
        Self::File(e)
    }
}

fn attrs_for(seg: &elf::Segment) -> Attributes {
    if seg.executable {
        Attributes::USER_TEXT
    } else if seg.writable {
        Attributes::USER_DATA
    } else {
        Attributes::USER_RODATA
    }
}

/// Makes the address space a program is loaded into: [`AddressSpace::new`] if the kernel asks,
/// [`AddressSpace::new_for_program`] if a program does.
type NewSpace = fn() -> Option<Arc<AddressSpace>>;

/// Loads the program in `source` and `args` into a new address space. On an error everything
/// taken for it is freed.
fn load<S: elf::Source>(
    source: &mut S,
    args: &ArgBlock,
    new_space: NewSpace,
) -> Result<(Arc<AddressSpace>, Entry), SpawnError>
where
    SpawnError: From<S::Error>,
{
    let mut buffer = memory::large_buffer(LOAD_BUFFER).ok_or(SpawnError::NoMemory)?;
    buffer.resize(LOAD_BUFFER, 0);
    let image = elf::parse(source)?;
    // Position-independent images go at the bottom of user space; static ones must already
    // lie inside it.
    let base = if image.position_independent {
        USER_BASE
    } else {
        0
    };
    // Images stay below the window of `map`, with an unmapped page between.
    let stack_base = STACK_TOP - (STACK_PAGES as u64) * mm::PAGE_SIZE;
    image
        .check_range(base, USER_BASE, MAP_BASE - mm::PAGE_SIZE)
        .map_err(|_| SpawnError::OutsideUserSpace)?;
    // Asked again: the load buffer and plan have been taken since the caller asked.
    heap_reserve()?;
    let aspace = new_space().ok_or(SpawnError::NoAddressSpace)?;
    for seg in &image.segments {
        let (lo, hi) = seg.pages();
        aspace.map_zeroed(
            base + lo,
            ((hi - lo) / mm::PAGE_SIZE) as usize,
            attrs_for(seg),
        )?;
        // The rest of the pages stays zero. `parse` has checked that the file holds these.
        let mut done = 0;
        while done < seg.filesz {
            let n = (seg.filesz - done).min(buffer.len() as u64);
            let chunk = buffer.get_mut(..n as usize).unwrap_or_default();
            source.read_at(seg.offset + done, chunk)?;
            aspace.write(base + seg.vaddr + done, chunk)?;
            done += n;
        }
    }
    for r in image.relocations(source, &mut buffer) {
        let r = r?;
        aspace.write(base + r.offset, &r.value(base).to_le_bytes())?;
    }
    aspace.sync_instructions();
    aspace.map_zeroed(stack_base, STACK_PAGES, Attributes::USER_DATA)?;
    // A page is left for the program itself.
    let room = (STACK_PAGES - 1) * mm::PAGE_SIZE as usize;
    let stack = proc::stack_image(args, STACK_TOP, room)?;
    aspace.write(stack.sp, &stack.bytes)?;
    Ok((
        aspace,
        Entry {
            entry: base + image.entry,
            sp: stack.sp,
            argc: stack.argc,
            argv: stack.argv,
        },
    ))
}

/// Whether one more child of `parent` (`None`: of the kernel) may be started. Asked before
/// anything is read or loaded; the table's limit is checked again at insert.
fn admit(parent: Option<Pid>) -> Result<(), SpawnError> {
    PROCS.with(|p| p.may_insert(parent))?;
    heap_reserve()
}

/// The heap a new address space and thread take without a way to be refused is still there.
fn heap_reserve() -> Result<(), SpawnError> {
    if memory::heap_is_low() {
        return Err(SpawnError::NoMemory);
    }
    Ok(())
}

impl From<InsertError> for SpawnError {
    fn from(e: InsertError) -> Self {
        match e {
            InsertError::Full | InsertError::UserLimit => Self::TooManyProcesses,
            InsertError::NoMemory => Self::NoMemory,
            InsertError::ParentEnding => Self::ParentEnding,
            InsertError::Changed => Self::Changed,
        }
    }
}

/// Who a new process is a child of.
#[derive(Clone, Copy)]
enum Maker {
    /// The kernel, in this job, for a process with these IDs.
    Kernel(Job, Credentials),
    /// A process that spawns, whose IDs were these when the call began.
    Spawn(Pid, Changes),
    /// A process one of whose threads forks.
    Fork(Pid),
}

impl Maker {
    /// The parent, `None` for the kernel.
    fn parent(self) -> Option<Pid> {
        match self {
            Self::Kernel(..) => None,
            Self::Spawn(parent, _) | Self::Fork(parent) => Some(parent),
        }
    }
}

/// Gives a loaded program a process, a child of `maker`, and a thread on `cpu`. A child of a process
/// is in the job of its parent.
fn start(
    maker: Maker,
    name: Name,
    (aspace, start): (Arc<AddressSpace>, Start),
    files: Descriptors<Object>,
    cpu: usize,
) -> Result<Pid, SpawnError> {
    let forker = match start {
        Start::Forked(_, key) => Some(key),
        _ => None,
    };
    // The thread and its records cannot be refused, and the program's load has slept.
    heap_reserve()?;
    let lock = SleepLock::new();
    lock.install(());
    let lock = TryArc::try_new(lock).map_err(|_| SpawnError::NoMemory)?;
    let process = Process {
        name,
        bytes_written: 0,
        files,
        lock,
    };
    let (pid, key) = PROCS
        .with(|p| match maker {
            Maker::Kernel(job, who) => p.insert_from_kernel(job, who, process, start),
            Maker::Spawn(parent, seen) => p.insert(parent, seen, process, start),
            // Only a `Start::Forked` has a key; no thread has the key 0.
            Maker::Fork(parent) => p.insert_forked(parent, forker.unwrap_or(0), process, start),
        })
        .map_err(|(e, ..)| SpawnError::from(e))?;
    let spawned = if forker.is_some() {
        sched::spawn_forked(
            cpu,
            sched::PRIO_NORMAL,
            name,
            user_thread,
            key as usize,
            aspace,
        )
    } else {
        sched::spawn_with(
            cpu,
            sched::PRIO_NORMAL,
            name,
            user_thread,
            key as usize,
            Some(aspace),
        )
    };
    // The thread finds its place by the key and records its id there ([`user_thread`]).
    if spawned.is_none() {
        drop(PROCS.with(|p| p.remove(pid)));
        wake_flagged(); // another thread of the parent may wait for this child
        return Err(SpawnError::NoThread);
    }
    Ok(pid)
}

/// Starts `bytes` (an ELF program) as a new process of the kernel on `cpu` with the arguments of
/// the kernel's own callers: `name`, `mode` and `aux`, the numbers in decimal (user/init reads
/// them).
pub fn spawn(
    name: impl Into<Name>,
    bytes: &[u8],
    cpu: usize,
    mode: u64,
    aux: u64,
) -> Result<Pid, SpawnError> {
    admit(None)?;
    let name = name.into();
    let mut args = ArgBlock::new();
    args.push(name.as_str().as_bytes())?;
    args.push_decimal(mode)?;
    args.push_decimal(aux)?;
    let mut source = bytes;
    let (aspace, entry) = load(&mut source, &args, AddressSpace::new)?;
    let loaded = (aspace, Start::Program(entry));
    start(
        Maker::Kernel(0, Credentials::ROOT),
        name,
        loaded,
        console_files()?,
        cpu,
    )
}

/// Starts the program at `path` as a new process of the kernel on `cpu`, as user 0: for boot and
/// the tests. Reads the disk, so it sleeps.
pub fn spawn_path(path: &[u8], args: &ArgBlock, cpu: usize) -> Result<Pid, SpawnError> {
    spawn_in_job(0, Credentials::ROOT, path, args, cpu, console_files()?)
}

/// The number of a job that has no process yet. Never given out again.
pub fn new_job() -> Job {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// [`spawn_path`] of a program that belongs to `job`, with these descriptors, as a process with
/// the IDs `who`, which the path is checked with. On an error the descriptors are dropped.
pub fn spawn_in_job(
    job: Job,
    who: Credentials,
    path: &[u8],
    args: &ArgBlock,
    cpu: usize,
    files: Descriptors<Object>,
) -> Result<Pid, SpawnError> {
    spawn_child(Maker::Kernel(job, who), &who, path, args, cpu, files)
}

fn spawn_child(
    maker: Maker,
    who: &Credentials,
    path: &[u8],
    args: &ArgBlock,
    cpu: usize,
    files: Descriptors<Object>,
) -> Result<Pid, SpawnError> {
    admit(maker.parent())?;
    let new_space: NewSpace = match maker.parent() {
        None => AddressSpace::new,
        Some(_) => AddressSpace::new_for_program,
    };
    let (aspace, entry) = load_file(path, who, args, new_space)?;
    race_pause(false);
    let loaded = (aspace, Start::Program(entry));
    start(maker, Name::of_path(path), loaded, files, cpu)
}

/// An open program file as [`load`] reads it.
struct FileSource<'a> {
    open: &'a mut OpenFile,
    size: u64,
}

impl elf::Source for FileSource<'_> {
    type Error = vfs::Error;

    fn len(&self) -> u64 {
        self.size
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), vfs::Error> {
        let offset = i64::try_from(offset).map_err(|_| vfs::Error::Invalid)?;
        self.open.seek(vfs::Whence::Start, offset)?;
        let mut done = 0;
        while done < buf.len() {
            let rest = buf.get_mut(done..).unwrap_or_default();
            match self.open.read(rest)? {
                0 => return Err(vfs::Error::Io), // shorter than it says
                n => done += n,
            }
        }
        Ok(())
    }
}

/// [`load`] of the file at `path`, closed again on return. `who` needs to execute it, not to
/// read it.
fn load_file(
    path: &[u8],
    who: &Credentials,
    args: &ArgBlock,
    new_space: NewSpace,
) -> Result<(Arc<AddressSpace>, Entry), SpawnError> {
    // Only a regular file opens for this.
    let file = crate::fs::open(path, who, Access::Execute)?;
    let mut open = file.lock()?;
    let size = open.metadata().size;
    let mut source = FileSource {
        open: &mut open,
        size,
    };
    load(&mut source, args, new_space)
}

/// The online CPUs in turn: where a process goes when nobody names a CPU.
pub fn next_cpu() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let cpus = crate::smp::cpus().len().max(1);
    (0..cpus)
        .map(|_| NEXT.fetch_add(1, Ordering::Relaxed) % cpus)
        .find(|&cpu| crate::smp::is_ready(cpu))
        .unwrap_or(0)
}

/// Kernel side of every user thread: registers itself, then drops to EL0. It may run before its
/// creator knows its id, so it finds its place in the table by its key.
fn user_thread(key: usize) {
    let key = key as Key;
    let Some(tid) = sched::current() else {
        return;
    };
    let Some(flag) = kcore::thread::current().map(Flag) else {
        return;
    };
    let Some((pid, start)) = PROCS.with(|p| p.begin(key, tid, flag)) else {
        return;
    };
    Me::set(Some(Me { pid, key }));
    if FIRST_USER.swap(false, Ordering::Relaxed) {
        crate::timeline::mark("first-user");
        kprintln!(
            "boot: first user process ({}) entering EL0 {} us after kernel entry (M2)",
            PROCS.with(|p| p.get(pid).map_or(Name::UNKNOWN, |p| p.name)),
            crate::timeline::since_entry_us("first-user")
        );
    }
    if let Start::Thread(at) = &start {
        kcore::thread::set_user_tls(at.tls);
    }
    // This frees what `start` owns: nothing after the next lines runs.
    let Some(mut frame) = start.registers() else {
        return;
    };
    // The end of the process, or a signal, may have come before the thread could be woken for it.
    // So it looks as on every way to EL0. From the last look on, masked, an interrupt that is to
    // bring the thread out waits for EL0.
    kcore::irq::disable();
    signals::before_user_return(&mut frame);
    kcore::user::resume_user(&frame)
}

/// The calling user thread; `None` for a kernel thread, and for one on its way out.
fn me() -> Option<Me> {
    kcore::thread::with_current(|t| {
        let [pid, key] = &t.note().words;
        let (pid, key) = (pid.load(Ordering::Relaxed), key.load(Ordering::Relaxed));
        (pid != 0).then_some(Me { pid, key })
    })?
}

/// Whether the table may have something for the calling thread: it must leave, or has a signal to
/// handle. If not, the table need not be asked, which takes the lock of all processes.
///
/// The answer can be old: a change made on another CPU just now is not seen yet. That is as if the
/// thread had looked at the table just before the change, which was always possible, and it is
/// made to look again for the same reason. Whoever changes the table sets the flag under its lock
/// and afterwards calls [`sched::rouse`] for the threads that have to act ([`wake_flagged`], here
/// or on a CPU that took the lock later). `rouse` looks at the thread under the scheduler's lock:
/// * It runs on another CPU. That CPU gets an interrupt, sent after a barrier that makes the flag
///   visible first (`gic_cpu::send_sgi1`). The check before EL0 is made with interrupts masked, so
///   one that missed the flag is followed by the interrupt at EL0 at the latest, and by a new check.
/// * It runs on this CPU. Then it is the caller, or an interrupt handler interrupted it: its check is
///   still to come.
/// * It does not run. It can only start to by the scheduler's lock, taken after this look, and so
///   sees the flag.
/// * It asks here and then parks. That takes the scheduler's lock too: either the wake-up came
///   before and `park` returns at once, or it finds the thread asleep. Either way it asks again.
fn asked() -> bool {
    kcore::thread::with_current(|t| t.note().flag.load(Ordering::Acquire)).unwrap_or(true)
}

fn current_pid() -> Option<Pid> {
    me().map(|me| me.pid)
}

fn must_leave(me: Me) -> bool {
    PROCS.with(|p| p.must_leave(me.pid, me.key))
}

/// [`sched::park`] in a system call that may sleep for long: not if the thread is
/// [`interrupted`]. Whoever makes it so later leaves a wake-up behind, which `park` does not sleep
/// over.
pub(crate) fn park() {
    if !interrupted() {
        sched::park();
    }
}

/// Whether the calling thread must leave its process.
pub(crate) fn leaving() -> bool {
    asked() && me().is_some_and(must_leave)
}

/// Whether the call that asks ends with `EINTR` instead of sleeping: the thread must leave its
/// process, or has a signal to handle, which it takes for itself in this step. Ask only when there
/// is nothing the call can do at once.
pub(crate) fn interrupted() -> bool {
    asked() && me().is_some_and(|me| PROCS.with(|p| p.interrupted(me.pid, me.key)))
}

/// Wakes the threads that a change of the table has flagged. Call after each such change, with
/// no lock held.
fn wake_flagged() {
    while let Some(tid) = PROCS.with(|p| p.next_wake()) {
        sched::rouse(tid);
    }
}

/// Runs `f` on the current process's descriptor table, under the lock of all processes: `f` drops
/// no object that could be the last of its kind.
fn with_files<R>(
    f: impl FnOnce(&mut Descriptors<Object>) -> Result<R, vfs::Error>,
) -> Result<R, vfs::Error> {
    let pid = current_pid().ok_or(vfs::Error::BadDescriptor)?;
    PROCS.with(|p| f(&mut p.get_mut(pid).ok_or(vfs::Error::BadDescriptor)?.files))
}

/// What descriptor `fd` of the current process stands for.
pub(crate) fn object(fd: u32) -> Result<Object, vfs::Error> {
    with_files(|files| files.get(fd))
}

/// Gives the current process a descriptor for `object`.
pub(crate) fn add_object(object: &Object) -> Result<u32, vfs::Error> {
    // The table gets a clone: a refused one only drops a count under the lock, and the object
    // itself closes in the caller.
    with_files(|files| {
        room_for_descriptor(files, None)?;
        files.insert(object.clone())
    })
}

/// Refuses, before the table takes it, growth that would leave less than the heap's reserve.
fn room_for_descriptor(files: &Descriptors<Object>, number: Option<u32>) -> Result<(), vfs::Error> {
    if !memory::may_grow(files.growth(number)) {
        return Err(vfs::Error::NoMemory);
    }
    Ok(())
}

/// [`add_object`] if the IDs of the process are still those that `seen` was given with, in one step
/// of the table: after a `set_ids` nothing that was opened with the old ones appears.
pub(crate) fn add_object_unchanged(object: &Object, seen: Changes) -> Result<u32, Refused> {
    let pid = current_pid().ok_or(sys::EINVAL)?;
    PROCS.with(|p| {
        if !p.unchanged(pid, seen) {
            return Err(Refused::Changed);
        }
        let files = &mut p.get_mut(pid).ok_or(sys::EBADF)?.files;
        let added = room_for_descriptor(files, None).and_then(|()| files.insert(object.clone()));
        Ok(added.map_err(crate::files::errno)?)
    })
}

/// Takes `fd` out of the current process's table if `wanted` says so. The caller drops the object,
/// outside the lock.
pub(crate) fn remove_object(
    fd: u32,
    wanted: impl FnOnce(&Object) -> bool,
) -> Result<Object, vfs::Error> {
    with_files(|files| {
        if !wanted(&files.get(fd)?) {
            return Err(vfs::Error::BadDescriptor);
        }
        files.remove(fd)
    })
}

/// Makes `new` of the current process stand for what `old` does, in one step for its other
/// threads. The caller drops what `new` was, outside the lock.
pub(crate) fn dup(old: u32, new: u32) -> Result<Option<Object>, vfs::Error> {
    with_files(|files| {
        let object = files.get(old)?;
        if old == new {
            return Ok(None);
        }
        room_for_descriptor(files, Some(new))?;
        files.set(new, object)
    })
}

/// The descriptors of a program the kernel starts: the console as 0 to 2.
pub fn console_files() -> Result<Descriptors<Object>, SpawnError> {
    let mut files = Descriptors::new();
    for _ in 0..STANDARD {
        files
            .insert(Object::Console)
            .map_err(|_| SpawnError::NoMemory)?;
    }
    Ok(files)
}

/// The sleeping lock of process `pid`, to lock once the table's lock is free.
fn address_space_lock(pid: Pid) -> Option<TryArc<SleepLock<()>>> {
    PROCS.with(|p| p.get(pid).map(|proc_| proc_.lock.clone()))
}

/// The one way out of a process for a thread, whatever the reason. With a `cause` it ends the
/// process, unless that is ending already.
fn leave(cause: Option<Status>) -> ! {
    // Freeing a large address space and closing files take long, so IRQs are served meanwhile.
    // That is safe on all ways here. A system call or fault came from EL0, where they are never
    // masked, and holds no lock here. After an interrupt from EL0, `before_user_return` runs
    // when the dispatcher has ended every interrupt it acknowledged and passed its preemption
    // point: the CPU's running priority is idle again, and nothing of the dispatcher is live on
    // this stack. What the exception registers held is in the trap frame, not needed any more.
    // From here on this is a thread in the kernel like any other, also when preempted.
    kcore::irq::enable();
    if let Some(me) = me() {
        if let Some(status) = cause {
            PROCS.with(|p| p.end(me.pid, status, Some(me.key)));
            wake_flagged();
        }
        let address = PROCS.with(|p| p.tid_address(me.pid, me.key));
        if address != 0 {
            // Whoever sees the 0 also sees all that this thread wrote: the store alone has no
            // order with what came before it.
            fence(Ordering::SeqCst);
            clear_tid(me.pid, address);
        }
        // The address space goes before the thread is off the list. So whoever learns that the
        // process has ended, or that `exec` is alone, finds the memory free and, as dropping
        // it releases the framebuffer, the display too. Nothing below touches user memory.
        if let Ok(aspace) = kcore::thread::leave_address_space() {
            drop(aspace);
        }
        Me::set(None);
        let left = PROCS.with(|p| p.leave(me.pid, me.key, Status::Exited(0)));
        if let Left::Last(status) = left {
            finish(me.pid, status);
        }
        wake_flagged(); // the parent's threads, or the one in `exec`
    }
    sched::exit()
}

/// What the last thread of process `pid` does once it is off the list.
fn finish(pid: Pid, status: Status) {
    // Open files close before the status says the process ended, outside the lock.
    let files = PROCS.with(|p| {
        p.get_mut(pid)
            .map(|proc_| core::mem::take(&mut proc_.files))
    });
    drop(files);
    let name = PROCS.with(|p| {
        let name = p.get(pid).map(|proc_| proc_.name);
        p.finish(pid);
        name
    });
    // Its finished children, and itself if its parent is gone: dropped outside the lock.
    while let Some(gone) = PROCS.with(|p| p.collect()) {
        drop(gone);
    }
    let name = name.unwrap_or(Name::UNKNOWN);
    match status {
        Status::Killed {
            reason, elr, far, ..
        } => kprintln!("process {pid} ({name}) killed: {reason} (ELR {elr:#x}, FAR {far:#x})"),
        Status::Signalled(number) => {
            kprintln!("process {pid} ({name}) ended by signal {number}");
        }
        Status::Running | Status::Exited(_) => {}
    }
}

fn syscall(frame: &mut TrapFrame) {
    let (nr, a0, a1, a2, a3) = (frame.x[8], frame.x[0], frame.x[1], frame.x[2], frame.x[3]);
    crate::trace::event(crate::trace::Event::Syscall, nr, a0);
    let result: i64 = match nr {
        sys::EXIT => leave(Some(Status::Exited(a0 as i64))),
        sys::WRITE => write(a0, a1, a2),
        sys::YIELD => {
            sched::yield_now();
            0
        }
        sys::SLEEP_MS => sleep(a0.min(60_000)),
        sys::GETPID => current_pid().map_or(sys::EINVAL, |p| p as i64),
        sys::READ_INPUT => read_input(a0, a1),
        sys::DISPLAY_INFO => crate::displays::size().map_or(sys::ENODEV, |(w, h)| {
            (u64::from(w) << 32 | u64::from(h)) as i64
        }),
        sys::FILL_RECT => fill_rect(a0, a1, a2),
        sys::FB_MAP => fb_map(a0),
        sys::FB_FLUSH => fb_flush(a0, a1),
        sys::CLOCK => match a0 {
            0 => kcore::timer::counter() as i64,
            1 => kcore::timer::frequency() as i64,
            _ => sys::EINVAL,
        },
        sys::OPEN => crate::files::open(a0, a1, a2),
        sys::READ => crate::files::read(a0, a1, a2),
        sys::CLOSE => crate::files::close(a0),
        sys::LSEEK => crate::files::lseek(a0, a1 as i64, a2),
        sys::FSTAT => crate::files::fstat(a0, a1),
        sys::GETDENTS => crate::files::getdents(a0, a1, a2),
        sys::PIPE => crate::files::pipe(a0),
        sys::DUP => crate::files::dup(a0, a1),
        sys::SPAWN => sys_spawn(a0, a1, a2, a3).unwrap_or_else(|errno| errno),
        sys::FORK => sys_fork(frame).unwrap_or_else(|errno| errno),
        // On success the frame already holds the new program's registers: no result goes in it.
        sys::EXEC => match sys_exec(frame) {
            Ok(()) => return,
            Err(errno) => errno,
        },
        sys::WAIT => sys_wait(a0, a1, a2).unwrap_or_else(|errno| errno),
        sys::MAP => sys_map(a0).unwrap_or_else(|errno| errno),
        sys::UNMAP => sys_unmap(a0, a1).unwrap_or_else(|errno| errno),
        sys::THREAD_CREATE => {
            sys_thread_create(a0, a1, a2, a3, frame.x[4]).unwrap_or_else(|errno| errno)
        }
        sys::THREAD_EXIT => leave(None),
        sys::FUTEX_WAIT => sys_futex_wait(a0, a1, a2).unwrap_or_else(|errno| errno),
        sys::FUTEX_WAKE => sys_futex_wake(a0, a1).unwrap_or_else(|errno| errno),
        sys::GETTID => sched::current().map_or(sys::EINVAL, |tid| tid as i64),
        sys::GET_IDS => ids::get(a0).unwrap_or_else(|errno| errno),
        sys::SET_IDS => ids::set(a0).unwrap_or_else(|errno| errno),
        sys::KILL => signals::kill(a0, a1),
        sys::SIGNAL_ACTION => signals::action(a0, a1, a2),
        sys::SIGNAL_MASK => signals::mask(a0, a1),
        // As for `exec`: x0 is one of the registers it has set.
        sys::SIGNAL_RETURN => return signals::signal_return(frame),
        sys::PAN_PROBE if PAN_PROBE_ENABLED.load(Ordering::Relaxed) => {
            i64::from(kcore::user::privileged_read_faults(a0))
        }
        _ => sys::ENOSYS,
    };
    frame.x[0] = result as u64;
}

/// The `sleep_ms` call. A wake-up sent just before the thread sleeps stays with it: `park_timeout`
/// takes it and `sched::sleep_ms` would not. One for a signal that another thread took only makes
/// it look again.
fn sleep(ms: u64) -> i64 {
    if ms == 0 {
        sched::yield_now();
        return 0;
    }
    let freq = kcore::timer::frequency().max(1);
    let until = kcore::timer::counter() + (ms * freq).div_ceil(1000);
    loop {
        let left = until.saturating_sub(kcore::timer::counter());
        if left == 0 {
            return 0;
        }
        if interrupted() {
            return sys::EINTR;
        }
        sched::park_timeout((left * 1000).div_ceil(freq));
    }
}

/// The path and argument block of `spawn` and `exec`, copied in. The path's rules and errnos are
/// those of `open`; the lengths are checked before either pointer is looked at.
fn program_args(path: u64, len: u64, args: u64, args_len: u64) -> Result<(Vec<u8>, ArgBlock), i64> {
    if len == 0 {
        return Err(sys::ENOENT);
    }
    if len > PATH_MAX as u64 {
        return Err(sys::ENAMETOOLONG);
    }
    if args_len > proc::MAX_ARG_BYTES as u64 {
        return Err(sys::E2BIG);
    }
    let mut name = crate::files::buffer(len as usize)?;
    kcore::user::copy_from_user(&mut name, path).map_err(|_| sys::EFAULT)?;
    let mut block = crate::files::buffer(args_len as usize)?;
    if !block.is_empty() {
        kcore::user::copy_from_user(&mut block, args).map_err(|_| sys::EFAULT)?;
    }
    let args = ArgBlock::parse(block).map_err(|e| SpawnError::from(e).errno())?;
    Ok((name, args))
}

/// Runs `f`, which reads the disk and loads a program, with IRQs enabled: a system call runs with
/// them masked, and loading a large program takes long, so the timer and the devices of this CPU
/// are served meanwhile, as when a kernel thread loads one. No lock may be held. Masked again
/// before the way back to EL0, which needs it.
pub(crate) fn with_irqs<R>(f: impl FnOnce() -> R) -> R {
    kcore::irq::enable();
    let result = f();
    kcore::irq::disable();
    result
}

/// The `spawn` call.
fn sys_spawn(path: u64, len: u64, args: u64, args_len: u64) -> Result<i64, i64> {
    let parent = current_pid().ok_or(sys::EINVAL)?;
    // All of it again after a change of IDs: the program is looked up and the descriptors are taken
    // with the new ones.
    with_ids(|who, seen| {
        let (name, args) = program_args(path, len, args, args_len)?;
        let files =
            with_files(|files| files.try_clone_first(STANDARD)).map_err(crate::files::errno)?;
        let maker = Maker::Spawn(parent, seen);
        let pid = with_irqs(|| spawn_child(maker, who, &name, &args, next_cpu(), files))?;
        Ok(pid as i64)
    })
}

/// The `fork` call. The child has one thread, a copy of the caller. It is made completely before it
/// can run; a failure leaves the caller as it was.
fn sys_fork(frame: &TrapFrame) -> Result<i64, i64> {
    let me = me().ok_or(sys::EINVAL)?;
    let parent = me.pid;
    let aspace = kcore::thread::current()
        .and_then(|t| t.address_space())
        .ok_or(sys::EINVAL)?;
    let mut registers = Vec::new();
    registers.try_reserve_exact(1).map_err(|_| sys::ENOMEM)?;
    registers.push(*frame);
    registers[0].x[0] = 0;
    let registers = registers.into_boxed_slice(); // no reallocation: it is full
    let lock = address_space_lock(parent).ok_or(sys::EINVAL)?;
    // The tables of a large program take long to copy.
    with_irqs(|| {
        admit(Some(parent)).map_err(SpawnError::errno)?;
        // Held until the child is in the table: its memory, descriptors and IDs are then all from
        // before a `set_ids` of another thread, or all from after it. Lock order: this one, then
        // `PROCS`.
        let _unchanging = lock.lock();
        // Asked again: others may have filled the heap while this one slept for the lock.
        heap_reserve().map_err(SpawnError::errno)?;
        let child = aspace.fork().map_err(|e| SpawnError::from(e).errno())?;
        race_pause(false);
        let (name, files, leaving) = PROCS.with(|p| {
            let proc_ = p.get(parent).ok_or(sys::EINVAL)?;
            let files = proc_.files.try_clone().map_err(crate::files::errno)?;
            Ok::<_, i64>((proc_.name, files, p.must_leave(parent, me.key)))
        })?;
        if leaving {
            return Err(sys::EINTR); // it ends on the way back to EL0
        }
        let cpu = match FORK_CPU.load(Ordering::Relaxed) {
            usize::MAX => next_cpu(),
            cpu => cpu,
        };
        let start_at = (child, Start::Forked(registers, me.key));
        start(Maker::Fork(parent), name, start_at, files, cpu)
            .map(|pid| pid as i64)
            .map_err(SpawnError::errno)
    })
}

/// The `exec` call. Everything that can fail happens first, with the caller's program untouched and
/// its other threads running; then they leave, and the process moves to the new program with
/// the caller as its only thread. No new process entry is made, so a full table does not matter;
/// the old and the new address space both exist for a moment.
fn sys_exec(frame: &mut TrapFrame) -> Result<(), i64> {
    let me = me().ok_or(sys::EINVAL)?;
    // Up to `begin_exec` nothing of the caller changes, so all of that starts again after a change
    // of IDs.
    let (path, aspace, start) = with_ids(|who, seen| {
        let (path, args) = program_args(frame.x[0], frame.x[1], frame.x[2], frame.x[3])?;
        with_irqs(|| {
            heap_reserve().map_err(SpawnError::errno)?;
            let (aspace, start) = load_file(&path, who, &args, AddressSpace::new_for_program)
                .map_err(SpawnError::errno)?;
            race_pause(false);
            // Without the process's lock: another thread may need it to finish what it does.
            become_only_thread(me, seen)?;
            Ok((path, aspace, start))
        })
    })?;
    with_irqs(|| {
        let old = kcore::thread::replace_address_space(aspace).map_err(|_| sys::EINVAL)?;
        // Nothing below can fail. The old tables are out of use, and nobody else holds them:
        // dropping them removes their translations, releases a framebuffer they mapped before
        // the new program can ask for it, and frees their frames.
        drop(old);
        Ok::<_, i64>(())
    })?;
    let name = Name::of_path(&path);
    PROCS.with(|p| {
        if let Some(proc_) = p.get_mut(me.pid) {
            proc_.name = name;
        }
    });
    sched::set_current_name(name);
    kcore::thread::reset_user_registers();
    frame.start_user(start.entry, start.sp, start.argc, start.argv);
    Ok(())
}

/// Makes the other threads of the process leave and waits until they have. `EINTR` if the caller
/// has to leave instead, which it does on the way back to EL0: the process is ending, or
/// another thread was first.
fn become_only_thread(me: Me, seen: Changes) -> Result<(), Refused> {
    match PROCS.with(|p| p.begin_exec(me.pid, me.key, seen)) {
        BeginExec::Begun => {}
        BeginExec::Leaving => return Err(sys::EINTR.into()),
        BeginExec::Changed => return Err(Refused::Changed),
    }
    wake_flagged();
    loop {
        // The last thread to go and a kill both flag this one under the same lock.
        match PROCS.with(|p| p.poll_exec(me.pid, me.key)) {
            Exec::Alone => {
                wake_flagged(); // a signal may end the new program before it begins
                return Ok(());
            }
            Exec::Ended => return Err(sys::EINTR.into()),
            Exec::Wait => sched::park(),
        }
    }
}

/// The `thread_create` call. The id is claimed and written before the thread is made, so that the
/// program finds it there whichever thread runs first.
fn sys_thread_create(
    entry: u64,
    sp: u64,
    arg: u64,
    tls: u64,
    tid_address: u64,
) -> Result<i64, i64> {
    // A stack may end where user space does.
    if !(USER_BASE..USER_TOP).contains(&entry)
        || !(USER_BASE + 1..=USER_TOP).contains(&sp)
        || !sp.is_multiple_of(16)
        || !tid_address.is_multiple_of(4)
    {
        return Err(sys::EINVAL);
    }
    let me = me().ok_or(sys::EINVAL)?;
    let aspace = kcore::thread::current()
        .and_then(|t| t.address_space())
        .ok_or(sys::EINVAL)?;
    let start = Start::Thread(ThreadStart {
        entry,
        sp,
        arg,
        tls,
    });
    let (key, name) = PROCS.with(|p| {
        if !memory::may_grow(p.add_growth(me.pid)) {
            return Err(sys::ENOMEM);
        }
        let key = p
            .add(me.pid, me.key, start, tid_address, thread_limit())
            .map_err(|(e, _)| match e {
                AddError::Leaving => sys::EINTR, // it ends on the way back to EL0
                AddError::Limit | AddError::UserLimit => sys::EAGAIN,
                AddError::NoMemory => sys::ENOMEM,
            })?;
        Ok::<_, i64>((key, p.get(me.pid).map_or(Name::UNKNOWN, |p| p.name)))
    })?;
    let made = make_thread(me.pid, key, name, aspace, tid_address);
    if made.is_err() {
        drop(PROCS.with(|p| p.cancel(me.pid, key)));
        wake_flagged();
    }
    made
}

/// The part of `thread_create` after the new thread has its place in the table, which the caller
/// takes back on an error.
fn make_thread(
    pid: Pid,
    key: Key,
    name: Name,
    aspace: Arc<AddressSpace>,
    tid_address: u64,
) -> Result<i64, i64> {
    heap_reserve().map_err(SpawnError::errno)?;
    let tid = sched::claim_tid(MAX_SYSTEM_THREADS).ok_or(sys::EAGAIN)?;
    let number = u32::try_from(tid).map_err(|_| sys::EAGAIN)?;
    if tid_address != 0 {
        kcore::user::store_u32(tid_address, number).map_err(|_| sys::EFAULT)?;
    }
    let cpu = match THREAD_CPU.load(Ordering::Relaxed) {
        usize::MAX => next_cpu(),
        SAME_CPU => kcore::cpu::id(),
        cpu => cpu,
    };
    if sched::spawn_claimed(tid, cpu, name, user_thread, key as usize, aspace).is_none() {
        if tid_address != 0 {
            clear_tid(pid, tid_address); // no thread will
        }
        return Err(sys::EAGAIN);
    }
    Ok(i64::from(number))
}

/// Writes 0 to the thread id at `address` and wakes all that wait for that.
fn clear_tid(pid: Pid, address: u64) {
    // The program may have unmapped it. Who waits there is woken all the same.
    let _ = kcore::user::store_u32(address, 0);
    futex_wake(pid, address, usize::MAX);
}

/// The errno of an address that cannot be a futex's, whatever is mapped there.
fn futex_address(address: u64) -> Result<(), i64> {
    if !address.is_multiple_of(4) {
        return Err(sys::EINVAL);
    }
    if !(USER_BASE..USER_TOP).contains(&address) {
        return Err(sys::EFAULT);
    }
    Ok(())
}

/// The `futex_wait` call. The thread enters the queue before it reads the word, so that a waker
/// which changes the word and then looks at the queue finds it there, or has changed the word
/// before it is read. From then on it may be chosen and counted at any moment: every way out asks,
/// and says "woken" if it was.
fn sys_futex_wait(address: u64, expected: u64, timeout_ms: u64) -> Result<i64, i64> {
    let expected = u32::try_from(expected).map_err(|_| sys::EINVAL)?;
    futex_address(address)?;
    let me = me().ok_or(sys::EINVAL)?;
    // The last counter value is never reached.
    let until = match timeout_ms {
        u64::MAX => u64::MAX,
        ms => sched::deadline_in(ms),
    };
    if !PROCS.with(|p| p.futex_enter(me.pid, me.key, address)) {
        return Err(sys::EINTR); // it ends on the way back to EL0
    }
    let give_up = |errno| match PROCS.with(|p| p.futex_cancel(me.pid, me.key)) {
        true => Ok(0),
        false => Err(errno),
    };
    // Orders the entry in the queue before the load of the word, as the one in `futex_wake` does
    // the program's change of the word before the look at the queue. With only a release between
    // them, as in the unlock, the load could move up into the locked section, before the entry.
    // It could not move above the lock's acquire, and both sides take the lock, so that alone
    // would do: whoever is second under the lock sees what the first did before its unlock. With
    // the barriers the rule does not depend on how the table is locked.
    fence(Ordering::SeqCst);
    match kcore::user::load_u32(address) {
        Ok(value) if value == expected => {}
        Ok(_) => return give_up(sys::EAGAIN),
        Err(_) => return give_up(sys::EFAULT),
    }
    loop {
        // Whoever changes this flags the thread under the same lock, and the wake-up stays with
        // it if it is not asleep yet. Any other wake-up only makes it look again.
        match PROCS.with(|p| p.futex_state(me.pid, me.key)) {
            Futex::Chosen => return Ok(0),
            // A waker may choose it until it is off the queue; then the call gives 0 all the same.
            Futex::Leaving | Futex::Interrupted => return give_up(sys::EINTR),
            Futex::Waiting => {}
        }
        if until == u64::MAX {
            sched::park();
        } else if kcore::timer::counter() < until {
            sched::park_until(until);
        } else {
            return give_up(sys::ETIMEDOUT);
        }
    }
}

/// The `futex_wake` call.
fn sys_futex_wake(address: u64, count: u64) -> Result<i64, i64> {
    futex_address(address)?;
    let pid = current_pid().ok_or(sys::EINVAL)?;
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    Ok(futex_wake(pid, address, count) as i64)
}

/// Wakes up to `count` threads of `pid` that wait at `address`; how many. The caller, or its
/// program, has changed the word before.
fn futex_wake(pid: Pid, address: u64, count: usize) -> usize {
    // That change before the look at the queue: see `sys_futex_wait`.
    fence(Ordering::SeqCst);
    let woken = PROCS.with(|p| p.futex_wake(pid, address, count));
    wake_flagged();
    woken
}

/// The calling process's address space and its lock.
fn own_memory() -> Result<(Arc<AddressSpace>, TryArc<SleepLock<()>>), i64> {
    let lock = current_pid()
        .and_then(address_space_lock)
        .ok_or(sys::EINVAL)?;
    let aspace = kcore::thread::current()
        .and_then(|t| t.address_space())
        .ok_or(sys::EINVAL)?;
    Ok((aspace, lock))
}

/// The errno of `map` and `unmap`. Exhaustive on purpose: a new variant must be given one.
fn map_errno(e: UserMapError) -> i64 {
    match e {
        UserMapError::TooLarge | UserMapError::OutOfMemory | UserMapError::NoRoom => sys::ENOMEM,
        UserMapError::BadRange
        | UserMapError::NotMapped
        | UserMapError::Conflict
        | UserMapError::Unmapped
        | UserMapError::Shared
        | UserMapError::TooManyShared
        | UserMapError::NoAsid => sys::EINVAL,
    }
}

/// The `map` call.
fn sys_map(len: u64) -> Result<i64, i64> {
    let (aspace, lock) = own_memory()?;
    with_irqs(|| {
        let _unchanging = lock.lock();
        aspace.map(len).map(|va| va as i64).map_err(map_errno)
    })
}

/// The `unmap` call.
fn sys_unmap(addr: u64, len: u64) -> Result<i64, i64> {
    let (aspace, lock) = own_memory()?;
    with_irqs(|| {
        let _unchanging = lock.lock();
        aspace.unmap(addr, len).map(|()| 0).map_err(map_errno)
    })
}

/// The `wait` call. It sleeps until a child it may take has finished, or it must leave or has a
/// signal to handle. A child that is found is this thread's until its status is copied out, so no
/// two threads report it.
fn sys_wait(pid: u64, status_ptr: u64, flags: u64) -> Result<i64, i64> {
    if flags & !sys::WNOHANG != 0 {
        return Err(sys::EINVAL);
    }
    let which = match pid as i64 {
        -1 => None,
        1.. => Some(pid),
        _ => return Err(sys::EINVAL),
    };
    let me = me().ok_or(sys::EINVAL)?;
    let sleep = flags & sys::WNOHANG == 0;
    loop {
        // Looking and asking to be woken is one step, so a child that finishes in between
        // wakes us, and so does whoever ends the process.
        match PROCS.with(|p| p.wait(me.pid, me.key, which, sleep)) {
            Wait::Leaving | Wait::Interrupted => return Err(sys::EINTR),
            Wait::NoChild => return Err(sys::ECHILD),
            Wait::Running if !sleep => return Ok(0),
            Wait::Running => sched::park(),
            Wait::Finished(child, status) => {
                // With no lock held. A bad address leaves the child waitable.
                let copied = status_ptr == 0
                    || kcore::user::copy_to_user(status_ptr, &status_word(status).to_le_bytes())
                        .is_ok();
                let gone = PROCS.with(|p| {
                    if copied {
                        p.remove_child(me.pid, child)
                    } else {
                        p.give_back(me.pid, child);
                        None
                    }
                });
                drop(gone);
                wake_flagged();
                return if copied {
                    Ok(child as i64)
                } else {
                    Err(sys::EFAULT)
                };
            }
        }
    }
}

/// How `wait` reports an ending: the Linux layout.
fn status_word(status: Status) -> u32 {
    match status {
        Status::Exited(code) => ((code & 0xff) as u32) << 8,
        Status::Signalled(number) => u32::from(number),
        Status::Running | Status::Killed { .. } => 9,
    }
}

/// The `write` call, counted for `ps` and the tests.
fn write(fd: u64, buf: u64, len: u64) -> i64 {
    let written = crate::files::write(fd, buf, len);
    if written > 0
        && let Some(pid) = current_pid()
    {
        PROCS.with(|p| {
            if let Some(proc_) = p.get_mut(pid) {
                proc_.bytes_written += written as u64;
            }
        });
    }
    written
}

fn read_input(buf: u64, max: u64) -> i64 {
    let (count, bytes) = match take_input(max, ids::may_read_input) {
        Ok(taken) => taken,
        Err(errno) => return errno,
    };
    if count == 0 {
        return 0; // also the presence check: read_input(NULL, 0)
    }
    // Rights may have gone since the events were taken: they are lost, not handed over.
    if !ids::may_read_input() {
        return sys::EPERM;
    }
    // Events already taken from the queue are lost if the copy faults, like a bad read()
    // buffer on Linux.
    match kcore::user::copy_to_user(buf, &bytes) {
        Ok(()) => count as i64,
        Err(_) => sys::EFAULT,
    }
}

/// The kernel side of `read_input`: takes up to `max` events from the queue and encodes them.
/// `Err` is the errno to return. Both buffers are reserved before the first event leaves the
/// queue, so a failed allocation (`ENOMEM`) loses nothing. `allowed` is asked as
/// [`crate::inputs::read`] says; callers inside the kernel pass `|| true`.
pub(crate) fn take_input(max: u64, allowed: impl Fn() -> bool) -> Result<(usize, Vec<u8>), i64> {
    let max = (max as usize).min(MAX_INPUT_EVENTS);
    // Small, and not asked of the heap's reserve: the owner of the screen must go on when others
    // have filled the heap.
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(max * INPUT_EVENT_SIZE)
        .map_err(|_| sys::ENOMEM)?;
    let mut events = Vec::new();
    match crate::inputs::read(&mut events, max, allowed) {
        Ok(_) => {}
        Err(crate::inputs::ReadError::NotAllowed) => return Err(sys::EPERM),
        Err(crate::inputs::ReadError::NoDevice) => return Err(sys::ENODEV),
        Err(crate::inputs::ReadError::NoMemory) => return Err(sys::ENOMEM),
        Err(crate::inputs::ReadError::Interrupted) => return Err(sys::EINTR),
    }
    let freq = kcore::timer::frequency();
    let t0 = crate::timeline::entry_counter();
    for s in &events {
        bytes.extend_from_slice(&s.event.kind.to_le_bytes());
        bytes.extend_from_slice(&s.event.code.to_le_bytes());
        bytes.extend_from_slice(&s.event.value.to_le_bytes());
        let us = kcore::timer::ticks_to_us(s.counter.saturating_sub(t0), freq);
        bytes.extend_from_slice(&us.to_le_bytes());
    }
    Ok((events.len(), bytes))
}

/// The compositor, if any.
pub fn framebuffer_owner() -> Option<Pid> {
    crate::displays::owner()
}

fn release_framebuffer(pid: Pid) {
    crate::displays::release(pid);
}

/// The `fb_map` call. The claim is given up when the address space that maps the framebuffer is
/// dropped.
fn fb_map(va: u64) -> i64 {
    let Some(pid) = current_pid() else {
        return sys::EINVAL;
    };
    let Ok((aspace, lock)) = own_memory() else {
        return sys::EINVAL;
    };
    with_irqs(|| {
        let _unchanging = lock.lock();
        // Under the lock, so that a `set_ids` is wholly before or after the check and the claim.
        if !ids::is_root() {
            return sys::EPERM;
        }
        race_pause(false);
        let fb = match crate::displays::claim(pid) {
            Ok(fb) => fb,
            Err(e) => return display_errno(e),
        };
        let pages = fb.bytes.div_ceil(mm::PAGE_SIZE as usize);
        // Not into the window of `map`, nor the unmapped page at either of its ends.
        let clear = va
            .checked_add(pages as u64 * mm::PAGE_SIZE)
            .is_some_and(|end| end <= MAP_BASE - mm::PAGE_SIZE || va >= MAP_END + mm::PAGE_SIZE);
        let release = Some((release_framebuffer as fn(u64), pid));
        if !clear
            || aspace
                .map_shared(va, fb.phys, pages, Attributes::USER_DATA, release)
                .is_err()
        {
            release_framebuffer(pid);
            return sys::EINVAL;
        }
        i64::from(fb.stride())
    })
}

/// The errno a display failure becomes at the syscall boundary. Exhaustive on purpose: a new
/// variant must be given an errno here, it cannot fall through to a default.
fn display_errno(e: displaydev::Error) -> i64 {
    use displaydev::Error;
    match e {
        Error::NoDisplay => sys::ENODEV,
        Error::Busy => sys::EBUSY,
        Error::Device(_) => sys::EIO,
    }
}

fn fb_flush(xy: u64, size: u64) -> i64 {
    if current_pid() != framebuffer_owner() {
        return sys::EBUSY;
    }
    let rect = displaydev::Rect::new(
        xy as u32,
        (xy >> 32) as u32,
        size as u32,
        (size >> 32) as u32,
    );
    match crate::displays::flush(rect) {
        Ok(()) => {
            crate::inputs::frame_presented();
            0
        }
        Err(e) => display_errno(e),
    }
}

fn fill_rect(xy: u64, size: u64, color: u64) -> i64 {
    if !ids::is_root() {
        return sys::EPERM;
    }
    if framebuffer_owner().is_some() {
        return sys::EBUSY; // the compositor draws the screen
    }
    let rect = displaydev::Rect::new(
        xy as u32,
        (xy >> 32) as u32,
        size as u32,
        (size >> 32) as u32,
    );
    if crate::displays::size().is_none() {
        return sys::ENODEV;
    }
    match crate::displays::fill(rect, color as u32) {
        Ok(()) => {
            crate::inputs::frame_presented();
            0
        }
        Err(e) => display_errno(e),
    }
}

fn user_fault(frame: &mut TrapFrame, fault: UserFault) -> ! {
    let esr = Esr(frame.esr);
    crate::trace::event(
        crate::trace::Event::UserFault,
        u64::from(esr.class()),
        frame.far,
    );
    leave(Some(Status::Killed {
        reason: match fault {
            UserFault::Exception => esr.class_name(),
            UserFault::OutOfMemory => "out of memory",
        },
        class: esr.class(),
        elr: frame.elr,
        far: if esr.far_valid() { frame.far } else { 0 },
    }))
}

/// Asks process `pid` to die; its threads do so the next time they would return to EL0.
pub fn kill(pid: Pid) -> bool {
    let running = PROCS.with(|p| p.end(pid, Status::KILLED, None)).is_some();
    wake_flagged();
    running
}

/// Sends `signal` to `pid`, whoever its parent is. `false` if there is no such process.
pub fn send(pid: Pid, signal: Signal) -> bool {
    let known = PROCS.with(|p| p.send_from_kernel(pid, signal));
    wake_flagged();
    known
}

/// Sends `signal` to all processes of `job` that run, descendants whose parent has ended too, and
/// says to how many. After signal 9 none of them runs its program again or gets a child.
pub fn signal_job(job: Job, signal: Signal) -> usize {
    let reached = PROCS.with(|p| p.signal_job(job, signal));
    wake_flagged();
    reached
}

/// [`signal_job`] for all processes of `user`, in one hold of the table and without allocating, so
/// that it works when users have used everything up.
pub fn signal_user(user: u32, signal: Signal) -> usize {
    let reached = PROCS.with(|p| p.signal_user(user, signal));
    wake_flagged();
    reached
}

/// One process as `ps` shows it.
#[derive(Debug, Clone, Copy)]
pub struct Listed {
    pub pid: Pid,
    pub user: u32,
    pub name: Name,
    pub status: Status,
    pub written: u64,
}

/// The process with the smallest pid above `pid`. One short hold of the table and no allocation:
/// whoever walks all of them sees none twice, and misses those that end meanwhile.
pub fn next_after(pid: Pid) -> Option<Listed> {
    PROCS.with(|table| {
        let (pid, status, p) = table
            .iter()
            .filter(|&(other, ..)| other > pid)
            .min_by_key(|&(other, ..)| other)?;
        let (ids, _) = table.credentials(pid)?;
        Some(Listed {
            pid,
            user: ids.user(),
            name: p.name,
            status: status.unwrap_or(Status::Running),
            written: p.bytes_written,
        })
    })
}

pub fn status(pid: Pid) -> Option<Status> {
    PROCS.with(|p| p.status(pid).map(|s| s.unwrap_or(Status::Running)))
}

pub fn bytes_written(pid: Pid) -> u64 {
    PROCS.with(|p| p.get(pid).map_or(0, |p| p.bytes_written))
}

/// Whether a thread of `pid` sleeps in the `wait` call, for tests.
pub fn is_waiting(pid: Pid) -> bool {
    PROCS.with(|p| p.is_waiting(pid))
}

/// The threads of `pid`, for tests.
pub fn thread_count(pid: Pid) -> usize {
    PROCS.with(|p| p.members(pid))
}

/// Waits up to `timeout_ms` for `pid` to end. A process of the kernel then stays until
/// [`reap`]. Sleeps until the end itself wakes the caller, so that it takes no longer than that;
/// only a second thread that waits for the same process, or one that waits for a child of a
/// program, looks every millisecond.
pub fn wait(pid: Pid, timeout_ms: u64) -> Option<Status> {
    let until = sched::deadline_in(timeout_ms);
    // Without the scheduler no process runs: there is nothing to wait for.
    let Some(me) = sched::current() else {
        return status(pid);
    };
    loop {
        if kcore::timer::counter() >= until {
            PROCS.with(|p| p.unwatch(pid, me));
            return status(pid);
        }
        match PROCS.with(|p| p.watch(pid, me)) {
            Watch::Gone => return None,
            Watch::Finished(status) => return Some(status),
            // The bound only matters if another thread reaps the process meanwhile.
            Watch::Watching => sched::park_until(until.min(sched::deadline_in(1000))),
            Watch::Untold => sched::sleep_ms(1),
        }
    }
}

/// Removes a finished process of the kernel and returns how it ended.
pub fn reap(pid: Pid) -> Option<Status> {
    let (process, status) = PROCS.with(|p| p.reap(pid))?;
    drop(process);
    Some(status)
}

/// [`wait`], then [`reap`]. A process still running after `timeout_ms` is killed and removed,
/// so that a caller that gives up leaves nothing behind; the result is then still `Running`.
pub fn wait_reap(pid: Pid, timeout_ms: u64) -> Option<Status> {
    let status = wait(pid, timeout_ms);
    if status == Some(Status::Running) {
        kill(pid);
        wait(pid, KILL_MS);
    }
    reap(pid);
    status
}

/// `(pid, name, status, bytes written)` of every process, for the tests only: it allocates under
/// the table's lock, without a way to be refused. [`next_after`] is for everything else.
pub fn list() -> Vec<(Pid, Name, Status, u64)> {
    PROCS.with(|p| {
        p.iter()
            .map(|(pid, status, p)| {
                let status = status.unwrap_or(Status::Running);
                (pid, p.name, status, p.bytes_written)
            })
            .collect()
    })
}
