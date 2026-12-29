//! The `map` and `unmap` calls (user/progs/src/bin/mapper.rs). The rows about loss count heap
//! bytes, frames, ASIDs and process entries.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::exec::resources;
use super::{EC_DABT_LOWER, exited, free, run_disk, spawn_disk};
use crate::process::{self, Status};
use crate::selftest::{Results, wait_until};

/// Frames of the 32 MiB that `mapper hold` maps, and what its ended thread may still hold when
/// `wait` returns (its kernel stack).
const HELD_FRAMES: usize = 8192;
const SLACK_FRAMES: usize = 64;
/// Frames left free for `mapper oom`, whose 16 MiB mapping is 4096: it runs out part way.
const OOM_FRAMES: usize = 2048;

/// Tells `mapper` whether it may have threads, which it needs for some accesses from EL0.
fn threads() -> &'static [u8] {
    if process::thread_limit() == 1 {
        b"single"
    } else {
        b"threads"
    }
}

pub(super) fn rows(r: &mut Results, cpu: usize) {
    for (row, mode, what) in [
        (
            "map-basic",
            &b"basic"[..],
            "zeroed, usable, unmapped pages between; 32 MiB and not a page more",
        ),
        (
            "map-errors",
            b"errors",
            "huge, overflowing, unaligned, image, stack and unmapped ranges refused with nothing changed; fb_map near the window refused",
        ),
        (
            "map-partial",
            b"partial",
            "parts of a mapping unmapped, the rest kept; a range over a hole refused",
        ),
        (
            "map-fork",
            b"fork",
            "the child has copies; both write, map and unmap without seeing the other's",
        ),
        (
            "map-exec",
            b"exec",
            "the new program has none of the mappings and all of the limit",
        ),
    ] {
        let before = process::list().len();
        let status = run_disk(cpu, &[b"/bin/mapper", mode, threads()]);
        let left = process::list().len();
        r.check(
            row,
            exited(&status, 0) && left == before,
            format_args!("{what}: {status:?}; processes {before} -> {left}"),
        );
    }
    faults(r, cpu);
    leak(r, cpu);
    oom(r, cpu);
    freed_at_wait(r, cpu);
    framebuffer(r, cpu);
}

fn faults(r: &mut Results, cpu: usize) {
    let before = process::list().len();
    let status = run_disk(cpu, &[b"/bin/mapper", b"faults", threads()]);
    let left = process::list().len();
    r.check(
        "map-faults",
        matches!(
            status,
            Ok(Some(Status::Killed {
                class: EC_DABT_LOWER,
                ..
            }))
        ) && left == before
            && crate::fs::open_files() == 0,
        format_args!(
            "stores below and above a mapping, loads and stores of pages unmapped under a running thread, and across into unmapped ones kill, the kernel's copies give EFAULT; then the program's own: {status:?}; processes {before} -> {left}"
        ),
    );
}

/// Runs `mapper ARGS` and expects it to exit with 0.
fn run_mapper(cpu: usize, args: &[&[u8]]) -> Result<(), String> {
    let mut argv: Vec<&[u8]> = alloc::vec![b"/bin/mapper"];
    argv.extend_from_slice(args);
    let pid = spawn_disk(cpu, &argv).map_err(|e| format!("{e}"))?;
    match process::wait_reap(pid, 90_000) {
        Some(Status::Exited(0)) => Ok(()),
        other => Err(format!("{other:?}")),
    }
}

/// Runs `round` once to warm up and once more, which must lose nothing.
fn lossless(mut round: impl FnMut() -> Result<(), String>) -> Result<(), String> {
    round()?;
    let before = resources()?;
    round()?;
    let after = resources()?;
    if before != after {
        return Err(format!(
            "(heap, frames, ASIDs) free {before:?} -> {after:?}"
        ));
    }
    Ok(())
}

fn leak(r: &mut Results, cpu: usize) {
    let outcome = lossless(|| run_mapper(cpu, &[b"churn", b"1000"]));
    r.check(
        "map-churn",
        outcome.is_ok(),
        format_args!(
            "1000 rounds of map, unmap in up to three parts and now and then fork, twice: no heap, frames or ASIDs lost: {outcome:?}"
        ),
    );
}

