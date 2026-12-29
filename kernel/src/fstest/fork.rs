//! The `fork` call (user/progs/src/bin/forker.rs). The rows about loss count heap bytes, frames,
//! ASIDs and process entries.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use super::exec::resources;
use super::{exited, free, run_disk, spawn_disk, storm_round};
use crate::process::{self, FORK_CPU, Pid, SpawnError, Status};
use crate::sched;
use crate::selftest::{Results, wait_until};

/// Rounds of `fork-exec-wait` and `fork-churn`.
const MANY: &[u8] = b"1000";

pub(super) fn rows(r: &mut Results, cpu: usize, other: usize) {
    for (row, mode, what) in [
        (
            "fork-basic",
            &b"basic"[..],
            "child 0, parent the pid; x1..x30, SP, NZCV, q0..q31, FPCR, FPSR, TPIDR_EL0 equal",
        ),
        (
            "fork-isolation",
            b"isolation",
            "data, 1 MiB of bss and stack, written in both orders and by 3 generations",
        ),
        (
            "fork-kernel-writes",
            b"kernel-writes",
            "read, fstat, getdents and wait into shared pages; EFAULT into read-only ones",
        ),
        (
            "fork-files",
            b"files",
            "offsets shared, descriptor tables apart",
        ),
    ] {
        let before = process::list().len();
        let status = run_disk(cpu, &[b"/bin/forker", mode]);
        let left = process::list().len();
        let open = crate::fs::open_files();
        r.check(
            row,
            exited(&status, 0) && left == before && open == 0,
            format_args!(
                "{what}: {status:?}; processes {before} -> {left}; files left open {open}"
            ),
        );
    }
    repeated(r, cpu, "fork-exec-wait", b"exec", "fork, exec and wait");
    repeated(
        r,
        cpu,
        "fork-churn",
        b"churn",
        "forks written on both sides",
    );
    framebuffer(r, cpu);
    oom(r, cpu);
    storm(r, cpu);
    tlb(r, cpu, other);
    cross_page(r, cpu);
    kill_at_start(r, cpu, other);
}

/// Runs `forker ARGS` and expects it to exit with 0.
fn run_forker(cpu: usize, args: &[&[u8]]) -> Result<(), String> {
    let mut argv: Vec<&[u8]> = alloc::vec![b"/bin/forker"];
    argv.extend_from_slice(args);
    let pid = spawn_disk(cpu, &argv).map_err(|e| format!("{e}"))?;
    match process::wait_reap(pid, 90_000) {
        Some(Status::Exited(0)) => Ok(()),
        other => Err(format!("{other:?}")),
    }
}

/// Runs `warm_up`, then `measured`, which must lose no heap bytes, frames, ASIDs or process
/// entries. Returns what the measured run took, in milliseconds.
pub(super) fn lossless(
    warm_up: impl FnOnce() -> Result<(), String>,
    measured: impl FnOnce() -> Result<(), String>,
) -> Result<u64, String> {
    warm_up()?;
    let before = resources()?;
    let processes = process::list().len();
    let start = kcore::timer::counter();
    measured()?;
    let ms = (kcore::timer::counter() - start) * 1000 / kcore::timer::frequency().max(1);
    let after = resources()?;
    let left = process::list().len();
    if before != after || processes != left {
        return Err(format!(
            "(heap, frames, ASIDs) free {before:?} -> {after:?}, processes {processes} -> {left}"
        ));
    }
    Ok(ms)
}

fn repeated(r: &mut Results, cpu: usize, row: &str, mode: &[u8], what: &str) {
    let outcome = lossless(
        || run_forker(cpu, &[mode, b"20"]),
        || run_forker(cpu, &[mode, MANY]),
    );
    r.check(
        row,
        outcome.is_ok(),
        format_args!("1000 {what}, no heap, frames, ASIDs or processes lost; ms {outcome:?}"),
    );
}

