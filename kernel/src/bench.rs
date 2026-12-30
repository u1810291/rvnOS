//! `bench` on the command line: runs the benchmark scenarios in user space and powers off.
//!
//! Every result is one `BENCH <name> total_ns=<n> iters=<n> check=<hex>` line on the console
//! (format: crates/benchcore), which tools/bench-compare.py reads next to the same lines from
//! the Linux comparison program. Method and caveats: docs/testing/benchmarks.md.

use core::fmt::Write;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::process::{self, Status};

/// Mode numbers of user/init (keep in sync).
const BENCH_SOLO: u64 = 13;
const BENCH_YIELD: u64 = 14;
const BENCH_SLEEP: u64 = 15;
const BENCH_YIELD_THREAD: u64 = 25;
const BENCH_YIELD_CROWDED: u64 = 26;
const BENCH_SIGNAL: u64 = 27;
const BENCH_SCALE: u64 = 28;
const BENCH_OPEN: u64 = 29;
const BENCH_NOOP: u64 = 18;
const BENCH_SURVIVOR: u64 = 19;
/// `FAULT_UNMAPPED` of user/init: loads from an unmapped address, so the kernel kills it.
const FAULT_UNMAPPED: u64 = 1;

/// Rounds of the scenarios that only this kernel runs (no Linux counterpart does the same work).
const REBIND_OPS: u64 = 32;
const DISPLAY_SMALL_OPS: u64 = 256;
const DISPLAY_FULL_OPS: u64 = 16;
const SPAWN_PATH_OPS: u64 = 1000;
/// Sleeping threads beside the yielding pair of `yield_crowded`.
const CROWD: usize = 200;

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
        .and_then(|p| process::wait_reap(p, LIMIT_MS))
}

/// Process start, fault handling and isolation. Ours is driven from the kernel, with the
/// embedded program (no file is read); the Linux side re-executes itself, see tools/linux-bench.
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
    let survived = survivor.and_then(|p| process::wait_reap(p, LIMIT_MS));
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

/// Two processes yield to each other while [`CROWD`] other threads of the CPU sleep: what a switch
/// costs because other threads exist.
fn crowded_scenario() -> bool {
    static DISMISSED: AtomicBool = AtomicBool::new(false);
    fn member(_: usize) {
        while !DISMISSED.load(Ordering::Acquire) {
            crate::sched::park();
        }
    }
    let crowd: alloc::vec::Vec<_> = (0..CROWD)
        .map_while(|_| crate::sched::spawn(0, crate::sched::PRIO_NORMAL, "bench-crowd", member, 0))
        .collect();
    crate::sched::sleep_ms(20); // all of them have run and sleep
    benchcore::warm_up();
    let pair = [(); 2].map(|()| {
        process::spawn(
            "bench-crowded",
            process::INIT_ELF,
            0,
            BENCH_YIELD_CROWDED,
            0,
        )
        .ok()
    });
    let ended = pair.map(|p| p.and_then(|p| process::wait_reap(p, LIMIT_MS)));
    DISMISSED.store(true, Ordering::Release);
    for &tid in &crowd {
        crate::sched::unpark(tid);
    }
    crowd.len() == CROWD && ended == [Some(Status::Exited(0)); 2]
}

/// Removing the disk's driver and binding it again (D2.7). Runs after the other block scenarios,
/// which then see the disk as it was bound at boot.
fn rebind_scenario() -> bool {
    use benchcore::blk;
    if crate::block::capacity().is_none() {
        return true; // block_scenarios has said so
    }
    let (ns, mut ok) = time_ops(REBIND_OPS, |_| {
        crate::block::unbind().is_ok() && crate::block::rebind().is_ok()
    });
    // The disk must still work: its first sector, as made by tools/make-test-disk.py.
    let mut sector = [0u8; blk::SECTOR];
    ok &= crate::block::read(0, &mut sector).is_ok()
        && (0..blk::SECTOR).all(|j| sector[j] == blk::disk_byte(0, j));
    emit("blk_rebind", ns, REBIND_OPS, 0);
    ok
}

