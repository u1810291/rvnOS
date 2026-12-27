//! Fault injection for the panic report (`crashtest=<kind>` on the command line; see
//! docs/kernel/FATAL-FAULTS.md). Each kind ends in the fatal-fault path and, with `poweroff`
//! on the command line, in a power-off the test harness can read. Never part of normal use.

use crate::sched;

/// Raises the fault named by `kind` (`None` or `brk`: an unhandled breakpoint). Never returns.
pub fn run(kind: Option<&str>, alloc_fail: Option<&str>) -> ! {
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

/// The workload of REL-003's kernel-internal sweep: start a user process and wait for it.
fn spawn_workload() -> bool {
    let cpus = crate::smp::cpus().len().max(1);
    let cpu = if cpus > 1 { 1 } else { 0 };
    let pid = crate::process::spawn("hello", crate::process::INIT_ELF, cpu, 0, 0);
    matches!(
        pid.ok().and_then(|p| crate::process::wait(p, 5000)),
        Some(crate::process::Status::Exited(0))
    )
}

fn allocfail(arg: Option<&str>) -> ! {
    let nth = arg.and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    kcore::mm::inject_arm(if nth == 0 { u64::MAX } else { nth });
    let ok = spawn_workload();
    let (count, fired) = kcore::mm::inject_disarm();
    kprintln!(
        "crashtest: allocfail nth={nth}: {count} allocations, failure injected {fired}, workload ok {ok}"
    );
    crate::power::off()
}