fn framebuffer(r: &mut Results, cpu: usize) {
    if crate::displays::count() == 0 {
        r.skip("fork-framebuffer", "no display");
        return;
    }
    let pid = spawn_disk(cpu, &[b"/bin/forker", b"framebuffer"]);
    // It prints once its child is dead.
    let printed = pid.is_ok_and(|p| wait_until(10_000, || process::bytes_written(p) > 0));
    let owner = process::framebuffer_owner();
    let status = pid.map(|p| process::wait_reap(p, 30_000));
    r.check(
        "fork-framebuffer",
        printed && owner == pid.ok() && exited(&status, 0),
        format_args!(
            "the child has neither mapping nor claim and is killed reading it; the parent keeps both: owner {owner:?}, parent {status:?}"
        ),
    );
}

/// Takes every frame but `leave`.
pub(super) fn hog(leave: usize) -> Vec<kcore::mm::OwnedFrames> {
    let mut held = Vec::new();
    let mut chunk = 256;
    while chunk > 0 && kcore::mm::frame_stats().0 > leave {
        let want = chunk.min(kcore::mm::frame_stats().0 - leave);
        match kcore::mm::alloc_frames(want, 1) {
            Some(frames) => held.push(frames),
            None => chunk = want / 2,
        }
    }
    held
}

/// `fork` with `leave` frames free.
fn refused_fork(cpu: usize, leave: usize) -> Result<(), String> {
    let pid = spawn_disk(cpu, &[b"/bin/forker", b"oom-fork"]).map_err(|e| format!("{e}"))?;
    if !wait_until(10_000, || process::bytes_written(pid) > 0) {
        return Err(format!("not ready: {:?}", process::status(pid)));
    }
    let held = hog(leave);
    let status = process::wait_reap(pid, 30_000);
    drop(held);
    match status {
        Some(Status::Exited(0)) => Ok(()),
        other => Err(format!("{leave} frames free: {other:?}")),
    }
}

/// A write after `fork` with no frame free: the writer is killed, its child is not.
fn refused_write(cpu: usize) -> Result<(), String> {
    let parent = spawn_disk(cpu, &[b"/bin/forker", b"oom-write"]).map_err(|e| format!("{e}"))?;
    // "ready\n"
    if !wait_until(10_000, || process::bytes_written(parent) >= 6) {
        return Err(format!("not ready: {:?}", process::status(parent)));
    }
    let child = other_forker(parent).ok_or("no child")?;
    let held = hog(0);
    let status = process::wait(parent, 10_000);
    // "efault\n" after "ready\n", and nothing more.
    let said = process::bytes_written(parent);
    process::reap(parent);
    let intact = wait_until(10_000, || process::bytes_written(child) > 0);
    let running = process::status(child);
    drop(held);
    let gone = wait_until(10_000, || process::status(child).is_none());
    if !matches!(
        status,
        Some(Status::Killed {
            reason: "out of memory",
            ..
        })
    ) || said != 13
        || !intact
        || running != Some(Status::Running)
        || !gone
    {
        return Err(format!(
            "writer {status:?} after {said} bytes; its child intact {intact}, {running:?}, gone {gone}"
        ));
    }
    Ok(())
}

fn other_forker(than: Pid) -> Option<Pid> {
    let name = proc::Name::from("forker");
    process::list()
        .into_iter()
        .find(|p| p.1 == name && p.0 != than)
        .map(|p| p.0)
}

fn oom(r: &mut Results, cpu: usize) {
    // None free: not even the child's root table. Four: the child's tables run out with part
    // of the parent already shared.
    let round = || {
        refused_fork(cpu, 0)?;
        refused_fork(cpu, 4)?;
        refused_write(cpu)
    };
    let outcome = lossless(round, round);
    let open = crate::fs::open_files();
    r.check(
        "fork-oom",
        outcome.is_ok() && open == 0,
        format_args!(
            "fork refused with 0 and 4 frames free, parent intact; a write with none free kills only the writer (out of memory), a kernel write gives EFAULT; nothing lost; ms {outcome:?}"
        ),
    );
}

fn storm(r: &mut Results, cpu: usize) {
    // Children that are orphans by now are removed as they end.
    let round = || {
        storm_round(cpu, &[b"/bin/forker", b"storm"])?;
        sched::sleep_ms(10);
        Ok(())
    };
    // A CPU's run queue grows for the threads pinned to it, once. All children of a warm-up
    // round go to one CPU, so that each queue has had more than the measured round gives it.
    let warm_up = || {
        let result = (0..crate::smp::cpus().len()).try_for_each(|c| {
            FORK_CPU.store(c, Ordering::Relaxed);
            round()
        });
        FORK_CPU.store(usize::MAX, Ordering::Relaxed);
        result
    };
    let outcome = lossless(warm_up, round);
    r.check(
        "fork-storm",
        outcome.is_ok(),
        format_args!(
            "forking until refused, with a spawn of the kernel's own meanwhile, then waiting for all; nothing lost; ms {outcome:?}"
        ),
    );
}

