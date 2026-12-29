//! Per-CPU ring of recent kernel events, for the panic report (F1, docs/design/fatal-faults.md).
//!
//! Recording must not make a timing or locking problem worse, so an event is three relaxed
//! stores into a fixed array: no lock, no allocation, no formatting. Each CPU writes only its
//! own ring; a slot is reserved with one atomic add, which stays correct if an interrupt handler
//! records an event while the interrupted code is part-way through its own. The ring is read
//! only by the panic report, after the other CPUs were told to stop; an entry being written at
//! that moment may be torn, and the report says so for CPUs that did not stop.
//!
//! Before the MMU is on, atomic read-modify-write is not allowed (see `kcore::sync`), so events
//! are not recorded then.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use kcore::smp::MAX_CPUS;

/// Events kept per CPU (a power of two).
pub const SLOTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Event {
    /// An interrupt was dispatched: `a` = INTID.
    Irq = 1,
    /// A context switch: `a` = thread switched to, `b` = thread switched from.
    Switch = 2,
    /// A system call from user space: `a` = number, `b` = first argument.
    Syscall = 3,
    /// A user process was killed by a fault: `a` = exception class, `b` = fault address.
    UserFault = 4,
    /// A thread went to sleep: `a` = requested ms, `b` = deadline (counter).
    Sleep = 5,
    /// A thread was woken explicitly: `a` = its id.
    Wake = 6,
    /// This CPU started the panic report.
    Panic = 7,
    /// This CPU received the stop request and halted.
    Stopped = 8,
}

impl Event {
    pub fn name(code: u8) -> &'static str {
        match code {
            1 => "irq",
            2 => "switch",
            3 => "syscall",
            4 => "user-fault",
            5 => "sleep",
            6 => "wake",
            7 => "panic",
            8 => "stopped",
            _ => "?",
        }
    }
}

/// On cache lines of its own: its CPU writes to it at every system call.
#[repr(align(128))]
struct Ring {
    /// Number of events ever recorded on this CPU.
    head: AtomicU64,
    /// `SLOTS` events of three words: counter, `code | a << 8`, `b`.
    words: [AtomicU64; SLOTS * 3],
}

static RINGS: [Ring; MAX_CPUS] = [const {
    Ring {
        head: AtomicU64::new(0),
        words: [const { AtomicU64::new(0) }; SLOTS * 3],
    }
}; MAX_CPUS];
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Turns recording on or off (`trace=off` on the kernel command line).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// Records an event on this CPU. `a` keeps its low 56 bits.
#[inline]
pub fn event(code: Event, a: u64, b: u64) {
    if !ENABLED.load(Ordering::Relaxed) || !kcore::sync::atomics_enabled() {
        return;
    }
    let Some(ring) = RINGS.get(kcore::cpu::id()) else {
        return;
    };
    let slot = (ring.head.fetch_add(1, Ordering::Relaxed) as usize % SLOTS) * 3;
    ring.words[slot].store(kcore::timer::counter_unordered(), Ordering::Relaxed);
    ring.words[slot + 1].store(code as u64 | a << 8, Ordering::Relaxed);
    ring.words[slot + 2].store(b, Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Entry {
    pub counter: u64,
    pub code: u8,
    pub a: u64,
    pub b: u64,
}

/// The newest events of `cpu`, oldest first, into `out`; returns how many were stored and how
/// many events the CPU has recorded in all.
pub fn last(cpu: usize, out: &mut [Entry]) -> (usize, u64) {
    let Some(ring) = RINGS.get(cpu) else {
        return (0, 0);
    };
    let total = ring.head.load(Ordering::Acquire);
    let n = (total.min(SLOTS as u64) as usize).min(out.len());
    for (i, e) in out.iter_mut().take(n).enumerate() {
        let seq = total - (n - i) as u64;
        let slot = (seq as usize % SLOTS) * 3;
        let meta = ring.words[slot + 1].load(Ordering::Relaxed);
        *e = Entry {
            counter: ring.words[slot].load(Ordering::Relaxed),
            code: meta as u8,
            a: meta >> 8,
            b: ring.words[slot + 2].load(Ordering::Relaxed),
        };
    }
    (n, total)
}
