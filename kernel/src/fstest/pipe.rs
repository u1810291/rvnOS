//! Pipes, `dup` and the descriptors a program starts with (user/progs/src/bin/piper.rs). Sleeps at
//! a pipe have no time limit: a lost wake-up leaves the program asleep, and the row fails when its
//! limit here has passed.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use kcore::mm::{AddressSpace, USER_BASE};
use kcore::sync::IrqCell;
use kcore::try_arc::TryArc;
use mm::paging::Attributes;

use super::exec::resources;
use super::fork::{hog, killed};
use super::thread::{no_thread_lost, nothing_left};
use super::{EC_DABT_LOWER, spawn_disk};
use crate::pipe::{ReadEnd, WriteEnd};
use crate::process::{self, FORK_CPU, Pid, Status, THREAD_CPU, sys};
use crate::sched;
use crate::selftest::{Results, wait_until};

/// No program here needs a tenth of this, unless a wake-up is lost.
const LIMIT_MS: u64 = 30_000;
/// A file of 100000 bytes, more than the pipes of a chain hold.
const FILE: &str = "/pattern.bin";
/// What `piper stream` sends.
const LONG: u64 = 100_000_000;
/// It has longer, as it may run on an emulated CPU.
const LONG_MS: u64 = 240_000;
/// A process whose threads sleep at pipes must have ended this soon.
const END_MS: u64 = 10_000;
const ENDINGS: [&[u8]; 4] = [b"exit", b"fault", b"exec", b"kill"];
/// What a pipe holds.
const CAPACITY: u64 = 16 << 10;
const PIECE: usize = 4096;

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
        let status = run(cpu, &[mode]);
        r.check(row, status.is_ok(), format_args!("{what}: {status:?}"));
    }
    let spread = run(cpu, &[b"fork"]);
    FORK_CPU.store(cpu, Ordering::Relaxed);
    let one = run(cpu, &[b"fork"]);
    FORK_CPU.store(usize::MAX, Ordering::Relaxed);
    r.check(
        "pipe-fork",
        spread.is_ok() && one.is_ok(),
        format_args!(
            "1 MiB each way between parent and child with the right checksum, a write of 4096 that waits for room for all of it, and 600 from two children, none mixed; {cpus} CPUs: {spread:?}, all on cpu{cpu}: {one:?}"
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
    stream(r, cpu);
    memory(r, cpu);
    // The other rows need threads.
    if process::thread_limit() > 1 {
        close(r, cpu);
        end(r, cpu);
    }
    leak(r, cpu);
}

/// As [`nothing_left`], and no pipe.
pub(super) fn no_pipe_left(before: usize) -> Result<(), String> {
    nothing_left(before)?;
    match crate::pipe::pipes() {
        0 => Ok(()),
        pipes => Err(format!("{pipes} pipes left")),
    }
}

fn start(cpu: usize, args: &[&[u8]]) -> Result<Pid, String> {
    let mut argv: Vec<&[u8]> = alloc::vec![b"/bin/piper"];
    argv.extend_from_slice(args);
    spawn_disk(cpu, &argv).map_err(|e| format!("{e}"))
}

/// Runs `piper ARGS`, which must exit with 0 in time and leave nothing.
fn run(cpu: usize, args: &[&[u8]]) -> Result<(), String> {
    run_within(cpu, args, LIMIT_MS)
}

fn run_within(cpu: usize, args: &[&[u8]], limit_ms: u64) -> Result<(), String> {
    let before = process::list().len();
    match process::wait_reap(start(cpu, args)?, limit_ms) {
        Some(Status::Exited(0)) => no_pipe_left(before),
        Some(Status::Running) => Err(format!("still running after {limit_ms} ms, killed")),
        other => Err(format!("{other:?}")),
    }
}

/// How each program of `command` ended, `None` for one that did not start, and what it wrote.
fn pipeline(command: &str) -> Result<Vec<Option<(Status, u64)>>, String> {
    let mut started = Vec::new();
    if !crate::shell::start_pipeline(0, cred::Credentials::ROOT, command, |_, pid| {
        started.push(pid.ok())
    }) {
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

fn ms_since(from: u64) -> u64 {
    (kcore::timer::counter() - from) * 1000 / kcore::timer::frequency().max(1)
}

fn stream(r: &mut Results, cpu: usize) {
    let from = kcore::timer::counter();
    let outcome = run_within(cpu, &[b"stream"], LONG_MS);
    let ms = ms_since(from).max(1);
    r.check(
        "pipe-stream",
        outcome.is_ok(),
        format_args!(
            "{LONG} bytes from a child to its parent, in calls of many sizes, with the right count and checksum: {ms} ms, {} MB/s with making and checking them: {outcome:?}",
            LONG / 1000 / ms
        ),
    );
}

fn close(r: &mut Results, cpu: usize) {
    // Two threads that share a CPU meet at few points of a call, so once apart.
    let apart = (cpu + 1) % crate::smp::cpus().len().max(1);
    THREAD_CPU.store(apart, Ordering::Relaxed);
    let closes = run(cpu, &[b"close", b"12000"]);
    THREAD_CPU.store(cpu, Ordering::Relaxed);
    let one = run(cpu, &[b"close", b"3000"]);
    THREAD_CPU.store(usize::MAX, Ordering::Relaxed);
    let many = run(cpu, &[b"many", b"200000"]);
    r.check(
        "pipe-close",
        closes.is_ok() && one.is_ok() && many.is_ok(),
        format_args!(
            "12000 times an end, or the descriptor in use, closed at a moment of the other thread's call that varies, from cpu{apart}: {closes:?}, 3000 times from its own cpu{cpu}: {one:?}; 600000 numbers from 3 threads to 3, each once, until the last end closes: {many:?}"
        ),
    );
}

/// Starts `piper ARGS` and waits until it has written more than `filled` bytes: what it puts into
/// its pipes, and then a line.
fn start_ready(cpu: usize, args: &[&[u8]], filled: u64) -> Result<Pid, String> {
    let pid = start(cpu, args)?;
    if !wait_until(LIMIT_MS, || process::bytes_written(pid) > filled) {
        process::wait_reap(pid, 0);
        return Err(String::from("never ready"));
    }
    Ok(pid)
}

/// The processes that are not in `known`.
pub(super) fn others(known: &[Pid]) -> Vec<Pid> {
    let all = process::list().into_iter().map(|(pid, ..)| pid);
    all.filter(|pid| !known.contains(pid)).collect()
}

pub(super) fn known() -> Vec<Pid> {
    others(&[])
}

/// One `piper end HOW`: how long it took to end, in milliseconds.
fn end_all(cpu: usize, how: &[u8]) -> Result<u64, String> {
    let before = process::list().len();
    let pid = start_ready(cpu, &[b"end", how], CAPACITY)?;
    let from = kcore::timer::counter();
    if how == b"kill" {
        process::kill(pid);
    }
    let status = process::wait_reap(pid, END_MS);
    let ms = ms_since(from);
    let right = match status {
        Some(Status::Exited(5)) => how == b"exit",
        Some(Status::Exited(9)) => how == b"exec",
        Some(Status::Killed { class, .. }) if class == EC_DABT_LOWER => how == b"fault",
        status => how == b"kill" && killed(status),
    };
    if !right {
        return Err(format!("alone, {}: {status:?}", how.escape_ascii()));
    }
    no_pipe_left(before)?;
    Ok(ms)
}

/// One `piper shared HOW`: how long until its child had ended and all that depends on it was seen.
fn end_child(cpu: usize, how: &[u8]) -> Result<u64, String> {
    let mut known = known();
    let before = known.len();
    let pid = start_ready(cpu, &[b"shared", how], 2 * CAPACITY)?;
    known.push(pid);
    let from = kcore::timer::counter();
    if how == b"kill" {
        others(&known).into_iter().for_each(|child| {
            process::kill(child);
        });
    }
    let status = process::wait_reap(pid, END_MS);
    let ms = ms_since(from);
    if status != Some(Status::Exited(0)) {
        others(&known[..before]).into_iter().for_each(|child| {
            process::kill(child);
        });
        return Err(format!("a child, {}: {status:?}", how.escape_ascii()));
    }
    no_pipe_left(before)?;
    Ok(ms)
}

/// Kills the writer or the reader of a stream after `ms`.
fn kill_in_stream(cpu: usize, writer: bool, ms: u64) -> Result<(), String> {
    let mut known = known();
    let before = known.len();
    let pid = start_ready(cpu, &[b"pair"], 0)?;
    known.push(pid);
    sched::sleep_ms(ms);
    // The writer was made first.
    let mut children = others(&known);
    children.sort_unstable();
    let victim = if writer {
        children.first()
    } else {
        children.last()
    };
    let killed = children.len() == 2 && victim.is_some_and(|&pid| process::kill(pid));
    let status = process::wait_reap(pid, END_MS);
    if !killed || status != Some(Status::Exited(0)) {
        for child in children {
            process::kill(child);
        }
        return Err(format!(
            "stream, writer {writer}, after {ms} ms: killed {killed}, {status:?}"
        ));
    }
    no_pipe_left(before)
}

fn endings(cpu: usize, kills: u64) -> Result<(u64, u64), String> {
    let mut longest = (0, 0);
    for how in ENDINGS {
        longest.0 = longest.0.max(end_all(cpu, how)?);
        longest.1 = longest.1.max(end_child(cpu, how)?);
    }
    for i in 0..kills {
        kill_in_stream(cpu, i % 2 == 0, i % 7)?;
    }
    Ok(longest)
}

fn end(r: &mut Results, cpu: usize) {
    const KILLS: u64 = 20;
    let outcome = endings(cpu, KILLS);
    r.check(
        "pipe-end",
        outcome.is_ok(),
        format_args!(
            "exit, fault, exec and kill while threads sleep at an empty and a full pipe, their own or shared: the other side gets the end of the data or EPIPE, sleepers at a copy go on; {KILLS} kills in a stream; longest ms (alone, child) {outcome:?}"
        ),
    );
}

/// [`crate::pipe::new`] with each of its heap allocations refused, then with 0 to 3 frames free.
/// How many allocations there are.
fn refused_new() -> Result<u64, String> {
    let before = resources()?;
    kcore::mm::inject_arm(u64::MAX);
    let ends = crate::pipe::new();
    let (allocations, _) = kcore::mm::inject_disarm();
    if ends.is_none() || crate::pipe::pipes() != 1 || allocations == 0 {
        return Err(format!("no pipe, with {allocations} allocations"));
    }
    drop(ends);
    for nth in 1..=allocations {
        kcore::mm::inject_arm(nth);
        let refused = crate::pipe::new().is_none();
        let (_, fired) = kcore::mm::inject_disarm();
        // The call fails before it looks at the address or the process, which has none here.
        kcore::mm::inject_arm(nth);
        let errno = crate::files::pipe(0);
        let (_, again) = kcore::mm::inject_disarm();
        let pipes = crate::pipe::pipes();
        if (refused, fired, again, errno, pipes) != (true, true, true, sys::ENOMEM, 0) {
            return Err(format!(
                "allocation {nth}: refused {refused}, fired {fired} {again}, errno {errno}, {pipes} pipes"
            ));
        }
    }
    for frames in 0..4 {
        let held = hog(frames);
        let refused = crate::pipe::new().is_none();
        drop(held);
        if !refused || crate::pipe::pipes() != 0 {
            return Err(format!("a pipe of {frames} frames"));
        }
    }
    // The last part of the heap is not for pipes, or a program could take it all with them.
    let mut held: Vec<Vec<u8>> = Vec::with_capacity(1024);
    while !crate::memory::heap_is_low() {
        let mut piece = Vec::new();
        if held.len() == held.capacity() || piece.try_reserve_exact(8 << 10).is_err() {
            return Err(String::from("the heap does not get low"));
        }
        held.push(piece);
    }
    let refused = crate::pipe::new().is_none();
    let errno = crate::files::pipe(0);
    drop(held);
    if !refused || errno != sys::ENOMEM {
        return Err(format!(
            "below the heap's reserve: refused {refused}, {errno}"
        ));
    }
    let after = resources()?;
    if before != after {
        return Err(format!(
            "(heap, frames, ASIDs) free {before:?} -> {after:?}"
        ));
    }
    Ok(allocations)
}

/// The same for a program: `ENOMEM` and no descriptor, and a pipe once there is memory.
fn refused_call(cpu: usize) -> Result<(), String> {
    let before = process::list().len();
    let pid = start_ready(cpu, &[b"refused"], 0)?;
    let held = hog(3);
    let first = process::bytes_written(pid);
    let refused = wait_until(LIMIT_MS, || process::bytes_written(pid) > first);
    drop(held);
    match process::wait_reap(pid, LIMIT_MS) {
        Some(Status::Exited(0)) if refused => no_pipe_left(before),
        other => Err(format!("a program, refused {refused}: {other:?}")),
    }
}

type Ends = (TryArc<ReadEnd>, TryArc<WriteEnd>);

/// The pipe of [`sleeper`] and [`other_side`], each of which takes its end.
static READER: IrqCell<Option<TryArc<ReadEnd>>> = IrqCell::new(None);
static WRITER: IrqCell<Option<TryArc<WriteEnd>>> = IrqCell::new(None);
/// Whether the sleeper was refused its place, and which of the two saw what it should.
static REFUSED: AtomicBool = AtomicBool::new(false);
static RIGHT: AtomicUsize = AtomicUsize::new(0);

/// A kernel thread has no program to read and write for, so these two have an address space with
/// a page for each.
const SLEEPERS_PAGE: u64 = USER_BASE;
const OTHERS_PAGE: u64 = USER_BASE + PIECE as u64;

fn write_page(end: &WriteEnd, page: u64, value: u8) -> bool {
    kcore::user::copy_to_user(page, &[value; PIECE]).is_ok()
        && end.write(page, PIECE as u64) == Ok(PIECE as u64)
}

/// Reads one piece of `value`s.
fn read_page(end: &ReadEnd, page: u64, value: u8) -> bool {
    let mut got = [0; PIECE];
    let read = end.read(page, PIECE as u64);
    kcore::user::copy_from_user(&mut got, page).is_ok()
        && read == Ok(PIECE as u64)
        && got == [value; PIECE]
}

/// `f` with the second allocation refused: the first is the buffer of the call, the second the
/// place on the list, if the call has to sleep.
fn without_a_place(f: impl FnOnce() -> bool) -> bool {
    kcore::mm::inject_arm(2);
    let right = f();
    let (_, fired) = kcore::mm::inject_disarm();
    REFUSED.store(fired, Ordering::Relaxed);
    right
}

/// Sleeps in a read of the empty pipe (`writes` is 0) or in a write to the full one.
fn sleeper(writes: usize) {
    let right = if writes == 0 {
        let end = READER.with(Option::take);
        end.is_some_and(|end| without_a_place(|| read_page(&end, SLEEPERS_PAGE, 1)))
    } else {
        let end = WRITER.with(Option::take);
        end.is_some_and(|end| {
            (1..5).all(|value| write_page(&end, SLEEPERS_PAGE, value))
                && without_a_place(|| write_page(&end, SLEEPERS_PAGE, 5))
        })
    };
    RIGHT.fetch_add(right.into(), Ordering::Release);
}

/// Gives the sleeper time to sleep, then what it waits for.
fn other_side(writes: usize) {
    sched::sleep_ms(5);
    let right = if writes == 0 {
        let end = WRITER.with(Option::take);
        end.is_some_and(|end| write_page(&end, OTHERS_PAGE, 1))
    } else {
        let end = READER.with(Option::take);
        end.is_some_and(|end| (1..6).all(|value| read_page(&end, OTHERS_PAGE, value)))
    };
    RIGHT.fetch_add(right.into(), Ordering::Release);
}

/// A sleeper that is refused its place on the list looks again by itself and goes on.
fn refused_place(cpu: usize, writes: usize) -> Result<(), String> {
    // The refusal is missed if the other side is faster than the sleeper, which is rare.
    for _ in 0..100 {
        let threads = sched::threads().len();
        let (reader, writer): Ends = crate::pipe::new().ok_or("no pipe")?;
        READER.with(|end| *end = Some(reader));
        WRITER.with(|end| *end = Some(writer));
        REFUSED.store(false, Ordering::Relaxed);
        RIGHT.store(0, Ordering::Relaxed);
        let aspace = AddressSpace::new().ok_or("no address space")?;
        aspace
            .map_zeroed(USER_BASE, 2, Attributes::USER_DATA)
            .map_err(|e| format!("{e:?}"))?;
        // The sleeper comes first on its CPU, so that nobody else takes the refusal.
        for (priority, f) in [
            (sched::PRIO_HIGH, sleeper as fn(usize)),
            (sched::PRIO_NORMAL, other_side),
        ] {
            sched::spawn_with(cpu, priority, "pipe", f, writes, Some(aspace.clone()))
                .ok_or("no thread")?;
        }
        if !wait_until(END_MS, || sched::threads().len() == threads) {
            return Err(format!(
                "writes {writes}: still asleep after {END_MS} ms, refused"
            ));
        }
        let right = RIGHT.load(Ordering::Acquire);
        if right != 2 || crate::pipe::pipes() != 0 {
            let pipes = crate::pipe::pipes();
            return Err(format!(
                "writes {writes}: {right} of 2 right, {pipes} pipes"
            ));
        }
        if REFUSED.load(Ordering::Relaxed) {
            return Ok(());
        }
    }
    Err(format!("writes {writes}: never refused"))
}

fn without_memory(cpu: usize) -> Result<u64, String> {
    let allocations = refused_new()?;
    refused_call(cpu)?;
    refused_place(cpu, 0)?;
    refused_place(cpu, 1)?;
    Ok(allocations)
}

fn memory(r: &mut Results, cpu: usize) {
    let outcome = without_memory(cpu);
    r.check(
        "pipe-memory",
        outcome.is_ok(),
        format_args!(
            "each allocation of a new pipe refused, or its frames: ENOMEM, nothing left, and a pipe once there is memory; a reader and a writer refused their place on the list go on; allocations {outcome:?}"
        ),
    );
}

/// Heap bytes, frames, ASIDs, processes and threads are compared; files and pipes must be none.
fn leak(r: &mut Results, cpu: usize) {
    let outcome = no_thread_lost(|| {
        for _ in 0..3 {
            for mode in [&b"basic"[..], b"dup", b"fork", b"spawn"] {
                run(cpu, &[mode])?;
            }
            chain()?;
            broken_chain()?;
        }
        without_memory(cpu)?;
        if process::thread_limit() > 1 {
            run(cpu, &[b"close", b"600"])?;
            run(cpu, &[b"many", b"10000"])?;
            endings(cpu, 6)?;
        }
        Ok(())
    });
    let ended = wait_until(1000, || crate::pipe::pipes() == 0);
    r.check(
        "pipe-leak",
        outcome.is_ok() && ended,
        format_args!(
            "3 rounds of the short ones, and all refusals and endings, leave no pipe, file, frame, heap byte, ASID, process or thread; ms {outcome:?}"
        ),
    );
}
