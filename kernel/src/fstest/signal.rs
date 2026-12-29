//! Signals (user/progs/src/bin/signaler.rs).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use core::sync::atomic::Ordering;

use super::pipe::{known, no_pipe_left, others};
use super::spawn_disk;
use super::thread::no_thread_lost;
use crate::process::{self, FORK_CPU, Status};
use crate::selftest::Results;

const LIMIT_MS: u64 = 60_000;
/// Children with a hostile frame, per round; there are two rounds.
const FRAMES: u64 = 1000;
/// Signals to each call that sleeps.
const ROUNDS: &[u8] = b"400";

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
    for _ in 0..100 {
        let wild = others(&known);
        if wild.is_empty() {
            break;
        }
        for pid in wild {
            process::kill(pid);
        }
        crate::sched::sleep_ms(1);
    }
    if status != Some(Status::Exited(0)) {
        return Err(format!("{status:?}"));
    }
    no_pipe_left(known.len())
}

fn hostile(cpu: usize, seed: u64) -> Result<(), String> {
    let (rounds, seed) = (format!("{FRAMES}"), format!("{seed}"));
    run(cpu, &[b"frames", rounds.as_bytes(), seed.as_bytes()])
}
