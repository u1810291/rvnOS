//! Periodic tick from the EL1 virtual timer, on every CPU (the timer PPI is banked).

use core::sync::atomic::{AtomicBool, Ordering};

use devgraph::ProbeError;
use kcore::smp::MAX_CPUS;
use kcore::sync::{BootCell, IrqCell};

use crate::devices::Probe;

pub const HZ: u64 = 100;

/// Fault injection (`crashtest=tick`): the next tick handler panics.
static CRASH_IN_TICK: AtomicBool = AtomicBool::new(false);

pub fn crashtest_panic_in_next_tick() {
    CRASH_IN_TICK.store(true, Ordering::Relaxed);
}

struct State {
    /// Counter value of the next scheduling tick.
    deadline: u64,
    /// What the timer compare register holds: `deadline`, or an earlier sleeper's deadline.
    programmed: u64,
    ticks: u64,
    late: u64,
}

static PERIOD: BootCell<u64> = BootCell::new();
static FREQUENCY: BootCell<u64> = BootCell::new();
static STATE: [IrqCell<State>; MAX_CPUS] = [const {
    IrqCell::new(State {
        deadline: 0,
        programmed: 0,
        ticks: 0,
        late: 0,
    })
}; MAX_CPUS];

fn arm_first_tick() {
    let period = period();
    STATE[kcore::cpu::id()].with(|s| {
        s.deadline = kcore::timer::counter() + period;
        s.programmed = s.deadline;
        kcore::timer::set_virtual_deadline(s.deadline);
    });
}

/// On a secondary CPU (after `interrupts::init_secondary` enabled the timer PPI).
pub fn start_secondary() {
    if running() {
        arm_first_tick();
    }
}

pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    let frequency = match kcore::timer::frequency() {
        // Only the highest EL can program CNTFRQ_EL0; fall back to the DT for our arithmetic.
        0 => u64::from(
            p.node
                .prop_u32("clock-frequency")
                .ok_or(ProbeError::Failed("CNTFRQ_EL0 is 0 and no clock-frequency"))?,
        ),
        f => f,
    };
    let period = frequency / HZ;
    FREQUENCY.set(frequency);
    PERIOD.set(period);
    // Binding order: secure phys, non-secure phys, virtual, hypervisor phys [, hyp virtual].
    let intid = crate::interrupts::register_irq(p.node, 2, on_tick)?;
    arm_first_tick();
    kprintln!("  timer      : virtual timer INTID {intid}, {frequency} Hz counter, {HZ} Hz tick");
    Ok(())
}

pub fn running() -> bool {
    PERIOD.get().is_some()
}

/// Timer interrupt: either the scheduling tick is due, or only a sleeper's deadline is (the
/// timer is armed for whichever comes first, see [`arm_wake`]).
fn on_tick() {
    let period = period();
    let cpu = kcore::cpu::id();
    let now = kcore::timer::counter();
    crate::watchdog::on_tick(cpu, now);
    let tick_due = STATE[cpu].with(|s| {
        if now < s.deadline {
            return false; // woken early for a sleeper
        }
        let mut next = s.deadline + period;
        if next <= now {
            next = now + period;
            s.late += 1;
        }
        s.deadline = next;
        s.ticks += 1;
        true
    });
    // Wakes the sleepers whose deadline has passed; charges the time slice only on a tick.
    crate::sched::on_timer(cpu, now, tick_due);
    STATE[cpu].with(|s| {
        // Every sleeper left has a deadline in the future (the due ones were just woken).
        // Writing a future compare value de-asserts the level-triggered interrupt before EOI.
        let next = crate::sched::next_wake(cpu).map_or(s.deadline, |d| d.min(s.deadline));
        s.programmed = next;
        kcore::timer::set_virtual_deadline(next);
    });
    if CRASH_IN_TICK.load(Ordering::Relaxed) {
        panic!("crashtest: panic inside the tick handler");
    }
}

/// Makes the timer fire at counter value `deadline` if that is earlier than what it is armed
/// for, so a sleeper wakes at its deadline instead of at the next tick. Call on the CPU the
/// sleeper is pinned to, with interrupts masked, after registering the deadline.
pub fn arm_wake(deadline: u64) {
    STATE[kcore::cpu::id()].with(|s| {
        if deadline < s.programmed {
            s.programmed = deadline;
            kcore::timer::set_virtual_deadline(deadline);
        }
    });
}

/// Ticks on the calling CPU.
pub fn ticks() -> u64 {
    ticks_on(kcore::cpu::id())
}

pub fn ticks_on(cpu: usize) -> u64 {
    STATE.get(cpu).map_or(0, |s| s.with(|s| s.ticks))
}

/// Late ticks on the calling CPU.
pub fn late_ticks() -> u64 {
    STATE[kcore::cpu::id()].with(|s| s.late)
}

pub fn period() -> u64 {
    PERIOD.get().copied().unwrap_or(0)
}

pub fn frequency() -> u64 {
    FREQUENCY.get().copied().unwrap_or(0)
}
