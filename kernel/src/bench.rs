//! `bench` on the command line: runs the benchmark scenarios in user space and powers off.
//!
//! Every result is one `BENCH <name> total_ns=<n> iters=<n> check=<hex>` line on the console
//! (format: crates/benchcore), which tools/bench-compare.py reads next to the same lines from
//! the Linux comparison program. Method and caveats: docs/testing/benchmarks.md.

use core::fmt::Write;

use crate::process::{self, Status};

/// Mode numbers of user/init (keep in sync).
const BENCH_SOLO: u64 = 13;
const BENCH_YIELD: u64 = 14;
const BENCH_SLEEP: u64 = 15;
const BENCH_NOOP: u64 = 18;
const BENCH_SURVIVOR: u64 = 19;
/// `FAULT_UNMAPPED` of user/init: loads from an unmapped address, so the kernel kills it.
const FAULT_UNMAPPED: u64 = 1;

/// Upper bound for one scenario, in ms: TCG on a shared runner is slow, a hang is not.
const LIMIT_MS: u64 = 120_000;

struct Console;

impl Write for Console {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        crate::console::write_bytes(s.as_bytes());
        Ok(())
    }
}

fn emit(name: &str, total_ns: u64, iterations: u64, check: u64) {
    let _ = benchcore::emit(&mut Console, name, total_ns, iterations, check);
}

/// Nanoseconds from counter value `start` to now.
fn since(start: u64) -> u64 {
    benchcore::ticks_to_ns(
        kcore::timer::counter().wrapping_sub(start),
        kcore::timer::frequency(),
    )
}

/// Starts `mode` as a process on CPU 0 and waits for it.
fn run_process(mode: u64) -> Option<Status> {
    process::spawn("bench-proc", process::INIT_ELF, 0, mode, 0)
        .ok()
        .and_then(|p| process::wait(p, LIMIT_MS))
}

/// Process start, fault handling and isolation. Ours is driven from the kernel (there is no
/// spawn system call): the Linux side re-executes itself, see tools/linux-bench.
fn process_scenarios() -> bool {
    use benchcore::iters;
    let start = kcore::timer::counter();
    let exited = (0..iters::PROC)
        .filter(|_| run_process(BENCH_NOOP) == Some(Status::Exited(0)))
        .count() as u64;
    emit("proc_spawn_exit", since(start), iters::PROC, 0);
    let mut ok = exited == iters::PROC;

    // The kernel prints one line per killed process: part of what a fault costs here.
    let is_killed = |s: Option<Status>| matches!(s, Some(Status::Killed { .. }));
    let start = kcore::timer::counter();
    let kills = (0..iters::PROC_FAULT)
        .filter(|_| is_killed(run_process(FAULT_UNMAPPED)))
        .count() as u64;
    emit("proc_fault_reap", since(start), iters::PROC_FAULT, kills);
    ok &= kills == iters::PROC_FAULT;

    // Isolation: a survivor computes while faulting processes are started and killed beside
    // it. It reports its own checksum, which must equal the Linux side's.
    let survivor = process::spawn("bench-survivor", process::INIT_ELF, 0, BENCH_SURVIVOR, 0).ok();
    let faulted = (0..iters::ISOLATION_FAULTERS)
        .filter(|_| is_killed(run_process(FAULT_UNMAPPED)))
        .count() as u64;
    let survived = survivor.and_then(|p| process::wait(p, LIMIT_MS));
    ok &= faulted == iters::ISOLATION_FAULTERS && survived == Some(Status::Exited(0));
    ok
}

/// Runs `op(0..n)`, timing each call and summing; also whether every call succeeded.
fn time_ops(n: u64, mut op: impl FnMut(u64) -> bool) -> (u64, bool) {
    let (mut total, mut ok) = (0, true);
    for i in 0..n {
        let start = kcore::timer::counter();
        ok &= op(i);
        total += since(start);
    }
    (total, ok)
}

/// virtio-blk through this kernel's driver (no system call, no page cache). Skipped, with a
/// line saying so, when the machine has no disk. Linux counterpart: `O_DIRECT` on `/dev/vda`.
fn block_scenarios() -> bool {
    use benchcore::{FOLD_START, blk, fold, iters};
    let Some(sectors) = crate::block::capacity() else {
        kprintln!("bench: no disk, block scenarios skipped");
        return true;
    };
    if sectors < blk::DISK_SECTORS {
        kprintln!(
            "bench: disk has {sectors} sectors, need {}",
            blk::DISK_SECTORS
        );
        return false;
    }
    let mut ok = true;
    let mut buf = alloc::vec![0u8; blk::MIB_BYTES];
    // Only the requests are timed (summed one by one): the checksum work between them is not.
    let mut ops = alloc::vec![0u8; blk::OP_BYTES * iters::BLK_4K_OPS as usize];
    let (ns, good) = time_ops(iters::BLK_4K_OPS, |i| {
        let at = i as usize * blk::OP_BYTES;
        crate::block::read(blk::read_sector(i), &mut ops[at..at + blk::OP_BYTES]).is_ok()
    });
    ok &= good;
    emit("blk_read_4k", ns, iters::BLK_4K_OPS, fold(FOLD_START, &ops));

    let mut check = FOLD_START;
    let mut total = 0;
    for i in 0..iters::BLK_1M_OPS {
        let start = kcore::timer::counter();
        ok &= crate::block::read(i * blk::MIB_SECTORS, &mut buf).is_ok();
        total += since(start);
        check = fold(check, &buf);
    }
    emit("blk_read_1m", total, iters::BLK_1M_OPS, check);

    for i in 0..iters::BLK_4K_OPS {
        let at = i as usize * blk::OP_BYTES;
        blk::fill_write_pattern(&mut ops[at..at + blk::OP_BYTES], i);
    }
    let (ns, good) = time_ops(iters::BLK_4K_OPS, |i| {
        let at = i as usize * blk::OP_BYTES;
        crate::block::write(blk::write_sector(i), &ops[at..at + blk::OP_BYTES]).is_ok()
    });
    ok &= good;
    let start = kcore::timer::counter();
    ok &= crate::block::flush().is_ok();
    let flush_ns = since(start);
    // What the disk now holds, read back (not timed): the checksum of the written data.
    let mut back = alloc::vec![0u8; blk::OP_BYTES * iters::BLK_4K_OPS as usize];
    ok &= crate::block::read(blk::WRITE_START, &mut back).is_ok();
    emit(
        "blk_write_4k",
        ns,
        iters::BLK_4K_OPS,
        fold(FOLD_START, &back),
    );
    emit("blk_flush", flush_ns, 1, 0);
    ok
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

    let processes = process_scenarios();
    let blocks = block_scenarios();

    let ok = solo == Some(Status::Exited(0))
        && yielded == (Some(Status::Exited(0)), Some(Status::Exited(0)))
        && processes
        && blocks;
    kprintln!("bench: {}", if ok { "done" } else { "FAILED" });
}

/// `benchsleep=N`: the sleep sweep of TMR-001 (docs/testing/test-plan.md) with `N` samples per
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
