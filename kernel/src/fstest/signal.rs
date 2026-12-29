//! Signals (user/progs/src/bin/signaler.rs, and stormer.rs for the hard cases).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use core::sync::atomic::Ordering;

use cred::Credentials;
use signal::Signal;

use super::pipe::{known, no_pipe_left, others};
use super::spawn_disk;
use super::thread::no_thread_lost;
use super::user::Paused;
use crate::process::{self, FORK_CPU, Job, Pid, Status, THREAD_CPU};
use crate::selftest::{Results, wait_until};

const LIMIT_MS: u64 = 60_000;
/// Children with a hostile frame, per round; there are two rounds.
const FRAMES: u64 = 1000;
/// Signals to each call that sleeps.
const ROUNDS: &[u8] = b"400";
/// Signals that come just after what a pipe's `read` or `write` waits for, and the pause in which
/// both come: longer than the 100 us that `signaler` waits before.
const READY_ROUNDS: &[u8] = b"50";
const READY_PAUSE_US: u64 = 1000;
/// Jobs ended while they fork and spawn, twice.
const JOBS: u64 = 100;
/// Short processes of `signal-leak`, twice.
const SHORT: u64 = 300;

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
    let ready = {
        let _pause = Paused::new(READY_PAUSE_US);
        on_each(cpu, apart, &[b"ready-first", READY_ROUNDS])
    };
    r.check(
        "signal-ready",
        ready.is_ok(),
        format_args!(
            "a byte, or room, and then a signal, both while a read or write of a pipe is about to sleep: the call gives its result, not EINTR, and the handler runs; child on cpu{apart}, then on cpu{cpu} too: {ready:?}"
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
            "handlers, mask and waiting signals over fork, exec, spawn and thread_create; a child made in a handler returns from it; another user's parent, sibling and orphan cannot be signalled; children on cpu{apart}, then on cpu{cpu} too: {family:?}"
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
    hard_cases(r, cpu, apart);
}

/// The rows of /bin/stormer.
fn hard_cases(r: &mut Results, cpu: usize, apart: usize) {
    if process::thread_limit() == 1 {
        r.skip("signal-threads", "threads=1");
    } else {
        let taken = storm_on_each(cpu, apart, b"threads", b"2000");
        let edges = edges(cpu, apart);
        r.check(
            "signal-threads",
            taken.is_ok() && edges.is_ok(),
            format_args!(
                "10000 bursts of signals to 9 threads that block, unblock, sleep for ever, end and are made: each handled once, by one that does not block it; one for a thread that ends or has not begun; children on other CPUs, then all threads on cpu{cpu}: {taken:?}; one sent again as a thread claims the first, and one for a thread that exec drives out: {edges:?}"
            ),
        );
    }
    let nested = storm_on_each(cpu, apart, b"nested", b"300");
    r.check(
        "signal-nested",
        nested.is_ok(),
        format_args!(
            "three handlers inside each other in every order, one 40 deep in itself, 300 interrupted by others: all registers and the mask as before after each return; child on cpu{apart}, then on cpu{cpu} too: {nested:?}"
        ),
    );
    let stack = storm_on_each(cpu, apart, b"stack", b"0");
    r.check(
        "signal-stack",
        stack.is_ok(),
        format_args!(
            "a frame that just fits, is moved to a multiple of 16, or lies on two pages, also shared after a fork; one that does not fit or is over code ends the process; child on cpu{apart}, then on cpu{cpu} too: {stack:?}"
        ),
    );
    let ends = storm_on_each(cpu, apart, b"end", b"40");
    r.check(
        "signal-end",
        ends.is_ok(),
        format_args!(
            "40 signals each before, in and after exit, thread_exit, a fault, exec and signal 9, with and without a handler and other threads: one status, a right one, found once by the parent's handler; children on cpu{apart}, then on cpu{cpu} too: {ends:?}"
        ),
    );
    let seed = Cell::new(0);
    let lost = no_thread_lost(|| {
        seed.set(seed.get() + 1);
        let (short, seed) = (format!("{SHORT}"), format!("{}", seed.get()));
        run_program(
            cpu,
            &[b"/bin/stormer", b"leak", short.as_bytes(), seed.as_bytes()],
        )?;
        for (mode, rounds) in [
            (&b"nested"[..], &b"50"[..]),
            (b"stack", b"0"),
            (b"end", b"4"),
            (b"threads", b"200"),
            (b"edges", b"20"),
        ] {
            if process::thread_limit() > 1 || !matches!(mode, b"threads" | b"edges") {
                storm(cpu, apart, mode, rounds)?;
            }
        }
        Ok(())
    });
    r.check(
        "signal-leak",
        lost.is_ok(),
        format_args!(
            "{SHORT} short processes with pipes, threads, handlers and exec, many ended by a signal in the middle, and the rows above in short, twice: no pipe, file, frame, heap byte, ASID, process or thread is lost; ms {lost:?}"
        ),
    );
}

/// Runs `stormer MODE ROUNDS` with its children and threads on other CPUs, then all on `cpu`.
fn storm_on_each(cpu: usize, apart: usize, mode: &[u8], rounds: &[u8]) -> Result<(), String> {
    storm(cpu, apart, mode, rounds)?;
    storm(cpu, cpu, mode, rounds)
}

/// Runs `stormer MODE ROUNDS` with its children on the CPU `children`. Its threads are there too if
/// that is `cpu`, or else on all CPUs in turn. The program is told which it is.
fn storm(cpu: usize, children: usize, mode: &[u8], rounds: &[u8]) -> Result<(), String> {
    let (threads, together): (_, &[u8]) = match children == cpu {
        true => (cpu, b"1"),
        false => (usize::MAX, b"0"),
    };
    placed(children, threads, || {
        run_program(cpu, &[b"/bin/stormer", mode, rounds, together])
    })
}

/// Runs `f` with `fork` and `thread_create` using these CPUs.
fn placed<R>(children: usize, threads: usize, f: impl FnOnce() -> R) -> R {
    FORK_CPU.store(children, Ordering::Relaxed);
    THREAD_CPU.store(threads, Ordering::Relaxed);
    let result = f();
    for word in [&FORK_CPU, &THREAD_CPU] {
        word.store(usize::MAX, Ordering::Relaxed);
    }
    result
}

/// `stormer edges`. The moment it is about is so short that it takes four CPUs to hit it: for the
/// thread that claims a signal, the sender, the thread in `exec` that drives the first out, and a
/// program that makes the others wait for the table of processes.
fn edges(cpu: usize, apart: usize) -> Result<(), String> {
    let cpus = crate::smp::cpus().len();
    if cpus < 4 {
        return storm(cpu, apart, b"edges", b"200");
    }
    let known = known();
    let outcome = placed((cpu + 1) % cpus, (cpu + 2) % cpus, || {
        let hammer = spawn_disk((cpu + 3) % cpus, &[b"/bin/stormer", b"hammer"]);
        let hammer = hammer.map_err(|e| format!("{e}"))?;
        let ready = wait_until(LIMIT_MS, || process::bytes_written(hammer) > 0);
        let status = finished(cpu, &[b"/bin/stormer", b"edges", b"1000", b"0"]);
        process::kill(hammer);
        process::wait_reap(hammer, LIMIT_MS);
        if ready {
            status
        } else {
            Err(String::from("no hammer"))
        }
    });
    end_others(&known);
    outcome?;
    no_pipe_left(known.len())
}

fn start_in(job: Job, cpu: usize, mode: &[u8]) -> Result<Pid, String> {
    let mut args = proc::ArgBlock::new();
    for arg in [b"/bin/signaler", mode] {
        args.push(arg).map_err(|e| format!("{e:?}"))?;
    }
    let files = process::console_files().map_err(|e| format!("{e}"))?;
    process::spawn_in_job(job, Credentials::ROOT, b"/bin/signaler", &args, cpu, files)
        .map_err(|e| format!("{e}"))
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
    let mut argv: Vec<&[u8]> = alloc::vec![b"/bin/signaler"];
    argv.extend_from_slice(args);
    run_program(cpu, &argv)
}

fn run_program(cpu: usize, argv: &[&[u8]]) -> Result<(), String> {
    let known = known();
    let outcome = finished(cpu, argv);
    // A child with a hostile frame may have run wild and called `fork`, and one of a program that
    // failed goes on. They are nobody's.
    end_others(&known);
    outcome?;
    no_pipe_left(known.len())
}

/// Runs a program, which must exit with 0 in time.
fn finished(cpu: usize, argv: &[&[u8]]) -> Result<(), String> {
    let pid = spawn_disk(cpu, argv).map_err(|e| format!("{e}"))?;
    match process::wait_reap(pid, LIMIT_MS) {
        Some(Status::Exited(0)) => Ok(()),
        status => Err(format!("{status:?}")),
    }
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
