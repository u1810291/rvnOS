//! Fatal-fault policy: what the kernel does when it must stop (F1, docs/kernel/FATAL-FAULTS.md).
//!
//! A panic is never recovered from. The first CPU to panic wins; it stops the other CPUs (a
//! stop IPI, a bounded wait for acknowledgements), breaks the console lock a stopped CPU may
//! have died holding, prints one bounded report, and then applies the policy chosen with
//! `panic=` on the command line. A CPU that panics while another already owns the report halts
//! quietly; a panic while the report itself is being written prints one line and halts, so the
//! report cannot recurse.
//!
//! Everything here avoids allocation and avoids waiting for locks: the panic may have happened
//! inside the very critical section the report would like to look at, so the scheduler state is
//! read with a try-lock and the report says when it could not be read.

use core::panic::PanicInfo;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use kcore::smp::MAX_CPUS;

use crate::trace::{self, Entry, Event};

/// SGI that tells a CPU to stop (0-2 are the cross-call, ping and reschedule IPIs).
pub const IPI_STOP: u32 = 3;
/// How long the owner waits for the other CPUs to acknowledge: two scheduling ticks.
const STOP_WAIT_TICKS: u64 = 2;
/// Events listed per CPU in the report (threads: `sched::PANIC_THREADS`).
const EVENTS_PER_CPU: usize = 12;

/// CPU id + 1 of the CPU that owns the report; 0 = no panic yet.
static OWNER: AtomicUsize = AtomicUsize::new(0);
/// One bit per CPU that acknowledged the stop request (or was already halting).
static STOPPED: AtomicU32 = AtomicU32::new(0);
static POLICY: AtomicU32 = AtomicU32::new(Policy::Auto as u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Policy {
    /// Power off when the run asked for it (`selftest`, `poweroff`, `bench`), else halt.
    Auto,
    Halt,
    PowerOff,
    /// PSCI SYSTEM_RESET. There is no limit on reboot loops yet: leave off unless watched.
    Reset,
    /// The one-line message of before F1, with no report (rollback).
    Legacy,
}

impl Policy {
    fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Halt,
            2 => Self::PowerOff,
            3 => Self::Reset,
            4 => Self::Legacy,
            _ => Self::Auto,
        }
    }
}

/// Reads `panic=halt|poweroff|reset|legacy` from the command line.
pub fn init(arg: Option<&str>) {
    let policy = match arg {
        None | Some("auto") => Policy::Auto,
        Some("halt") => Policy::Halt,
        Some("poweroff") => Policy::PowerOff,
        Some("reset") => Policy::Reset,
        Some("legacy") => Policy::Legacy,
        Some(other) => {
            kprintln!("  panic      : unknown policy \"{other}\", using the default");
            Policy::Auto
        }
    };
    POLICY.store(policy as u32, Ordering::Relaxed);
    if policy != Policy::Auto {
        kprintln!("  panic      : policy {policy:?}");
    }
}

/// The stop IPI: record the acknowledgement and halt for good.
pub fn on_stop_ipi() {
    trace::event(Event::Stopped, 0, 0);
    mark_stopped(kcore::cpu::id());
    kcore::cpu::halt()
}

fn mark_stopped(cpu: usize) {
    if kcore::sync::atomics_enabled() {
        STOPPED.fetch_or(1 << cpu, Ordering::AcqRel);
    } else {
        STOPPED.store(
            STOPPED.load(Ordering::Relaxed) | 1 << cpu,
            Ordering::Relaxed,
        );
    }
}

