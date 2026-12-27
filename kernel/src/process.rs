//! User processes: loading ELF programs into their own address space, running them at EL0
//! on a kernel thread, system calls, faults and kills.
//!
//! A process is one thread for now. The kernel never dereferences user pointers: syscalls
//! copy through `kcore::user::copy_*_user`, which check EL0 permissions and turn faults into
//! `EFAULT`. Any other exception from EL0 kills only the faulting process.
//!
//! Devices (K7) are reached through three calls for now: `read_input` (blocking, evdev-style
//! events), `display_info` and `fill_rect`.

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use kcore::exception::{Esr, TrapFrame};
use kcore::mm::{AddressSpace, USER_BASE, USER_TOP};
use kcore::sync::IrqCell;
use mm::paging::Attributes;

use crate::sched::{self, Tid};

/// The first user program (user/init), built and embedded by kernel/build.rs.
pub static INIT_ELF: &[u8] = include_bytes!(env!("USER_INIT_ELF"));
/// init's mode at boot: greet, then echo input to the screen while devices exist (keep in
/// sync with user/init/src/main.rs).
pub const INIT_SESSION: u64 = 8;

pub type Pid = u64;

const STACK_PAGES: usize = 16;
/// Top of every user stack, with an unmapped guard region above it.
const STACK_TOP: u64 = USER_TOP - 0x10_0000;

pub mod sys {
    pub const EXIT: u64 = 0;
    pub const WRITE: u64 = 1;
    pub const YIELD: u64 = 2;
    pub const SLEEP_MS: u64 = 3;
    pub const GETPID: u64 = 4;
    /// read_input(buf, max): up to `max` 16-byte events (le16 type, le16 code, le32 value,
    /// le64 microseconds since kernel entry); blocks while there are none. Returns the
    /// count (0 after a wake-up without events).
    pub const READ_INPUT: u64 = 5;
    /// display_info(): `width << 32 | height`.
    pub const DISPLAY_INFO: u64 = 6;
    /// fill_rect(x | y << 32, width | height << 32, 0x00RRGGBB): fills and shows a rectangle.
    pub const FILL_RECT: u64 = 7;
    /// fb_map(va): maps the framebuffer read-write at page-aligned user address `va` and makes
    /// the caller the compositor. Returns the row stride in bytes; `EBUSY` if another process
    /// owns the framebuffer, `ENODEV` without a display. Pixels are 0x00RRGGBB little-endian
    /// u32s, `width * 4` bytes per row (see display_info). Released when the process ends.
    pub const FB_MAP: u64 = 8;
    /// fb_flush(x | y << 32, width | height << 32): shows that rectangle of the framebuffer
    /// (compositor only).
    pub const FB_FLUSH: u64 = 9;
    /// clock(which): 0 = the virtual counter (CNTVCT_EL0) in ticks, 1 = its frequency in Hz.
    /// EL0 cannot read the counter itself (CNTKCTL_EL1.EL0VCTEN stays 0), so benchmarks ask.
    pub const CLOCK: u64 = 10;
    /// pan_probe(addr): self-test only (refused unless the self-test enabled it). Makes the
    /// kernel read `addr` with an ordinary load; returns 1 if that faulted (PAN working), 0
    /// if it succeeded.
    pub const PAN_PROBE: u64 = 0x100;
    pub const EIO: i64 = -5;
    pub const ENOMEM: i64 = -12;
    pub const EBUSY: i64 = -16;
    pub const EFAULT: i64 = -14;
    pub const ENODEV: i64 = -19;
    pub const EINVAL: i64 = -22;
    pub const ENOSYS: i64 = -38;
}

/// Events copied out per `read_input` call at most.
const MAX_INPUT_EVENTS: usize = 32;
const INPUT_EVENT_SIZE: usize = 16;
/// Set by the self-test around the PAN check; the probe syscall is refused otherwise.
pub static PAN_PROBE_ENABLED: AtomicBool = AtomicBool::new(false);
static FIRST_USER: AtomicBool = AtomicBool::new(true);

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
}

struct Process {
    name: &'static str,
    entry: u64,
    args: (u64, u64),
    status: Status,
    kill: bool,
    tid: Option<Tid>,
    bytes_written: u64,
}

static PROCS: IrqCell<BTreeMap<Pid, Process>> = IrqCell::new(BTreeMap::new());
static BY_TID: IrqCell<BTreeMap<Tid, Pid>> = IrqCell::new(BTreeMap::new());
static NEXT_PID: AtomicU64 = AtomicU64::new(1);

