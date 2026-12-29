//! The `exec` call (user/progs/src/bin/{execer,chain,dirty,fresh,touch}.rs). The rows about
//! loss count heap bytes, frames and ASIDs.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use kcore::mm::AddressSpace;

use super::{LEFT_FRAMES, ROUNDS, exited, free, pid_of, run_disk, spawn_disk};
use crate::process::{self, Status};
use crate::sched;
use crate::selftest::{Results, stacks_released, wait_until};

/// Where user programs have the framebuffer mapped (`ulib::fb::BASE`).
const FB_BASE: u64 = 0x80_2000_0000;

/// Execs of one process of `exec-chain`.
const CHAIN: &[u8] = b"1000";

pub(super) fn rows(r: &mut Results, cpu: usize, other: usize) {
    basic(r, cpu);
    state(r, cpu);
    files(r, cpu);
    errors(r, cpu);
    chain(r, cpu);
    busy(r, cpu);
    kill(r, cpu);
    others(r, cpu, other);
    framebuffer(r, cpu);
}

fn basic(r: &mut Results, cpu: usize) {
    let before = process::list().len();
    let parent = spawn_disk(cpu, &[b"/bin/execer", b"basic"]);
    // The child keeps its entry, with its new name, until the parent waits for it.
    let named = parent.is_ok() && wait_until(5000, || pid_of("args").is_some());
    let status = parent.map(|p| process::wait_reap(p, 30_000));
    let left = process::list().len();
    r.check(
        "exec-basic",
        named && exited(&status, 0) && left == before,
        format_args!(
            "a child execs /bin/args with 64 arguments: listed as args {named}; parent, having waited for the same pid and status 0, {status:?}"
        ),
    );
}

fn state(r: &mut Results, cpu: usize) {
    let status = run_disk(cpu, &[b"/bin/dirty"]);
    r.check(
        "exec-state",
        exited(&status, 0),
        format_args!(
            "x2..x30, q0..q31, FPSR, FPCR, NZCV, TPIDR_EL0, bss and stack zero in the new program: {status:?}"
        ),
    );
}

fn files(r: &mut Results, cpu: usize) {
    let status = run_disk(cpu, &[b"/bin/execer", b"files"]);
    let left = crate::fs::open_files();
    r.check(
        "exec-files",
        exited(&status, 0) && left == 0,
        format_args!(
            "a file read partly before exec goes on at its offset: {status:?}; files left open {left}"
        ),
    );
}

/// Every address space there is room for.
fn spaces() -> Vec<alloc::sync::Arc<AddressSpace>> {
    core::iter::from_fn(AddressSpace::new).collect()
}

fn errors(r: &mut Results, cpu: usize) {
    let errors = run_disk(cpu, &[b"/bin/execer", b"errors"]);

    // EAGAIN: the kernel holds every ASID but the one the calling program gets.
    let released = stacks_released();
    let mut held = spaces();
    let count = held.len();
    held.pop();
    let again = run_disk(cpu, &[b"/bin/execer", b"errors-eagain"]);
    drop(held);

    // ENOMEM: a load that runs out half way, which must give back what it took.
    let before = free();
    let mut hog = Vec::new();
    let mut chunk = 256;
    while chunk > 0 && kcore::mm::frame_stats().0 > LEFT_FRAMES {
        match kcore::mm::alloc_frames(chunk, 1) {
            Some(frames) => hog.push(frames),
            None => chunk /= 2,
        }
    }
    let no_memory = run_disk(cpu, &[b"/bin/execer", b"errors-enomem"]);
    drop(hog);
    let after = free();
    let lost = before
        .as_ref()
        .ok()
        .zip(after.as_ref().ok())
        .map(|(b, a)| b.1 - a.1);
    let displays = crate::displays::count();
    r.check(
        "exec-errors",
        exited(&errors, 0)
            && released
            && count > 200
            && exited(&again, 0)
            && exited(&no_memory, 0)
            && lost == Some(0)
            && crate::fs::open_files() == 0,
        format_args!(
            "every errno, with memory, an open file and {displays} framebuffer(s) intact after each {errors:?}; EAGAIN with {count} address spaces held {again:?}; ENOMEM {no_memory:?}, frames lost {lost:?}"
        ),
    );
}

/// Heap bytes and frames free, and ASIDs free, once the last process is gone.
pub(super) fn resources() -> Result<(i64, i64, usize), String> {
    let (heap, frames) = free()?;
    let asids = spaces().len();
    Ok((heap, frames, asids))
}

/// Runs `round` once to warm up, then [`ROUNDS`] times, and fails if heap bytes are lost in any
/// round, or frames or ASIDs over all of them.
fn no_loss(mut round: impl FnMut() -> Result<(), String>) -> Result<(), String> {
    round()?;
    let (mut heap, frames, asids) = resources()?;
    let mut lost = [0i64; ROUNDS];
    for l in &mut lost {
        round()?;
        let now = resources()?.0;
        *l = heap - now;
        heap = now;
    }
    let (_, frames_after, asids_after) = resources()?;
    if lost != [0; ROUNDS] || frames != frames_after || asids != asids_after {
        return Err(format!(
            "heap bytes lost per round {lost:?}, frames {frames} -> {frames_after}, ASIDs free {asids} -> {asids_after}"
        ));
    }
    Ok(())
}

/// One process that execs [`CHAIN`] times.
fn run_chain(cpu: usize) -> Result<(), String> {
    let pid = spawn_disk(cpu, &[b"/bin/chain", CHAIN, b"0"]).map_err(|e| format!("{e}"))?;
    match process::wait_reap(pid, 60_000) {
        Some(Status::Exited(0)) => Ok(()),
        other => Err(format!("chain: {other:?}")),
    }
}

