//! The sleeping lock (kernel/src/wait.rs) when its queue is refused memory.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use kcore::sync::IrqCell;

use super::{Results, gone, stacks_released, wait_until};
use crate::sched::{self, PRIO_HIGH, PRIO_NORMAL};
use crate::wait::SleepLock;

/// Threads a round has at most.
const MOST: usize = 12;
/// The one that is refused its place, and the one that comes when all is over.
const REFUSED: usize = MOST - 1;
const LAST: usize = MOST - 2;
/// Generous: a refused thread looks again after 1 ms.
const LIMIT_MS: u64 = 1000;

/// How often each thread has had the lock.
type Counts = [u8; MOST];

static LOCK: IrqCell<Option<Arc<SleepLock<Counts>>>> = IrqCell::new(None);
static ARMED: AtomicBool = AtomicBool::new(false);
static ENDED: AtomicUsize = AtomicUsize::new(0);

/// Takes the lock once and counts itself.
fn takes(i: usize) {
    let Some(lock) = LOCK.with(|l| l.clone()) else {
        return;
    };
    if i == REFUSED {
        kcore::mm::inject_arm(1);
        ARMED.store(true, Ordering::Release);
    }
    let guard = lock.lock();
    if i == REFUSED {
        kcore::mm::inject_disarm(); // done before, unless the round has given up
    }
    if let Some(mut counts) = guard {
        // Someone else let in at the same time would lose a count.
        let before = *counts;
        sched::yield_now();
        *counts = before;
        counts[i] += 1;
    }
    ENDED.fetch_add(1, Ordering::Release);
}

fn spawn(cpu: usize, priority: u8, i: usize) -> Result<usize, String> {
    sched::spawn(cpu, priority, "lock", takes, i).ok_or(String::from("no thread"))
}

/// This thread holds a fresh lock while another is refused its place in the queue, alone or, if
/// `crowded`, behind threads that have one. `false` if that thread had looked again, and so got a
/// place, before this one could see the queue without it.
fn round(crowded: bool, hold_ms: u64) -> Result<bool, String> {
    let lock = Arc::new(SleepLock::new());
    lock.install([0; MOST]);
    LOCK.with(|l| *l = Some(lock.clone()));
    ENDED.store(0, Ordering::Relaxed);
    ARMED.store(false, Ordering::Relaxed);
    let (here, cpus) = (kcore::cpu::id(), crate::smp::cpus().len().max(1));
    let mut tids = Vec::new();

    let guard = lock.lock().ok_or("nothing in a new lock")?;
    // As many as the queue has room for, so that the next one needs memory. The queue of a new
    // lock has no room at all.
    while crowded && (tids.is_empty() || lock.queue().0 < lock.queue().1) {
        let i = tids.len();
        if i == LAST {
            return Err(format!("the queue is never full: {:?}", lock.queue()));
        }
        tids.push(spawn((here + i) % cpus, PRIO_NORMAL, i)?);
        if !wait_until(LIMIT_MS, || lock.queue().0 == i + 1) {
            return Err(format!("thread {i} not in the queue"));
        }
    }
    let queued = tids.len();
    // It comes before this thread on this CPU: once it has begun, it sleeps, refused.
    tids.push(spawn(here, PRIO_HIGH, REFUSED)?);
    let end = crate::wait::deadline_ms(LIMIT_MS);
    while !ARMED.load(Ordering::Acquire) && kcore::timer::counter() < end {
        sched::yield_now();
    }
    let (_, refused) = kcore::mm::inject_disarm();
    let absent = lock.queue().0 == queued;
    if hold_ms > 0 {
        sched::sleep_ms(hold_ms);
    }
    let early = ENDED.load(Ordering::Acquire);
    drop(guard);
    if early != 0 {
        return Err(format!("{early} threads through while the lock was held"));
    }
    if !wait_until(LIMIT_MS, || {
        ENDED.load(Ordering::Acquire) == queued + 1 && gone(&tids)
    }) {
        let ended = ENDED.load(Ordering::Acquire);
        return Err(format!(
            "{ended} of {queued} queued and 1 refused ({refused}) thread done {LIMIT_MS} ms after the lock was free"
        ));
    }

    // Afterwards it is a lock like any other.
    let guard = lock.lock().ok_or("nothing in the lock afterwards")?;
    let last = spawn((here + 1) % cpus, PRIO_NORMAL, LAST)?;
    let waits = wait_until(LIMIT_MS, || lock.queue().0 == 1);
    drop(guard);
    let came = wait_until(LIMIT_MS, || gone(&[last]));
    let counts = lock.take();
    let want: Counts = core::array::from_fn(|i| (i < queued || i == REFUSED || i == LAST).into());
    if !waits || !came || counts != Some(want) || lock.queue().0 != 0 {
        return Err(format!(
            "{queued} queued, 1 refused ({refused}), then one more (waited {waits}, came {came}): had the lock {counts:?} times, {} left in the queue",
            lock.queue().0
        ));
    }
    Ok(refused && absent)
}

fn rounds() -> Result<u32, String> {
    let mut missed = 0;
    for (crowded, hold_ms) in [(false, 0), (false, 5), (true, 0), (true, 5)] {
        // Rarely it has looked again before this thread sees the queue.
        while !round(crowded, hold_ms)? {
            missed += 1;
            if missed == 20 {
                return Err(format!(
                    "crowded {crowded}: never refused and out of the queue"
                ));
            }
        }
    }
    Ok(missed)
}

pub(super) fn tests(r: &mut Results) {
    if !sched::is_running() {
        r.skip("sleep-lock-memory", "scheduler not running");
        return;
    }
    let start = kcore::timer::counter();
    let outcome = rounds();
    kcore::mm::inject_disarm();
    LOCK.with(Option::take);
    stacks_released();
    let ms = (kcore::timer::counter() - start) * 1000 / kcore::timer::frequency();
    r.check(
        "sleep-lock-memory",
        outcome.is_ok(),
        format_args!(
            "a thread refused its place in the queue, alone and behind a full one, stays out while the lock is held, then gets it once, unwoken, as do the others; rounds that missed the refusal, in {ms} ms: {outcome:?}"
        ),
    );
}
