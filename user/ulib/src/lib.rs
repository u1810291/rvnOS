//! User-space runtime. The only `unsafe` here is the `svc` instruction (and the name of the two
//! instructions a signal handler returns to, `signal`), the accesses to the mapped
//! framebuffer (`fb`) and the reading of argv (`args`).
//!
//! Syscall ABI (kernel/src/syscall.rs): `svc #0`, number in x8, arguments in x0..x4, result
//! in x0 (negative = error, Linux-style errno values). All other registers are preserved.

#![no_std]

use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};

pub mod signal;
pub mod sync;

pub mod sys {
    use core::sync::atomic::AtomicU32;

    pub const EXIT: u64 = 0;
    pub const WRITE: u64 = 1;
    pub const YIELD: u64 = 2;
    pub const SLEEP_MS: u64 = 3;
    pub const GETPID: u64 = 4;
    pub const READ_INPUT: u64 = 5;
    pub const DISPLAY_INFO: u64 = 6;
    pub const FILL_RECT: u64 = 7;
    pub const FB_MAP: u64 = 8;
    pub const FB_FLUSH: u64 = 9;
    pub const CLOCK: u64 = 10;
    pub const OPEN: u64 = 11;
    pub const READ: u64 = 12;
    pub const CLOSE: u64 = 13;
    pub const LSEEK: u64 = 14;
    pub const FSTAT: u64 = 15;
    pub const GETDENTS: u64 = 16;
    pub const SPAWN: u64 = 17;
    pub const WAIT: u64 = 18;
    pub const EXEC: u64 = 19;
    pub const FORK: u64 = 20;
    pub const MAP: u64 = 21;
    pub const UNMAP: u64 = 22;
    pub const THREAD_CREATE: u64 = 23;
    pub const THREAD_EXIT: u64 = 24;
    pub const GETTID: u64 = 25;
    pub const FUTEX_WAIT: u64 = 26;
    pub const FUTEX_WAKE: u64 = 27;
    pub const PIPE: u64 = 28;
    pub const DUP: u64 = 29;
    pub const KILL: u64 = 30;
    pub const SIGNAL_ACTION: u64 = 31;
    pub const SIGNAL_MASK: u64 = 32;
    pub const SIGNAL_RETURN: u64 = 33;
    pub const GET_IDS: u64 = 34;
    pub const SET_IDS: u64 = 35;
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

    /// `lseek`: where the offset counts from.
    pub const SEEK_SET: u64 = 0;
    pub const SEEK_CUR: u64 = 1;
    pub const SEEK_END: u64 = 2;

    /// `d_type` values of a directory record.
    pub const DT_UNKNOWN: u8 = 0;
    pub const DT_DIR: u8 = 4;
    pub const DT_REG: u8 = 8;
    pub const DT_LNK: u8 = 10;
    pub const EBUSY: i64 = -16;
    pub const ENOMEM: i64 = -12;
    pub const EFAULT: i64 = -14;
    pub const EACCES: i64 = -13;
    pub const ENODEV: i64 = -19;
    pub const EINVAL: i64 = -22;
    pub const ENOSYS: i64 = -38;
    pub const ETIMEDOUT: i64 = -110;

    /// evdev event types (Linux `include/uapi/linux/input-event-codes.h`).
    pub const EV_SYN: u16 = 0;
    pub const EV_KEY: u16 = 1;

    #[inline(always)]
    pub fn syscall(nr: u64, a0: u64, a1: u64, a2: u64) -> i64 {
        syscall4(nr, a0, a1, a2, 0)
    }

    #[inline(always)]
    pub fn syscall4(nr: u64, a0: u64, a1: u64, a2: u64, a3: u64) -> i64 {
        syscall5(nr, a0, a1, a2, a3, 0)
    }

