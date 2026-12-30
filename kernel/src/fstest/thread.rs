//! Several threads in one process (user/progs/src/bin/threader.rs). The rows about loss count heap
//! bytes, frames (with them kernel stacks), ASIDs, process entries and threads.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use super::exec::resources;
use super::fork::{killed, lossless};
use super::{EC_DABT_LOWER, exited, run_disk, spawn_disk};
use crate::process::{self, MAX_THREADS, Pid, Status, THREAD_CPU};
use crate::sched;
use crate::selftest::{Results, wait_until};

/// A process with busy threads must have ended this soon. Its threads, and the child some wait
/// for, would sleep for a minute.
const END_MS: u64 = 2000;
/// Processes that each make threads until refused, more than fit.
const HOLDERS: usize = 9;
/// What the scheduler holds at most while programs make threads (`MAX_SYSTEM_THREADS`), and the
/// threads of the kernel's own process started beside them.
pub(super) const SYSTEM_THREADS: usize = 512;

pub(super) fn rows(r: &mut Results, cpu: usize) {
    if process::thread_limit() == 1 {
        let status = run_threader(cpu, &[b"off"], 0);
        r.check(
            "thread-off",
            status.is_ok(),
            format_args!("threads=1: thread_create gives EAGAIN: {status:?}"),
        );
        r.skip("thread-basic", "threads=1");
        return;
    }
    let cpus = crate::smp::cpus().len().max(1);
    let count = format!("{cpus}");
    THREAD_CPU.store(cpu, Ordering::Relaxed);
    let one = run_threader(cpu, &[b"basic", b"1"], 0);
    THREAD_CPU.store(usize::MAX, Ordering::Relaxed);
    let all = run_threader(cpu, &[b"basic", count.as_bytes()], 0);
    r.check(
        "thread-basic",
        one.is_ok() && all.is_ok(),
        format_args!(
            "argument, zero registers, own FP state and TPIDR_EL0, ids; all on cpu{cpu} {one:?}; on {cpus} CPUs at the same time {all:?}"
        ),
    );
    for (row, args, what) in [
        (
            "thread-memory",
            &[&b"memory"[..]][..],
            "a mapping made by one thread is another's stack, unmapped by a third",
        ),
        (
            "thread-tid",
            &[b"tid"],
            "the id is at tid_address before the thread runs, 0 once it has ended",
        ),
        (
            "thread-causes",
            &[b"causes", b"100"],
            "100 processes ended by all 8 threads at once: one status each, one of those given",
        ),
        (
            "thread-wait",
            &[b"wait", b"50"],
            "50 rounds of 4 threads in wait for one child, their own, any of 8, with a bad address: each reported once",
        ),
        (
            "thread-limits",
            &[b"limits"],
            "64 threads and not one more, three times",
        ),
        (
            "thread-errors",
            &[b"errors"],
            "every refusal, with nothing changed; a thread that starts nowhere ends the process",
        ),
        (
            "thread-fork",
            &[b"fork", b"50"],
            "50 forks beside two writers of the same pages and a maker of threads: no write lost, none seen late, one thread in the child",
        ),
    ] {
        let status = run_threader(cpu, args, 0);
        r.check(row, status.is_ok(), format_args!("{what}: {status:?}"));
    }
    first_and_last(r, cpu);
    let before: Vec<Pid> = process::list().iter().map(|p| p.0).collect();
    end(r, cpu);
    // With one CPU each takes seconds: the load sleeps often and waits its turn each time.
    let execs = if cpus > 1 { 3 } else { 1 };
    exec(r, cpu, execs);
    // The rows `thread-end-*` ran three each.
    let runs = 9 + 3 * execs;
    let children: Vec<Pid> = process::list()
        .iter()
        .map(|p| p.0)
        .filter(|pid| !before.contains(pid))
        .collect();
    for &pid in &children {
        process::kill(pid);
    }
    let left = nothing_left(before.len());
    r.check(
        "thread-end-left",
        left.is_ok() && children.len() == runs,
        format_args!(
            "of those {runs} processes nothing is left but a child each ({}), and nothing of these once killed: {left:?}",
            children.len()
        ),
    );
    kills(r, cpu);
    leak(r, cpu);
    system_limit(r, cpu);
    framebuffer(r, cpu);
}

fn start(cpu: usize, args: &[&[u8]]) -> Result<Pid, String> {
    let mut argv: Vec<&[u8]> = alloc::vec![b"/bin/threader"];
    argv.extend_from_slice(args);
    spawn_disk(cpu, &argv).map_err(|e| format!("{e}"))
}