/// A mapping that runs out of memory part way is taken out again.
fn oom(r: &mut Results, cpu: usize) {
    let outcome = lossless(|| {
        let pid = spawn_disk(cpu, &[b"/bin/mapper", b"oom"]).map_err(|e| format!("{e}"))?;
        if !wait_until(10_000, || process::bytes_written(pid) > 0) {
            return Err(format!("not ready: {:?}", process::status(pid)));
        }
        let mut held = Vec::new();
        let mut chunk = 256;
        loop {
            // Read once: other CPUs may free frames meanwhile.
            let want = chunk.min(kcore::mm::frame_stats().0.saturating_sub(OOM_FRAMES));
            if want == 0 {
                break;
            }
            match kcore::mm::alloc_frames(want, 1) {
                Some(frames) => held.push(frames),
                None => chunk = want / 2,
            }
        }
        let status = process::wait_reap(pid, 30_000);
        drop(held);
        match status {
            Some(Status::Exited(0)) => Ok(()),
            other => Err(format!("{other:?}")),
        }
    });
    r.check(
        "map-oom",
        outcome.is_ok(),
        format_args!(
            "map with too little memory gives ENOMEM, twice, with the program's memory intact and nothing lost: {outcome:?}"
        ),
    );
}

/// The memory of a process is free when `wait` returns, however it ended.
fn freed_at_wait(r: &mut Results, cpu: usize) {
    let outcome = (|| {
        let mut lost = [0; 2];
        for (lost, kill) in lost.iter_mut().zip([false, true]) {
            let before = free()?.1 as usize;
            let mode: &[u8] = if kill { b"sleep" } else { b"exit" };
            let pid =
                spawn_disk(cpu, &[b"/bin/mapper", b"hold", mode]).map_err(|e| format!("{e}"))?;
            if kill {
                if !wait_until(30_000, || process::bytes_written(pid) > 0) {
                    return Err(format!("not holding: {:?}", process::status(pid)));
                }
                let held = before.saturating_sub(kcore::mm::frame_stats().0);
                process::kill(pid);
                if held < HELD_FRAMES {
                    return Err(format!("only {held} frames held"));
                }
            }
            let status = process::wait(pid, 30_000);
            *lost = before.saturating_sub(kcore::mm::frame_stats().0);
            process::reap(pid);
            if status == Some(Status::Running) {
                return Err(String::from("still running"));
            }
        }
        Ok(lost)
    })();
    r.check(
        "map-freed-at-wait",
        matches!(outcome, Ok(lost) if lost.iter().all(|&l| l <= SLACK_FRAMES)),
        format_args!(
            "frames of {HELD_FRAMES} mapped still taken as wait returns, after an exit and a kill (at most {SLACK_FRAMES}): {outcome:?}"
        ),
    );
}

/// The display can be claimed and removed as soon as `wait` returns its owner.
fn framebuffer(r: &mut Results, cpu: usize) {
    let paths = crate::displays::paths();
    let Some(path) = paths.first() else {
        r.skip("map-framebuffer", "no display");
        return;
    };
    let claims = run_mapper(cpu, &[b"fb-wait", b"50"]);
    let removal = (|| {
        for kill in [false, true] {
            let mode: &[u8] = if kill { b"sleep" } else { b"exit" };
            let pid =
                spawn_disk(cpu, &[b"/bin/mapper", b"fb-hold", mode]).map_err(|e| format!("{e}"))?;
            if kill {
                if !wait_until(10_000, || process::bytes_written(pid) > 0)
                    || process::framebuffer_owner() != Some(pid)
                {
                    return Err(format!("not holding: {:?}", process::status(pid)));
                }
                let refused = crate::devices::unbind(path);
                process::kill(pid);
                if refused.is_ok() {
                    return Err(String::from("removed while mapped"));
                }
            }
            let status = process::wait(pid, 10_000);
            let owner = process::framebuffer_owner();
            let removed = crate::devices::unbind(path);
            let bound = removed.is_ok().then(|| crate::devices::bind(path));
            process::reap(pid);
            if owner.is_some() || removed.is_err() || !matches!(bound, Some(Ok(_))) {
                return Err(format!(
                    "{status:?}: owner {owner:?}, unbind {removed:?}, bind {bound:?}"
                ));
            }
        }
        Ok(())
    })();
    r.check(
        "map-framebuffer",
        claims.is_ok() && removal.is_ok() && process::framebuffer_owner().is_none(),
        format_args!(
            "50 owners ending by exit or fault each followed at once by another, then exec: {claims:?}; removable as soon as wait returns, after exit and kill: {removal:?}"
        ),
    );
}