    #[inline(always)]
    pub fn syscall5(nr: u64, a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> i64 {
        let ret: u64;
        // SAFETY: the kernel validates every argument; only x0 is written back.
        unsafe {
            core::arch::asm!("svc #0", inlateout("x0") a0 => ret, in("x1") a1, in("x2") a2,
                in("x3") a3, in("x4") a4, in("x8") nr, options(nostack))
        };
        ret as i64
    }

    pub fn exit(code: i64) -> ! {
        syscall(EXIT, code as u64, 0, 0);
        loop {
            core::hint::spin_loop();
        }
    }

    /// Writes to descriptor 1, the console unless it was replaced; returns bytes written or a
    /// negative error.
    pub fn write(bytes: &[u8]) -> i64 {
        write_to(1, bytes)
    }

    /// Writes to `fd`; returns bytes written, which may be fewer, or a negative error.
    pub fn write_to(fd: u64, bytes: &[u8]) -> i64 {
        write_to_raw(fd, bytes.as_ptr() as u64, bytes.len() as u64)
    }

    /// `write` with an arbitrary address (to test the kernel's pointer checks).
    pub fn write_raw(addr: u64, len: u64) -> i64 {
        write_to_raw(1, addr, len)
    }

    /// `write_to` with an arbitrary address.
    pub fn write_to_raw(fd: u64, addr: u64, len: u64) -> i64 {
        syscall(WRITE, fd, addr, len)
    }

    /// A new pipe: the descriptors of its end to read and its end to write.
    pub fn pipe() -> Result<(u32, u32), i64> {
        let mut fds = [0u8; 8];
        let r = pipe_raw(fds.as_mut_ptr() as u64);
        if r < 0 {
            return Err(r);
        }
        let both = u64::from_le_bytes(fds);
        Ok((both as u32, (both >> 32) as u32))
    }

    /// `pipe` with an arbitrary address.
    pub fn pipe_raw(addr: u64) -> i64 {
        syscall(PIPE, addr, 0, 0)
    }

    /// Makes descriptor `new` the same object as `old`, closing what it was. Returns `new`.
    pub fn dup(old: u64, new: u64) -> i64 {
        syscall(DUP, old, new, 0)
    }

    /// Sends a signal to a process of the same user, or to any if this one is of user 0: 0 or a
    /// negative error. 0 for `signal` only asks whether that is allowed. See [`crate::signal`].
    pub fn kill(pid: u64, signal: u64) -> i64 {
        syscall(KILL, pid, signal, 0)
    }

    /// What this process does with a signal: `handler` is 0, 1 or an address (see
    /// [`crate::signal::handle`]). Returns the one before.
    pub fn signal_action(signal: u64, handler: u64, restorer: u64) -> i64 {
        syscall(SIGNAL_ACTION, signal, handler, restorer)
    }

    /// Blocks (`how` 0), unblocks (1) or sets (2) signals. Returns the set before.
    pub fn signal_mask(how: u64, set: u64) -> i64 {
        syscall(SIGNAL_MASK, how, set, 0)
    }

    /// The record of the IDs of a process: user, group, number of further groups, 0, then 16 places
    /// for those (`cred::Credentials` in the kernel).
    pub type Ids = [u32; 20];

    /// The IDs of this process.
    pub fn get_ids(ids: &mut Ids) -> i64 {
        get_ids_raw(ids.as_mut_ptr() as u64)
    }

    /// `get_ids` with an arbitrary address.
    pub fn get_ids_raw(addr: u64) -> i64 {
        syscall(GET_IDS, addr, 0, 0)
    }

    /// Replaces all IDs of this process, which only user 0 may: 0, or `EPERM`, `EINVAL` or `EINTR`.
    /// Call [`close_from`] first unless the descriptors are meant to stay.
    pub fn set_ids(ids: &Ids) -> i64 {
        set_ids_raw(ids.as_ptr() as u64)
    }

    /// `set_ids` with an arbitrary address.
    pub fn set_ids_raw(addr: u64) -> i64 {
        syscall(SET_IDS, addr, 0, 0)
    }

    /// Descriptor numbers run from 0 to one below this (`vfs::MAX_DESCRIPTORS` in the kernel).
    pub const MAX_DESCRIPTORS: u64 = 64;

    /// Closes every descriptor from `first` up. Neither `set_ids` nor `exec` closes anything, so a
    /// program that gives up rights calls this before them.
    pub fn close_from(first: u64) {
        for fd in first..MAX_DESCRIPTORS {
            close(fd);
        }
    }

    /// Maps the framebuffer at page-aligned `va` and becomes the compositor. Returns the row
    /// stride in bytes, or a negative error (`EBUSY`: another process owns it).
    pub fn fb_map(va: u64) -> i64 {
        syscall(FB_MAP, va, 0, 0)
    }

    /// Shows a rectangle of the mapped framebuffer (compositor only).
    pub fn fb_flush(x: u32, y: u32, w: u32, h: u32) -> i64 {
        syscall(
            FB_FLUSH,
            u64::from(x) | u64::from(y) << 32,
            u64::from(w) | u64::from(h) << 32,
            0,
        )
    }

    /// Self-test only: asks the kernel to read `addr` with an ordinary privileged load.
    /// 1 = the load faulted (PAN), 0 = it succeeded.
    pub fn pan_probe(addr: u64) -> i64 {
        syscall(PAN_PROBE, addr, 0, 0)
    }

    /// Opens `path` read-only; returns a descriptor or a negative error.
    pub fn open(path: &str) -> i64 {
        open_raw(path.as_ptr() as u64, path.len() as u64, 0)
    }

    /// `open` with an arbitrary address, length and flags.
    pub fn open_raw(path: u64, len: u64, flags: u64) -> i64 {
        syscall(OPEN, path, len, flags)
    }

    /// Returns the bytes read (0 at the end) or a negative error.
    pub fn read(fd: u64, buf: &mut [u8]) -> i64 {
        read_raw(fd, buf.as_mut_ptr() as u64, buf.len() as u64)
    }

    /// `read` with an arbitrary address: the kernel writes only where this process may.
    pub fn read_raw(fd: u64, addr: u64, len: u64) -> i64 {
        syscall(READ, fd, addr, len)
    }

    pub fn close(fd: u64) -> i64 {
        syscall(CLOSE, fd, 0, 0)
    }

    /// Returns the new offset or a negative error.
    pub fn lseek(fd: u64, offset: i64, whence: u64) -> i64 {
        syscall(LSEEK, fd, offset as u64, whence)
    }

    /// What `fstat` reports.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct Stat {
        pub inode: u64,
        pub size: u64,
        pub mode: u32,
        pub links: u32,
        pub user: u32,
        pub group: u32,
    }

