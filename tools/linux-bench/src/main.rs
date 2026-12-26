//! Linux side of the comparison: the scenarios of kernel/src/bench.rs and user/init, printing
//! the same `BENCH` lines. Run as /init of a one-CPU guest; exits, which ends the guest
//! (`panic=-1` plus QEMU's `-no-reboot`).
//!
//! `getpid` and `sched_yield` are reached through std (`process::id`, `thread::yield_now`),
//! which call the C library, which makes the system call each time (musl does not cache the
//! pid).

use std::hint::black_box;
use std::process::id;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use benchcore::iters;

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

fn main() {
    let (ns, _) = timed(|| {
        for _ in 0..iters::SYSCALL {
            black_box(id());
        }
        0
    });
    report("syscall_null", ns, iters::SYSCALL, 0);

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

    // Two threads yielding in turn on the one CPU: each yield switches to the other thread.
    let barrier = Arc::new(Barrier::new(2));
    let workers: Vec<_> = (0..2)
        .map(|_| {
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                let (ns, _) = timed(|| {
                    for _ in 0..iters::YIELD {
                        thread::yield_now();
                    }
                    0
                });
                report("yield_switch", ns, iters::YIELD, 0);
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    println!("bench: done");
}