/// Parent and child on one CPU and on two, hammering the pages `fork` has just shared. A
/// translation left writable in a TLB would let one write where the other reads.
fn tlb(r: &mut Results, cpu: usize, other: usize) {
    let mut outcome = Ok(());
    for child in [cpu, other] {
        FORK_CPU.store(child, Ordering::Relaxed);
        outcome = outcome.and_then(|()| {
            run_forker(cpu, &[b"tlb", b"200"]).map_err(|e| format!("child on cpu{child}: {e}"))
        });
    }
    FORK_CPU.store(usize::MAX, Ordering::Relaxed);
    let left = free().is_ok();
    r.check(
        "fork-tlb",
        outcome.is_ok() && left,
        format_args!(
            "200 forks with the child on the parent's cpu{cpu}, 200 with it on cpu{other}, both writing the same pages: {outcome:?}"
        ),
    );
}

/// Stores across a page boundary into shared pages, and atomics on them. A fault that comes
/// back for ever fails by the deadline (and `wait_reap` then kills the program).
fn cross_page(r: &mut Results, cpu: usize) {
    let lse = kcore::cpu::has_lse();
    let mode: &[u8] = if lse { b"lse" } else { b"no-lse" };
    let status = run_disk(cpu, &[b"/bin/forker", b"cross", mode]);
    r.check(
        "fork-cross-page",
        exited(&status, 0),
        format_args!(
            "STR, STP and STR q 1..15 bytes into the next page, both shared or one private, LDXR/STXR, LSE {lse}; into nothing kills: {status:?}"
        ),
    );
}

/// Kills of processes that have only just been made.
const KILLS: usize = 200;

pub(super) fn killed(status: Option<Status>) -> bool {
    matches!(
        status,
        Some(Status::Killed {
            reason: "killed",
            ..
        })
    )
}

/// `spawn` and `kill` at once, after delays that differ; each child would sleep for a minute.
fn kill_spawned(cpus: [usize; 2]) -> Result<(), String> {
    for i in 0..KILLS {
        let pid = spawn_disk(cpus[i % 2], &[b"/bin/args", b"exit", b"0", b"60000"])
            .map_err(|e| format!("{e}"))?;
        let until = kcore::timer::counter() + (i as u64 % 16) * kcore::timer::frequency() / 50_000;
        while kcore::timer::counter() < until {
            core::hint::spin_loop();
        }
        process::kill(pid);
        let status = process::wait(pid, 5000);
        if !killed(status) {
            process::wait_reap(pid, 0);
            return Err(format!("spawn {i}: {status:?}"));
        }
        process::reap(pid);
    }
    Ok(())
}

/// The same for `fork`: the kernel kills each child as soon as it is listed.
fn kill_forked(cpu: usize) -> Result<(), String> {
    let count = format!("{KILLS}");
    let parent = spawn_disk(cpu, &[b"/bin/forker", b"kill", count.as_bytes()])
        .map_err(|e| format!("{e}"))?;
    let name = proc::Name::from("forker");
    let (mut last, mut kills) = (parent, 0);
    let deadline = kcore::timer::counter() + 30 * kcore::timer::frequency();
    while process::status(parent) == Some(Status::Running) && kcore::timer::counter() < deadline {
        for (pid, called, status, _) in process::list() {
            if called == name && pid > last && status == Status::Running {
                last = pid;
                kills += usize::from(process::kill(pid));
            }
        }
        sched::yield_now();
    }
    let status = process::wait_reap(parent, 0);
    if status != Some(Status::Exited(0)) || kills != KILLS {
        return Err(format!("parent {status:?} after {kills} kills"));
    }
    Ok(())
}