    pub fn fstat(fd: u64) -> Result<Stat, i64> {
        let mut raw = [0u8; 32];
        let r = fstat_raw(fd, raw.as_mut_ptr() as u64);
        if r < 0 {
            return Err(r);
        }
        let word = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().unwrap_or_default());
        Ok(Stat {
            inode: word(0),
            size: word(8),
            mode: word(16) as u32,
            links: (word(16) >> 32) as u32,
            user: word(24) as u32,
            group: (word(24) >> 32) as u32,
        })
    }

    pub fn fstat_raw(fd: u64, addr: u64) -> i64 {
        syscall(FSTAT, fd, addr, 0)
    }

    /// One record of a directory.
    #[derive(Debug, Clone, Copy)]
    pub struct Dirent<'a> {
        pub inode: u64,
        /// The offset of the following entry.
        pub next: i64,
        /// One of the `DT_` values.
        pub kind: u8,
        pub name: &'a [u8],
    }

    /// The records one `getdents` call filled in. Ends at a record whose lengths do not hold.
    pub struct Dirents<'a>(&'a [u8]);

    impl<'a> Iterator for Dirents<'a> {
        type Item = Dirent<'a>;

        fn next(&mut self) -> Option<Dirent<'a>> {
            let rest: &'a [u8] = self.0;
            let length = usize::from(u16::from_le_bytes(rest.get(16..18)?.try_into().ok()?));
            if length < 20 || !length.is_multiple_of(8) {
                return None;
            }
            let record = rest.get(..length)?;
            let name = record.get(19..)?;
            let name = name.get(..name.iter().position(|&b| b == 0)?)?;
            self.0 = rest.get(length..)?;
            Some(Dirent {
                inode: u64::from_le_bytes(record.get(..8)?.try_into().ok()?),
                next: i64::from_le_bytes(record.get(8..16)?.try_into().ok()?),
                kind: *record.get(18)?,
                name,
            })
        }
    }

    /// The next entries of a directory, as many as fit in `buf`; none at the end.
    pub fn getdents(fd: u64, buf: &mut [u8]) -> Result<Dirents<'_>, i64> {
        let n = getdents_raw(fd, buf.as_mut_ptr() as u64, buf.len() as u64);
        if n < 0 {
            return Err(n);
        }
        Ok(Dirents(buf.get(..n as usize).unwrap_or(&[])))
    }

    pub fn getdents_raw(fd: u64, addr: u64, len: u64) -> i64 {
        syscall(GETDENTS, fd, addr, len)
    }

    /// Starts the program at `path`; `args` is its arguments, each ended by a NUL. Returns the
    /// pid or a negative error: `E2BIG` for too many or too long arguments, `EINVAL` for a
    /// block that does not end with a NUL.
    pub fn spawn(path: &str, args: &[u8]) -> i64 {
        spawn_raw(
            path.as_ptr() as u64,
            path.len() as u64,
            args.as_ptr() as u64,
            args.len() as u64,
        )
    }

    /// `spawn` with arbitrary addresses and lengths.
    pub fn spawn_raw(path: u64, len: u64, args: u64, args_len: u64) -> i64 {
        syscall4(SPAWN, path, len, args, args_len)
    }

    /// Replaces this program with the one at `path`; `args` as for [`spawn`]. Returns only on
    /// failure, with the negative error.
    pub fn exec(path: &str, args: &[u8]) -> i64 {
        exec_raw(
            path.as_ptr() as u64,
            path.len() as u64,
            args.as_ptr() as u64,
            args.len() as u64,
        )
    }

    /// `exec` with arbitrary addresses and lengths.
    pub fn exec_raw(path: u64, len: u64, args: u64, args_len: u64) -> i64 {
        syscall4(EXEC, path, len, args, args_len)
    }

    /// Makes a copy of this process: 0 in the child, the child's pid in the parent, or a
    /// negative error.
    pub fn fork() -> i64 {
        syscall(FORK, 0, 0, 0)
    }

    /// `len` bytes, rounded up to pages, of new zeroed memory: its address, or a negative
    /// error (`EINVAL` for 0, `ENOMEM` past 32 MiB per process or without memory). See
    /// [`crate::mem`] for access to it.
    pub fn map(len: u64) -> i64 {
        syscall(MAP, len, 0, 0)
    }

    /// Takes back pages of [`map`]. `EINVAL` if not all of the range is mapped by it.
    pub fn unmap(addr: u64, len: u64) -> i64 {
        syscall(UNMAP, addr, len, 0)
    }

    /// Starts a thread at `entry` with stack pointer `stack`, `arg` in x0 and `tls` in
    /// TPIDR_EL0. Its id, or a negative error (`EAGAIN`: too many threads). The kernel writes
    /// the id to the u32 at `tid_address` before the thread runs, and 0 when it ends (0: not
    /// wanted). See [`crate::thread`].
    pub fn thread_create(entry: u64, stack: u64, arg: u64, tls: u64, tid_address: u64) -> i64 {
        syscall5(THREAD_CREATE, entry, stack, arg, tls, tid_address)
    }

    /// `futex_wait`: no time limit.
    pub const FOREVER: u64 = u64::MAX;

    /// Sleeps while `word` is `expected`, until [`futex_wake`] chooses this thread: 0. Otherwise
    /// `EAGAIN`, the word is something else, or `ETIMEDOUT`, at least `timeout_ms` milliseconds
    /// have passed (0: without sleeping), or `EINTR`, this thread has handled a signal. Look at the
    /// word again after every return.
    pub fn futex_wait(word: &AtomicU32, expected: u32, timeout_ms: u64) -> i64 {
        futex_wait_raw(word.as_ptr() as u64, expected.into(), timeout_ms)
    }

    /// `futex_wait` with an arbitrary address and expected value.
    pub fn futex_wait_raw(address: u64, expected: u64, timeout_ms: u64) -> i64 {
        syscall(FUTEX_WAIT, address, expected, timeout_ms)
    }

    /// Wakes up to `count` threads of this process that sleep at `word`, the longest waiting
    /// first; how many. Change the word before.
    pub fn futex_wake(word: &AtomicU32, count: u64) -> i64 {
        futex_wake_raw(word.as_ptr() as u64, count)
    }

    /// `futex_wake` with an arbitrary address.
    pub fn futex_wake_raw(address: u64, count: u64) -> i64 {
        syscall(FUTEX_WAKE, address, count, 0)
    }

    /// `wait`: any child.
    pub const ANY: i64 = -1;

    /// Sleeps until the child `pid` (or [`ANY`]) has finished and removes it: its pid and
    /// status word (see [`exited`], [`killed`]). `EINTR` if none has and this thread has handled a
    /// signal.
    pub fn wait(pid: i64) -> Result<(u64, u32), i64> {
        let mut status = 0u32;
        let r = wait_raw(pid as u64, core::ptr::from_mut(&mut status) as u64, 0);
        if r < 0 {
            Err(r)
        } else {
            Ok((r as u64, status))
        }
    }

    /// [`wait`] without sleeping: `None` while no such child has finished.
    pub fn try_wait(pid: i64) -> Result<Option<(u64, u32)>, i64> {
        let mut status = 0u32;
        let r = wait_raw(pid as u64, core::ptr::from_mut(&mut status) as u64, 1);
        match r {
            0 => Ok(None),
            r if r < 0 => Err(r),
            r => Ok(Some((r as u64, status))),
        }
    }

    /// `wait` with arbitrary arguments; `status` is an address, 0 for none.
    pub fn wait_raw(pid: u64, status: u64, flags: u64) -> i64 {
        syscall(WAIT, pid, status, flags)
    }

    /// The signal that ended the process, 9 also if the kernel killed it; 0 if it exited.
    pub fn ended_by(status: u32) -> u64 {
        u64::from(status & 0x7f)
    }

    /// The exit code in a status word, `None` if the process was killed.
    pub fn exited(status: u32) -> Option<u8> {
        (status & 0x7f == 0).then_some((status >> 8) as u8)
    }

    /// Whether the kernel killed the process.
    pub fn killed(status: u32) -> bool {
        status & 0x7f == 9
    }

    pub fn yield_now() {
        syscall(YIELD, 0, 0, 0);
    }

    /// Sleeps for at least `ms` milliseconds, at most a minute: 0, or `EINTR` if the thread has
    /// handled a signal before that. Only a program with handlers need look at the result.
    pub fn sleep_ms(ms: u64) -> i64 {
        syscall(SLEEP_MS, ms, 0, 0)
    }

    /// The virtual counter, in ticks of `clock_frequency`.
    pub fn clock_ticks() -> u64 {
        syscall(CLOCK, 0, 0, 0) as u64
    }

    /// Frequency of `clock_ticks`, in Hz.
    pub fn clock_frequency() -> u64 {
        syscall(CLOCK, 1, 0, 0) as u64
    }

    pub fn getpid() -> u64 {
        syscall(GETPID, 0, 0, 0) as u64
    }

    /// One input event, as `read_input` delivers it.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct InputEvent {
        pub kind: u16,
        pub code: u16,
        pub value: u32,
        /// Microseconds after kernel entry at which the kernel received it.
        pub time_us: u64,
    }

    /// Fills `events` (at most 32 are used); blocks while none are queued. Returns the count
    /// (possibly 0 after a wake-up) or a negative error (`ENODEV`: no input device, `EINTR`: a
    /// signal was handled).
    pub fn read_input(events: &mut [InputEvent]) -> i64 {
        let mut raw = [0u8; 16 * 32];
        let max = events.len().min(32);
        let n = syscall(READ_INPUT, raw.as_mut_ptr() as u64, max as u64, 0);
        if n > 0 {
            for (e, b) in events.iter_mut().zip(raw.chunks_exact(16)).take(n as usize) {
                *e = InputEvent {
                    kind: u16::from_le_bytes([b[0], b[1]]),
                    code: u16::from_le_bytes([b[2], b[3]]),
                    value: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                    time_us: u64::from_le_bytes(b[8..16].try_into().unwrap_or_default()),
                };
            }
        }
        n
    }

    /// Whether an input device exists (does not block).
    pub fn has_input() -> bool {
        syscall(READ_INPUT, 0, 0, 0) >= 0
    }

    /// `(width, height)` of the display, if there is one.
    pub fn display_info() -> Option<(u32, u32)> {
        let r = syscall(DISPLAY_INFO, 0, 0, 0);
        (r >= 0).then_some(((r as u64 >> 32) as u32, r as u32))
    }

    /// Fills a rectangle with `color` (`0x00RRGGBB`) and shows it.
    pub fn fill_rect(x: u32, y: u32, width: u32, height: u32, color: u32) -> i64 {
        syscall(
            FILL_RECT,
            u64::from(x) | u64::from(y) << 32,
            u64::from(width) | u64::from(height) << 32,
            u64::from(color),
        )
    }
}

