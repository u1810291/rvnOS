//! Users and IDs (user/progs/src/bin/user.rs).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use cred::Credentials;
use proctable::{KERNEL_ENTRIES, MAX_ENTRIES};
use signal::Signal;

use super::pipe::{known, no_pipe_left, others};
use super::thread::no_thread_lost;
use super::{exited, run_disk, spawn_disk};
use crate::process::{self, Status};
use crate::selftest::{Results, wait_until};

const LIMIT_MS: u64 = 60_000;
/// Rounds of each form of `user-drop`, and with `fstest.long`: 10,000 in all.
const ROUNDS: u64 = 300;
const LONG_ROUNDS: u64 = 5000;
/// Rounds of each form in `user-leak`: enough for children of both users.
const LEAK_ROUNDS: &[u8] = b"100";
/// The part of `user-drop` with a pause in the gap: the pause, and its rounds of each form.
const DROP_PAUSE_US: u64 = 100;
const FORMS: [&[u8]; 5] = [b"fork", b"spawn", b"open", b"exec", b"spawn-root"];
const PAUSED_ROUNDS: &str = "100";
/// The pause for calls that must start again: longer than the 1 ms after which the other thread
/// of `user again` changes the IDs.
const AGAIN_PAUSE_US: u64 = 3000;
const AGAIN: [&[u8]; 3] = [b"open", b"spawn", b"exec"];

/// [`process::RACE_PAUSE_US`] is set while this lives.
struct Paused;

impl Paused {
    fn new(us: u64) -> Self {
        process::RACE_PAUSE_US.store(us, Ordering::Relaxed);
        Self
    }
}

impl Drop for Paused {
    fn drop(&mut self) {
        process::RACE_PAUSE_US.store(0, Ordering::Relaxed);
    }
}

/// `user again CALL`, during which that call must have started again.
fn again(cpu: usize, call: &[u8]) -> Result<(), String> {
    let _pause = Paused::new(AGAIN_PAUSE_US);
    let before = process::RESTARTS.load(Ordering::Relaxed);
    run(cpu, &[b"again", call])?;
    if process::RESTARTS.load(Ordering::Relaxed) == before {
        return Err(format!("{}: never started again", call.escape_ascii()));
    }
    Ok(())
}

pub(super) fn rows(r: &mut Results, cpu: usize, long: bool) {
    let threads = process::thread_limit() > 1;
    let flag: &[u8] = if threads { b"1" } else { b"0" };

    let cpus = (0..crate::smp::cpus().len()).filter(|&cpu| crate::smp::is_ready(cpu));
    let many: &[u8] = if cpus.count() > 1 { b"1" } else { b"0" };
    let ids = run(cpu, &[b"ids", flag, many]).and_then(|()| {
        let calls = if threads { &AGAIN[..] } else { &[] };
        calls.iter().try_for_each(|call| again(cpu, call))
    });
    r.check(
        "user-ids",
        ids.is_ok(),
        format_args!(
            "every result of get_ids and set_ids, 16 groups, no way back after giving up user 0 by fork, spawn, exec or thread_create, all threads see a change at once, the record is copied once, open, spawn and exec each start again (threads {threads}): {ids:?}"
        ),
    );
    let inherit = run(cpu, &[b"inherit"]);
    r.check(
        "user-inherit",
        inherit.is_ok(),
        format_args!(
            "descriptors 0 to 2 and above over set_ids, fork, spawn and exec, and close_from: {inherit:?}"
        ),
    );
    let signals = run(cpu, &[b"signal"]);
    r.check(
        "user-signal",
        signals.is_ok(),
        format_args!(
            "a process signals those of its user and itself, user 0 all, the IDs of the moment count, a parent waits for a child it cannot signal: {signals:?}"
        ),
    );
    let files = run(cpu, &[b"files"]);
    r.check(
        "user-files",
        files.is_ok(),
        format_args!(
            "open, read, getdents and fstat of /perm as user 0, the owner, members through the own and the 16th further group and others, search on the way, ENOTDIR before EACCES, a file opened before set_ids: {files:?}"
        ),
    );
    let starts = run(cpu, &[b"perm-exec", flag]);
    r.check(
        "user-exec",
        starts.is_ok(),
        format_args!(
            "spawn and exec of programs as those users, execute without read, user 0 and a file without x, a refused exec changes nothing (threads {threads}): {starts:?}"
        ),
    );
    let limits = run(cpu, &[b"limit", flag]).and_then(|()| table(cpu));
    r.check(
        "user-limit",
        limits.is_ok(),
        format_args!(
            "64 processes of one user, also forked from 4 at once, 256 threads over several, 4 users fill the table to its reserve, where user 0 forks 16 times and the kernel starts a program (threads {threads}): {limits:?}"
        ),
    );
    if !threads {
        r.skip("user-drop", "threads=1");
        r.skip("user-leak", "threads=1");
        return;
    }
    let rounds = format!("{}", if long { LONG_ROUNDS } else { ROUNDS });
    let from = kcore::timer::counter();
    let dropped = FORMS
        .into_iter()
        .try_for_each(|form| run(cpu, &[b"drop", form, rounds.as_bytes()]))
        .and_then(|()| {
            let _pause = Paused::new(DROP_PAUSE_US);
            FORMS
                .into_iter()
                .try_for_each(|form| run(cpu, &[b"drop", form, PAUSED_ROUNDS.as_bytes()]))
        });
    let ms = (kcore::timer::counter() - from) * 1000 / kcore::timer::frequency().max(1);
    r.check(
        "user-drop",
        dropped.is_ok(),
        format_args!(
            "{rounds} rounds each of fork, spawn, open, exec and spawn of root's program as another thread gives up user 0, and {PAUSED_ROUNDS} with {DROP_PAUSE_US} us in the gap: no child of the new user finds a wiped word or a closed descriptor, no file opens later, root's program runs as root only; {ms} ms: {dropped:?}"
        ),
    );
    let lost = no_thread_lost(|| {
        for args in [
            &[&b"ids"[..], flag, many][..],
            &[b"inherit"],
            &[b"signal"],
            &[b"files"],
            &[b"perm-exec", flag],
            &[b"limit", flag],
            &[b"drop", b"fork", LEAK_ROUNDS],
            &[b"drop", b"spawn", LEAK_ROUNDS],
            &[b"drop", b"open", LEAK_ROUNDS],
            &[b"drop", b"exec", LEAK_ROUNDS],
            &[b"drop", b"spawn-root", LEAK_ROUNDS],
        ] {
            run(cpu, args)?;
        }
        AGAIN.iter().try_for_each(|call| again(cpu, call))
    });
    r.check(
        "user-leak",
        lost.is_ok(),
        format_args!(
            "every error of set_ids, EACCES on paths and from spawn and exec, EAGAIN at the limits and calls that start again, twice: no pipe, file, frame, heap byte, ASID, process or thread is lost; ms {lost:?}"
        ),
    );
}

