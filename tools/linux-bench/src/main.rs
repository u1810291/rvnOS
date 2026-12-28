//! Linux side of the comparison: the scenarios of kernel/src/bench.rs and user/init, printing
//! the same `BENCH` lines. Run as /init of a one-CPU guest; exits, which ends the guest
//! (`panic=-1` plus QEMU's `-no-reboot`).
//!
//! `getpid` and `sched_yield` are reached through std (`process::id`, `thread::yield_now`),
//! which call the C library, which makes the system call each time (musl does not cache the
//! pid).

use std::alloc::{Layout, alloc_zeroed};
use std::fs::OpenOptions;
use std::hint::black_box;
use std::io::Read;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, id};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use benchcore::{FOLD_START, blk, fold, iters};

fn report(name: &str, total_ns: u64, iterations: u64, check: u64) {
    let mut line = String::new();
    if benchcore::emit(&mut line, name, total_ns, iterations, check).is_ok() {
        print!("{line}");
    }
}

fn elapsed_ns(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn timed(f: impl FnOnce() -> u64) -> (u64, u64) {
    let start = Instant::now();
    let check = f();
    (elapsed_ns(start), check)
}

/// This program started again as a child (the initramfs holds only `/init`): there is no
/// `/proc`, so `current_exe` would not work.
const SELF: &str = "/init";
/// `O_DIRECT` on arm64 (`arch/arm64/include/uapi/asm/fcntl.h`): requests skip the page cache,
/// as this kernel's driver path has none.
const O_DIRECT: i32 = 0o200000;
const SYS_CLOCK_GETTIME: u64 = 113;
const SYS_MOUNT: u64 = 40;

fn raw_syscall(nr: u64, a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> i64 {
    let ret: i64;
    // SAFETY: a plain Linux system call; the callers pass valid pointers for the call's duration.
    unsafe {
        core::arch::asm!("svc #0", inlateout("x0") a0 as i64 => ret, in("x1") a1, in("x2") a2,
            in("x3") a3, in("x4") a4, in("x8") nr, options(nostack));
    }
    ret
}

/// A 4096-aligned buffer, as `O_DIRECT` needs.
struct Aligned {
    ptr: *mut u8,
    len: usize,
}

impl Aligned {
    fn new(len: usize) -> Self {
        let layout = Layout::from_size_align(len, 4096).expect("layout");
        // SAFETY: non-zero size, valid layout; the block is never freed (the program is short).
        let ptr = unsafe { alloc_zeroed(layout) };
        assert!(!ptr.is_null(), "out of memory");
        Self { ptr, len }
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: `ptr` points to `len` initialised bytes owned by `self`.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

fn read_full(file: &std::fs::File, buf: &mut [u8], offset: u64) -> bool {
    let mut done = 0;
    while done < buf.len() {
        match file.read_at(&mut buf[done..], offset + done as u64) {
            Ok(n) if n > 0 => done += n,
            _ => return false,
        }
    }
    true
}

fn write_full(file: &std::fs::File, buf: &[u8], offset: u64) -> bool {
    let mut done = 0;
    while done < buf.len() {
        match file.write_at(&buf[done..], offset + done as u64) {
            Ok(n) if n > 0 => done += n,
            _ => return false,
        }
    }
    true
}

/// Runs `op(0..n)`, timing each call and summing; also whether every call succeeded.
fn time_ops(n: u64, mut op: impl FnMut(u64) -> bool) -> (u64, bool) {
    let (mut total, mut ok) = (0, true);
    for i in 0..n {
        let start = Instant::now();
        ok &= op(i);
        total += elapsed_ns(start);
    }
    (total, ok)
}

/// The block scenarios of kernel/src/bench.rs, on `/dev/vda` with `O_DIRECT`: the same requests
/// and the same checksums. Linux's path includes a system call and the block layer per request.
fn block_scenarios() -> bool {
    // devtmpfs holds /dev/vda; a kernel that already mounted it just gets a second mount.
    let _ = raw_syscall(
        SYS_MOUNT,
        c"devtmpfs".as_ptr() as u64,
        c"/dev".as_ptr() as u64,
        c"devtmpfs".as_ptr() as u64,
        0,
        0,
    );
    let Ok(file) = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_DIRECT)
        .open("/dev/vda")
    else {
        println!("bench: no disk, block scenarios skipped");
        return true;
    };
    let mut ops = Aligned::new(blk::OP_BYTES * iters::BLK_4K_OPS as usize);
    let mut mib = Aligned::new(blk::MIB_BYTES);
    let sector = blk::SECTOR as u64;

    let (ns, mut ok) = {
        let buf = ops.bytes();
        time_ops(iters::BLK_4K_OPS, |i| {
            let at = i as usize * blk::OP_BYTES;
            read_full(
                &file,
                &mut buf[at..at + blk::OP_BYTES],
                blk::read_sector(i) * sector,
            )
        })
    };
    report(
        "blk_read_4k",
        ns,
        iters::BLK_4K_OPS,
        fold(FOLD_START, ops.bytes()),
    );

    let (mut check, mut total) = (FOLD_START, 0);
    for i in 0..iters::BLK_1M_OPS {
        let start = Instant::now();
        ok &= read_full(&file, mib.bytes(), i * blk::MIB_SECTORS * sector);
        total += elapsed_ns(start);
        check = fold(check, mib.bytes());
    }
    report("blk_read_1m", total, iters::BLK_1M_OPS, check);

    for i in 0..iters::BLK_4K_OPS {
        let at = i as usize * blk::OP_BYTES;
        blk::fill_write_pattern(&mut ops.bytes()[at..at + blk::OP_BYTES], i);
    }
    let (ns, good) = {
        let buf = ops.bytes();
        time_ops(iters::BLK_4K_OPS, |i| {
            let at = i as usize * blk::OP_BYTES;
            write_full(
                &file,
                &buf[at..at + blk::OP_BYTES],
                blk::write_sector(i) * sector,
            )
        })
    };
    ok &= good;
    let start = Instant::now();
    ok &= file.sync_all().is_ok();
    let flush_ns = elapsed_ns(start);
    let back = ops.bytes();
    ok &= read_full(&file, back, blk::WRITE_START * sector);
    report(
        "blk_write_4k",
        ns,
        iters::BLK_4K_OPS,
        fold(FOLD_START, back),
    );
    report("blk_flush", flush_ns, 1, 0);
    ok
}

fn child(mode: &str) -> ! {
    match mode {
        "noop" => std::process::exit(0),
        // Store to address 0: SIGSEGV, the counterpart of this kernel's FAULT_UNMAPPED.
        "fault" => {
            // SAFETY: deliberately faulting; the kernel kills this process.
            unsafe { std::ptr::null_mut::<u8>().write_volatile(1) };
            std::process::exit(3)
        }
        "yield" => {
            // Starts when the parent closes the other end: both children are then there.
            let _ = std::io::stdin().read_to_end(&mut Vec::new());
            yields("yield_switch");
            std::process::exit(0)
        }
        "survivor" => {
            let (ns, check) = timed(|| benchcore::int_hash(iters::ISOLATION_ROUNDS));
            report("isolation", ns, 1, check);
            std::process::exit(0)
        }
        _ => std::process::exit(2),
    }
}

/// The calling thread's context switches so far, voluntary or not.
fn switches() -> u64 {
    const SYS_GETRUSAGE: u64 = 165;
    const RUSAGE_THREAD: u64 = 1;
    // `struct rusage`: two `timeval`s (4 words), then 14 longs, the last two of which are
    // `ru_nvcsw` and `ru_nivcsw`.
    let mut usage = [0_u64; 18];
    raw_syscall(
        SYS_GETRUSAGE,
        RUSAGE_THREAD,
        usage.as_mut_ptr() as u64,
        0,
        0,
        0,
    );
    usage[16] + usage[17]
}

/// One of two tasks yielding in turn on the one CPU. Linux does not promise that each yield
/// switches to the other task, so it also says how often that happened.
fn yields(name: &str) {
    let before = switches();
    let (ns, _) = timed(|| {
        for _ in 0..iters::YIELD {
            thread::yield_now();
        }
        0
    });
    let switched = switches() - before;
    report(name, ns, iters::YIELD, 0);
    println!(
        "bench: {name}: switched away {switched} times in {} yields",
        iters::YIELD
    );
}

/// Two processes yield to each other, as on this kernel.
fn yield_processes() -> bool {
    let Ok((start, hold)) = std::io::pipe() else {
        return false;
    };
    let children: Vec<_> = (0..2)
        .map(|_| {
            let stdin = start.try_clone()?;
            Command::new(SELF).arg("yield").stdin(stdin).spawn()
        })
        .collect();
    drop(hold);
    children.into_iter().fold(true, |ok, child| {
        ok & child.and_then(|mut c| c.wait()).is_ok_and(|s| s.success())
    })
}

/// Process start, fault handling and isolation. Ours is driven from the kernel (no spawn system
/// call); here the program starts itself again and waits, which includes loading the ELF.
fn process_scenarios() -> bool {
    let start = Instant::now();
    let exited = (0..iters::PROC)
        .filter(|_| {
            Command::new(SELF)
                .arg("noop")
                .status()
                .is_ok_and(|s| s.success())
        })
        .count() as u64;
    report("proc_spawn_exit", elapsed_ns(start), iters::PROC, 0);
    let mut ok = exited == iters::PROC;

    const SIGSEGV: i32 = 11;
    let segv = |_: u64| {
        Command::new(SELF)
            .arg("fault")
            .status()
            .is_ok_and(|s| s.signal() == Some(SIGSEGV))
    };
    let start = Instant::now();
    let kills = (0..iters::PROC_FAULT).filter(|&i| segv(i)).count() as u64;
    report(
        "proc_fault_reap",
        elapsed_ns(start),
        iters::PROC_FAULT,
        kills,
    );
    ok &= kills == iters::PROC_FAULT;

    let survivor = Command::new(SELF).arg("survivor").spawn();
    let faulted = (0..iters::ISOLATION_FAULTERS).filter(|&i| segv(i)).count() as u64;
    let survived = survivor
        .and_then(|mut c| c.wait())
        .is_ok_and(|s| s.success());
    ok & (faulted == iters::ISOLATION_FAULTERS) & survived
}

fn main() {
    if let Some(mode) = std::env::args().nth(1) {
        child(&mode);
    }
    let (ns, _) = timed(|| {
        for _ in 0..iters::SYSCALL {
            black_box(id());
        }
        0
    });
    report("syscall_null", ns, iters::SYSCALL, 0);

    // A real system call, not the vDSO that `clock_gettime` normally uses.
    let (ns, _) = timed(|| {
        let mut ts = [0_i64; 2];
        for _ in 0..iters::CLOCK {
            black_box(raw_syscall(
                SYS_CLOCK_GETTIME,
                1,
                ts.as_mut_ptr() as u64,
                0,
                0,
                0,
            ));
        }
        0
    });
    report("syscall_clock", ns, iters::CLOCK, 0);

    let (ns, check) = timed(|| benchcore::int_hash(iters::INT_HASH));
    report("compute_int", ns, iters::INT_HASH, check);
    let (ns, check) = timed(|| benchcore::matmul(iters::MATMUL));
    report("compute_fp", ns, iters::MATMUL, check);
    let (ns, check) = timed(|| benchcore::sieve(iters::SIEVE));
    report("compute_mem", ns, iters::SIEVE, check);

    let (ns, _) = timed(|| {
        for _ in 0..iters::SLEEP {
            thread::sleep(Duration::from_millis(benchcore::SLEEP_MS));
        }
        0
    });
    report("sleep_10ms", ns, iters::SLEEP, 0);

    benchcore::warm_up();
    let yielded = yield_processes();
    // The same with two threads of one process: a switch that keeps the address space.
    benchcore::warm_up();
    let barrier = Arc::new(Barrier::new(2));
    let workers: Vec<_> = (0..2)
        .map(|_| {
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                yields("yield_thread");
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    let processes = process_scenarios();
    let blocks = block_scenarios();
    println!(
        "bench: {}",
        if yielded && processes && blocks {
            "done"
        } else {
            "FAILED"
        }
    );
}