pub struct Console;

impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        write_all(1, s.as_bytes()).map_err(|_| fmt::Error)
    }
}

#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        use core::fmt::Write as _;
        let _ = writeln!($crate::Console, $($arg)*);
    }};
}

/// Prints a line to descriptor 2: errors, which must not go where the output does.
#[macro_export]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use core::fmt::Write as _;
        let _ = writeln!($crate::Output::new(2), $($arg)*);
    }};
}

/// Writes all of `bytes` to `fd`, in as many calls as that takes. It goes on after a signal.
pub fn write_all(fd: u64, mut bytes: &[u8]) -> Result<(), i64> {
    while !bytes.is_empty() {
        match sys::write_to(fd, bytes) {
            0 => return Err(sys::EIO), // it would go on for ever
            sys::EINTR => {}
            n if n < 0 => return Err(n),
            n => bytes = bytes.get(n as usize..).unwrap_or_default(),
        }
    }
    Ok(())
}

/// Text to a descriptor, all of it, a line at a time: so a line of up to [`Output::ROOM`] bytes is
/// not mixed with what others write there. What comes after the last line end needs a `flush`.
pub struct Output {
    fd: u64,
    line: [u8; Self::ROOM],
    len: usize,
    /// The first error of a write; nothing is written after it.
    pub error: Option<i64>,
}

