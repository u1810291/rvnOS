//! Secondary CPUs: discovery from `/cpus`, bring-up, cross-CPU calls and IPIs.
//!
//! IPIs are GIC SGIs: [`IPI_CALL`] wakes a CPU to run a function from its mailbox (in its idle
//! loop, IRQs on, so the function may wait for its own interrupts); [`IPI_PING`] is answered
//! directly in the interrupt handler and measures the IPI round trip.

use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use fdt::Fdt;
use gic_v3::Trigger;
use kcore::smp::MAX_CPUS;
use kcore::sync::{BootCell, IrqCell};

pub const IPI_CALL: u32 = 0;
pub const IPI_PING: u32 = 1;
const START_TIMEOUT_MS: u64 = 200;

#[derive(Debug, Clone, Copy)]
pub struct CpuDesc {
    pub mpidr: u64,
    /// Packed `Aff3:Aff2:Aff1:Aff0`, as `kcore::cpu::affinity()` and the GIC use.
    pub affinity: u32,
    pub core: &'static str,
}

fn pack(mpidr: u64) -> u32 {
    ((((mpidr >> 32) & 0xff) << 24) | (mpidr & 0x00ff_ffff)) as u32
}

static CPUS: BootCell<Vec<CpuDesc>> = BootCell::new();
static READY: [AtomicBool; MAX_CPUS] = [const { AtomicBool::new(false) }; MAX_CPUS];

#[derive(Clone, Copy)]
struct Call {
    seq: u64,
    func: Option<fn() -> u64>,
    done: u64,
    result: u64,
}

static MAILBOX: [IrqCell<Call>; MAX_CPUS] = [const {
    IrqCell::new(Call {
        seq: 0,
        func: None,
        done: 0,
        result: 0,
    })
}; MAX_CPUS];
static PING: AtomicU64 = AtomicU64::new(0);
static PONG: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];

pub fn cpus() -> &'static [CpuDesc] {
    CPUS.get().map_or(&[], Vec::as_slice)
}

pub fn is_ready(cpu: usize) -> bool {
    cpu == 0 || READY.get(cpu).is_some_and(|r| r.load(Ordering::Acquire))
}

pub fn ready_count() -> usize {
    (0..cpus().len().max(1)).filter(|&c| is_ready(c)).count()
}

/// Discovers CPUs (boot CPU = logical 0, others in DT order) and starts them. Call with IRQs
/// on (the boot CPU waits for secondaries) but before any further `BootCell::set`.
pub fn start(fdt: &Fdt<'static>) {
    let me = kcore::cpu::affinity();
    let mut list: Vec<CpuDesc> = Vec::new();
    for c in fdt.cpus() {
        let desc = CpuDesc {
            mpidr: c.mpidr,
            affinity: pack(c.mpidr),
            core: c.node.prop_str("compatible").unwrap_or("?"),
        };
        if desc.affinity == me {
            list.insert(0, desc)
        } else if list.len() < MAX_CPUS {
            list.push(desc)
        }
    }
    if list.first().is_none_or(|c| c.affinity != me) {
        kprintln!("  smp        : boot CPU {me:#x} not found under /cpus; staying uniprocessor");
        return;
    }
    let ipis = crate::interrupts::register(IPI_CALL, Trigger::Edge, on_call)
        .and_then(|()| crate::interrupts::register(IPI_PING, Trigger::Edge, on_ping))
        .and_then(|()| {
            crate::interrupts::register(
                crate::fatal::IPI_STOP,
                Trigger::Edge,
                crate::fatal::on_stop_ipi,
            )
        });
    let conduit = crate::power::conduit();
    kcore::irq::without_interrupts(|| CPUS.set(list));
    let (Ok(()), Some(conduit)) = (ipis, conduit) else {
        kprintln!("  smp        : IPIs or PSCI unavailable; staying uniprocessor");
        return;
    };
    let freq = kcore::timer::frequency();
    for (cpu, desc) in cpus().iter().enumerate().skip(1) {
        let t0 = kcore::timer::counter();
        let result =
            kcore::smp::start_cpu(conduit, cpu, desc.mpidr, START_TIMEOUT_MS * freq / 1000).map(
                |()| {
                    while !is_ready(cpu)
                        && kcore::timer::counter() - t0 < START_TIMEOUT_MS * freq / 1000
                    {
                        core::hint::spin_loop();
                    }
                },
            );
        let us = kcore::timer::ticks_to_us(kcore::timer::counter() - t0, freq);
        match result {
            Ok(()) if is_ready(cpu) => kprintln!(
                "  smp        : cpu{cpu} MPIDR {:#x} {}: ready in {us} us",
                desc.mpidr,
                desc.core
            ),
            Ok(()) => kprintln!(
                "  smp        : cpu{cpu} MPIDR {:#x}: online but not ready after {us} us",
                desc.mpidr
            ),
            Err(e) => kprintln!(
                "  smp        : cpu{cpu} MPIDR {:#x}: failed to start: {e:?}",
                desc.mpidr
            ),
        }
    }
    kprintln!(
        "  smp        : {}/{} CPUs ready",
        ready_count(),
        cpus().len()
    );
}

