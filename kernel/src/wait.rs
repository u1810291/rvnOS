//! Waiting for devices: a sleeping lock for drivers whose operations block, and a waiter
//! that a device interrupt wakes.
//!
//! Spinlocks (`IrqCell`) mask interrupts and must never be held across a sleep, so a driver
//! that waits for its device lives in a [`SleepLock`]: the holder takes the driver out, may
//! sleep, and puts it back on drop. The device's interrupt handler acknowledges the device
//! through its registers alone (it never needs the driver) and wakes the [`Waiter`].
//!
//! Before the scheduler runs (boot probes) there is one thread: the lock is never contended
//! and waiting spins on the counter.

use alloc::collections::VecDeque;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicUsize, Ordering};

use kcore::sync::IrqCell;

use crate::sched::{self, Tid};

enum Slot<T> {
    Absent,
    Free(T),
    Held,
}

struct State<T> {
    slot: Slot<T>,
    waiters: VecDeque<Tid>,
}

pub struct SleepLock<T> {
    state: IrqCell<State<T>>,
}

impl<T> SleepLock<T> {
    pub const fn new() -> Self {
        Self {
            state: IrqCell::new(State {
                slot: Slot::Absent,
                waiters: VecDeque::new(),
            }),
        }
    }

    /// Stores the value (a bound driver). Replaces nothing: call once.
    pub fn install(&self, value: T) {
        self.state.with(|s| {
            assert!(matches!(s.slot, Slot::Absent), "SleepLock installed twice");
            s.slot = Slot::Free(value);
        });
    }

    pub fn is_installed(&self) -> bool {
        self.state.with(|s| !matches!(s.slot, Slot::Absent))
    }

    /// Threads in the queue, and how many it has room for without more memory (for the self-test).
    pub(crate) fn queue(&self) -> (usize, usize) {
        self.state.with(|s| (s.waiters.len(), s.waiters.capacity()))
    }

    /// Takes the value, sleeping while another thread holds it. `None` if nothing was
    /// installed.
    ///
    /// Threads get it in the order they came: one that takes it again and again, as a program
    /// that reads a file in a loop does, cannot keep the others from it for ever.
    pub fn lock(&self) -> Option<Guard<'_, T>> {
        let me = sched::current();
        loop {
            match self.state.with(|s| s.attempt(me)) {
                Attempt::Taken(value) => {
                    return Some(Guard {
                        lock: self,
                        value: Some(value),
                    });
                }
                Attempt::Absent(next) => {
                    // The others in the queue find out too.
                    if let Some(tid) = next {
                        sched::unpark(tid);
                    }
                    return None;
                }
                _ if me.is_none() => panic!("SleepLock contended before the scheduler runs"),
                // Woken by the holder's unlock; the timeout only bounds a missed hand-off. A
                // wake-up meant for something else ends the sleep too: hence the loop.
                Attempt::Queued => sched::park_timeout(100),
                // Nobody will wake it.
                Attempt::NoMemory => sched::park_timeout(1),
            }
        }
    }
}

/// What came of one attempt to take the lock.
enum Attempt<T> {
    Taken(T),
    /// Nothing is installed; the thread to tell next.
    Absent(Option<Tid>),
    Queued,
    /// As many threads wait as programs make, so the queue may be refused memory.
    NoMemory,
}

impl<T> State<T> {
    fn attempt(&mut self, me: Option<Tid>) -> Attempt<T> {
        let queued = me.is_some_and(|tid| self.waiters.contains(&tid));
        let first = self.waiters.front().copied();
        // A free lock with a queue belongs to the first in it, which its last holder has woken.
        let mine = first.is_none() || first == me;
        let attempt = match core::mem::replace(&mut self.slot, Slot::Held) {
            Slot::Free(value) if mine => Attempt::Taken(value),
            Slot::Absent => {
                self.slot = Slot::Absent;
                Attempt::Absent(None)
            }
            other => {
                self.slot = other;
                // Once each, however often it wakes.
                if !queued && let Some(tid) = me {
                    if self.waiters.try_reserve(1).is_err() {
                        return Attempt::NoMemory;
                    }
                    self.waiters.push_back(tid);
                }
                return Attempt::Queued;
            }
        };
        if queued {
            self.waiters.retain(|&tid| Some(tid) != me);
        }
        match attempt {
            Attempt::Absent(_) => Attempt::Absent(self.waiters.front().copied()),
            taken => taken,
        }
    }
}

impl<T> SleepLock<T> {
    /// Removes the value (unbinding a driver), waiting while another thread holds it.
    /// `None` if nothing was installed.
    pub fn take(&self) -> Option<T> {
        let mut guard = self.lock()?;
        // The guard puts back nothing: the slot becomes Absent.
        guard.value.take()
    }
}

pub struct Guard<'a, T> {
    lock: &'a SleepLock<T>,
    value: Option<T>,
}

impl<T> Deref for Guard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.value
            .as_ref()
            .expect("guard holds the value until drop")
    }
}

impl<T> DerefMut for Guard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.value
            .as_mut()
            .expect("guard holds the value until drop")
    }
}

impl<T> Drop for Guard<'_, T> {
    fn drop(&mut self) {
        let value = self.value.take();
        let next = self.lock.state.with(|s| {
            s.slot = value.map_or(Slot::Absent, Slot::Free);
            // It leaves the queue when it takes the lock.
            s.waiters.front().copied()
        });
        if let Some(tid) = next {
            sched::unpark(tid);
        }
    }
}

/// The thread waiting for one device, woken by that device's interrupt handler.
pub struct Waiter(AtomicUsize);

impl Waiter {
    pub const fn new() -> Self {
        Self(AtomicUsize::new(0))
    }

    /// Records the calling thread as the one to wake. Call before starting the operation,
    /// so an interrupt that arrives at once still finds it.
    pub fn arm(&self) {
        self.0
            .store(sched::current().map_or(0, |t| t + 1), Ordering::Release);
    }

    /// From the interrupt handler.
    pub fn wake(&self) {
        let t = self.0.load(Ordering::Acquire);
        if t != 0 {
            sched::unpark(t - 1);
        }
    }

    /// Waits a little for the device: sleeps until its interrupt (or a tick) once the
    /// scheduler runs, spins before. Returns `false` once `deadline` (counter value) has
    /// passed: callers poll the device between calls.
    pub fn step(&self, deadline: u64) -> bool {
        let now = kcore::timer::counter();
        if now >= deadline {
            return false;
        }
        if sched::current().is_some() {
            let freq = kcore::timer::frequency();
            sched::park_timeout(((deadline - now) * 1000).div_ceil(freq));
        } else {
            core::hint::spin_loop();
        }
        true
    }
}

/// Counter value `ms` milliseconds from now.
pub fn deadline_ms(ms: u64) -> u64 {
    kcore::timer::counter() + kcore::timer::frequency() * ms / 1000
}
