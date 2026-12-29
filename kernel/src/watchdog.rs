//! Soft watchdog (F4, docs/design/soft-watchdog.md): turns a silent hang into a diagnosed stop.
//!
//! Two detectors, one limit:
//! * **Heartbeat.** Every timer interrupt stores the counter in its CPU's slot. Each CPU's tick
//!   also looks at the other CPUs' slots; a slot older than the limit means that CPU has taken no
//!   timer interrupt for that long (interrupts masked, or a loop inside a critical section), and
//!   the checking CPU panics through the fatal-fault path (F1), which prints every CPU's event
//!   ring. A CPU cannot see itself hang, so this needs a second CPU.
//! * **Bounded lock wait.** A [`kcore::sync::SpinLock`] that has waited longer than the limit
//!   panics naming the lock and its holder. This is what catches a deadlock between two CPUs
//!   that have both stopped ticking, so it works with any CPU count above one.
//!
//! Everything here is lock-free: the watchdog must not wait for the thing it is watching.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use kcore::smp::MAX_CPUS;
use kcore::sync::CacheAligned;
use sched::watchdog::{Setting, counts_to_ms, ms_to_counts, parse, stalled_for};

/// Limit used when the command line does not say (`watchdog=<ms>`), in milliseconds.
const DEFAULT_MS: u64 = 1000;

/// Counter value at each CPU's latest timer interrupt; 0 until its first.
static BEAT: [CacheAligned<AtomicU64>; MAX_CPUS] =
    [const { CacheAligned(AtomicU64::new(0)) }; MAX_CPUS];
/// Longest interval between two timer interrupts on each CPU, in counter values.
static MAX_GAP: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];
/// Counter value at which a checking CPU first saw each CPU online without a heartbeat.
static SEEN: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];
/// Set while a CPU is in tickless idle (F2): its periodic tick is stopped on purpose, so a quiet
/// heartbeat there is not a hang. A CPU that hangs while idle is not caught by the heartbeat.
static IDLE: [CacheAligned<AtomicBool>; MAX_CPUS] =
    [const { CacheAligned(AtomicBool::new(false)) }; MAX_CPUS];
/// The limit in counter values; 0 while off or not yet armed.
static LIMIT: AtomicU64 = AtomicU64::new(0);

/// Reads `watchdog=off|<ms>` and arms the watchdog. Call once the CPUs are running.
pub fn init(arg: Option<&str>) {
    let freq = kcore::timer::frequency();
    let ms = match parse(arg, DEFAULT_MS) {
        Ok(Setting::Ms(ms)) => ms,
        Ok(Setting::Off) => {
            kprintln!("  watchdog   : off");
            return;
        }
        Err(why) => {
            kprintln!("  watchdog   : bad argument ({why}), using {DEFAULT_MS} ms");
            DEFAULT_MS
        }
    };
    let limit = ms_to_counts(ms, freq);
    // A CPU's slot may hold a value from before the check was armed.
    let now = kcore::timer::counter();
    for beat in BEAT.iter().filter(|b| b.load(Ordering::Relaxed) != 0) {
        beat.store(now, Ordering::Relaxed);
    }
    LIMIT.store(limit, Ordering::Release);
    kcore::sync::set_lock_wait_limit(limit);
    kprintln!("  watchdog   : armed, {ms} ms (heartbeat of every CPU, lock waits)");
}

/// Marks `cpu` as entering (`true`) or leaving (`false`) tickless idle. Lock-free. On leaving, the
/// heartbeat restarts from now, so the time spent idle never counts against the limit.
pub fn set_idle(cpu: usize, idle: bool) {
    let Some(flag) = IDLE.get(cpu) else { return };
    if !idle {
        BEAT[cpu].store(kcore::timer::counter(), Ordering::Relaxed);
    }
    flag.store(idle, Ordering::Release);
}

/// Called from every timer interrupt, with the counter value read at its entry.
pub fn on_tick(cpu: usize, now: u64) {
    let Some(beat) = BEAT.get(cpu) else { return };
    let previous = beat.swap(now, Ordering::Relaxed);
    if previous != 0 && previous < now && !IDLE[cpu].load(Ordering::Relaxed) {
        MAX_GAP[cpu].fetch_max(now - previous, Ordering::Relaxed);
    }
    let limit = LIMIT.load(Ordering::Acquire);
    if limit == 0 {
        return;
    }
    let cpus = crate::smp::cpus().len().min(MAX_CPUS);
    for (peer, slot) in BEAT.iter().enumerate().take(cpus) {
        if peer == cpu || !kcore::smp::is_online(peer) || IDLE[peer].load(Ordering::Acquire) {
            continue;
        }
        let mut last = slot.load(Ordering::Relaxed);
        if last == 0 {
            // Online but no timer interrupt yet: count from when it was first seen, so a CPU
            // that hangs before its first tick is caught too.
            last = match SEEN[peer].compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => now,
                Err(first_seen) => first_seen,
            };
        }
        if let Some(age) = stalled_for(now, last, limit) {
            let freq = kcore::timer::frequency();
            panic!(
                "WATCHDOG: cpu{peer} has taken no timer interrupt for {} ms (limit {} ms), \
                 detected on cpu{cpu}; it is running with interrupts masked or is stuck in a \
                 critical section",
                counts_to_ms(age, freq),
                counts_to_ms(limit, freq)
            );
        }
    }
}

/// Whether `cpu` is in tickless idle, where a quiet heartbeat is expected.
pub fn is_idle(cpu: usize) -> bool {
    IDLE.get(cpu).is_some_and(|f| f.load(Ordering::Acquire))
}

pub fn is_armed() -> bool {
    LIMIT.load(Ordering::Relaxed) != 0
}

/// The limit in milliseconds (0 when off).
pub fn limit_ms() -> u64 {
    counts_to_ms(LIMIT.load(Ordering::Relaxed), kcore::timer::frequency())
}

/// Counter value of `cpu`'s latest timer interrupt (0: none yet).
pub fn last_beat(cpu: usize) -> u64 {
    BEAT.get(cpu).map_or(0, |b| b.load(Ordering::Relaxed))
}

/// What the run measured, for choosing the limit: the longest gap between two timer interrupts on
/// each CPU, and the longest completed lock wait, both in microseconds.
pub fn measured() -> ([u64; MAX_CPUS], u64) {
    let freq = kcore::timer::frequency();
    let mut gaps = [0; MAX_CPUS];
    for (g, m) in gaps.iter_mut().zip(&MAX_GAP) {
        *g = kcore::timer::ticks_to_us(m.load(Ordering::Relaxed), freq);
    }
    (
        gaps,
        kcore::timer::ticks_to_us(kcore::sync::max_lock_wait(), freq),
    )
}