impl Output {
    pub const ROOM: usize = 256;

    pub const fn new(fd: u64) -> Self {
        Self {
            fd,
            line: [0; Self::ROOM],
            len: 0,
            error: None,
        }
    }

    pub fn flush(&mut self) {
        if self.error.is_none() {
            self.error = write_all(self.fd, &self.line[..self.len]).err();
        }
        self.len = 0;
    }
}

impl fmt::Write for Output {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() {
            self.line[self.len] = b;
            self.len += 1;
            if b == b'\n' || self.len == Self::ROOM {
                self.flush();
            }
        }
        self.error.map_or(Ok(()), |_| Err(fmt::Error))
    }
}

/// What to tell a person about the error of a call.
pub fn error_text(errno: i64) -> &'static str {
    match errno {
        sys::EPERM => "not permitted",
        sys::ENOENT => "no such file or directory",
        sys::ESRCH => "no such process",
        sys::EINTR => "interrupted",
        sys::EIO => "input/output error",
        sys::EBADF => "bad descriptor",
        sys::ENOMEM => "out of memory",
        sys::ENOTDIR => "not a directory",
        sys::EISDIR => "is a directory",
        sys::EINVAL => "invalid argument",
        sys::EMFILE => "too many open files",
        sys::ENAMETOOLONG => "name too long",
        sys::EOPNOTSUPP => "not supported",
        sys::EPIPE => "broken pipe",
        _ => "unknown error",
    }
}

