//! `stackcrash` boot argument: a kernel thread that recurses until its stack overflows.
//!
//! With guard pages (the default) the overflow must end in the "KERNEL STACK OVERFLOW" report;
//! with `kstack=linear` the same thread silently runs past the bottom of its stack (R3).

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Never false; keeps the compiler from turning the recursion into a loop or removing it.
static KEEP_GOING: AtomicBool = AtomicBool::new(true);
/// Deepest frame reached, so a run that does not stop can still say how far it got.
static DEPTH: AtomicUsize = AtomicUsize::new(0);

#[inline(never)]
fn recurse(depth: usize) -> usize {
    let mut pad = [0u8; 256];
    pad[depth % 256] = depth as u8;
    DEPTH.store(depth, Ordering::Relaxed);
    let below = if KEEP_GOING.load(Ordering::Relaxed) {
        recurse(depth + 1)
    } else {
        0
    };
    below + usize::from(core::hint::black_box(pad)[depth % 256])
}

fn thread(_: usize) {
    recurse(0);
}

/// Starts the recursing thread on CPU 0 and waits for the overflow to end the kernel.
pub fn run() {
    kprintln!("stackcrash: starting a kernel thread that recurses without bound");
    if crate::sched::spawn(0, crate::sched::PRIO_NORMAL, "recurse", thread, 0).is_none() {
        kprintln!("stackcrash: cannot start the thread");
        return;
    }
    let start = kcore::timer::counter();
    let wait = 3 * kcore::timer::frequency();
    while kcore::timer::counter() - start < wait {
        crate::sched::yield_now();
    }
    kprintln!(
        "stackcrash: no fault after 3 s; recursion depth reached {} (about {} KiB of stack)",
        DEPTH.load(Ordering::Relaxed),
        DEPTH.load(Ordering::Relaxed) * 288 / 1024
    );
}