fn chain(r: &mut Results, cpu: usize) {
    let freq = kcore::timer::frequency().max(1);
    let start = kcore::timer::counter();
    let outcome = no_loss(|| run_chain(cpu));
    let ms = (kcore::timer::counter() - start) * 1000 / freq;
    r.check(
        "exec-chain",
        outcome.is_ok(),
        format_args!(
            "{} rounds of 1000 execs in one process, same pid, no heap, frames or ASIDs lost: {outcome:?}; {ms} ms",
            ROUNDS + 1
        ),
    );
}

/// Busy kernel threads run until this is set.
static STOP: AtomicBool = AtomicBool::new(false);

fn spin(_: usize) {
    while !STOP.load(Ordering::Relaxed) {
        core::hint::spin_loop();
    }
}

/// Loading sleeps for every disk read. In turn with the busy threads, each read would take 8 slices
/// of 20 ms.
fn busy(r: &mut Results, cpu: usize) {
    const BUSY: usize = 8;
    const EXECS: &[u8] = b"5";
    const LIMIT_MS: u64 = 5000;
    STOP.store(false, Ordering::Relaxed);
    let threads = (0..BUSY)
        .filter_map(|_| sched::spawn(cpu, sched::PRIO_NORMAL, "busy", spin, 0))
        .count();
    let start = kcore::timer::counter();
    let status = run_disk(cpu, &[b"/bin/chain", EXECS, b"0"]);
    let ms = (kcore::timer::counter() - start) * 1000 / kcore::timer::frequency().max(1);
    STOP.store(true, Ordering::Relaxed);
    r.check(
        "exec-busy",
        threads == BUSY && exited(&status, 0) && ms < LIMIT_MS,
        format_args!(
            "a program started from disk and 5 execs of it beside {BUSY} busy threads on cpu{cpu}: {ms} ms, at most {LIMIT_MS} expected: {status:?}"
        ),
    );
}

fn kill(r: &mut Results, cpu: usize) {
    let mut kills = 0;
    let outcome = no_loss(|| {
        let pid = spawn_disk(cpu, &[b"/bin/chain", b"1000000000", b"0", b"tick"])
            .map_err(|e| format!("{e}"))?;
        // Two dots: at least 50 execs behind it.
        if !wait_until(10_000, || process::bytes_written(pid) >= 2) {
            return Err(format!("not looping: {:?}", process::status(pid)));
        }
        // A different moment each time.
        kills += 1;
        sched::sleep_ms(kills * 7);
        process::kill(pid);
        match process::wait_reap(pid, 5000) {
            Some(Status::Killed {
                reason: "killed", ..
            }) => Ok(()),
            other => Err(format!("{other:?}")),
        }
    });
    r.check(
        "exec-kill",
        outcome.is_ok(),
        format_args!(
            "a process calling exec in a loop, killed {kills} times at different moments: {outcome:?}"
        ),
    );
}

/// A process on another CPU keeps checking its memory while the chain runs: a stale TLB entry or
/// an ASID reused too early would show there (with real TLBs: `--hvf`).
fn others(r: &mut Results, cpu: usize, other: usize) {
    let outcome = (|| {
        let watcher = spawn_disk(other, &[b"/bin/execer", b"watch"]).map_err(|e| format!("{e}"))?;
        let watching = wait_until(5000, || process::bytes_written(watcher) > 0);
        let before = process::bytes_written(watcher);
        let chain = run_chain(cpu);
        let went_on = process::bytes_written(watcher) > before;
        let status = process::status(watcher);
        process::kill(watcher);
        let end = process::wait_reap(watcher, 5000);
        chain?;
        if !watching
            || !went_on
            || status != Some(Status::Running)
            || !matches!(
                end,
                Some(Status::Killed {
                    reason: "killed",
                    ..
                })
            )
        {
            return Err(format!(
                "watching {watching}, went on {went_on}, then {status:?}, ended {end:?}"
            ));
        }
        Ok(())
    })();
    r.check(
        "exec-threads-of-others",
        outcome.is_ok(),
        format_args!(
            "a process on cpu{other} checking its memory while 1000 execs run on cpu{cpu}: {outcome:?}"
        ),
    );
}

fn framebuffer(r: &mut Results, cpu: usize) {
    if crate::displays::count() == 0 {
        r.skip("exec-framebuffer", "no display");
        return;
    }
    let pid = spawn_disk(cpu, &[b"/bin/execer", b"fb"]);
    // Its first output comes from the program it execs.
    let new = pid.is_ok_and(|p| wait_until(5000, || process::bytes_written(p) > 0));
    let owner = process::framebuffer_owner();
    let claim = run_disk(cpu, &[b"/bin/execer", b"claim"]);
    let alive = pid.is_ok_and(|p| process::status(p) == Some(Status::Running));
    let status = pid.map(|p| process::wait_reap(p, 30_000));
    r.check(
        "exec-framebuffer",
        new && owner.is_none()
            && exited(&claim, 0)
            && alive
            && matches!(
                status,
                Ok(Some(Status::Killed {
                    class: super::EC_DABT_LOWER,
                    far: FB_BASE,
                    ..
                }))
            ),
        format_args!(
            "new program running {new}; owner then {owner:?}; another process claims it {claim:?} while it runs ({alive}); touching the old mapping: {status:?}"
        ),
    );
}