/// Becomes the owner of the report. `Err(owner)` carries the CPU id + 1 of the current owner.
fn claim(me: usize) -> Result<(), usize> {
    if kcore::sync::atomics_enabled() {
        OWNER
            .compare_exchange(0, me + 1, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
    } else {
        // One CPU, MMU off: plain accesses only (exclusives are not allowed yet).
        match OWNER.load(Ordering::Relaxed) {
            0 => {
                OWNER.store(me + 1, Ordering::Relaxed);
                Ok(())
            }
            owner => Err(owner),
        }
    }
}

/// The panic handler's body. Interrupts are already masked on this CPU.
pub fn fatal(info: &PanicInfo) -> ! {
    let me = kcore::cpu::id();
    if let Err(owner) = claim(me) {
        if owner == me + 1 {
            // The report itself panicked: say so in one line and stop.
            crate::console::force_unlock();
            kprintln!("\nNESTED PANIC on cpu{me} while reporting: {info}");
        }
        mark_stopped(me);
        kcore::cpu::halt()
    }
    if Policy::from_u32(POLICY.load(Ordering::Relaxed)) == Policy::Legacy {
        kprintln!("\nKERNEL PANIC: {info}");
        crate::power::panic_action()
    }
    trace::event(Event::Panic, 0, 0);
    let (asked, acked) = stop_others(me);
    // A stopped CPU may have halted while holding the console lock.
    crate::console::force_unlock();
    report(info, me, asked, acked);
    finish()
}

/// Sends the stop IPI to every other online CPU and waits, bounded, for acknowledgements.
/// Returns the bit sets of CPUs asked and CPUs that acknowledged.
fn stop_others(me: usize) -> (u32, u32) {
    let mut asked = 0u32;
    if kcore::sync::atomics_enabled() && kcore::smp::secondaries_started() {
        for (cpu, desc) in crate::smp::cpus().iter().enumerate() {
            if cpu != me && cpu < MAX_CPUS && kcore::smp::is_online(cpu) {
                asked |= 1 << cpu;
                crate::interrupts::send_sgi(IPI_STOP, desc.affinity);
            }
        }
    }
    let wait = kcore::timer::frequency() / crate::tick::HZ * STOP_WAIT_TICKS;
    let start = kcore::timer::counter();
    while STOPPED.load(Ordering::Acquire) & asked != asked
        && kcore::timer::counter().wrapping_sub(start) < wait
    {
        core::hint::spin_loop();
    }
    (asked, STOPPED.load(Ordering::Acquire))
}

fn report(info: &PanicInfo, me: usize, asked: u32, acked: u32) {
    let freq = kcore::timer::frequency();
    let now = kcore::timer::counter();
    let ncpu = crate::smp::cpus().len().clamp(1, MAX_CPUS);
    let view = crate::sched::panic_view();

    kprintln!();
    kprintln!("================ KERNEL PANIC ================");
    kprintln!("build   : {}", env!("KERNEL_BUILD_ID"));
    kprintln!("message : {info}");
    let thread = view.as_ref().and_then(|v| {
        let tid = v.current[me]?;
        v.threads.iter().flatten().find(|t| t.tid == tid)
    });
    match thread {
        Some(t) => kprintln!("where   : cpu{me}, thread {} \"{}\"", t.tid, t.name),
        None => kprintln!("where   : cpu{me}, thread unknown"),
    }

    if let Some(f) = kcore::exception::fatal_frame() {
        kprintln!("exception frame ({}):", f.vector_name());
        kprintln!(
            "  ELR {:#018x}  FAR {:#018x}  SPSR {:#x}  ESR {:#x}  SP_EL0 {:#x}",
            f.elr,
            f.far,
            f.spsr,
            f.esr,
            f.sp_el0
        );
        for row in 0..8 {
            let i = row * 4;
            let n = (31 - i).min(4);
            kprint_regs(&f.x, i, n);
        }
    }

    kprintln!("cpus    :");
    for cpu in 0..ncpu {
        let state = if cpu == me {
            "reporting"
        } else if asked & 1 << cpu == 0 {
            "not started"
        } else if acked & 1 << cpu != 0 {
            "stopped"
        } else {
            "NOT STOPPED: no acknowledgement (interrupts masked or hung); its trace may be torn"
        };
        kprintln!("  cpu{cpu}: {state}");
    }

    match &view {
        Some(v) => {
            kprintln!("threads : {} in all, showing {}", v.total, v.shown());
            for t in v.threads.iter().flatten() {
                kprint!(
                    "  tid {:>3} {:<14} cpu{} prio {} {:?} runtime {} ticks, {} switches",
                    t.tid,
                    t.name,
                    t.cpu,
                    t.priority,
                    t.state,
                    t.runtime,
                    t.switches
                );
                match v.current.iter().position(|c| *c == Some(t.tid)) {
                    Some(c) => kprintln!("  <- current on cpu{c}"),
                    None => kprintln!(),
                }
            }
        }
        None => kprintln!("threads : scheduler state unavailable (its lock is held)"),
    }

    kprintln!("trace   : newest last, time in us before the panic");
    for cpu in 0..ncpu {
        let mut entries = [Entry::default(); EVENTS_PER_CPU];
        let (n, total) = trace::last(cpu, &mut entries);
        kprintln!("  cpu{cpu}: {n} of {total} events");
        for e in &entries[..n] {
            let ago = kcore::timer::ticks_to_us(now.wrapping_sub(e.counter), freq);
            kprintln!(
                "    -{ago:>8} us  {:<10} {:#x} {:#x}",
                Event::name(e.code),
                e.a,
                e.b
            );
        }
    }
    kprintln!("================ end of panic report ================");
}

fn kprint_regs(x: &[u64; 31], first: usize, n: usize) {
    match n {
        4 => kprintln!(
            "  x{:<2} {:#018x} x{:<2} {:#018x} x{:<2} {:#018x} x{:<2} {:#018x}",
            first,
            x[first],
            first + 1,
            x[first + 1],
            first + 2,
            x[first + 2],
            first + 3,
            x[first + 3]
        ),
        3 => kprintln!(
            "  x{:<2} {:#018x} x{:<2} {:#018x} x{:<2} {:#018x}",
            first,
            x[first],
            first + 1,
            x[first + 1],
            first + 2,
            x[first + 2]
        ),
        _ => {}
    }
}

/// The last step: apply the policy. Never returns.
fn finish() -> ! {
    match Policy::from_u32(POLICY.load(Ordering::Relaxed)) {
        Policy::Halt => kcore::cpu::halt(),
        Policy::PowerOff => crate::power::off(),
        Policy::Reset => crate::power::reset(),
        Policy::Auto | Policy::Legacy => crate::power::panic_action(),
    }
}
