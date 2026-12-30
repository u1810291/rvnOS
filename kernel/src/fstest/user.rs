//! Users and IDs (user/progs/src/bin/user.rs).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use core::sync::atomic::Ordering;

use cred::Credentials;
use kcore::mm::AddressSpace;
use proctable::{KERNEL_ENTRIES, MAX_ENTRIES, ROOT_ENTRIES, USER_PROCESSES};
use signal::Signal;

use super::exec::resources;
use super::pipe::{known, no_pipe_left, others};
use super::thread::{SYSTEM_THREADS, no_thread_lost};
use super::{exited, run_disk, spawn_disk};
use crate::console;
use crate::inputs;
use crate::process::{self, Pid, Status};
use crate::sched;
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
const AGAIN: [&[u8]; 4] = [b"open", b"spawn", b"exec", b"refused"];
/// The pause for `refused`, in which the other thread changes the IDs once: longer than a time
/// slice of 2 ticks of 10 ms. On one CPU the caller, itself woken from the disk, is not displaced
/// by that thread before its slice ends.
const REFUSED_PAUSE_US: u64 = 50_000;
/// Events queued for `user devices`, one for each read it is allowed.
const ALLOWED_READS: usize = 2;
/// Bytes of the long write of `user console-race`, and the chunk of `write_console`: at most
/// that much may still come as it was after `set_ids` returned.
const LONG_WRITE: usize = 2048;
const CHUNK: usize = 256;
/// Rounds of `user console-race`.
const RACE_ROUNDS: usize = 200;

/// [`process::RACE_PAUSE_US`] is set while this lives.
pub(super) struct Paused;

