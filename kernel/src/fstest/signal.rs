//! Signals (user/progs/src/bin/signaler.rs).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use core::sync::atomic::Ordering;

use signal::Signal;

use super::pipe::{known, no_pipe_left, others};
use super::spawn_disk;
use super::thread::no_thread_lost;
use crate::process::{self, FORK_CPU, Job, Pid, Status};
use crate::selftest::{Results, wait_until};

const LIMIT_MS: u64 = 60_000;
/// Children with a hostile frame, per round; there are two rounds.
const FRAMES: u64 = 1000;
/// Signals to each call that sleeps.
const ROUNDS: &[u8] = b"400";
/// Jobs ended while they fork and spawn, twice.
const JOBS: u64 = 100;

pub(super) fn rows(r: &mut Results, cpu: usize) {
    let cpus = crate::smp::cpus().len().max(1);
    let apart = (cpu + 1) % cpus;
    let basic = on_each(cpu, apart, &[b"basic"]);
    let soon = on_each(cpu, apart, &[b"soon", b"100"]);
    r.check(
        "signal-basic",
        basic.is_ok() && soon.is_ok(),
        format_args!(
            "calls, refusals, defaults and their status, masks, handlers in handlers: {basic:?}; 100 signals to a child that spins, 2 ms each at most on average: {soon:?}; child on cpu{apart}, then on cpu{cpu} too"
        ),
    );
    // On one CPU a signal can only arrive while the child runs once a time slice has ended.
    let kept = on_each(cpu, apart, &[b"registers", b"200"]);
    r.check(
        "signal-registers",
        kept.is_ok(),
        format_args!(
            "at least 200 signals each time, half of them in calls that sleep, whose handler overwrites all: x1..x30, NZCV, q0..q31, FPSR and FPCR kept, and the result of a call; child on cpu{apart}, then on cpu{cpu} too: {kept:?}"
        ),
    );
    let count = format!("{cpus}");
    let slept = on_each(cpu, apart, &[b"sleep", ROUNDS, count.as_bytes()]).and_then(|()| {
        match crate::inputs::waiting_reader() {
            None => Ok(()),
            Some(tid) => Err(format!("thread {tid} is still the reader of events")),
        }
    });
    r.check(
        "signal-sleep",
        slept.is_ok(),
        format_args!(
            "a signal at every moment before and in wait, sleep_ms, futex_wait, read and write of a pipe, and in read_input: the handler runs once and the call gives EINTR or its result; what is there already comes first, ignored and blocked ones interrupt nothing; child on cpu{apart}, then on cpu{cpu} too: {slept:?}"
        ),
    );
    let children = on_each(cpu, apart, &[b"child", b"200"]);
    r.check(
        "signal-child",
        children.is_ok(),
        format_args!(
            "a handler finds 32 children that end at once or one by one, each once, and always a status; not handled, the signal interrupts no wait and takes no child; a finished child comes before EINTR; children on cpu{apart}, then on cpu{cpu} too: {children:?}"
        ),
    );
    let family = on_each(cpu, apart, &[b"family"]);
    r.check(
        "signal-family",
        family.is_ok(),
        format_args!(
            "handlers, mask and waiting signals over fork, exec, spawn and thread_create; a child made in a handler returns from it; parent, sibling and orphan cannot be signalled; children on cpu{apart}, then on cpu{cpu} too: {family:?}"
        ),
    );
    let round = Cell::new(0);
    let outcome = no_thread_lost(|| {
        round.set(round.get() + 1);
        hostile(cpu, round.get())
    });
    r.check(
        "signal-frame",
        outcome.is_ok(),
        format_args!(
            "{} children with a frame, a stack pointer or a signal_return that is wrong, {FRAMES} a round: each ends or goes on, and no pipe, file, frame, heap byte, ASID, process or thread is lost; ms {outcome:?}",
            round.get() * FRAMES
        ),
    );
    let ended = no_thread_lost(|| jobs(cpu, apart));
    r.check(
        "signal-job",
        ended.is_ok(),
        format_args!(
            "{JOBS} jobs, twice, always in a fork and a spawn, with children, grandchildren and orphans: one signal 9 leaves none of them, another job goes on, and no pipe, file, frame, heap byte, ASID, process or thread is lost; ms {ended:?}"
        ),
    );
}