/// Filling a rectangle and showing it: 8x8 pixels (the cost of a flush) and the whole screen
/// (mostly pixels). Skipped, with a line saying so, when the machine has no display.
fn display_scenarios() -> bool {
    use crate::displays::{fill, pixel, size};
    use displaydev::Rect;
    let Some((w, h)) = size() else {
        kprintln!("bench: no display, display scenarios skipped");
        return true;
    };
    let mut ok = true;
    for (name, rect, n) in [
        ("display_small", Rect::new(0, 0, 8, 8), DISPLAY_SMALL_OPS),
        ("display_full", Rect::new(0, 0, w, h), DISPLAY_FULL_OPS),
    ] {
        let (ns, good) = time_ops(n, |i| fill(rect, i as u32 + 1).is_ok());
        // The last colour is in the framebuffer.
        ok &= good && pixel(0, 0) == Some(n as u32);
        emit(name, ns, n, u64::from(w) << 32 | u64::from(h));
    }
    ok
}

/// Signals: a process to itself, and to a child on another CPU if there is one.
fn signal_scenario() -> bool {
    let more = crate::smp::cpus().len() > 1;
    if !more {
        kprintln!("bench: one CPU, signals to a child on another skipped");
    }
    process::FORK_CPU.store(usize::from(more), Ordering::Relaxed);
    benchcore::warm_up();
    let ended = process::spawn(
        "bench-signal",
        process::INIT_ELF,
        0,
        BENCH_SIGNAL,
        u64::from(more),
    )
    .ok()
    .and_then(|p| process::wait_reap(p, LIMIT_MS));
    process::FORK_CPU.store(usize::MAX, Ordering::Relaxed);
    ended == Some(Status::Exited(0))
}

/// Path walking on the root filesystem: a process opens a nested file again and again, and the
/// kernel starts a program from it. The files are those of scripts/make-bench-root.sh. Skipped,
/// with a line saying so, without a root filesystem.
fn path_scenarios() -> bool {
    if !crate::fs::is_mounted() {
        kprintln!("bench: no root filesystem, path scenarios skipped");
        return true;
    }
    benchcore::warm_up();
    let opened = run_process(BENCH_OPEN) == Some(Status::Exited(0));

    const PROGRAM: &[u8] = b"/bin/exit0";
    let mut args = proc::ArgBlock::new();
    if args.push(PROGRAM).is_err() {
        return false;
    }
    benchcore::warm_up();
    let start = kcore::timer::counter();
    let exited = (0..SPAWN_PATH_OPS)
        .filter(|_| {
            process::spawn_path(PROGRAM, &args, 0)
                .ok()
                .and_then(|p| process::wait_reap(p, LIMIT_MS))
                == Some(Status::Exited(0))
        })
        .count() as u64;
    emit("spawn_path", since(start), SPAWN_PATH_OPS, 0);
    opened && exited == SPAWN_PATH_OPS
}

/// The same work on 1, 2, 4 and all CPUs at once, one process or pair of them on each. A line's
/// `iters` is what all CPUs did together in the common time `total_ns`.
fn scale_scenarios() -> bool {
    use benchcore::scale::Work;
    let all = crate::smp::cpus().len();
    if all == 1 {
        kprintln!("bench: one CPU, work on several at once skipped");
    }
    let counts = || {
        [1, 2, 4]
            .into_iter()
            .filter(move |&k| k <= all)
            .chain((all > 4).then_some(all))
    };
    process::THREAD_CPU.store(process::SAME_CPU, Ordering::Relaxed);
    let mut ok = true;
    for (work, name, processes) in [
        (Work::Compute, "scale_compute", 1),
        (Work::Getpid, "scale_getpid", 1),
        (Work::Yield, "scale_yield", 2),
        (Work::Futex, "scale_futex", 1),
    ] {
        for cpus in counts() {
            ok &= scale(work, name, cpus, processes).is_some();
        }
    }
    process::THREAD_CPU.store(usize::MAX, Ordering::Relaxed);
    ok
}