/// Runs `threader ARGS`, which must exit with `code` and leave no process or open file.
fn run_threader(cpu: usize, args: &[&[u8]], code: i64) -> Result<(), String> {
    let before = process::list().len();
    run_only(cpu, args, code)?;
    nothing_left(before)
}

fn run_only(cpu: usize, args: &[&[u8]], code: i64) -> Result<(), String> {
    match process::wait_reap(start(cpu, args)?, 90_000) {
        Some(Status::Exited(c)) if c == code => Ok(()),
        other => Err(format!("{other:?}")),
    }
}

/// Back to `before` processes, once orphans have ended, and no open file.
pub(super) fn nothing_left(before: usize) -> Result<(), String> {
    if !wait_until(10_000, || process::list().len() == before) {
        return Err(format!("processes {before} -> {}", process::list().len()));
    }
    match crate::fs::open_files() {
        0 => Ok(()),
        open => Err(format!("{open} files left open")),
    }
}

fn first_and_last(r: &mut Results, cpu: usize) {
    let first = run_threader(cpu, &[b"first"], 7);
    r.check(
        "thread-exit-first",
        first.is_ok(),
        format_args!(
            "the first thread ends, another goes on and ends the process with 7: {first:?}"
        ),
    );
    let last = (|| {
        let pid = start(cpu, &[b"last"])?;
        let status = process::wait(pid, 10_000);
        let said = process::bytes_written(pid);
        process::reap(pid);
        // Four lines of 24 bytes: the status came after all of them.
        if status != Some(Status::Exited(0)) || said != 96 {
            return Err(format!("{status:?} after {said} bytes"));
        }
        Ok(())
    })();
    r.check(
        "thread-exit-last",
        last.is_ok(),
        format_args!("the end of the last of 5 threads is an exit with 0: {last:?}"),
    );
}

/// One `threader end HOW`: how long it took to end once busy, in milliseconds.
fn end_busy(cpu: usize, how: &[u8]) -> Result<u64, String> {
    let pid = start(cpu, &[b"end", how])?;
    let busy = wait_until(15_000, || process::bytes_written(pid) > 0);
    let threads = process::thread_count(pid);
    let from = kcore::timer::counter();
    if how == b"kill" {
        process::kill(pid);
    }
    let status = process::wait(pid, END_MS);
    let ms = (kcore::timer::counter() - from) * 1000 / kcore::timer::frequency().max(1);
    process::wait_reap(pid, 0);
    let right = match status {
        Some(Status::Exited(5)) => how == b"exit",
        Some(Status::Killed { class, .. }) if class == EC_DABT_LOWER => how == b"fault",
        status => how == b"kill" && killed(status),
    };
    let how = core::str::from_utf8(how).unwrap_or("?");
    if !busy || !right {
        return Err(format!("{how}, {threads} threads busy {busy}: {status:?}"));
    }
    Ok(ms)
}

fn end(r: &mut Results, cpu: usize) {
    for (row, how) in [
        ("thread-end-exit", &b"exit"[..]),
        ("thread-end-fault", b"fault"),
        ("thread-end-kill", b"kill"),
    ] {
        let mut longest: Result<u64, String> = Ok(0);
        for _ in 0..3 {
            longest = longest.and_then(|l| Ok(l.max(end_busy(cpu, how)?)));
        }
        r.check(
            row,
            longest.is_ok(),
            format_args!(
                "3 processes ended while 12 threads spin, sleep in wait, sleep_ms and read_input, read files, map and make threads: longest ms {longest:?}"
            ),
        );
    }
}

fn exec(r: &mut Results, cpu: usize, rounds: usize) {
    for (row, who) in [
        ("thread-exec-main", &b"main"[..]),
        ("thread-exec-other", b"thread"),
        ("thread-exec-race", b"race"),
    ] {
        let outcome = (0..rounds).try_for_each(|_| run_only(cpu, &[b"exec", who], 9));
        r.check(
            row,
            outcome.is_ok(),
            format_args!(
                "{rounds} execs beside 12 busy threads: same pid and child, one thread, all places free at once: {outcome:?}"
            ),
        );
    }
}