/// Installs the syscall, user-fault and return-to-user handlers. Call before secondary CPUs
/// start (the hooks are boot-time cells).
pub fn init() {
    // Boot-time cells: set with IRQs masked (they may already be enabled here).
    kcore::irq::without_interrupts(|| {
        kcore::exception::set_syscall_handler(syscall);
        kcore::exception::set_user_fault_handler(user_fault);
        kcore::exception::set_user_return_hook(before_user_return);
    });
}

/// Why a process could not be started. Recoverable: the caller decides (boot prints it and goes
/// on to the shell; a test counts it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnError {
    /// The bytes are not a loadable AArch64 ELF.
    NotElf,
    /// Out of ASIDs or memory for a new address space.
    NoAddressSpace,
    /// A segment's address range overflows.
    BadSegment,
    /// A segment (or the stack) would lie outside user space.
    OutsideUserSpace,
    /// Mapping or filling user memory failed.
    Map(kcore::mm::UserMapError),
    /// The scheduler could not create the thread.
    NoThread,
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
        }
    }
}

impl From<kcore::mm::UserMapError> for SpawnError {
    fn from(e: kcore::mm::UserMapError) -> Self {
        Self::Map(e)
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

/// Loads `image` into a new address space. Returns it and the entry address.
fn load(bytes: &[u8]) -> Result<(Arc<AddressSpace>, u64), SpawnError> {
    let image = elf::parse(bytes).map_err(|_| SpawnError::NotElf)?;
    let aspace = AddressSpace::new().ok_or(SpawnError::NoAddressSpace)?;
    // Position-independent images go at the bottom of user space; static ones must already
    // lie inside it.
    let base = if image.position_independent {
        USER_BASE
    } else {
        0
    };
    for seg in &image.segments {
        let (lo, hi) = seg.pages();
        let (start, end) = (
            base.checked_add(lo).ok_or(SpawnError::BadSegment)?,
            base.checked_add(hi).ok_or(SpawnError::BadSegment)?,
        );
        if start < USER_BASE || end > STACK_TOP - (STACK_PAGES as u64) * mm::PAGE_SIZE {
            return Err(SpawnError::OutsideUserSpace);
        }
        aspace.map_zeroed(
            start,
            ((end - start) / mm::PAGE_SIZE) as usize,
            attrs_for(seg),
        )?;
        aspace.write(base + seg.vaddr, image.file_bytes(bytes, seg))?;
    }
    for r in &image.relocations {
        aspace.write(base + r.offset, &(base + r.addend).to_le_bytes())?;
    }
    let stack_base = STACK_TOP - (STACK_PAGES as u64) * mm::PAGE_SIZE;
    aspace.map_zeroed(stack_base, STACK_PAGES, Attributes::USER_DATA)?;
    Ok((aspace, base + image.entry))
}

/// Starts `bytes` (an ELF program) as a new process on `cpu`, with `arg0`/`arg1` in x0/x1.
pub fn spawn(
    name: &'static str,
    bytes: &[u8],
    cpu: usize,
    arg0: u64,
    arg1: u64,
) -> Result<Pid, SpawnError> {
    let (aspace, entry) = load(bytes)?;
    let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
    PROCS.with(|p| {
        p.insert(
            pid,
            Process {
                name,
                entry,
                args: (arg0, arg1),
                status: Status::Running,
                kill: false,
                tid: None,
                bytes_written: 0,
            },
        )
    });
    let tid = sched::spawn_with(
        cpu,
        sched::PRIO_NORMAL,
        name,
        user_thread,
        pid as usize,
        Some(aspace),
    );
    match tid {
        Some(tid) => {
            PROCS.with(|p| p.get_mut(&pid).map(|proc_| proc_.tid = Some(tid)));
            Ok(pid)
        }
        None => {
            PROCS.with(|p| p.remove(&pid));
            Err(SpawnError::NoThread)
        }
    }
}

/// Kernel side of a process thread: registers itself, then drops to EL0.
fn user_thread(pid: usize) {
    let pid = pid as Pid;
    let Some((entry, (a0, a1))) = PROCS.with(|p| p.get(&pid).map(|p| (p.entry, p.args))) else {
        return;
    };
    if let Some(tid) = sched::current() {
        BY_TID.with(|m| m.insert(tid, pid));
    }
    if FIRST_USER.swap(false, Ordering::Relaxed) {
        crate::timeline::mark("first-user");
        kprintln!(
            "boot: first user process ({}) entering EL0 {} us after kernel entry (M2)",
            PROCS.with(|p| p.get(&pid).map_or("?", |p| p.name)),
            crate::timeline::since_entry_us("first-user")
        );
    }
    kcore::user::enter_user(entry, STACK_TOP, a0, a1)
}

fn current_pid() -> Option<Pid> {
    let tid = sched::current()?;
    BY_TID.with(|m| m.get(&tid).copied())
}

/// Records the final status of the current process and ends its thread.
fn finish(status: Status) -> ! {
    if let Some(pid) = current_pid() {
        // Before the address space, which still maps the framebuffer, is dropped: the display
        // may be removed and its frames freed from here on. Safe only because a process has one
        // thread, this one, which never returns to EL0. Dropping the address space later
        // leaves shared frames alone and invalidates its ASID before the ASID is used again.
        // Threads in one process (plan step P3) break this: ownership must then be released
        // when the address space goes.
        release_framebuffer(pid);
        let name = PROCS.with(|p| {
            p.get_mut(&pid).map(|proc_| {
                proc_.status = status;
                proc_.name
            })
        });
        if let Some(tid) = sched::current() {
            BY_TID.with(|m| m.remove(&tid));
        }
        if let Status::Killed {
            reason, elr, far, ..
        } = status
        {
            kprintln!(
                "process {pid} ({}) killed: {reason} (ELR {elr:#x}, FAR {far:#x})",
                name.unwrap_or("?")
            );
        }
    }
    sched::exit()
}

fn syscall(frame: &mut TrapFrame) {
    let (nr, a0, a1, a2) = (frame.x[8], frame.x[0], frame.x[1], frame.x[2]);
    crate::trace::event(crate::trace::Event::Syscall, nr, a0);
    let result: i64 = match nr {
        sys::EXIT => finish(Status::Exited(a0 as i64)),
        sys::WRITE => write(a0, a1, a2),
        sys::YIELD => {
            sched::yield_now();
            0
        }
        sys::SLEEP_MS => {
            sched::sleep_ms(a0.min(60_000));
            0
        }
        sys::GETPID => current_pid().map_or(sys::EINVAL, |p| p as i64),
        sys::READ_INPUT => read_input(a0, a1),
        sys::DISPLAY_INFO => crate::display::size().map_or(sys::ENODEV, |(w, h)| {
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
        sys::PAN_PROBE if PAN_PROBE_ENABLED.load(Ordering::Relaxed) => {
            i64::from(kcore::user::privileged_read_faults(a0))
        }
        _ => sys::ENOSYS,
    };
    frame.x[0] = result as u64;
}

/// write(fd, buf, len): fd 1 or 2 = console. Copies through the checked user-copy path.
fn write(fd: u64, buf: u64, len: u64) -> i64 {
    if fd != 1 && fd != 2 {
        return sys::EINVAL;
    }
    let len = len.min(4096) as usize;
    let mut chunk = [0u8; 256];
    let mut done = 0;
    while done < len {
        let n = (len - done).min(chunk.len());
        if kcore::user::copy_from_user(&mut chunk[..n], buf + done as u64).is_err() {
            return if done == 0 { sys::EFAULT } else { done as i64 };
        }
        crate::console::write_bytes(&chunk[..n]);
        done += n;
    }
    if let Some(pid) = current_pid() {
        PROCS.with(|p| {
            p.get_mut(&pid)
                .map(|proc_| proc_.bytes_written += done as u64)
        });
    }
    done as i64
}

fn read_input(buf: u64, max: u64) -> i64 {
    let (count, bytes) = match take_input(max) {
        Ok(taken) => taken,
        Err(errno) => return errno,
    };
    if count == 0 {
        return 0; // also the presence check: read_input(NULL, 0)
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
/// queue, so a failed allocation (`ENOMEM`) loses nothing.
pub(crate) fn take_input(max: u64) -> Result<(usize, Vec<u8>), i64> {
    let max = (max as usize).min(MAX_INPUT_EVENTS);
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(max * INPUT_EVENT_SIZE)
        .map_err(|_| sys::ENOMEM)?;
    let mut events = Vec::new();
    match crate::input::read(&mut events, max) {
        Ok(_) => {}
        Err(crate::input::ReadError::NoDevice) => return Err(sys::ENODEV),
        Err(crate::input::ReadError::NoMemory) => return Err(sys::ENOMEM),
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
    crate::display::owner()
}

fn release_framebuffer(pid: Pid) {
    crate::display::release(pid);
}

fn fb_map(va: u64) -> i64 {
    let Some(pid) = current_pid() else {
        return sys::EINVAL;
    };
    let fb = match crate::display::claim(pid) {
        Ok(fb) => fb,
        Err(e) => return display_errno(e),
    };
    let pages = fb.bytes.div_ceil(mm::PAGE_SIZE as usize);
    let mapped = kcore::thread::current()
        .and_then(|t| t.address_space().cloned())
        .is_some_and(|a| {
            a.map_shared(va, fb.phys, pages, Attributes::USER_DATA)
                .is_ok()
        });
    if !mapped {
        release_framebuffer(pid);
        return sys::EINVAL;
    }
    i64::from(fb.stride())
}

/// The errno a display failure becomes at the syscall boundary. Exhaustive on purpose: a new
/// variant must be given an errno here, it cannot fall through to a default.
fn display_errno(e: crate::display::DisplayError) -> i64 {
    use crate::display::DisplayError;
    match e {
        DisplayError::NoDisplay => sys::ENODEV,
        DisplayError::Busy => sys::EBUSY,
        DisplayError::Gpu(_) => sys::EIO,
    }
}

fn fb_flush(xy: u64, size: u64) -> i64 {
    if current_pid() != framebuffer_owner() {
        return sys::EBUSY;
    }
    let rect = crate::display::Rect::new(
        xy as u32,
        (xy >> 32) as u32,
        size as u32,
        (size >> 32) as u32,
    );
    match crate::display::flush(rect) {
        Ok(()) => {
            crate::input::frame_presented();
            0
        }
        Err(e) => display_errno(e),
    }
}

fn fill_rect(xy: u64, size: u64, color: u64) -> i64 {
    if framebuffer_owner().is_some() {
        return sys::EBUSY; // the compositor draws the screen
    }
    let rect = crate::display::Rect::new(
        xy as u32,
        (xy >> 32) as u32,
        size as u32,
        (size >> 32) as u32,
    );
    if crate::display::size().is_none() {
        return sys::ENODEV;
    }
    match crate::display::fill(rect, color as u32) {
        Ok(()) => {
            crate::input::frame_presented();
            0
        }
        Err(e) => display_errno(e),
    }
}

fn user_fault(frame: &mut TrapFrame) -> ! {
    let esr = Esr(frame.esr);
    crate::trace::event(
        crate::trace::Event::UserFault,
        u64::from(esr.class()),
        frame.far,
    );
    finish(Status::Killed {
        reason: esr.class_name(),
        class: esr.class(),
        elr: frame.elr,
        far: if esr.far_valid() { frame.far } else { 0 },
    })
}

fn before_user_return(frame: &mut TrapFrame) {
    let kill = current_pid().is_some_and(|pid| PROCS.with(|p| p.get(&pid).is_some_and(|p| p.kill)));
    if kill {
        finish(Status::Killed {
            reason: "killed",
            class: 0,
            elr: frame.elr,
            far: 0,
        });
    }
}

/// Asks process `pid` to die; it does so the next time it would return to EL0.
pub fn kill(pid: Pid) -> bool {
    let tid = PROCS.with(|p| {
        p.get_mut(&pid)
            .filter(|p| p.status == Status::Running)
            .map(|p| {
                p.kill = true;
                p.tid
            })
    });
    match tid {
        Some(tid) => {
            if let Some(tid) = tid {
                sched::unpark(tid); // a sleeping process wakes up to be killed
            }
            true
        }
        None => false,
    }
}

pub fn status(pid: Pid) -> Option<Status> {
    PROCS.with(|p| p.get(&pid).map(|p| p.status))
}

pub fn bytes_written(pid: Pid) -> u64 {
    PROCS.with(|p| p.get(&pid).map_or(0, |p| p.bytes_written))
}

/// Waits up to `timeout_ms` for `pid` to end.
pub fn wait(pid: Pid, timeout_ms: u64) -> Option<Status> {
    let freq = kcore::timer::frequency();
    let start = kcore::timer::counter();
    loop {
        match status(pid)? {
            Status::Running if kcore::timer::counter() - start < timeout_ms * freq / 1000 => {
                sched::sleep_ms(1)
            }
            s => return Some(s),
        }
    }
}

/// `(pid, name, status, bytes written)` of every process.
pub fn list() -> alloc::vec::Vec<(Pid, &'static str, Status, u64)> {
    PROCS.with(|p| {
        p.iter()
            .map(|(&pid, p)| (pid, p.name, p.status, p.bytes_written))
            .collect()
    })
}
