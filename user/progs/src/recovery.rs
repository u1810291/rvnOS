//! What ordinary users do to use something up, for `user-recovery`
//! (docs/design/users-and-permissions.md, section 4). Part of `user`. Each goes on trying until it
//! is ended; the kernel starts it with its user's IDs and watches its own counters.

use core::sync::atomic::{AtomicU32, Ordering};

use ulib::mem::Mapping;
use ulib::sys;
use ulib::thread;

use super::sleeps;

/// Time for the kernel to start all programs of a case before the first has used up what the
/// others need to start.
const GATE_MS: u64 = 500;
const STACK: u64 = 16 << 10;
/// What `heap` maps before it forks: each fork copies the record of every page of it.
const COPIED: u64 = 4 << 20;
/// What `readers` maps before it forks: large, so that few copies of its records fill the heap and
/// threads are left for the readers.
const SHARED: u64 = 28 << 20;
/// Processes of `readers` that read, and the reading threads of each.
const READERS: usize = 4;
const WORKERS: usize = 50;
/// Forks refused, 1 ms apart, before `readers` takes the heap for full.
const REFUSALS: u32 = 20;
/// What the lock holder of `readers` maps and unmaps.
const LOCKED: u64 = 16 << 20;
/// Set when the heap is full.
static GO: AtomicU32 = AtomicU32::new(0);

pub fn run(what: Option<&[u8]>) -> i64 {
    if what == Some(b"fork-refused") {
        // Exit 0 only if this one call was refused as it must be.
        return i64::from(sys::fork() != sys::EAGAIN);
    }
    sys::sleep_ms(GATE_MS);
    match what {
        // As fast as it can, and so do all it makes.
        Some(b"entries") => loop {
            sys::fork();
        },
        Some(b"asids") => loop {
            if sys::fork() < 0 {
                sys::sleep_ms(1);
            }
        },
        Some(b"threads") => threads(),
        Some(b"heap") => heap(),
        Some(b"frames") => frames(),
        Some(b"pipes") => pipes(),
        Some(b"readers") => readers(),
        _ => 99,
    }
}

/// Four processes, as one has too few threads to reach its user's limit.
fn threads() -> ! {
    for _ in 0..3 {
        if sys::fork() == 0 {
            break;
        }
    }
    loop {
        let Ok(stack) = Mapping::new(STACK) else {
            sys::sleep_ms(1);
            continue;
        };
        if thread::spawn(sleeps, &stack, 0).is_err() {
            stack.unmap();
            sys::sleep_ms(1);
        }
    }
}

/// Copies of the records of a large mapping, which share its frames, then single pages until the
/// heap's reserve is reached.
fn heap() -> ! {
    sys::map(COPIED);
    while sys::fork() >= 0 {}
    loop {
        if sys::map(4096) < 0 {
            sys::sleep_ms(1);
        }
    }
}

/// Everything it can map, in pieces that get smaller.
fn frames() -> ! {
    loop {
        let mut len = 4 << 20;
        while len >= 4096 {
            if sys::map(len) < 0 {
                len /= 2;
            }
        }
        sys::sleep_ms(1);
    }
}

/// Pipes until refused, then another process for more descriptors. One of them has no parent any
/// more, which `kill user` must reach as well.
fn pipes() -> ! {
    if sys::fork() == 0 && sys::fork() != 0 {
        sys::exit(0);
    }
    loop {
        if sys::pipe().is_ok() {
            continue;
        }
        if sys::fork() == 0 {
            sys::close_from(3);
            continue;
        }
        sys::sleep_ms(1);
    }
}

/// Fills the heap with records and pipes while other processes wait to read a large file in many
/// threads, one holds its own lock with large `map` calls and waits to `fork` in another thread:
/// what those calls take in their middle, after they have slept, must not use up the reserve.
fn readers() -> ! {
    let Ok((gate, open_gate)) = sys::pipe() else {
        sys::exit(98);
    };
    for process in 0..READERS {
        if sys::fork() == 0 {
            reader(process, u64::from(gate));
        }
    }
    if sys::fork() == 0 {
        forks_and_maps();
    }
    sys::sleep_ms(GATE_MS);
    // All that is mapped here at once nearly fills the memory, so this too may be refused for a
    // moment. Less will do.
    let (mut size, mut refused) = (SHARED, 0);
    let at = loop {
        let at = sys::map(size);
        if at >= 0 {
            break at;
        }
        refused += 1;
        if refused % REFUSALS == 0 && size > LOCKED / 4 {
            size /= 2;
        }
        sys::sleep_ms(1);
    };
    // Forks that copy less and less: with copies of one size the heap could stay a little less than
    // one of them away from full. A refusal alone says little: others fill the heap for a moment.
    refused = 0;
    while refused < REFUSALS || size > 4096 {
        if refused == REFUSALS {
            let half = (size / 2).next_multiple_of(4096);
            sys::unmap(at as u64 + half, size - half);
            (size, refused) = (half, 0);
        }
        match sys::fork() {
            0 => idle(),
            pid if pid < 0 => {
                refused += 1;
                sys::sleep_ms(1);
            }
            _ => {}
        }
    }
    sys::write_to(u64::from(open_gate), &[0; READERS]);
    // Goes on, so that the heap is full again whenever others give something back.
    loop {
        if sys::fork() == 0 {
            while sys::pipe().is_ok() {}
            idle();
        }
        sys::sleep_ms(1);
    }
}

fn idle() -> ! {
    loop {
        sys::sleep_ms(1000);
    }
}

fn reader(process: usize, gate: u64) -> ! {
    for worker in 0..WORKERS {
        if let Ok(stack) = Mapping::new(STACK)
            && thread::spawn(reads, &stack, (process * WORKERS + worker) as u64).is_err()
        {
            stack.unmap();
        }
    }
    sys::read(gate, &mut [0]);
    GO.store(1, Ordering::Release);
    idle()
}

/// Opens the file for itself and reads single bytes where its block map has two levels.
extern "C" fn reads(worker: u64) -> ! {
    while GO.load(Ordering::Acquire) == 0 {
        sys::sleep_ms(20);
    }
    let mut round = 0;
    loop {
        let fd = sys::open("/bin/large");
        if fd < 0 {
            sys::sleep_ms(1);
            continue;
        }
        for _ in 0..8 {
            round += 1;
            // Above the 268 KiB that the direct and the first indirect block reach.
            let kib = 272 + (worker * 263 + round * 521) % 5700;
            sys::lseek(fd as u64, (kib << 10) as i64, sys::SEEK_SET);
            sys::read(fd as u64, &mut [0]);
        }
        sys::close(fd as u64);
    }
}

/// One thread holds the process's lock most of the time, the other forks.
fn forks_and_maps() -> ! {
    if let Ok(stack) = Mapping::new(STACK) {
        let _ = thread::spawn(maps, &stack, 0);
    }
    loop {
        match sys::fork() {
            0 => sys::exit(0),
            pid if pid < 0 => {
                sys::sleep_ms(1);
            }
            _ => {
                let _ = sys::wait(sys::ANY);
            }
        }
    }
}

extern "C" fn maps(_: u64) -> ! {
    loop {
        let at = sys::map(LOCKED);
        if at < 0 {
            sys::sleep_ms(1);
        } else {
            let _ = sys::unmap(at as u64, LOCKED);
        }
    }
}
