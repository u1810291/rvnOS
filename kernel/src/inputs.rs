//! The input device class in the kernel: the input devices in service and the one event queue
//! they feed, delivered to user space. An input driver registers an `Arc<dyn InputDevice>`
//! when it binds, pushes its events here and unregisters when it unbinds; the system calls
//! read the queue.
//!
//! One thread reads at a time (the `read_input` system call). A reader that goes to sleep while
//! another one sleeps takes its place and wakes it: the displaced one returns with nothing, as
//! after any wake-up. When the last device is removed the sleeping reader is woken and told
//! there is no device, after whatever was still queued has been delivered.
//!
//! A reference to a device is only had from here, so once it is delisted no new one can
//! appear, and [`crate::devices::unbind`] can wait for the last one.
//!
//! No device is called or dropped, and no thread woken or parked, with the class locked. A
//! driver may [`push`] with its own lock held, so the class lock is never held while taking a
//! device's.
//!
//! Metric M4 in QEMU (key press → response on screen): when a key press is handed to user
//! space, its interrupt time is kept until the next frame user space flushes, and the
//! difference is printed as `METRIC M4`. On the Pixel the same path starts at a touch-down.

use alloc::collections::TryReserveError;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

use inputdev::{Class, EV_KEY, Event, Id, InputDevice, Poll, QUEUE_CAP, Stamped};
use kcore::sync::IrqCell;

use crate::sched::{self, Tid};

static CLASS: IrqCell<Class<Tid>> = IrqCell::new(Class::new());
/// Counter value of the oldest key press given to user space and not yet answered by a
/// frame (0 = none).
static PENDING_PRESS: AtomicU64 = AtomicU64::new(0);

/// Reserves the event queue: drivers push from interrupt context, which never allocates.
pub fn reserve() -> Result<(), TryReserveError> {
    CLASS.with(|c| c.reserve())
}

pub fn register(device: Arc<dyn InputDevice>) -> Id {
    CLASS.with(|c| c.register(device))
}

/// Delists a device, and wakes the reader if it was the last one.
pub fn unregister(id: Id) {
    let (gone, reader) = CLASS.with(|c| c.unregister(id));
    drop(gone); // outside the lock
    wake(reader);
}

/// Queues an event a device delivered at counter value `counter`. [`wake_reader`] afterwards.
pub fn push(event: Event, counter: u64) {
    CLASS.with(|c| c.push(event, counter));
}

/// Wakes the sleeping reader, if any.
pub fn wake_reader() {
    wake(CLASS.with(|c| c.take_reader()));
}

/// Unparks a reader taken out of the class. Call with no lock held.
fn wake(reader: Option<Tid>) {
    if let Some(tid) = reader {
        sched::unpark(tid);
    }
}

/// The first device in service.
pub fn first() -> Option<Arc<dyn InputDevice>> {
    CLASS.with(|c| c.devices().next().cloned())
}

/// Why [`read`] gave nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    NoDevice,
    /// The buffer for the events could not be allocated. Nothing was taken from the queue.
    NoMemory,
    /// Nothing is queued, and the caller must leave its process or has a signal to handle.
    Interrupted,
    /// The caller may not read input. Nothing was taken from the queue.
    NotAllowed,
}

pub fn is_present() -> bool {
    CLASS.with(|c| c.device_count() > 0)
}

/// Moves up to `max` queued events into `out`. With none queued, sleeps until one arrives
/// (or a wake-up such as a kill, or another reader taking the place) and returns what is there
/// then, possibly nothing; that is [`ReadError::Interrupted`] if the caller is to leave or handle a
/// signal. What is queued is delivered even when no device is left; only then is it
/// [`ReadError::NoDevice`]. `max` 0 asks whether there is a device.
///
/// `allowed` is asked before each look, also after the sleep, as the rights of the caller can
/// change meanwhile. A caller refused then is not left registered and takes no event.
pub fn read(
    out: &mut Vec<Stamped>,
    max: usize,
    allowed: impl Fn() -> bool,
) -> Result<usize, ReadError> {
    if max == 0 {
        if !allowed() {
            return Err(ReadError::NotAllowed);
        }
        return is_present().then_some(0).ok_or(ReadError::NoDevice);
    }
    // Everything that can fail happens before an event leaves the queue, and outside its lock.
    out.try_reserve(max).map_err(|_| ReadError::NoMemory)?;
    let me = sched::current();
    for attempt in 0..2 {
        // Outside the class's lock: the question takes other locks.
        if !allowed() {
            CLASS.with(|c| c.forget(me));
            return Err(ReadError::NotAllowed);
        }
        // Looking for a device and registering to be woken are one step: a removal comes
        // either before both or after both.
        match CLASS.with(|c| c.poll(out, max, me, attempt == 0)) {
            Poll::NoDevice => return Err(ReadError::NoDevice),
            // It is not registered as the reader any more.
            Poll::Ready(0) if crate::process::interrupted() => return Err(ReadError::Interrupted),
            Poll::Ready(n) => {
                for s in &out[out.len() - n..] {
                    if s.event.is_key_press() {
                        let _ = PENDING_PRESS.compare_exchange(
                            0,
                            s.counter,
                            Ordering::Relaxed,
                            Ordering::Relaxed,
                        );
                    }
                }
                return Ok(n);
            }
            Poll::Sleep { displaced } => {
                wake(displaced);
                crate::process::park();
            }
        }
    }
    Ok(0)
}

/// User space finished a frame: reports M4 if it answers a key press.
pub fn frame_presented() {
    let press = PENDING_PRESS.swap(0, Ordering::Relaxed);
    if press != 0 {
        let freq = kcore::timer::frequency();
        let us = kcore::timer::ticks_to_us(kcore::timer::counter().saturating_sub(press), freq);
        kprintln!("METRIC M4 key-press-to-frame {us} us");
    }
}

/// The devices in service, cloned out so that none is called with the class locked.
fn devices() -> Vec<Arc<dyn InputDevice>> {
    CLASS.with(|c| c.devices().cloned().collect())
}

/// `(posted buffers, delivered, dropped)`, the buffers summed over the devices; `None` with
/// no device.
pub fn stats() -> Option<(u16, u64, u64)> {
    let devices = devices();
    if devices.is_empty() {
        return None;
    }
    let posted = devices.iter().map(|d| d.buffers()).sum();
    Some(CLASS.with(|c| (posted, c.delivered(), c.dropped())))
}

/// The paths in the device graph of the devices in service.
pub fn paths() -> Vec<String> {
    devices().iter().map(|d| d.path().into()).collect()
}

/// The thread registered to be woken, for the self-tests.
pub fn waiting_reader() -> Option<Tid> {
    CLASS.with(|c| c.reader())
}

/// How many events the queue can hold without allocating, for the self-tests.
pub fn queue_capacity() -> usize {
    CLASS.with(|c| c.capacity())
}

/// Test hook (REL-003): queues `n` synthetic key events, as if a device had delivered them.
pub fn test_enqueue(n: usize) {
    let now = kcore::timer::counter();
    CLASS.with(|c| {
        for i in 0..n.min(QUEUE_CAP.saturating_sub(c.queued())) {
            c.push(
                Event {
                    kind: EV_KEY,
                    code: 30 + i as u16,
                    value: 0,
                },
                now,
            );
        }
    });
}

/// Events waiting in the queue.
pub fn queued() -> usize {
    CLASS.with(|c| c.queued())
}
