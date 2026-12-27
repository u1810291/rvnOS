//! Fault injection for the panic report (`crashtest=<kind>` on the command line; see
//! docs/design/fatal-faults.md). Each kind ends in the fatal-fault path and, with `poweroff`
//! on the command line, in a power-off the test harness can read. Never part of normal use.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use kcore::sync::SpinLock;

use crate::sched;

/// Raises the fault named by `kind` (`None` or `brk`: an unhandled breakpoint). Never returns.
pub fn run(kind: Option<&str>, soak_seconds: Option<&str>, alloc_fail: Option<&str>) -> ! {
    kprintln!("crashtest: {}", kind.unwrap_or("brk"));
    match kind {
        None | Some("brk") => kcore::cpu::unhandled_breakpoint(),
        // A data abort and an instruction abort at EL1, on unmapped kernel addresses.
        Some("dabt") => kcore::cpu::crashtest_data_abort(),
        Some("iabt") => kcore::cpu::crashtest_instruction_abort(),
        // A panic while holding the scheduler lock: the report must not wait for it.
        Some("lock") => sched::crashtest_panic_in_lock(),
        // A panic in interrupt context, in the tick handler.
        Some("tick") => {
            crate::tick::crashtest_panic_in_next_tick();
            loop {
                kcore::cpu::wait_for_interrupt();
            }
        }
        // A panic on a secondary CPU; the boot CPU must be stopped by it.
        Some("secondary") => {
            if crate::smp::call_async(1, || -> u64 { panic!("crashtest: panic on cpu1") }).is_none()
            {
                panic!("crashtest=secondary needs a second CPU (use -smp 2 or more)");
            }
            loop {
                kcore::cpu::wait_for_interrupt();
            }
        }
        // A peer CPU hangs holding the console lock with interrupts masked, so it cannot be
        // stopped; the report must still print.
        Some("peer-hang") => {
            if crate::smp::call_async(1, peer_hang).is_none() {
                panic!("crashtest=peer-hang needs a second CPU (use -smp 2 or more)");
            }
            let wait = kcore::timer::frequency() / 20; // 50 ms for the peer to take the lock
            let start = kcore::timer::counter();
            while kcore::timer::counter().wrapping_sub(start) < wait {
                core::hint::spin_loop();
            }
            panic!("crashtest: panic while cpu1 hangs holding the console lock");
        }
        // Another CPU loops with interrupts masked: only the heartbeat can notice (watchdog).
        Some("hang-masked") => {
            if crate::smp::call_async(1, hang_masked).is_none() {
                panic!("crashtest=hang-masked needs a second CPU (use -smp 2 or more)");
            }
            kprintln!(
                "crashtest: cpu1 now loops with interrupts masked; the watchdog must stop us"
            );
            loop {
                kcore::cpu::wait_for_interrupt();
            }
        }
        // Two CPUs take two locks in opposite orders: both stop ticking, so only the bounded
        // lock wait can notice (watchdog).
        Some("hang-deadlock") => {
            if crate::smp::call_async(1, deadlock_a_then_b).is_none() {
                panic!("crashtest=hang-deadlock needs a second CPU (use -smp 2 or more)");
            }
            kprintln!(
                "crashtest: cpu0 and cpu1 now deadlock on two locks; the watchdog must stop us"
            );
            deadlock_b_then_a();
            unreachable!("a deadlock cannot return")
        }
        // Not a fault: load for the watchdog's false-positive soak (`soak=<seconds>`, default 60).
        Some("soak") => soak(soak_seconds),
        // REL-003: fail the Nth heap allocation of one process start-up (`allocfail=<N>`; 0 only
        // counts them). The report names what the kernel did with the failure.
        Some("allocfail") => allocfail(alloc_fail),
        // Integer overflow in a release build: must panic (overflow-checks), not wrap.
        Some("overflow") => {
            let a = core::hint::black_box(u64::MAX);
            let b = core::hint::black_box(1u64);
            let sum = a + b;
            panic!("crashtest: overflow-checks is off: {a} + {b} wrapped to {sum}");
        }
        Some(other) => panic!("crashtest: unknown kind \"{other}\""),
    }
    // The faulting instruction was not fatal (it must always be): make that visible.
    panic!("crashtest: the fault did not stop the kernel")
}

fn peer_hang() -> u64 {
    crate::console::crashtest_hold_forever()
}

fn hang_masked() -> u64 {
    kcore::irq::without_interrupts(|| -> u64 {
        loop {
            core::hint::spin_loop();
        }
    })
}

