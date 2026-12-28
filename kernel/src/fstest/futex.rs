//! Futexes and `ulib::sync` (user/progs/src/bin/futexer.rs). Most sleeps there have no time limit:
//! a lost wake-up leaves the program asleep, and the row fails when its limit here has passed.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use super::fork::killed;
use super::thread::{no_thread_lost, nothing_left};
use super::{EC_DABT_LOWER, spawn_disk};
use crate::process::{self, Pid, Status, THREAD_CPU};
use crate::sched;
use crate::selftest::{Results, wait_until};

/// No program here needs a tenth of this, unless a wake-up is lost.
const LIMIT_MS: u64 = 30_000;
/// A process whose threads sleep without a limit must have ended this soon.
const END_MS: u64 = 2000;
/// The threads `futexer last` leaves asleep.
const ASLEEP: usize = 8;

pub(super) fn rows(r: &mut Results, cpu: usize) {
    if process::thread_limit() == 1 {
        let status = run(cpu, &[b"single"]);
        r.check(
            "futex-off",
            status.is_ok(),
            format_args!("threads=1: errors and timeouts of the only thread: {status:?}"),
        );
        return;
    }
    let cpus = crate::smp::cpus().len().max(1);
    for (row, args, what) in [
        (
            "futex-errors",
            &[&b"single"[..]][..],
            "every refusal; another value; time limits, never early, and 0 never sleeps",
        ),
        (
            "futex-huge",
            &[b"huge"],
            "time limits past the end of the counter, ended by a wake",
        ),
        (
            "futex-order",
            &[b"order"],
            "as many of 6 woken as asked for, the longest waiting first",
        ),
        (
            "futex-apart",
            &[b"apart"],
            "nobody woken at another address, or at the same one in a forked child",
        ),
        (
            "futex-hand-over",
            &[b"hand-over", b"20000"],
            "two threads take 20000 turns, and 20000 at varied times",
        ),
    ] {
        let status = run(cpu, args);
        r.check(
            row,
            status.is_ok(),
            format_args!("{what}; {cpus} CPUs: {status:?}"),
        );
    }
    THREAD_CPU.store(cpu, Ordering::Relaxed);
    let one = run(cpu, &[b"hand-over", b"5000"]).and_then(|()| run(cpu, &[b"mutex", b"500"]));
    THREAD_CPU.store(usize::MAX, Ordering::Relaxed);
    r.check(
        "futex-one-cpu",
        one.is_ok(),
        format_args!("5000 turns twice, and 8 threads at one mutex, all on cpu{cpu}: {one:?}"),
    );
    for (row, args, what) in [
        (
            "futex-gap",
            &[&b"gap"[..], b"50000"][..],
            "2 words change 50000 times each, once and just as a thread goes to sleep there",
        ),
        (
            "futex-race",
            &[b"race", b"20000"],
            "2 threads wake 20000 times each while 4 wait for up to 2 ms at a word that changes: each wake counted is one wait that returned 0",
        ),
        (
            "futex-mutex",
            &[b"mutex", b"5000"],
            "8 threads add 5000 times each with a load and a store: none lost",
        ),
        (
            "futex-condvar",
            &[b"condvar", b"6000"],
            "6000 items through 4 slots from 3 threads to 3, each taken once; notify_all; time limits",
        ),
        (
            "futex-join",
            &[b"join", b"1000"],
            "1000 threads joined, by two at times: all they wrote is there, and the stack is unmapped at once",
        ),
        (
            "futex-fork",
            &[b"fork", b"50"],
            "a word and a thread id on pages shared with a child; turns on a page that forks share again and again",
        ),
    ] {
        let status = run(cpu, args);
        r.check(row, status.is_ok(), format_args!("{what}: {status:?}"));
    }
    end(r, cpu);
    last(r, cpu);
    churn(r, cpu);
}

fn start(cpu: usize, args: &[&[u8]]) -> Result<Pid, String> {
    let mut argv: Vec<&[u8]> = alloc::vec![b"/bin/futexer"];
    argv.extend_from_slice(args);
    spawn_disk(cpu, &argv).map_err(|e| format!("{e}"))
}

