//! Filesystem tests: `fstest` on the command line, with `root=` naming a copy of
//! crates/fs/ext2/tests/images/ext2-1k.img. Apart from the self-test, which writes to every
//! disk, these need an ext2 disk and write nothing. Output lines `TEST fs-<name>: PASS|FAIL`.

use alloc::format;
use alloc::string::String;

use crate::process::{self, Pid, Status, sys};
use crate::sched;
use crate::selftest::{Results, stacks_released, wait_until};

// Modes of user/init (keep in sync with user/init/src/main.rs).
const FS_READ: u64 = 20;
const FS_ERRORS: u64 = 21;
const FS_LEAVE_OPEN: u64 = 22;
const FS_CHECKSUM: u64 = 23;
const FS_UNBIND: u64 = 24;

const EC_DABT_LOWER: u8 = 0x24;

/// Rounds measured; each ends one process by exit, one by a fault and one by a kill.
const ROUNDS: usize = 4;

fn spawn(name: &'static str, cpu: usize, mode: u64, aux: u64) -> Option<Pid> {
    process::spawn(name, process::INIT_ELF, cpu, mode, aux).ok()
}

fn run_user(name: &'static str, cpu: usize, mode: u64, aux: u64) -> Option<Status> {
    spawn(name, cpu, mode, aux).and_then(|p| process::wait(p, 30_000))
}

pub fn run() -> bool {
    let mut r = Results::default();
    if !sched::is_running() {
        r.check("fs", false, format_args!("scheduler not running"));
        return false;
    }
    let cpus = crate::smp::cpus().len().max(1);
    let other = usize::from(cpus > 1);
    let third = if cpus > 2 { 2 } else { 0 };

    let s = run_user("fs-read", other, FS_READ, 0);
    r.check(
        "fs-read",
        s == Some(Status::Exited(0)),
        format_args!("contents, offsets, fstat and a listing of 82 entries: {s:?}"),
    );
    let s = run_user("fs-errors", other, FS_ERRORS, 0);
    r.check(
        "fs-errors",
        s == Some(Status::Exited(0)),
        format_args!("refused calls give their errno and move nothing: {s:?}"),
    );
    concurrent(&mut r, other, third);
    close_on_exit(&mut r, other);
    unbind(&mut r, other); // last: the mount is dead afterwards
    kprintln!("fstest: {}/{} passed", r.passed, r.total);
    r.passed == r.total
}

fn concurrent(r: &mut Results, first: usize, second: usize) {
    let a = spawn("fs-sum-a", first, FS_CHECKSUM, 0);
    let b = spawn("fs-sum-b", second, FS_CHECKSUM, 0);
    let both = [a, b]
        .iter()
        .all(|p| p.and_then(process::status) == Some(Status::Running));
    let sa = a.and_then(|p| process::wait(p, 30_000));
    let sb = b.and_then(|p| process::wait(p, 30_000));
    r.check(
        "fs-concurrent",
        sa == Some(Status::Exited(0)) && sb == Some(Status::Exited(0)),
        format_args!(
            "4 checksums of one file each on cpu{first} and cpu{second}, both running at once {both}: {sa:?} / {sb:?}"
        ),
    );
}

/// One process of each ending, all with three files open. Returns what went wrong.
fn end_three(cpu: usize) -> Result<(), String> {
    let exit = run_user("fs-exit", cpu, FS_LEAVE_OPEN, 0);
    if exit != Some(Status::Exited(0)) {
        return Err(format!("exit: {exit:?}"));
    }
    let fault = run_user("fs-fault", cpu, FS_LEAVE_OPEN, 1);
    if !matches!(
        fault,
        Some(Status::Killed {
            class: EC_DABT_LOWER,
            ..
        })
    ) {
        return Err(format!("fault: {fault:?}"));
    }
    let spinner = spawn("fs-kill", cpu, FS_LEAVE_OPEN, 2).ok_or("kill: no process")?;
    // Its line on the console says the files are open.
    if !wait_until(5000, || process::bytes_written(spinner) > 0) {
        return Err(format!("kill: not ready, {:?}", process::status(spinner)));
    }
    let held = crate::fs::open_files();
    if held != 3 {
        return Err(format!("kill: {held} files open before it"));
    }
    process::kill(spinner);
    let killed = process::wait(spinner, 5000);
    if !matches!(
        killed,
        Some(Status::Killed {
            reason: "killed",
            ..
        })
    ) {
        return Err(format!("kill: {killed:?}"));
    }
    Ok(())
}

