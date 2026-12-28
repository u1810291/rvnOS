//! Pipes, `dup` and the descriptors a program starts with (user/progs/src/bin/piper.rs). Sleeps at
//! a pipe have no time limit: a lost wake-up leaves the program asleep, and the row fails when its
//! limit here has passed.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use super::spawn_disk;
use super::thread::{no_thread_lost, nothing_left};
use crate::process::{self, FORK_CPU, Status};
use crate::selftest::{Results, wait_until};

/// No program here needs a tenth of this, unless a wake-up is lost.
const LIMIT_MS: u64 = 30_000;
/// A file of 100000 bytes, more than the pipes of a chain hold.
const FILE: &str = "/pattern.bin";

pub(super) fn rows(r: &mut Results, cpu: usize) {
    let cpus = crate::smp::cpus().len().max(1);
    for (row, mode, what) in [
        (
            "pipe-basic",
            &b"basic"[..],
            "numbers, order, the ring's wrap, the end of the data, EPIPE, wrong calls, and bad addresses that lose nothing",
        ),
        (
            "pipe-dup",
            b"dup",
            "dup to a free, an open, the same and a bad number; an end closes with its last copy; 0 to 2 are given out again",
        ),
        (
            "pipe-spawn",
            b"spawn",
            "a spawned program has its parent's 0 to 2 and no more, and exec keeps all",
        ),
    ] {
        let status = run(cpu, mode);
        r.check(row, status.is_ok(), format_args!("{what}: {status:?}"));
    }
    let spread = run(cpu, b"fork");
    FORK_CPU.store(cpu, Ordering::Relaxed);
    let one = run(cpu, b"fork");
    FORK_CPU.store(usize::MAX, Ordering::Relaxed);
    r.check(
        "pipe-fork",
        spread.is_ok() && one.is_ok(),
        format_args!(
            "1 MiB each way between parent and child with the right checksum, and 600 whole writes of 4096 from two children, none mixed; {cpus} CPUs: {spread:?}, all on cpu{cpu}: {one:?}"
        ),
    );
    let outcome = chain();
    r.check(
        "pipe-chain",
        outcome.is_ok(),
        format_args!(
            "cat {FILE} | cat | wc, started as the shell does, with a last program that counts the file itself and compares: {outcome:?}"
        ),
    );
    let outcome = broken_chain();
    r.check(
        "pipe-chain-broken",
        outcome.is_ok(),
        format_args!(
            "a program missing in the middle: the one before gets EPIPE, the one after the end of the data; an empty one starts nothing: {outcome:?}"
        ),
    );
    leak(r, cpu);
}

/// As [`nothing_left`], and no pipe.
fn no_pipe_left(before: usize) -> Result<(), String> {
    nothing_left(before)?;
    match crate::pipe::pipes() {
        0 => Ok(()),
        pipes => Err(format!("{pipes} pipes left")),
    }
}

/// Runs `piper MODE`, which must exit with 0 in time and leave nothing.
fn run(cpu: usize, mode: &[u8]) -> Result<(), String> {
    let before = process::list().len();
    let pid = spawn_disk(cpu, &[b"/bin/piper", mode]).map_err(|e| format!("{e}"))?;
    match process::wait_reap(pid, LIMIT_MS) {
        Some(Status::Exited(0)) => no_pipe_left(before),
        Some(Status::Running) => Err(format!("still running after {LIMIT_MS} ms, killed")),
        other => Err(format!("{other:?}")),
    }
}

/// How each program of `command` ended, `None` for one that did not start, and what it wrote.
fn pipeline(command: &str) -> Result<Vec<Option<(Status, u64)>>, String> {
    let mut started = Vec::new();
    if !crate::shell::start_pipeline(command, |_, pid| started.push(pid.ok())) {
        return Err(String::from("refused"));
    }
    // All are reaped, whatever happens to the first.
    let ended = started.iter().map(|pid| {
        pid.map(|pid| {
            process::wait(pid, LIMIT_MS);
            let written = process::bytes_written(pid);
            let status = process::wait_reap(pid, 0).unwrap_or(Status::Running);
            (status, written)
        })
    });
    Ok(ended.collect())
}

fn chain() -> Result<(), String> {
    let before = process::list().len();
    let ended = pipeline(&format!(
        "/bin/cat {FILE}|/bin/cat | /bin/wc |/bin/piper counts {FILE}"
    ))?;
    let good = Status::Exited(0);
    match ended[..] {
        [
            Some((first, 100_000)),
            Some((second, 100_000)),
            Some((third, _)),
            Some((last, 0)),
        ] if [first, second, third, last] == [good; 4] => {}
        _ => return Err(format!("(status, bytes written) {ended:?}")),
    }
    // The three alone, with the console at the end: "LINES WORDS 100000\n" at least.
    let ended = pipeline(&format!("/bin/cat {FILE} | /bin/cat | /bin/wc"))?;
    match ended[..] {
        [
            Some((first, 100_000)),
            Some((second, 100_000)),
            Some((last, 11..)),
        ] if [first, second, last] == [good; 3] => {}
        _ => return Err(format!("(status, bytes written) {ended:?}")),
    }
    no_pipe_left(before)
}

fn broken_chain() -> Result<(), String> {
    let before = process::list().len();
    let ended = pipeline(&format!("/bin/cat {FILE} | /bin/nothing | /bin/wc"))?;
    // `cat` fails and says so; `wc` writes "0 0 0\n".
    match ended[..] {
        [
            Some((Status::Exited(1), _)),
            None,
            Some((Status::Exited(0), 6)),
        ] => {}
        _ => return Err(format!("(status, bytes written) {ended:?}")),
    }
    for command in ["", "|", "/bin/cat |", "| /bin/cat", "/bin/cat | | /bin/cat"] {
        if let Ok(ended) = pipeline(command) {
            return Err(format!("\"{command}\" started: {ended:?}"));
        }
    }
    no_pipe_left(before)
}

/// Heap bytes, frames, ASIDs, processes and threads are compared; files and pipes must be none.
fn leak(r: &mut Results, cpu: usize) {
    let outcome = no_thread_lost(|| {
        for _ in 0..3 {
            for mode in [&b"basic"[..], b"dup", b"fork", b"spawn"] {
                run(cpu, mode)?;
            }
            chain()?;
            broken_chain()?;
        }
        Ok(())
    });
    let ended = wait_until(1000, || crate::pipe::pipes() == 0);
    r.check(
        "pipe-leak",
        outcome.is_ok() && ended,
        format_args!(
            "3 rounds of all of these leave no pipe, file, frame, heap byte, ASID, process or thread; ms {outcome:?}"
        ),
    );
}