/// Entry of every secondary CPU (from `kernel_secondary_main`).
pub fn secondary_main(cpu: usize) -> ! {
    kcore::cpu::enable_pan();
    kcore::cpu::deny_el0_timers();
    if let Err(e) = crate::interrupts::init_secondary() {
        kprintln!("smp: cpu{cpu}: interrupt controller: {e}");
        kcore::cpu::halt();
    }
    crate::tick::start_secondary();
    if crate::sched::is_running()
        && let Err(e) = crate::sched::init_secondary(cpu)
    {
        kprintln!("smp: cpu{cpu}: scheduler: {e}");
    }
    READY[cpu].store(true, Ordering::Release);
    kcore::irq::enable();
    loop {
        run_mailbox(cpu);
        // Masked from the look at the mailbox to the WFI, which a pending interrupt ends all the
        // same (Arm ARM, WFI wake-up events). Unmasked, a call that came in between would be
        // handled before the WFI, and with the tick stopped nothing would end that.
        kcore::irq::without_interrupts(|| {
            if !has_call(cpu) {
                crate::tick::idle_enter();
                kcore::cpu::wait_for_interrupt();
            }
        });
    }
}

fn on_call() {} // wake-up only: the idle loop runs the mailbox

fn on_ping() {
    PONG[kcore::cpu::id()].store(PING.load(Ordering::Acquire), Ordering::Release);
}

fn has_call(cpu: usize) -> bool {
    MAILBOX[cpu].with(|m| m.seq != m.done)
}

fn run_mailbox(cpu: usize) {
    let pending = MAILBOX[cpu].with(|m| (m.seq != m.done).then_some((m.seq, m.func)));
    if let Some((seq, Some(f))) = pending {
        // A job is work, not idleness: it may wait on ticks (the per-CPU timer check does).
        crate::tick::idle_leave();
        let result = f();
        MAILBOX[cpu].with(|m| {
            m.result = result;
            m.done = seq;
        });
    }
}

/// Asks `cpu` to run `f` and returns a ticket for [`wait`]. `None` if the CPU is not ready or
/// busy with a previous call.
pub fn call_async(cpu: usize, f: fn() -> u64) -> Option<u64> {
    if cpu == 0 || !is_ready(cpu) {
        return None;
    }
    let seq = MAILBOX[cpu].with(|m| {
        (m.seq == m.done).then(|| {
            m.seq += 1;
            m.func = Some(f);
            m.seq
        })
    })?;
    crate::interrupts::send_sgi(IPI_CALL, cpus()[cpu].affinity);
    Some(seq)
}

/// Waits up to `timeout_ms` for call `seq` on `cpu`; returns `f`'s result.
pub fn wait(cpu: usize, seq: u64, timeout_ms: u64) -> Option<u64> {
    let freq = kcore::timer::frequency();
    let start = kcore::timer::counter();
    loop {
        if let Some(r) = MAILBOX[cpu].with(|m| (m.done == seq).then_some(m.result)) {
            return Some(r);
        }
        if kcore::timer::counter() - start > timeout_ms * freq / 1000 {
            return None;
        }
        core::hint::spin_loop();
    }
}

pub fn call(cpu: usize, f: fn() -> u64, timeout_ms: u64) -> Option<u64> {
    let seq = call_async(cpu, f)?;
    wait(cpu, seq, timeout_ms)
}

/// IPI round trips to `cpu` (counter ticks each), or `None` if one was not answered.
pub fn ping(cpu: usize, rounds: usize) -> Option<Vec<u64>> {
    if cpu == 0 || !is_ready(cpu) {
        return None;
    }
    let affinity = cpus()[cpu].affinity;
    // 1 s per round: generous on purpose. Under emulation each vCPU is a host thread that a
    // loaded host may not run for many milliseconds; a lost IPI still fails.
    let limit = kcore::timer::frequency();
    let mut samples = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let seq = PING.fetch_add(1, Ordering::AcqRel) + 1;
        let t0 = kcore::timer::counter();
        crate::interrupts::send_sgi(IPI_PING, affinity);
        while PONG[cpu].load(Ordering::Acquire) != seq {
            if kcore::timer::counter() - t0 > limit {
                return None;
            }
            core::hint::spin_loop();
        }
        samples.push(kcore::timer::counter() - t0);
    }
    Some(samples)
}