/// Processes that make threads, or exec beside threads, killed at different moments.
fn kills(r: &mut Results, cpu: usize) {
    const KILLS: u64 = 20;
    let round = || {
        for i in 0..KILLS {
            let args: [&[u8]; 2] = if i % 2 == 0 {
                [b"churn", b""]
            } else {
                [b"again", b"9998"]
            };
            let before = process::list().len();
            let pid = start(cpu, &args)?;
            // Some before they have started a thread.
            if i % 4 != 0 {
                wait_until(10_000, || process::thread_count(pid) > 1);
            }
            sched::sleep_ms(i * 3);
            process::kill(pid);
            let status = process::wait_reap(pid, 5000);
            if !killed(status) {
                return Err(format!("{i}: {status:?}"));
            }
            nothing_left(before)?;
        }
        Ok(())
    };
    let outcome = no_thread_lost(round);
    r.check(
        "thread-kill",
        outcome.is_ok(),
        format_args!(
            "{KILLS} processes killed while they make threads or exec beside them, twice; nothing lost: {outcome:?}"
        ),
    );
}

/// `round` as a warm-up and once more, which must lose nothing, threads included.
pub(super) fn no_thread_lost(round: impl Fn() -> Result<(), String>) -> Result<u64, String> {
    let mut before = 0;
    let warm_up = || {
        round()?;
        // The last thread of the round may still be on its way out: wait as `lossless` does before
        // it counts the rest, and before `after` below.
        resources()?;
        before = sched::threads().len();
        Ok(())
    };
    let ms = lossless(warm_up, &round)?;
    let after = sched::threads().len();
    if before != after {
        return Err(format!("threads {before} -> {after}"));
    }
    Ok(ms)
}

fn leak(r: &mut Results, cpu: usize) {
    let outcome = no_thread_lost(|| {
        run_threader(cpu, &[b"storm", b"50"], 0)?;
        run_threader(cpu, &[b"again", b"6"], 0)?;
        run_threader(cpu, &[b"causes", b"20"], 0)?;
        run_threader(cpu, &[b"wait", b"5"], 0)?;
        run_threader(cpu, &[b"limits"], 0)
    });
    r.check(
        "thread-churn",
        outcome.is_ok(),
        format_args!(
            "50 processes that exit while 4 threads make threads, 6 execs beside 5 threads, first causes, waits and limits, twice; nothing lost; ms {outcome:?}"
        ),
    );
}

/// Processes that take all threads there may be. The kernel still starts one of its own.
fn system_limit(r: &mut Results, cpu: usize) {
    let mut most = 0;
    let mut round = || {
        let before = process::list().len();
        let mut pids = Vec::new();
        let mut ready = true;
        for _ in 0..HOLDERS {
            let pid = start(cpu, &[b"hold"])?;
            ready &= wait_until(20_000, || process::bytes_written(pid) > 0);
            pids.push(pid);
        }
        let threads = sched::threads().len();
        most = threads.max(most);
        let counts: Vec<usize> = pids.iter().map(|&p| process::thread_count(p)).collect();
        let own = run_disk(cpu, &[b"/bin/args", b"exit", b"0"]);
        for &pid in &pids {
            process::kill(pid);
        }
        let all_killed = pids.iter().all(|&p| killed(process::wait_reap(p, 10_000)));
        // Processes are not refused at this limit: each adds its first thread.
        let near = SYSTEM_THREADS..=SYSTEM_THREADS + HOLDERS;
        if !ready
            || !near.contains(&threads)
            || counts.first() != Some(&MAX_THREADS)
            || !exited(&own, 0)
            || !all_killed
        {
            return Err(format!(
                "ready {ready}, {threads} threads, by process {counts:?}; the kernel's own meanwhile {own:?}; killed {all_killed}"
            ));
        }
        nothing_left(before)
    };
    let outcome = round().and_then(|()| lossless(&mut round, || Ok(())));
    r.check(
        "thread-system-limit",
        outcome.is_ok(),
        format_args!(
            "{HOLDERS} processes make threads until refused, {most} in the system, and are killed, twice: {:?}",
            outcome.map(|_| ())
        ),
    );
}

fn framebuffer(r: &mut Results, cpu: usize) {
    if crate::displays::count() == 0 {
        r.skip("thread-framebuffer", "no display");
        return;
    }
    let outcome = (0..5).try_for_each(|_| run_threader(cpu, &[b"framebuffer"], 0));
    let owner = process::framebuffer_owner();
    r.check(
        "thread-framebuffer",
        outcome.is_ok() && owner.is_none(),
        format_args!(
            "one of 4 threads gets the framebuffer; exec while it draws, and the new program claims it at once: {outcome:?}; owner left {owner:?}"
        ),
    );
}