fn kill_at_start(r: &mut Results, cpu: usize, other: usize) {
    let round = || {
        kill_spawned([cpu, other])?;
        kill_forked(cpu)
    };
    let outcome = lossless(round, round);
    let open = crate::fs::open_files();
    r.check(
        "kill-at-start",
        outcome.is_ok() && open == 0,
        format_args!(
            "{KILLS} spawned and {KILLS} forked processes killed as they start, each due to sleep a minute; nothing lost, files left open {open}; ms {outcome:?}"
        ),
    );
}

/// Rounds of each of the two programs of `spawn-heap`.
const HEAP_ROUNDS: &[u8] = b"10";

/// Two programs, on two CPUs, start large files at once. Returns the least free heap seen.
fn load_at_once(cpus: [usize; 2]) -> Result<u64, String> {
    let argv: [&[u8]; 3] = [b"/bin/forker", b"heap", HEAP_ROUNDS];
    let mut pids = Vec::new();
    for cpu in cpus {
        pids.push(spawn_disk(cpu, &argv).map_err(|e| format!("{e}"))?);
    }
    let mut least = u64::MAX;
    let running = |p: &Pid| process::status(*p) == Some(Status::Running);
    let deadline = kcore::timer::counter() + 60 * kcore::timer::frequency();
    while pids.iter().any(running) && kcore::timer::counter() < deadline {
        least = least.min(kcore::mm::heap_stats().0);
        sched::yield_now();
    }
    for pid in pids {
        match process::wait_reap(pid, 0) {
            Some(Status::Exited(0)) => {}
            other => return Err(format!("{other:?}")),
        }
    }
    Ok(least)
}

/// Runs before every other row, on a heap not yet cut up: what it loads alone must also load
/// after loads from two CPUs have run.
pub(super) fn spawn_heap(r: &mut Results, first: usize, second: usize) {
    let mut least = u64::MAX;
    let alone = || run_forker(first, &[b"heap", b"1"]);
    let outcome = lossless(
        || {
            alone()?;
            load_at_once([first, second]).map(|_| ())
        },
        || {
            least = load_at_once([first, second])?;
            alone()
        },
    );
    let total = kcore::mm::heap_stats().1;
    // The reserve is an eighth; what may be taken below it is small and bounded.
    let floor = total / 16;
    r.check(
        "spawn-heap",
        outcome.is_ok() && least >= floor,
        format_args!(
            "3 MiB of relocations loaded, and files of 4 MiB and 2.5 MiB refused as no ELF, spawned and execed from cpu{first} and cpu{second} at once, then alone; nothing lost; least free heap seen {least} of {total} (floor {floor}); ms {outcome:?}"
        ),
    );
}

/// Programs larger than the kernel's heap (user/progs/src/bin/large.rs), and large ones that
/// fail: one cut short, one with a bad relocation that is found when its pages are mapped.
pub(super) fn spawn_large(r: &mut Results, cpu: usize) {
    let load = || {
        let start = kcore::timer::counter();
        let pid = spawn_disk(cpu, &[b"/bin/large"]).map_err(|e| format!("{e}"))?;
        let ms = (kcore::timer::counter() - start) * 1000 / kcore::timer::frequency().max(1);
        match process::wait_reap(pid, 60_000) {
            Some(Status::Exited(0)) => Ok(ms),
            other => Err(format!("large: {other:?}")),
        }
    };
    let refused = |path: &[u8]| match spawn_disk(cpu, &[path]) {
        Err(SpawnError::BadSegment) => Ok(()),
        other => {
            if let Ok(pid) = other {
                process::wait_reap(pid, 5000);
            }
            let name = proc::Name::of_path(path);
            Err(format!("{name}: {other:?}"))
        }
    };
    let mut took = [0; 3];
    let round = |took: &mut [u64]| {
        for ms in took {
            *ms = load()?;
        }
        refused(b"/bin/large-cut")?;
        refused(b"/bin/bad-reloc")
    };
    let outcome = lossless(|| round(&mut [0]), || round(&mut took));
    let open = crate::fs::open_files();
    r.check(
        "spawn-large",
        outcome.is_ok() && open == 0,
        format_args!(
            "6 MiB of program checked by itself, spawn took {took:?} ms; cut short and with a bad last relocation refused; nothing lost, files left open {open}: {:?}",
            outcome.map(|_| ())
        ),
    );
}