/// Free heap bytes and frames, once the last process is really gone.
fn free() -> Result<(i64, i64), String> {
    // A thread's stack and address space go a little after its process has ended.
    if !stacks_released() {
        return Err(String::from("kernel stacks not released"));
    }
    sched::sleep_ms(50);
    Ok((
        kcore::mm::heap_stats().0 as i64,
        kcore::mm::frame_stats().0 as i64,
    ))
}

/// Ended processes and their threads keep a table entry (until plan step P2.2). The entries are
/// stored in bulk: the process table (a B-tree) allocates a node every few processes, the
/// scheduler's table (a vector) doubles now and then, and most rounds allocate neither. So the
/// cost of the tables is zero in at least one of the rounds, while anything a process leaked
/// would be lost in every round: the smallest loss of a round must be exactly 0 bytes. Frames
/// are compared over all rounds.
fn close_on_exit(r: &mut Results, cpu: usize) {
    let outcome = (|| {
        end_three(cpu)?; // warm-up
        let (mut heap, frames) = free()?;
        let mut lost = [0i64; ROUNDS];
        for round in &mut lost {
            end_three(cpu)?;
            let now = free()?.0;
            *round = heap - now;
            heap = now;
        }
        Ok::<_, String>((lost, frames - free()?.1))
    })();
    let left = crate::fs::open_files();
    match outcome {
        Ok((lost, frames)) => r.check(
            "fs-close-on-exit",
            lost.iter().min() == Some(&0) && frames == 0 && left == 0,
            format_args!(
                "{ROUNDS} rounds of 3 processes with 3 files open, ending by exit, fault and kill: heap bytes lost per round {lost:?} (table entries), frames lost {frames}, files left open {left}"
            ),
        ),
        Err(why) => r.check("fs-close-on-exit", false, format_args!("{why}")),
    }
}

fn read_start(file: &crate::fs::File) -> Result<usize, vfs::Error> {
    let mut buf = [0u8; 64];
    let mut open = file.lock()?;
    open.seek(vfs::Whence::Start, 0)?;
    open.read(&mut buf)
}

fn unbind(r: &mut Results, cpu: usize) {
    let file = match crate::fs::open(b"/pattern.bin") {
        Ok(file) => file,
        Err(e) => {
            r.check("fs-unbind", false, format_args!("open: {e}"));
            return;
        }
    };
    let before = read_start(&file);
    let user = spawn("fs-unbind", cpu, FS_UNBIND, 0);
    let ready = user.is_some_and(|p| wait_until(5000, || process::bytes_written(p) > 0));
    let unbound = crate::block::unbind();
    let gone = read_start(&file);
    let open_gone = crate::fs::open(b"/pattern.bin").err();
    let status = user.and_then(|p| process::wait(p, 10_000));
    let rebound = crate::block::rebind();
    let old = read_start(&file);
    let again = crate::fs::open(b"/pattern.bin").err();
    drop(file);
    r.check(
        "fs-unbind",
        before == Ok(64)
            && ready
            && unbound.is_ok()
            && gone == Err(vfs::Error::Io)
            && open_gone == Some(vfs::Error::Io)
            && status == Some(Status::Exited(0))
            && rebound.is_ok()
            && old == Err(vfs::Error::Io)
            && again == Some(vfs::Error::Io)
            && crate::fs::open_files() == 0,
        format_args!(
            "read {before:?}; unbind {unbound:?}: read {gone:?}, open {open_gone:?}, user process (EIO is {}) {status:?}; rebind {rebound:?}: old mount still read {old:?}, open {again:?}",
            sys::EIO
        ),
    );
}
