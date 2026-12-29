//! What ordinary users do to use something up, for `user-recovery`
//! (docs/design/users-and-permissions.md, section 4). Part of `user`. Each goes on trying until it
//! is ended; the kernel starts it with its user's IDs and watches its own counters.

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
