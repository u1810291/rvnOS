//! `bench` on the command line: runs the benchmark scenarios in user space and powers off.
//!
//! Every result is one `BENCH <name> total_ns=<n> iters=<n> check=<hex>` line on the console
//! (format: crates/benchcore), which tools/bench-compare.py reads next to the same lines from
//! the Linux comparison program. Method and caveats: docs/kernel/BENCHMARKS.md.

use core::fmt::Write;

use crate::process::{self, Status};

/// Mode numbers of user/init (keep in sync).
const BENCH_SOLO: u64 = 13;
const BENCH_YIELD: u64 = 14;
const BENCH_SLEEP: u64 = 15;

/// Upper bound for one scenario, in ms: TCG on a shared runner is slow, a hang is not.
const LIMIT_MS: u64 = 120_000;

struct Console;

impl Write for Console {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        crate::console::write_bytes(s.as_bytes());
        Ok(())
    }
}

pub fn run() {
    kprintln!("bench: start");
    // The scenarios run on CPU 0 so that the two yielding processes share one CPU, as the
    // Linux side does with `-smp 1`.
    let solo = process::spawn("bench-solo", process::INIT_ELF, 0, BENCH_SOLO, 0)
        .ok()
        .and_then(|p| process::wait(p, LIMIT_MS));
    let a = process::spawn("bench-yield-a", process::INIT_ELF, 0, BENCH_YIELD, 0).ok();
    let b = process::spawn("bench-yield-b", process::INIT_ELF, 0, BENCH_YIELD, 0).ok();
    let yielded = (
        a.and_then(|p| process::wait(p, LIMIT_MS)),
        b.and_then(|p| process::wait(p, LIMIT_MS)),
    );

    // Boot costs, from the kernel's own timeline (microseconds after the first instruction).
    let ready_ns = crate::timeline::since_entry_us("ready") * 1000;
    let first_user_ns = crate::timeline::since_entry_us("first-user") * 1000;
    let _ = benchcore::emit(&mut Console, "boot_to_ready", ready_ns, 1, 0);
    let _ = benchcore::emit(&mut Console, "boot_to_first_user", first_user_ns, 1, 0);

    let ok = solo == Some(Status::Exited(0))
        && yielded == (Some(Status::Exited(0)), Some(Status::Exited(0)));
    kprintln!("bench: {}", if ok { "done" } else { "FAILED" });
}

/// `benchsleep=N`: the sleep sweep of TMR-001 (docs/kernel/TEST-PLAN.md) with `N` samples per
/// case (at most 120), as raw `BENCH2 sleep_sweep` lines for tools/sleep-analyze.py.
pub fn run_sleep(samples: u64) {
    let samples = samples.clamp(1, benchcore::SLEEP_SWEEP_MAX_SAMPLES as u64);
    kprintln!("bench: sleep sweep, {samples} samples per case");
    // The analysis needs the tick the kernel really uses, not a copy of the constant.
    // `sleep=deadline`: sleeps wake at an absolute counter deadline (the analysis expects
    // `[ms, ms + latency]`); logs from the older tick-counted sleep lack the token.
    kprintln!(
        "BENCH2 tick hz={} freq={} sleep=deadline",
        crate::tick::HZ,
        crate::tick::frequency()
    );
    let period_us = 1_000_000 / crate::tick::HZ;
    let status = process::spawn(
        "bench-sleep",
        process::INIT_ELF,
        0,
        BENCH_SLEEP,
        samples | period_us << 16,
    )
    .ok()
    // 14 cases x 2 variants x samples x about 30 ms, with generous headroom.
    .and_then(|p| process::wait(p, 30_000 + samples * 4_000));
    kprintln!(
        "bench: {}",
        if status == Some(Status::Exited(0)) {
            "done"
        } else {
            "FAILED"
        }
    );
}
