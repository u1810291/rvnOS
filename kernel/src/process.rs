//! User processes: loading ELF programs into their own address space, running them at EL0
//! on a kernel thread, system calls, faults and kills.
//!
//! A process is one thread for now. The kernel never dereferences user pointers: syscalls
//! copy through `kcore::user::copy_*_user`, which check EL0 permissions and turn faults into
//! `EFAULT`. Any other exception from EL0 kills only the faulting process.

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};

use kcore::exception::{Esr, TrapFrame};
use kcore::mm::{AddressSpace, USER_BASE, USER_TOP};
use kcore::sync::IrqCell;
use mm::paging::Attributes;

use crate::sched::{self, Tid};

/// The first user program (user/init), built and embedded by kernel/build.rs.
pub static INIT_ELF: &[u8] = include_bytes!(env!("USER_INIT_ELF"));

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
    pub const EFAULT: i64 = -14;
    pub const EINVAL: i64 = -22;
    pub const ENOSYS: i64 = -38;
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
fn load(bytes: &[u8]) -> Result<(Arc<AddressSpace>, u64), &'static str> {
    let image = elf::parse(bytes).map_err(|_| "not a loadable AArch64 ELF")?;
    let aspace = AddressSpace::new().ok_or("no address space (out of ASIDs or memory)")?;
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
            base.checked_add(lo).ok_or("bad segment")?,
            base.checked_add(hi).ok_or("bad segment")?,
        );
        if start < USER_BASE || end > STACK_TOP - (STACK_PAGES as u64) * mm::PAGE_SIZE {
            return Err("segment outside user space");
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
) -> Result<Pid, &'static str> {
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
            Err("cannot create the process thread")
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
    kcore::user::enter_user(entry, STACK_TOP, a0, a1)
}

fn current_pid() -> Option<Pid> {
    let tid = sched::current()?;
    BY_TID.with(|m| m.get(&tid).copied())
}

/// Records the final status of the current process and ends its thread.
fn finish(status: Status) -> ! {
    if let Some(pid) = current_pid() {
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

fn user_fault(frame: &mut TrapFrame) -> ! {
    let esr = Esr(frame.esr);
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
