//! Synchronisation primitives.
//!
//! Two phases:
//! * **Before the MMU is on** every data access is Device memory, where exclusive loads and
//!   stores and LSE atomics are not guaranteed to work (IMPLEMENTATION DEFINED; QEMU happens
//!   to accept them, which would hide the bug until real silicon). Only one CPU runs, so locks
//!   degrade to a re-entrancy flag written with plain stores.
//! * **After `mm::enable`** RAM is Normal cacheable memory and atomics work; the locks become
//!   ticket spinlocks, required once secondary CPUs run.
//!
//! [`BootCell`] is for values written once during single-CPU boot; [`IrqCell`] for shared
//! mutable state; [`SpinLock`] is the bare lock (e.g. for the console).

use core::cell::UnsafeCell;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

static ATOMICS: AtomicBool = AtomicBool::new(false);

/// Called by `mm::enable` once RAM is mapped Normal cacheable.
pub(crate) fn enable_atomics() {
    ATOMICS.store(true, Ordering::Release);
}

pub fn atomics_enabled() -> bool {
    ATOMICS.load(Ordering::Acquire)
}

/// Longest wait for a [`SpinLock`], in counter values, before the waiter panics (0: wait for
/// ever). Set by the kernel's soft watchdog; a lock held this long means a deadlock or a CPU
/// that hung inside the critical section.
static WAIT_LIMIT: AtomicU64 = AtomicU64::new(0);
/// Longest wait that ended normally, in counter values (a measurement for choosing the limit).
static MAX_WAIT: AtomicU64 = AtomicU64::new(0);

/// Makes a [`SpinLock`] wait longer than `counts` counter values a panic naming the lock and
/// its holder. 0 turns the check off.
pub fn set_lock_wait_limit(counts: u64) {
    WAIT_LIMIT.store(counts, Ordering::Relaxed);
}

/// Longest completed [`SpinLock`] wait so far, in counter values.
pub fn max_lock_wait() -> u64 {
    MAX_WAIT.load(Ordering::Relaxed)
}

/// Spins checked between two reads of the counter while waiting for a lock.
const SPINS_PER_CHECK: u32 = 1 << 10;

/// A value written once during boot (interrupts masked, one CPU), then read-only.
pub struct BootCell<T> {
    ready: AtomicBool,
    value: UnsafeCell<MaybeUninit<T>>,
}

// SAFETY: the value is written once before it is published by a release store, then only
// shared immutably; `set` is restricted to the masked, single-CPU boot phase.
unsafe impl<T: Send + Sync> Sync for BootCell<T> {}

impl<T> BootCell<T> {
    pub const fn new() -> Self {
        Self {
            ready: AtomicBool::new(false),
            value: UnsafeCell::new(MaybeUninit::uninit()),
        }
    }

    /// Stores the value. Panics if already set, if IRQs are unmasked, or once secondary CPUs
    /// have been started (another CPU could race the check-then-write).
    #[track_caller]
    pub fn set(&self, value: T) -> &T {
        assert!(
            crate::irq::are_masked(),
            "BootCell::set with interrupts unmasked"
        );
        assert!(
            !crate::smp::secondaries_started(),
            "BootCell::set after secondary CPUs started"
        );
        assert!(!self.ready.load(Ordering::Acquire), "BootCell already set");
        // SAFETY: not yet published, IRQs masked, one CPU: no other reference exists.
        unsafe { (*self.value.get()).write(value) };
        self.ready.store(true, Ordering::Release);
        // SAFETY: just initialised and published.
        unsafe { (*self.value.get()).assume_init_ref() }
    }

    pub fn get(&self) -> Option<&T> {
        if self.ready.load(Ordering::Acquire) {
            // SAFETY: `ready` is set only after the value was fully written, and it is never
            // written again.
            Some(unsafe { (*self.value.get()).assume_init_ref() })
        } else {
            None
        }
    }
}

impl<T> Default for BootCell<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Ticket spinlock that masks IRQs while held. Fair (FIFO) and detects a CPU re-acquiring a
/// lock it already holds (which would otherwise deadlock silently).
pub struct SpinLock {
    next: AtomicU32,
    serving: AtomicU32,
    /// Holder's CPU id + 1; 0 = free. Before atomics are enabled: 1 = held.
    owner: AtomicU32,
}

impl Default for SpinLock {
    fn default() -> Self {
        Self::new()
    }
}

impl SpinLock {
    pub const fn new() -> Self {
        Self {
            next: AtomicU32::new(0),
            serving: AtomicU32::new(0),
            owner: AtomicU32::new(0),
        }
    }

    fn me() -> u32 {
        crate::cpu::id() as u32 + 1
    }

    pub fn held_by_this_cpu(&self) -> bool {
        let owner = self.owner.load(Ordering::Relaxed);
        if atomics_enabled() {
            owner == Self::me()
        } else {
            owner != 0
        }
    }

    /// Call with IRQs masked.
    #[track_caller]
    fn acquire(&self) {
        assert!(
            !self.held_by_this_cpu(),
            "lock re-acquired by the CPU holding it"
        );
        if atomics_enabled() {
            let ticket = self.next.fetch_add(1, Ordering::Relaxed);
            // The uncontended path reads no timer: only a wait that has begun is timed.
            if self.serving.load(Ordering::Acquire) != ticket {
                self.wait_for(ticket);
            }
            self.owner.store(Self::me(), Ordering::Relaxed);
        } else {
            self.owner.store(1, Ordering::Relaxed);
        }
    }