/// One line of [`scale_scenarios`]; `None` if a process failed.
fn scale(work: benchcore::scale::Work, name: &str, cpus: usize, processes: usize) -> Option<()> {
    use benchcore::scale;
    let start = crate::sched::deadline_in(scale::LEAD_MS);
    let started: alloc::vec::Vec<_> = (0..cpus * processes)
        .map(|i| {
            process::spawn(
                "bench-scale",
                process::INIT_ELF,
                i % cpus,
                BENCH_SCALE,
                scale::argument(work, start),
            )
            .ok()
        })
        .collect();
    // Each ends with the number of its operations, or a negative one if it came too late.
    let mut done = alloc::vec![0; cpus];
    let mut ok = true;
    for (i, pid) in started.into_iter().enumerate() {
        match pid.and_then(|p| process::wait_reap(p, LIMIT_MS)) {
            Some(Status::Exited(n)) if n > 0 => done[i % cpus] += n as u64,
            _ => ok = false,
        }
    }
    if !ok {
        kprintln!("bench: {name}_{cpus}: a process failed or started too late");
        return None;
    }
    let total = done.iter().sum();
    let name = alloc::format!("{name}_{cpus}");
    emit(&name, scale::WINDOW_MS * 1_000_000, total, 0);
    kprintln!("bench: {name} on each CPU: {done:?}");
    Some(())
}

pub fn run() {
    kprintln!("bench: start");
    // The scenarios run on CPU 0 so that the two yielding processes share one CPU, as the
    // Linux side does with `-smp 1`.
    let solo = process::spawn("bench-solo", process::INIT_ELF, 0, BENCH_SOLO, 0)
        .ok()
        .and_then(|p| process::wait_reap(p, LIMIT_MS));
    benchcore::warm_up();
    let a = process::spawn("bench-yield-a", process::INIT_ELF, 0, BENCH_YIELD, 0).ok();
    let b = process::spawn("bench-yield-b", process::INIT_ELF, 0, BENCH_YIELD, 0).ok();
    let yielded = (
        a.and_then(|p| process::wait_reap(p, LIMIT_MS)),
        b.and_then(|p| process::wait_reap(p, LIMIT_MS)),
    );
    benchcore::warm_up();
    let threads = run_process(BENCH_YIELD_THREAD);

    // Boot costs, from the kernel's own timeline (microseconds after the first instruction).
    let ready_ns = crate::timeline::since_entry_us("ready") * 1000;
    let first_user_ns = crate::timeline::since_entry_us("first-user") * 1000;
    let _ = benchcore::emit(&mut Console, "boot_to_ready", ready_ns, 1, 0);
    let _ = benchcore::emit(&mut Console, "boot_to_first_user", first_user_ns, 1, 0);

    let processes = process_scenarios();
    let blocks = block_scenarios();
    // Last, so that they cannot disturb the scenarios compared with Linux.
    let devices = rebind_scenario() & display_scenarios();
    let crowded = crowded_scenario();
    let signals = signal_scenario();
    let paths = path_scenarios();
    let scaled = scale_scenarios();

    let ok = solo == Some(Status::Exited(0))
        && yielded == (Some(Status::Exited(0)), Some(Status::Exited(0)))
        && threads == Some(Status::Exited(0))
        && processes
        && blocks
        && devices
        && crowded
        && signals
        && paths
        && scaled;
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
    .and_then(|p| process::wait_reap(p, 30_000 + samples * 4_000));
    kprintln!(
        "bench: {}",
        if status == Some(Status::Exited(0)) {
            "done"
        } else {
            "FAILED"
        }
    );
}