/// Threads of this process. They share its memory: data they pass to each other goes through
/// statics with atomics.
pub mod thread {
    use core::hint::black_box;
    use core::sync::atomic::{AtomicU32, Ordering};

    use super::mem::Mapping;
    use super::sys;

    /// Runs `entry(arg)` in a new thread on `stack`, which must stay mapped, and unused by
    /// others, until the thread has ended. The thread's id, or the errno.
    pub fn spawn(entry: extern "C" fn(u64) -> !, stack: &Mapping, arg: u64) -> Result<u32, i64> {
        spawn_at(entry, stack, arg, 0)
    }

    /// [`spawn`] for a thread to be waited for with [`join`]. `id` holds its id until it has ended,
    /// then 0; one word for each such thread at a time. It is static, as the kernel writes to it
    /// whenever the thread ends.
    pub fn spawn_joinable(
        entry: extern "C" fn(u64) -> !,
        stack: &Mapping,
        arg: u64,
        id: &'static AtomicU32,
    ) -> Result<u32, i64> {
        spawn_at(entry, stack, arg, id.as_ptr() as u64)
    }

    fn spawn_at(
        entry: extern "C" fn(u64) -> !,
        stack: &Mapping,
        arg: u64,
        id: u64,
    ) -> Result<u32, i64> {
        let top = stack.address() + stack.bytes();
        let r = sys::thread_create(entry as usize as u64, top, arg, 0, id);
        if r < 0 { Err(r) } else { Ok(r as u32) }
    }

    /// Sleeps until the thread that [`spawn_joinable`] gave `id` has ended. Then all it wrote is
    /// visible to the caller, and its stack may be unmapped or used again. Several threads may
    /// wait for one.
    pub fn join(id: &AtomicU32) {
        loop {
            // Acquire: the kernel writes the 0 after a barrier that follows all the thread did.
            match id.load(Ordering::Acquire) {
                0 => return,
                running => sys::futex_wait(id, running, sys::FOREVER),
            };
        }
    }

    /// Ends the calling thread, and the process, with exit code 0, if it is the last one.
    pub fn exit() -> ! {
        sys::syscall(sys::THREAD_EXIT, 0, 0, 0);
        loop {
            core::hint::spin_loop();
        }
    }

    /// The calling thread's id.
    pub fn id() -> u32 {
        sys::syscall(sys::GETTID, 0, 0, 0) as u32
    }

    /// Has the kernel end the process for a data abort of the calling thread, for tests: a store
    /// from EL0 to its stack, where nothing is mapped. (A system call with such an address would
    /// only return `EFAULT`.)
    ///
    /// A thread on a [`Mapping`] unmaps the page it stands on. The first thread's stack is not
    /// from `map`, so that is refused; it goes on past the end of its stack instead, below which
    /// two pages are never mapped (crates/kcore/src/mm.rs, `MAP_END`).
    pub fn fault() -> ! {
        let word = AtomicU32::new(0);
        let page = core::ptr::from_ref(&word) as u64 & !4095;
        // Once is enough, unless another thread maps the page again before the store.
        while sys::unmap(page, 4096) == 0 {
            word.store(1, Ordering::Relaxed);
            black_box(&word);
        }
        loop {
            overflow(0);
        }
    }

    /// Calls itself until the stack is used up. Each call writes its frame, which is smaller than
    /// a page, so none steps over the unmapped ones.
    #[inline(never)]
    fn overflow(depth: u64) -> u64 {
        let frame = black_box([depth; 32]);
        if depth == u64::MAX {
            return 0;
        }
        // Used after the call, so that it stays a call.
        overflow(depth + 1) ^ black_box(&frame)[0]
    }
}