fn start_in(job: Job, cpu: usize, mode: &[u8]) -> Result<Pid, String> {
    let mut args = proc::ArgBlock::new();
    for arg in [b"/bin/signaler", mode] {
        args.push(arg).map_err(|e| format!("{e:?}"))?;
    }
    let files = process::console_files().map_err(|e| format!("{e}"))?;
    process::spawn_in_job(job, b"/bin/signaler", &args, cpu, files).map_err(|e| format!("{e}"))
}

/// Ends [`JOBS`] jobs one after the other, beside one that must not notice.
fn jobs(cpu: usize, apart: usize) -> Result<(), String> {
    let known = known();
    let job = process::new_job();
    let other = start_in(job, apart, b"asleep")?;
    let ended = (0..JOBS).try_for_each(|round| end_job(round, cpu, apart));
    let unharmed = process::status(other);
    let reached = process::signal_job(job, Signal::Interrupt);
    let status = process::wait_reap(other, LIMIT_MS);
    ended?;
    let interrupted = Some(Status::Signalled(Signal::Interrupt.number()));
    if (unharmed, reached, status) != (Some(Status::Running), 1, interrupted) {
        return Err(format!("another job: {unharmed:?}, {reached}, {status:?}"));
    }
    no_pipe_left(known.len())
}

fn end_job(round: u64, cpu: usize, apart: usize) -> Result<(), String> {
    let known = known();
    let job = process::new_job();
    let programs = [
        start_in(job, cpu, b"hoppers")?,
        start_in(job, apart, b"respawn")?,
    ];
    // Five that go on and one that spawns, and the ended ones whose parent goes on: the first of each
    // that hops and the program that spawned.
    let going = wait_until(LIMIT_MS, || others(&known).len() >= 10);
    // At another moment of a `fork` or `spawn` each time.
    let from = kcore::timer::counter();
    let delay = kcore::timer::frequency() * (round * 37 % 100) / 100_000;
    while kcore::timer::counter() - from < delay {
        core::hint::spin_loop();
    }
    let none = process::signal_job(0, Signal::Kill);
    let reached = process::signal_job(job, Signal::Kill);
    let ended = programs.map(|pid| {
        process::wait(pid, LIMIT_MS);
        process::reap(pid)
    });
    let killed = matches!(
        ended[0],
        Some(Status::Killed {
            reason: "killed",
            ..
        })
    );
    let gone = wait_until(5000, || others(&known).is_empty());
    let left = others(&known).len();
    end_others(&known);
    if going && gone && none == 0 && reached >= 4 && killed {
        return Ok(());
    }
    Err(format!(
        "job {round}: {reached} reached, {ended:?}, {left} left; job 0: {none}"
    ))
}

/// Runs `signaler ARGS` with its children on another CPU, then all on `cpu`.
fn on_each(cpu: usize, apart: usize, args: &[&[u8]]) -> Result<(), String> {
    let outcome = [apart, cpu].into_iter().try_for_each(|children| {
        FORK_CPU.store(children, Ordering::Relaxed);
        run(cpu, args)
    });
    FORK_CPU.store(usize::MAX, Ordering::Relaxed);
    outcome
}

/// Runs `signaler ARGS`, which must exit with 0 in time and leave nothing.
fn run(cpu: usize, args: &[&[u8]]) -> Result<(), String> {
    let known = known();
    let mut argv: Vec<&[u8]> = alloc::vec![b"/bin/signaler"];
    argv.extend_from_slice(args);
    let pid = spawn_disk(cpu, &argv).map_err(|e| format!("{e}"))?;
    let status = process::wait_reap(pid, LIMIT_MS);
    // A child with a hostile frame may have run wild and called `fork`, and one of a program that
    // failed goes on. They are nobody's.
    end_others(&known);
    if status != Some(Status::Exited(0)) {
        return Err(format!("{status:?}"));
    }
    no_pipe_left(known.len())
}

/// Kills every process that is not among these.
fn end_others(known: &[Pid]) {
    for _ in 0..100 {
        let wild = others(known);
        if wild.is_empty() {
            break;
        }
        for pid in wild {
            process::kill(pid);
        }
        crate::sched::sleep_ms(1);
    }
}

fn hostile(cpu: usize, seed: u64) -> Result<(), String> {
    let (rounds, seed) = (format!("{FRAMES}"), format!("{seed}"));
    run(cpu, &[b"frames", rounds.as_bytes(), seed.as_bytes()])
}