impl Paused {
    pub(super) fn new(us: u64) -> Self {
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
    let us = match call {
        b"refused" => REFUSED_PAUSE_US,
        _ => AGAIN_PAUSE_US,
    };
    let _pause = Paused::new(us);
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
    recovery(r, cpu, threads);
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

/// What `user-recovery` uses up, one after the other, and with how many users from [`FIRST`] on.
const CASES: [(&str, u32); 7] = [
    ("entries", 4),
    ("threads", 2),
    ("asids", 3),
    ("heap", 2),
    ("frames", 6),
    ("pipes", 4),
    ("readers", 2),
];
const FIRST: u32 = 1001;
/// The heap is full for `readers` when less than this is left above the reserve.
const NEARLY_KIB: usize = 16;
/// The most `kill user` may take to end all of them.
const GONE_MS: u64 = 5000;
/// Frames left when they count as used up.
const FRAMES_LEFT: usize = 64;

/// What one case found. Numbers only: nothing is formatted while the heap may be full.
#[derive(Debug, Default, Clone, Copy)]
struct Used {
    processes: usize,
    threads: usize,
    /// Address spaces the test itself holds.
    held: usize,
    /// ASIDs the kernel can still take then.
    kernel_asids: usize,
    heap_free: u64,
    /// [`above_reserve`].
    above_reserve: usize,
    frames_free: usize,
    pipes: usize,
    ended_ms: u64,
}

fn processes() -> impl Iterator<Item = process::Listed> {
    core::iter::successors(process::next_after(0), |p| process::next_after(p.pid))
}

fn running_of(users: &Range<u32>) -> usize {
    processes()
        .filter(|p| p.status == Status::Running && users.contains(&p.user))
        .count()
}

fn system_threads() -> usize {
    core::iter::successors(sched::next_after(None), |t| sched::next_after(Some(t.tid))).count()
}

/// KiB of the heap that a program may still take, at most [`NEARLY_KIB`].
fn above_reserve() -> usize {
    (0..NEARLY_KIB)
        .find(|kib| !crate::memory::may_grow((kib + 1) << 10))
        .unwrap_or(NEARLY_KIB)
}

/// Whether `what` is used up, by the kernel's own counters.
fn used_up(what: &str, users: &Range<u32>) -> bool {
    match what {
        "entries" => processes().count() >= MAX_ENTRIES - KERNEL_ENTRIES - ROOT_ENTRIES,
        "threads" => system_threads() >= SYSTEM_THREADS,
        // These do not reach the limit of ASIDs by themselves: the test holds the rest.
        "asids" => running_of(users) == users.len() * USER_PROCESSES,
        // Whole blocks count, not bytes: pipes leave gaps in which nothing of the kernel fits.
        "heap" => crate::memory::heap_is_low(),
        // Calls are refused already for what they would take, a little above the reserve.
        "readers" => above_reserve() < NEARLY_KIB,
        "frames" => kcore::mm::frame_stats().0 < FRAMES_LEFT,
        _ => crate::pipe::new().is_none(),
    }
}

/// Starts `/bin/ARGS` with the IDs of `user`, as the shell's `as` does.
fn spawn_as(cpu: usize, user: u32, argv: &[&[u8]]) -> Result<Pid, process::SpawnError> {
    let mut args = proc::ArgBlock::new();
    for arg in argv {
        args.push(arg)?;
    }
    let who = Credentials::new(user, user, &[]).ok_or(process::SpawnError::BadArguments)?;
    let path = argv.first().copied().unwrap_or_default();
    process::spawn_in_job(0, who, path, &args, cpu, process::console_files()?)
}

/// A pipeline of the shell as user 1000: both programs must exit with 0.
fn pipeline() -> bool {
    let mut pids = [None; 2];
    let mut count = 0;
    let who = Credentials::new(1000, 1000, &[]);
    let whole = who.is_some_and(|who| {
        crate::shell::start_pipeline(
            process::new_job(),
            who,
            "/bin/cat /hello.txt | /bin/wc",
            |_, started| {
                if let Some(slot) = pids.get_mut(count) {
                    *slot = started.ok();
                }
                count += 1;
            },
        )
    });
    let ran = pids.map(|pid| pid.and_then(|pid| process::wait_reap(pid, LIMIT_MS)));
    whole && ran == [Some(Status::Exited(0)); 2]
}

/// Users use `what` up; `ps` works, `kill user` ends them all in time and everything works again.
fn use_up(cpu: usize, what: &'static str, count: u32) -> Result<Used, String> {
    let users = FIRST..FIRST + count;
    let entries = processes().count();
    let mut leaders = [None; 8];
    for (leader, user) in leaders.iter_mut().zip(users.clone()) {
        let argv: &[&[u8]] = &[b"/bin/user", b"recovery", what.as_bytes()];
        *leader = spawn_as(cpu, user, argv).ok();
    }
    let started = leaders.iter().flatten().count() == users.len();
    // Before anything is used up: from here to the end nothing may be allocated without a way to
    // be refused.
    let mut held = Vec::with_capacity(256);
    let up = started && wait_until(LIMIT_MS, || used_up(what, &users));
    let mut used = Used::default();
    let mut refused = true;
    if what == "asids" {
        held.extend(core::iter::from_fn(AddressSpace::new_for_program));
        // Again, for those that forks held which the limit then refused.
        sched::sleep_ms(100);
        held.extend(core::iter::from_fn(AddressSpace::new_for_program));
        used.held = held.len();
        held.extend(core::iter::from_fn(AddressSpace::new));
        used.kernel_asids = held.len() - used.held;
        held.truncate(used.held);
        let probe = spawn_as(
            cpu,
            FIRST + count,
            &[b"/bin/user", b"recovery", b"fork-refused"],
        );
        refused =
            probe.is_ok_and(|pid| process::wait_reap(pid, LIMIT_MS) == Some(Status::Exited(0)));
    }
    if what == "heap" {
        sched::sleep_ms(500); // they go on to take what the reserve still holds
    }
    if what == "readers" {
        sched::sleep_ms(3000); // the readers go on against the full heap
    }
    used.processes = processes().count();
    used.threads = system_threads();
    used.heap_free = kcore::mm::heap_stats().0;
    used.above_reserve = above_reserve();
    used.frames_free = kcore::mm::frame_stats().0;
    used.pipes = crate::pipe::pipes();
    crate::shell::ps();
    // With entries or ASIDs used up the kernel's own are there; else it may be refused.
    let kernel = spawn_as(cpu, 1000, &[b"/bin/args", b"exit", b"0"])
        .map(|pid| process::wait_reap(pid, LIMIT_MS));
    let kernel_ran = match what {
        "entries" | "asids" => kernel == Ok(Some(Status::Exited(0))),
        "heap" => matches!(kernel, Err(process::SpawnError::NoMemory)),
        _ => true,
    };
    let from = kcore::timer::counter();
    for user in users.clone() {
        process::signal_user(user, Signal::Kill);
    }
    let gone = wait_until(GONE_MS, || running_of(&users) == 0);
    used.ended_ms = (kcore::timer::counter() - from) * 1000 / kcore::timer::frequency().max(1);
    drop(held); // stands for the threads inside `spawn` and `exec`, which have ended
    for pid in leaders.into_iter().flatten() {
        process::wait_reap(pid, LIMIT_MS);
    }
    let works = gone && pipeline();
    let back = wait_until(5000, || processes().count() == entries);
    if up && refused && kernel_ran && works && back {
        return Ok(used);
    }
    Err(format!(
        "{what}: started {started}, used up {up}, fork refused {refused}, the kernel's program {kernel:?}, all gone {gone}, pipeline {works}, entries back {back}: {used:?}"
    ))
}

/// `ps` and `threads` allocate nothing: they must work with a full heap.
fn listing_allocates(cpu: usize) -> Result<(), String> {
    // With no process there would be nothing to make a list of.
    let program = spawn_disk(cpu, &[b"/bin/signaler", b"asleep"]).map_err(|e| format!("{e}"))?;
    let running = wait_until(LIMIT_MS, || process::bytes_written(program) > 0);
    kcore::mm::inject_arm(u64::MAX);
    crate::shell::ps();
    let (ps, _) = kcore::mm::inject_disarm();
    kcore::mm::inject_arm(u64::MAX);
    crate::shell::threads();
    let (threads, _) = kcore::mm::inject_disarm();
    process::kill(program);
    process::wait_reap(program, LIMIT_MS);
    if running && ps == 0 && threads == 0 {
        Ok(())
    } else {
        Err(format!(
            "running {running}, allocations: ps {ps}, threads {threads}"
        ))
    }
}

/// What must be the same after each round: free heap and frames, each with what the kernel keeps of
/// it, and ASIDs. Its queues and the page tables for its stacks grow with how many threads happen to
/// wait or to exist at once, and stay.
fn nothing_kept() -> Result<(i64, i64, usize), String> {
    let (heap, frames, asids) = resources()?;
    let kept = sched::kept_bytes() + crate::block::kept_bytes();
    let (_, tables) = kcore::mm::kstack::stats();
    Ok((heap + kept as i64, frames + tables as i64, asids))
}

/// Row `user-recovery`.
fn recovery(r: &mut Results, cpu: usize, threads: bool) {
    let listing = listing_allocates(cpu);
    let cases = || {
        CASES
            .into_iter()
            .filter(|&(what, _)| threads || !matches!(what, "threads" | "readers"))
    };
    let mut found = [Used::default(); CASES.len()];
    let mut round = || -> Result<_, String> {
        for (used, (what, count)) in found.iter_mut().zip(cases()) {
            *used = use_up(cpu, what, count)?;
        }
        let kept = nothing_kept()?;
        let counts = (system_threads(), processes().count());
        let open = (crate::pipe::pipes(), crate::fs::open_files());
        Ok((kept, counts, open))
    };
    // The first round also grows the table of processes.
    let lost = round().and_then(|before| {
        let after = round()?;
        if before == after {
            Ok(())
        } else {
            Err(format!(
                "lost: ((heap, frames, ASIDs), (threads, entries), (pipes, files)) {before:?} -> {after:?}"
            ))
        }
    });
    let names = cases().map(|(what, _)| what);
    let numbers: Vec<_> = names.zip(found).collect();
    r.check(
        "user-recovery",
        listing.is_ok() && lost.is_ok(),
        format_args!(
            "ordinary users use up each of these, ps works, the kernel's program works with entries and ASIDs used up and is refused with the heap full, kill user ends them all within {GONE_MS} ms, a pipeline of user 1000 runs, nothing is lost: {lost:?}; ps and threads without allocation: {listing:?}; {numbers:?}"
        ),
    );
}