/// Memory from `map`.
pub mod mem {
    use super::sys;

    /// One mapping: where it is, and no access to it, so that unmapping it (also in part, with
    /// [`sys::unmap`]) leaves nothing dangling. A [`Mover`] reads and writes it; a thread whose
    /// stack it is ([`crate::thread::spawn`]) uses it from EL0.
    pub struct Mapping {
        base: u64,
        words: usize,
    }

    impl Mapping {
        /// Maps `len` bytes, rounded up to pages; `Err` carries the errno.
        pub fn new(len: u64) -> Result<Self, i64> {
            let at = sys::map(len);
            if at < 0 {
                return Err(at);
            }
            Ok(Self {
                base: at as u64,
                // In range: the kernel mapped that much.
                words: len.next_multiple_of(4096) as usize / 8,
            })
        }

        pub fn address(&self) -> u64 {
            self.base
        }

        /// The mapped size.
        pub fn bytes(&self) -> u64 {
            self.words as u64 * 8
        }

        /// The same in 64-bit words.
        pub fn words(&self) -> usize {
            self.words
        }

        /// Unmaps all of it: 0 or a negative error.
        pub fn unmap(self) -> i64 {
            sys::unmap(self.address(), self.bytes())
        }
    }

    /// Copies between this program's variables and any address, by way of a pipe: the kernel does
    /// the access, so an address that is not mapped gives `EFAULT` instead of ending the process.
    ///
    /// It belongs to one thread of one process: two that use it at once get each other's bytes.
    /// After `fork` parent and child have the same pipe, so the child makes a `Mover` of its own.
    /// It has two descriptors until it is dropped.
    pub struct Mover {
        reader: u64,
        writer: u64,
    }

    impl Mover {
        /// The most that is in the pipe at a time. A pipe holds as much (kernel/src/pipe.rs), so
        /// no call here ever waits.
        pub const STEP: usize = 16 << 10;

        /// `Err` carries the errno of `pipe`.
        pub fn new() -> Result<Self, i64> {
            sys::pipe().map(|(reader, writer)| Self {
                reader: reader.into(),
                writer: writer.into(),
            })
        }

        /// Writes `bytes` to address `at`: their number, or a negative error, with some of them
        /// perhaps written.
        pub fn store(&self, at: u64, bytes: &[u8]) -> i64 {
            self.copy(bytes.as_ptr() as u64, at, bytes.len())
        }

        /// Fills `bytes` from address `at`: their number, or a negative error, with some of them
        /// perhaps changed.
        pub fn load(&self, at: u64, bytes: &mut [u8]) -> i64 {
            self.copy(at, bytes.as_mut_ptr() as u64, bytes.len())
        }

        /// [`Mover::store`] for one 64-bit word.
        pub fn store_word(&self, at: u64, value: u64) -> i64 {
            self.store(at, &value.to_le_bytes())
        }

        /// [`Mover::load`] for one 64-bit word.
        pub fn load_word(&self, at: u64) -> Result<u64, i64> {
            let mut bytes = [0; 8];
            match self.load(at, &mut bytes) {
                8 => Ok(u64::from_le_bytes(bytes)),
                error => Err(error),
            }
        }

        fn copy(&self, from: u64, to: u64, len: usize) -> i64 {
            for done in (0..len).step_by(Self::STEP) {
                let step = (len - done).min(Self::STEP);
                let done = done as u64;
                let error = self.step(from.saturating_add(done), to.saturating_add(done), step);
                if error != 0 {
                    return error;
                }
            }
            len as i64
        }

        /// Copies up to [`Mover::STEP`] bytes: 0 or a negative error. The pipe is empty before and
        /// after, also after an error.
        fn step(&self, from: u64, to: u64, len: usize) -> i64 {
            let mut there = 0;
            while there < len {
                let at = from.saturating_add(there as u64);
                match sys::write_to_raw(self.writer, at, (len - there) as u64) {
                    n if n > 0 => there += n as usize,
                    error => return self.give_up(there, error),
                }
            }
            let mut done = 0;
            while done < len {
                let at = to.saturating_add(done as u64);
                match sys::read_raw(self.reader, at, (len - done) as u64) {
                    n if n > 0 => done += n as usize,
                    0 => return sys::EPIPE, // the bytes are gone: not only this thread reads here
                    error => return self.give_up(len - done, error),
                }
            }
            0
        }