/// Runs `user ARGS`, which must exit with 0 in time and leave nothing.
fn run(cpu: usize, args: &[&[u8]]) -> Result<(), String> {
    let mut argv: Vec<&[u8]> = alloc::vec![b"/bin/user"];
    argv.extend_from_slice(args);
    let known = known();
    let pid = spawn_disk(cpu, &argv).map_err(|e| format!("{e}"))?;
    // The long form of `drop` takes longer than the limit of the others.
    let status = process::wait_reap(pid, 10 * LIMIT_MS);
    // A program that failed may have left children.
    let gone = wait_until(5000, || others(&known).is_empty());
    for pid in others(&known) {
        process::kill(pid);
    }
    match status {
        Some(Status::Exited(0)) if gone => no_pipe_left(known.len()),
        status => Err(format!(
            "{}: {status:?}, all gone {gone}",
            args.join(&b' ').escape_ascii()
        )),
    }
}

/// `user table`: with the table full for programs, the kernel still starts one.
fn table(cpu: usize) -> Result<(), String> {
    let known = known();
    let job = process::new_job();
    let mut args = proc::ArgBlock::new();
    for arg in [&b"/bin/user"[..], b"table"] {
        args.push(arg).map_err(|e| format!("{e:?}"))?;
    }
    let files = process::console_files().map_err(|e| format!("{e}"))?;
    let pid = process::spawn_in_job(job, Credentials::ROOT, b"/bin/user", &args, cpu, files)
        .map_err(|e| format!("{e}"))?;
    let full = wait_until(LIMIT_MS, || process::bytes_written(pid) > 0);
    let entries = process::list().len();
    let started = run_disk(cpu, &[b"/bin/args", b"exit", b"0"]);
    process::signal_job(job, Signal::Terminate);
    let status = process::wait_reap(pid, LIMIT_MS);
    let gone = wait_until(5000, || others(&known).is_empty());
    let reserved = MAX_ENTRIES - KERNEL_ENTRIES;
    let ended = status == Some(Status::Exited(0)) && gone;
    if full && entries == reserved && exited(&started, 0) && ended {
        return no_pipe_left(known.len());
    }
    for pid in others(&known) {
        process::kill(pid);
    }
    Err(format!(
        "table: full {full}, {entries} entries, want {reserved}; the kernel's program {started:?}; {status:?}, all gone {gone}"
    ))
}
