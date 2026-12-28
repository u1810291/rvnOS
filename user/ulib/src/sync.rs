//! A mutex and a condition variable on the futex calls. They guard no data themselves: what they
//! protect is kept in atomics, or in a [`Mapping`](crate::mem::Mapping), so none of this needs
//! `unsafe`. Relaxed accesses are enough for data that is touched only with the mutex held.
//!
//! `fork` copies them as they are. A mutex that another thread held stays held in the child, where
//! that thread does not exist.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::sys;

const FREE: u32 = 0;
const HELD: u32 = 1;
/// Held, and others may sleep until it is free.
const WAITED: u32 = 2;

/// A lock that sleeps while another thread holds it. Without contention it makes no system call.
/// It is not fair, and a thread that locks it twice sleeps for ever.
pub struct Mutex(AtomicU32);

impl Default for Mutex {
    fn default() -> Self {
        Self::new()
    }
}

impl Mutex {
    pub const fn new() -> Self {
        Self(AtomicU32::new(FREE))
    }

    /// Takes the lock if it is free.
    pub fn try_lock(&self) -> Option<MutexGuard<'_>> {
        // Acquire pairs with the release in the guard's drop: what the last holder wrote is seen.
        // The guard is made only if the lock is ours: dropping one unlocks.
        self.0
            .compare_exchange(FREE, HELD, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
            .then(|| MutexGuard(self))
    }

    /// Takes the lock, sleeping until it is free.
    pub fn lock(&self) -> MutexGuard<'_> {
        if let Some(guard) = self.try_lock() {
            return guard;
        }
        // From here on it is taken as `WAITED`: this thread cannot know whether others sleep, and
        // one wake-up too many is harmless. Each change is one swap, so the holder's unlock comes
        // either before it, and the lock is ours, or after it, and wakes us.
        while self.0.swap(WAITED, Ordering::Acquire) != FREE {
            sys::futex_wait(&self.0, WAITED, sys::FOREVER);
        }
        MutexGuard(self)
    }
}

/// The lock is held as long as this exists.
#[must_use = "the lock is free again once this is dropped"]
pub struct MutexGuard<'a>(&'a Mutex);

impl Drop for MutexGuard<'_> {
    fn drop(&mut self) {
        // Release: what was written with the lock held comes before it is free.
        if self.0.0.swap(FREE, Ordering::Release) == WAITED {
            sys::futex_wake(&self.0.0, 1);
        }
    }
}

/// Threads sleep here until another says that something has changed. A wait can also end without
/// that, so it belongs in a loop that looks at the condition.
///
/// No notification is lost for a notifier that changes the condition with the mutex held (it may
/// notify after it has let go): the waiter reads the counter below before it lets go of the mutex,
/// and sleeps only while the counter still has that value. The counter wraps: a waiter that is
/// kept from running between that reading and its sleep for exactly 2^32 notifications, or a
/// multiple, would sleep although it was notified.
pub struct Condvar(AtomicU32);

impl Default for Condvar {
    fn default() -> Self {
        Self::new()
    }
}

impl Condvar {
    pub const fn new() -> Self {
        Self(AtomicU32::new(0))
    }

    /// Lets go of the mutex, sleeps until notified, and takes the mutex again.
    pub fn wait<'a>(&self, guard: MutexGuard<'a>) -> MutexGuard<'a> {
        self.wait_timeout(guard, sys::FOREVER).0
    }

    /// [`Self::wait`] for at least `timeout_ms` milliseconds at most; also whether the time ran out.
    /// Taking the mutex again may take longer.
    pub fn wait_timeout<'a>(
        &self,
        guard: MutexGuard<'a>,
        timeout_ms: u64,
    ) -> (MutexGuard<'a>, bool) {
        let mutex = guard.0;
        // Relaxed, as in `notify`: the counter passes on no data, the mutex does. That a notifier
        // which locked the mutex after us counts up after this load follows from the mutex too.
        let seen = self.0.load(Ordering::Relaxed);
        drop(guard);
        let r = sys::futex_wait(&self.0, seen, timeout_ms);
        (mutex.lock(), r == sys::ETIMEDOUT)
    }

    /// Wakes one waiting thread, if there is any.
    pub fn notify_one(&self) {
        self.notify(1);
    }

    /// Wakes all waiting threads.
    pub fn notify_all(&self) {
        self.notify(u64::MAX);
    }

    fn notify(&self, count: u64) {
        // The kernel orders this before its look at who waits.
        self.0.fetch_add(1, Ordering::Relaxed);
        sys::futex_wake(&self.0, count);
    }
}