        /// Takes the `left` bytes that are still in the pipe out of it, and returns `error`.
        fn give_up(&self, mut left: usize, error: i64) -> i64 {
            let mut sink = [0; 256];
            while left > 0 {
                let part = left.min(sink.len());
                match sys::read(self.reader, &mut sink[..part]) {
                    n if n > 0 => left -= n as usize,
                    _ => break, // closed by someone else: nothing works any more
                }
            }
            error
        }
    }

    impl Drop for Mover {
        fn drop(&mut self) {
            sys::close(self.reader);
            sys::close(self.writer);
        }
    }
}

/// The framebuffer, mapped into this process once it becomes the compositor.
pub mod fb {
    use super::sys;

    /// Where the kernel is asked to map it (inside the user range, clear of the program and
    /// stack).
    pub const BASE: u64 = 0x80_2000_0000;

    pub struct Framebuffer {
        base: *mut u32,
        stride_px: usize,
        pub width: u32,
        pub height: u32,
    }

    impl Framebuffer {
        /// Maps the framebuffer; `Err` carries the errno (`EBUSY`: someone else owns it,
        /// `ENODEV`: no display).
        pub fn map() -> Result<Self, i64> {
            let (width, height) = sys::display_info().ok_or(sys::ENODEV)?;
            let stride = sys::fb_map(BASE);
            if stride < 0 {
                return Err(stride);
            }
            Ok(Self {
                base: BASE as *mut u32,
                stride_px: stride as usize / 4,
                width,
                height,
            })
        }

        /// Fills a rectangle (clipped to the screen) with `0x00RRGGBB`. Call `flush` to show it.
        pub fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
            let (x1, y1) = (
                x.saturating_add(w).min(self.width),
                y.saturating_add(h).min(self.height),
            );
            for row in y..y1 {
                for col in x..x1 {
                    // SAFETY: (col, row) is inside the width x height pixels the kernel
                    // mapped read-write at `base`, rows `stride_px` apart.
                    unsafe {
                        self.base
                            .add(row as usize * self.stride_px + col as usize)
                            .write_volatile(color)
                    };
                }
            }
        }

        pub fn pixel(&self, x: u32, y: u32) -> Option<u32> {
            // SAFETY: bounds checked against the mapped width and height.
            (x < self.width && y < self.height).then(|| unsafe {
                self.base
                    .add(y as usize * self.stride_px + x as usize)
                    .read_volatile()
            })
        }

        pub fn flush(&self, x: u32, y: u32, w: u32, h: u32) -> i64 {
            sys::fb_flush(x, y, w, h)
        }
    }
}

static ARGC: AtomicU64 = AtomicU64::new(0);
static ARGV: AtomicU64 = AtomicU64::new(0);

/// Records where the kernel put the arguments (`entry!` does this).
///
/// # Safety
/// `argv` must be the address of `argc` pointers, each to a NUL-terminated string, and all of
/// it must stay mapped and unchanged while the program runs.
pub unsafe fn set_args(argc: u64, argv: u64) {
    ARGC.store(argc, Ordering::Relaxed);
    ARGV.store(argv, Ordering::Relaxed);
}

/// The arguments this program was started with, the program's name first.
pub fn args() -> Args {
    Args {
        next: 0,
        count: ARGC.load(Ordering::Relaxed),
    }
}

pub struct Args {
    next: u64,
    count: u64,
}

impl Iterator for Args {
    type Item = &'static [u8];

    fn next(&mut self) -> Option<&'static [u8]> {
        if self.next >= self.count {
            return None;
        }
        let table = ARGV.load(Ordering::Relaxed) as *const *const u8;
        // SAFETY: `count` is nonzero only after `set_args`, whose contract says the table has
        // that many pointers, and `next` is below it.
        let start = unsafe { table.add(self.next as usize).read() };
        let mut len = 0;
        // SAFETY: by the same contract the string ends in a NUL, and every byte up to it is
        // readable.
        while unsafe { start.add(len).read() } != 0 {
            len += 1;
        }
        self.next += 1;
        // SAFETY: the `len` bytes just read, unchanged for the life of the program.
        Some(unsafe { core::slice::from_raw_parts(start, len) })
    }
}

/// An argument that is a decimal number.
pub fn decimal(arg: &[u8]) -> Option<u64> {
    core::str::from_utf8(arg).ok()?.parse().ok()
}

/// Defines `_start(argc, argv)`, which records the arguments (see `args`), calls
/// `main() -> i64` and exits with its result.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn _start(argc: u64, argv: u64) -> ! {
            // SAFETY: the kernel starts every program with x0 = argc and x1 = argv, on its
            // stack above the initial stack pointer.
            unsafe { $crate::set_args(argc, argv) };
            let code: i64 = $main();
            $crate::sys::exit(code)
        }
    };
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("user panic: {info}");
    sys::exit(101)
}
