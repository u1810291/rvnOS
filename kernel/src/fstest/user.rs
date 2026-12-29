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
use crate::console;
use crate::inputs;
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
/// Events queued for `user devices`, one for each read it is allowed.
const ALLOWED_READS: usize = 2;
/// Bytes of the long write of `user console-race`, and the chunk of `write_console`: at most
/// that much may still come as it was after `set_ids` returned.
const LONG_WRITE: usize = 2048;
const CHUNK: usize = 256;
/// Rounds of `user console-race`.
const RACE_ROUNDS: usize = 200;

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
    let missing = missing_devices();
    let inherit = run(cpu, &[b"inherit"]).and_then(|()| match missing {
        Some(_) => Ok(()),
        None => run(cpu, &[b"screen"]),
    });
    r.check(
        "user-inherit",
        inherit.is_ok(),
        format_args!(
            "descriptors 0 to 2 and above over set_ids, fork, spawn and exec, and close_from, and the same for the screen and the input (skipped: {}): {inherit:?}",
            missing.unwrap_or("nothing")
        ),
    );
    match missing {
        Some(why) => r.skip("user-devices", why),
        None => {
            let checked = devices(cpu, threads);
            r.check(
                "user-devices",
                checked.is_ok(),
                format_args!(
                    "an ordinary user gets EPERM from fb_map, fill_rect and read_input, EBUSY from fb_flush; an owner of the screen keeps it and its input, exit, kill and exec release it; a sleeping reader that loses user 0 gets EPERM and no event (threads {threads}): {checked:?}"
                ),
            );
        }
    }
    let written = console_bytes(cpu).and_then(|()| {
        if threads {
            console_race(cpu)
        } else {
            Ok(String::from("no race with threads=1"))
        }
    });
    r.check(
        "user-console",
        written.is_ok(),
        format_args!(
            "of an ordinary user only printable ASCII, newline and tab reach the console, through a descriptor of user 0 too, pipes carry all bytes, and after set_ids at most one chunk of a write comes as it was: {written:?}"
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
    let screen = crate::displays::size().map(|_| &b"map"[..]);
    let forms = || FORMS.into_iter().chain(screen);
    let dropped = forms()
        .try_for_each(|form| run(cpu, &[b"drop", form, rounds.as_bytes()]))
        .and_then(|()| {
            let _pause = Paused::new(DROP_PAUSE_US);
            forms().try_for_each(|form| run(cpu, &[b"drop", form, PAUSED_ROUNDS.as_bytes()]))
        });
    let ms = (kcore::timer::counter() - from) * 1000 / kcore::timer::frequency().max(1);
    r.check(
        "user-drop",
        dropped.is_ok(),
        format_args!(
            "{rounds} rounds each of fork, spawn, open, exec and spawn of root's program, and fb_map with a display ({}), as another thread gives up user 0, and {PAUSED_ROUNDS} with {DROP_PAUSE_US} us in the gap: no child of the new user finds a wiped word or a closed descriptor, no file opens later, root's program runs as root only, the screen is claimed before set_ids returns or not at all; {ms} ms: {dropped:?}",
            screen.is_some()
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
        if missing_devices().is_none() {
            run(cpu, &[b"screen"])?;
            run(cpu, &[b"drop", b"map", LEAK_ROUNDS])?;
            devices(cpu, threads)?;
        }
        console_bytes(cpu)?;
        console_race(cpu)?;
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

/// Why the rows about the screen and the input cannot run.
fn missing_devices() -> Option<&'static str> {
    if crate::displays::size().is_none() {
        Some("no display")
    } else if !inputs::is_present() {
        Some("no input device")
    } else {
        None
    }
}

fn drain_input() {
    let mut events = Vec::new();
    while inputs::queued() > 0 && inputs::read(&mut events, 32, || true).is_ok() {
        events.clear();
    }
}

/// `user devices`, then the sleeping reader woken by an event and by nothing.
fn devices(cpu: usize, threads: bool) -> Result<(), String> {
    drain_input();
    inputs::test_enqueue(ALLOWED_READS);
    run(cpu, &[b"devices"])?;
    if inputs::queued() != 0 {
        return Err(format!("devices: {} events left", inputs::queued()));
    }
    if !threads {
        return Ok(());
    }
    refused_sleeper(cpu, true)?;
    // The event it did not get is for the next one.
    if inputs::queued() != 1 {
        return Err(format!("sleeper: {} events left, not 1", inputs::queued()));
    }
    run(cpu, &[b"next"])?;
    refused_sleeper(cpu, false)
}

/// `user sleeper`: its reader is asleep when the process gives up user 0, and is then woken by
/// an event, or without one. It must be refused and no longer be registered.
fn refused_sleeper(cpu: usize, event: bool) -> Result<(), String> {
    let known = known();
    let pid = spawn_disk(cpu, &[b"/bin/user", b"sleeper"]).map_err(|e| format!("{e}"))?;
    let dropped = wait_until(LIMIT_MS, || process::bytes_written(pid) > 0);
    let reader = inputs::waiting_reader();
    match reader {
        Some(_) if event => {
            inputs::test_enqueue(1);
            inputs::wake_reader();
        }
        Some(tid) => crate::sched::unpark(tid),
        None => {}
    }
    let status = process::wait_reap(pid, LIMIT_MS);
    let registered = inputs::waiting_reader().is_some();
    if dropped && reader.is_some() && status == Some(Status::Exited(0)) && !registered {
        return no_pipe_left(known.len());
    }
    for pid in others(&known) {
        process::kill(pid);
    }
    Err(format!(
        "sleeper (event {event}): dropped {dropped}, asleep {}, {status:?}, registered after {registered}",
        reader.is_some()
    ))
}

/// What `user console` writes, as it must come.
fn console_bytes(cpu: usize) -> Result<(), String> {
    let all: Vec<u8> = (0..=u8::MAX).collect();
    let mut filtered = all.clone();
    cmdline::to_printable(&mut filtered);
    let mut want = all;
    for _ in 0..5 {
        want.extend_from_slice(&filtered);
    }
    console::tap_start(2 * want.len());
    let ran = run(cpu, &[b"console"]);
    let got = console::tap_stop();
    ran?;
    if got != want {
        let at = got.iter().zip(&want).position(|(a, b)| a != b);
        return Err(format!(
            "console: {} bytes, want {}, first difference {at:?}",
            got.len(),
            want.len()
        ));
    }
    Ok(())
}

/// `user console-race`, over and over, with the delay steered into the long write.
fn console_race(cpu: usize) -> Result<String, String> {
    let many = (0..crate::smp::cpus().len())
        .filter(|&cpu| crate::smp::is_ready(cpu))
        .count()
        > 1;
    let mut delay = 100u64;
    let mut within = 0;
    for round in 0..RACE_ROUNDS {
        console::tap_start(2 * LONG_WRITE);
        let ran = run(cpu, &[b"console-race", format!("{delay}").as_bytes()]);
        let got = console::tap_stop();
        ran?;
        let marker = got.iter().position(|&b| b == b'M');
        let written = got.iter().filter(|&&b| b == 1 || b == b'.').count();
        let (Some(marker), LONG_WRITE, true) = (marker, written, got.len() == LONG_WRITE + 1)
        else {
            return Err(format!(
                "console-race round {round}: {} bytes, {written} of the write, marker {marker:?}",
                got.len()
            ));
        };
        let late = got[marker..].iter().filter(|&&b| b == 1).count();
        if late > CHUNK {
            return Err(format!(
                "console-race round {round}: {late} bytes came as they were after set_ids returned"
            ));
        }
        let raw = got.iter().filter(|&&b| b == 1).count();
        if raw == LONG_WRITE {
            delay = delay * 3 / 4;
        } else if raw == 0 {
            delay = delay * 5 / 4 + 1;
        } else {
            within += 1;
        }
    }
    // With one CPU the other thread may never run in the middle of the write.
    if many && within == 0 {
        return Err(format!(
            "console-race: no set_ids in the middle of a write, delay {delay}"
        ));
    }
    Ok(format!(
        "{within} of {RACE_ROUNDS} changes within the write"
    ))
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