static LOCK_A: SpinLock = SpinLock::new();
static LOCK_B: SpinLock = SpinLock::new();
/// CPUs that hold their first lock.
static HOLDING: AtomicU32 = AtomicU32::new(0);

/// Takes `first`, waits until the other CPU holds its first lock too, then takes `second`.
fn take_both(first: &SpinLock, second: &SpinLock) {
    first.with(|| {
        HOLDING.fetch_add(1, Ordering::AcqRel);
        while HOLDING.load(Ordering::Acquire) < 2 {
            core::hint::spin_loop();
        }
        second.with(|| ());
    });
}

fn deadlock_a_then_b() -> u64 {
    take_both(&LOCK_A, &LOCK_B);
    0
}

fn deadlock_b_then_a() {
    take_both(&LOCK_B, &LOCK_A);
}

static SOAK_STOP: AtomicBool = AtomicBool::new(false);
static SOAK_ROUNDS: AtomicU64 = AtomicU64::new(0);
static SOAK_LOCK: SpinLock = SpinLock::new();

/// Busy-waits `us` microseconds on the counter.
fn spin_us(us: u64) {
    let counts = kcore::timer::frequency() / 1_000_000 * us;
    let start = kcore::timer::counter();
    while kcore::timer::counter().wrapping_sub(start) < counts {
        core::hint::spin_loop();
    }
}

/// One soak worker: a short critical section on a lock every CPU shares, a sleep, a stretch of
/// non-yielding work the tick has to preempt, and now and then a line on the console.
fn soak_worker(id: usize) {
    let mut n = id;
    while !SOAK_STOP.load(Ordering::Relaxed) {
        SOAK_LOCK.with(|| spin_us(50));
        sched::sleep_ms(1 + (n % 7) as u64);
        spin_us(2_000);
        n += 1;
        if SOAK_ROUNDS
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(4000)
        {
            kprintln!(
                "soak: round {} (worker {id})",
                SOAK_ROUNDS.load(Ordering::Relaxed)
            );
        }
    }
}

fn soak(seconds: Option<&str>) -> ! {
    let seconds = seconds.and_then(|v| v.parse::<u64>().ok()).unwrap_or(60);
    let cpus = crate::smp::cpus().len().max(1);
    let mut started = 0;
    for cpu in 0..cpus {
        for w in 0..2 {
            if sched::spawn(cpu, sched::PRIO_NORMAL, "soak", soak_worker, cpu * 2 + w).is_some() {
                started += 1;
            }
        }
    }
    kprintln!("crashtest: soak for {seconds} s, {started} workers on {cpus} CPUs");
    for _ in 0..seconds {
        sched::sleep_ms(1000);
    }
    SOAK_STOP.store(true, Ordering::Relaxed);
    sched::sleep_ms(200);
    let (gaps, wait) = crate::watchdog::measured();
    kprintln!(
        "crashtest: soak done, {} rounds, watchdog limit {} ms, longest timer gap per CPU (us) {:?}, longest lock wait {wait} us",
        SOAK_ROUNDS.load(Ordering::Relaxed),
        crate::watchdog::limit_ms(),
        &gaps[..cpus.min(gaps.len())]
    );
    crate::power::off()
}

/// The workload of REL-003's kernel-internal sweep: start a user process and wait for it.
/// `Err` if it was refused, otherwise whether it ran and exited with 0.
fn spawn_workload() -> Result<bool, crate::process::SpawnError> {
    let cpus = crate::smp::cpus().len().max(1);
    let cpu = if cpus > 1 { 1 } else { 0 };
    let pid = crate::process::spawn("hello", crate::process::INIT_ELF, cpu, 0, 0)?;
    Ok(crate::process::wait_reap(pid, 5000) == Some(crate::process::Status::Exited(0)))
}

fn allocfail(arg: Option<&str>) -> ! {
    let nth = arg.and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let frames = kcore::mm::frame_stats().0;
    kcore::mm::inject_arm(if nth == 0 { u64::MAX } else { nth });
    let result = spawn_workload();
    let (count, fired) = kcore::mm::inject_disarm();
    let ok = result == Ok(true);
    kprintln!(
        "crashtest: allocfail nth={nth}: {count} allocations, failure injected {fired}, workload ok {ok}"
    );
    if let Err(e) = result {
        // Refused, not fatal: nothing may be lost, and the next start must work.
        let lost = frames.saturating_sub(kcore::mm::frame_stats().0);
        let again = spawn_workload() == Ok(true);
        kprintln!("crashtest: allocfail refused: {e}; frames lost {lost}, next start ok {again}");
    }
    crate::power::off()
}