/// Runs `futexer ARGS`, which must exit with 0 in time and leave nothing.
fn run(cpu: usize, args: &[&[u8]]) -> Result<(), String> {
    let before = process::list().len();
    match process::wait_reap(start(cpu, args)?, LIMIT_MS) {
        Some(Status::Exited(0)) => nothing_left(before),
        Some(Status::Running) => Err(format!("still asleep after {LIMIT_MS} ms, killed")),
        other => Err(format!("{other:?}")),
    }
}

/// Starts `futexer ARGS` and waits until its threads sleep.
fn start_asleep(cpu: usize, args: &[&[u8]]) -> Result<Pid, String> {
    let pid = start(cpu, args)?;
    if !wait_until(15_000, || process::bytes_written(pid) > 0) {
        process::wait_reap(pid, 0);
        return Err(String::from("never asleep"));
    }
    Ok(pid)
}

/// One `futexer end HOW`: how long it took to end, in milliseconds.
fn end_asleep(cpu: usize, how: &[u8]) -> Result<u64, String> {
    let before = process::list().len();
    let pid = start_asleep(cpu, &[b"end", how])?;
    let from = kcore::timer::counter();
    if how == b"kill" {
        sched::sleep_ms(10); // from its line to asleep
        process::kill(pid);
    }
    let status = process::wait(pid, END_MS);
    let ms = (kcore::timer::counter() - from) * 1000 / kcore::timer::frequency().max(1);
    process::wait_reap(pid, 0);
    let right = match status {
        Some(Status::Exited(5)) => how == b"exit",
        Some(Status::Exited(9)) => how == b"exec",
        Some(Status::Killed { class, .. }) if class == EC_DABT_LOWER => how == b"fault",
        status => how == b"kill" && killed(status),
    };
    if !right {
        return Err(format!("{status:?}"));
    }
    nothing_left(before)?;
    Ok(ms)
}

fn end(r: &mut Results, cpu: usize) {
    for (row, how) in [
        ("futex-end-exit", &b"exit"[..]),
        ("futex-end-fault", b"fault"),
        ("futex-end-exec", b"exec"),
        ("futex-end-kill", b"kill"),
    ] {
        let mut longest: Result<u64, String> = Ok(0);
        for _ in 0..5 {
            longest = longest.and_then(|l| Ok(l.max(end_asleep(cpu, how)?)));
        }
        r.check(
            row,
            longest.is_ok(),
            format_args!(
                "5 processes ended while {ASLEEP} threads sleep without a limit in futex_wait, a mutex, a condition variable and join: longest ms {longest:?}"
            ),
        );
    }
}

/// The last thread that is awake ends. The others are still there, and a kill ends them.
fn last_awake(cpu: usize) -> Result<(), String> {
    let before = process::list().len();
    let pid = start_asleep(cpu, &[b"last"])?;
    let alone = wait_until(5000, || process::thread_count(pid) == ASLEEP);
    sched::sleep_ms(50);
    let status = process::status(pid);
    let threads = process::thread_count(pid);
    process::kill(pid);
    let end = process::wait_reap(pid, END_MS);
    if !alone || status != Some(Status::Running) || threads != ASLEEP || !killed(end) {
        return Err(format!("{status:?} with {threads} threads, then {end:?}"));
    }
    nothing_left(before)
}

fn last(r: &mut Results, cpu: usize) {
    let outcome = last_awake(cpu);
    r.check(
        "futex-last",
        outcome.is_ok(),
        format_args!(
            "the last thread awake ends: the process stays with {ASLEEP} asleep until it is killed: {outcome:?}"
        ),
    );
}

fn churn(r: &mut Results, cpu: usize) {
    let outcome = no_thread_lost(|| {
        for args in [
            &[&b"hand-over"[..], b"1000"][..],
            &[b"race", b"2000"],
            &[b"mutex", b"500"],
            &[b"condvar", b"600"],
            &[b"join", b"100"],
            &[b"fork", b"10"],
        ] {
            run(cpu, args)?;
        }
        for how in [&b"exit"[..], b"fault", b"exec", b"kill"] {
            end_asleep(cpu, how)?;
        }
        last_awake(cpu)
    });
    r.check(
        "futex-churn",
        outcome.is_ok(),
        format_args!("all of these, shorter, twice; nothing lost; ms {outcome:?}"),
    );
}