    /// Waits for `ticket` to be served, and panics if that takes longer than the watchdog's
    /// limit: the holder is hung or the locks are taken in a cycle.
    #[cold]
    #[track_caller]
    fn wait_for(&self, ticket: u32) {
        let start = crate::timer::counter();
        let mut spins = 0u32;
        while self.serving.load(Ordering::Acquire) != ticket {
            core::hint::spin_loop();
            spins += 1;
            if spins.is_multiple_of(SPINS_PER_CHECK) {
                let waited = crate::timer::counter().wrapping_sub(start);
                let limit = WAIT_LIMIT.load(Ordering::Relaxed);
                if limit != 0 && waited > limit {
                    self.wait_timed_out(waited, limit);
                }
            }
        }
        MAX_WAIT.fetch_max(
            crate::timer::counter().wrapping_sub(start),
            Ordering::Relaxed,
        );
    }

    #[cold]
    #[track_caller]
    fn wait_timed_out(&self, waited: u64, limit: u64) -> ! {
        let freq = crate::timer::frequency();
        let waited_ms = crate::timer::ticks_to_us(waited, freq) / 1000;
        let limit_ms = crate::timer::ticks_to_us(limit, freq) / 1000;
        let me = crate::cpu::id();
        match self.owner.load(Ordering::Relaxed) {
            0 => panic!(
                "WATCHDOG: cpu{me} waited {waited_ms} ms for lock {self:p} (limit {limit_ms} ms), \
                 holder not visible"
            ),
            o => panic!(
                "WATCHDOG: cpu{me} waited {waited_ms} ms for lock {self:p} (limit {limit_ms} ms), \
                 held by cpu{}",
                o - 1
            ),
        }
    }

    /// Takes the lock only if it is free right now; never spins and never asserts, so it is safe
    /// to call from a path that may already hold the lock (the panic report). Call with IRQs
    /// masked.
    fn try_acquire(&self) -> bool {
        if !atomics_enabled() {
            if self.owner.load(Ordering::Relaxed) != 0 {
                return false;
            }
            self.owner.store(1, Ordering::Relaxed);
            return true;
        }
        let serving = self.serving.load(Ordering::Acquire);
        // The lock is free exactly when no ticket is outstanding (`next == serving`).
        if self
            .next
            .compare_exchange(
                serving,
                serving.wrapping_add(1),
                Ordering::Acquire,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            self.owner.store(Self::me(), Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// Like [`Self::with`], but returns `None` at once if the lock is taken (by this CPU or
    /// another) instead of waiting.
    pub fn try_with<R>(&self, f: impl FnOnce() -> R) -> Option<R> {
        crate::irq::without_interrupts(|| {
            if !self.try_acquire() {
                return None;
            }
            let result = f();
            self.release();
            Some(result)
        })
    }

    /// Forgets the current holder and any waiters. **Panic path only**, after the other CPUs
    /// were told to stop: a stopped CPU may have died holding the lock, and the report must
    /// still be able to print.
    pub fn force_unlock(&self) {
        let next = self.next.load(Ordering::Relaxed);
        self.serving.store(next, Ordering::Release);
        self.owner.store(0, Ordering::Relaxed);
    }

    fn release(&self) {
        self.owner.store(0, Ordering::Relaxed);
        if atomics_enabled() {
            // Only the holder writes `serving`: a plain increment suffices.
            let next = self.serving.load(Ordering::Relaxed).wrapping_add(1);
            self.serving.store(next, Ordering::Release);
        }
    }

    /// Runs `f` holding the lock with IRQs masked.
    #[track_caller]
    pub fn with<R>(&self, f: impl FnOnce() -> R) -> R {
        crate::irq::without_interrupts(|| {
            self.acquire();
            let result = f();
            self.release();
            result
        })
    }

    /// Like [`Self::with`], but if this CPU already holds the lock (e.g. a panic while
    /// printing), runs `f` without taking it again. For output paths only.
    pub fn with_reentrant<R>(&self, f: impl FnOnce() -> R) -> R {
        crate::irq::without_interrupts(|| {
            if self.held_by_this_cpu() {
                return f();
            }
            self.acquire();
            let result = f();
            self.release();
            result
        })
    }
}

/// Puts a value on cache lines of its own: a CPU that writes to a line takes it away from the
/// others, also from those that only use what lies beside the value. For what each CPU has one of,
/// and for what one CPU writes and others read often.
///
/// 128 bytes is the line of the Apple M1 (`sysctl hw.cachelinesize` on it), the longest of the CPUs
/// this runs on. The Cortex cores of the GS101 should have 64; not verified here (CTR_EL0.CWG tells).
#[repr(align(128))]
#[derive(Default)]
pub struct CacheAligned<T>(pub T);

impl<T> core::ops::Deref for CacheAligned<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

/// Mutable state shared between CPUs and interrupt handlers: a value behind a [`SpinLock`], on
/// cache lines of its own as in [`CacheAligned`].
#[repr(align(128))]
pub struct IrqCell<T> {
    lock: SpinLock,
    value: UnsafeCell<T>,
}

// SAFETY: all access goes through `with`, which holds the lock (IRQs masked, re-entry
// rejected), so there is never more than one `&mut T`.
unsafe impl<T: Send> Sync for IrqCell<T> {}

impl<T> IrqCell<T> {
    pub const fn new(value: T) -> Self {
        Self {
            lock: SpinLock::new(),
            value: UnsafeCell::new(value),
        }
    }

    #[track_caller]
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        // SAFETY: the lock gives this closure exclusive access to the value.
        self.lock.with(|| f(unsafe { &mut *self.value.get() }))
    }

    /// [`Self::with`] that gives up at once (`None`) if the lock is held, by this CPU or
    /// another. For reports from paths that may run inside a critical section of this very
    /// cell, such as the panic dump.
    pub fn try_with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        // SAFETY: as in `with`: the closure runs only while the lock is held.
        self.lock.try_with(|| f(unsafe { &mut *self.value.get() }))
    }
}
