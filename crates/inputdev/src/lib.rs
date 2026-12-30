//! The input device class (D2.8 in docs/plans/driver-and-linux-parity-plan.md).
//!
//! An input driver implements [`InputDevice`], registers it in the [`Class`] and pushes its
//! events there; a reader takes them out without knowing the device, so it works with any
//! input device (virtio, touch later) and is testable on the host against a fake.
//!
//! The registry and the event queue with its reader slot are one structure, kept under one
//! lock: no reader can find a device, miss its removal and then sleep for good.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::collections::{TryReserveError, VecDeque};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::any::Any;

/// Event types (Linux `include/uapi/linux/input-event-codes.h`).
pub const EV_SYN: u16 = 0;
pub const EV_KEY: u16 = 1;
pub const EV_REL: u16 = 2;
pub const EV_ABS: u16 = 3;
/// Key value of a press (evdev: 0 release, 1 press, 2 repeat).
pub const KEY_PRESS: u32 = 1;

/// Events the queue holds. When it is full, new events are dropped and counted.
pub const QUEUE_CAP: usize = 256;

/// One event, with evdev semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub kind: u16,
    pub code: u16,
    pub value: u32,
}

impl Event {
    pub fn is_key_press(&self) -> bool {
        self.kind == EV_KEY && self.value == KEY_PRESS
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamped {
    pub event: Event,
    /// Counter value when the interrupt delivered it.
    pub counter: u64,
}

/// An input device, as the class sees it. Its events arrive through [`Class::push`].
pub trait InputDevice: Any + Send + Sync {
    /// The device's place in the device graph.
    fn path(&self) -> &str;
    /// Event buffers posted to the device (0: out of service).
    fn buffers(&self) -> u16;
}

/// Identifies a registered device. Never reused within one class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Id(pub u32);

/// What [`Class::poll`] decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Poll<R> {
    /// Nothing is queued and there is no device.
    NoDevice,
    /// This many events were moved out, possibly none.
    Ready(usize),
    /// The caller is registered to be woken and should sleep. `displaced` is the reader whose
    /// place it took: wake it.
    Sleep { displaced: Option<R> },
}

/// The input devices in service and the queue their events go into. `R` identifies a reader.
///
/// Nothing here calls a device, so it can be kept under a spinlock. A removed handle and a
/// reader to wake are returned, to be dealt with outside it.
pub struct Class<R> {
    next: u32,
    devices: Vec<(Id, Arc<dyn InputDevice>)>,
    events: VecDeque<Stamped>,
    reader: Option<R>,
    delivered: u64,
    dropped: u64,
}

impl<R: Copy + PartialEq> Default for Class<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Copy + PartialEq> Class<R> {
    pub const fn new() -> Self {
        Self {
            next: 0,
            devices: Vec::new(),
            events: VecDeque::new(),
            reader: None,
            delivered: 0,
            dropped: 0,
        }
    }

    /// Reserves the queue, so that [`Self::push`] never allocates. Once reserved it stays, so
    /// a later call allocates nothing.
    pub fn reserve(&mut self) -> Result<(), TryReserveError> {
        self.events.try_reserve_exact(QUEUE_CAP - self.events.len())
    }

    pub fn register(&mut self, device: Arc<dyn InputDevice>) -> Id {
        let id = Id(self.next);
        self.next += 1;
        self.devices.push((id, device));
        id
    }

    /// Takes a device off the list. If it was the last one, also returns the sleeping reader,
    /// which must be woken. An unknown id changes nothing.
    pub fn unregister(&mut self, id: Id) -> (Option<Arc<dyn InputDevice>>, Option<R>) {
        let Some(at) = self.devices.iter().position(|(i, _)| *i == id) else {
            return (None, None);
        };
        let (_, device) = self.devices.remove(at);
        let reader = if self.devices.is_empty() {
            self.reader.take()
        } else {
            None
        };
        (Some(device), reader)
    }

    /// Queues an event, or drops and counts it when the queue is full. Never allocates.
    pub fn push(&mut self, event: Event, counter: u64) {
        let len = self.events.len();
        if len < QUEUE_CAP && len < self.events.capacity() {
            self.events.push_back(Stamped { event, counter });
        } else {
            self.dropped += 1;
        }
    }

    /// Takes `me` off as the reader to be woken: it will not look again. Another stays.
    pub fn forget(&mut self, me: Option<R>) {
        if self.reader == me {
            self.reader = None;
        }
    }

    /// The reader to wake after events were pushed.
    pub fn take_reader(&mut self) -> Option<R> {
        self.reader.take()
    }

    /// Moves up to `max` queued events into `out`, which the caller has reserved. What is
    /// queued is delivered even with no device. With nothing to deliver, `me` is registered to
    /// be woken if it `may_sleep`; a caller with no identity or that may not sleep never gets
    /// [`Poll::Sleep`] and leaves another reader registered.
    pub fn poll(
        &mut self,
        out: &mut Vec<Stamped>,
        max: usize,
        me: Option<R>,
        may_sleep: bool,
    ) -> Poll<R> {
        let n = self.events.len().min(max);
        out.extend(self.events.drain(..n));
        self.delivered += n as u64;
        if n == 0 && self.devices.is_empty() {
            return Poll::NoDevice;
        }
        if n == 0 && may_sleep && me.is_some() {
            let displaced = core::mem::replace(&mut self.reader, me).filter(|&r| Some(r) != me);
            return Poll::Sleep { displaced };
        }
        if self.reader == me {
            self.reader = None;
        }
        Poll::Ready(n)
    }

    /// The devices listed, in the order they were registered.
    pub fn devices(&self) -> impl Iterator<Item = &Arc<dyn InputDevice>> {
        self.devices.iter().map(|(_, d)| d)
    }

    pub fn device_count(&self) -> usize {
        self.devices.len()
    }

    /// Events waiting in the queue.
    pub fn queued(&self) -> usize {
        self.events.len()
    }

    /// Events the queue can hold without allocating.
    pub fn capacity(&self) -> usize {
        self.events.capacity()
    }

    /// The reader registered to be woken.
    pub fn reader(&self) -> Option<R> {
        self.reader
    }

    /// Events moved out to readers.
    pub fn delivered(&self) -> u64 {
        self.delivered
    }

    /// Events dropped because the queue was full.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(&'static str);

    impl InputDevice for Fake {
        fn path(&self) -> &str {
            self.0
        }
        fn buffers(&self) -> u16 {
            64
        }
    }

    const KEY: Event = Event {
        kind: EV_KEY,
        code: 30,
        value: KEY_PRESS,
    };

    /// A reserved class with one device.
    fn one() -> (Class<u32>, Id) {
        let mut c = Class::new();
        c.reserve().unwrap();
        let id = c.register(Arc::new(Fake("a")));
        (c, id)
    }

    fn sleep(c: &mut Class<u32>, me: u32) -> Poll<u32> {
        c.poll(&mut Vec::new(), 8, Some(me), true)
    }

    #[test]
    fn a_key_press_is_only_a_press_of_a_key() {
        assert!(KEY.is_key_press());
        assert!(!Event { value: 0, ..KEY }.is_key_press());
        assert!(!Event { value: 2, ..KEY }.is_key_press());
        assert!(
            !Event {
                kind: EV_REL,
                ..KEY
            }
            .is_key_press()
        );
    }

    #[test]
    fn queued_events_are_delivered_in_order_up_to_max() {
        let (mut c, _) = one();
        for i in 0..3 {
            c.push(KEY, i);
        }
        let mut out = Vec::new();
        assert_eq!(c.poll(&mut out, 2, Some(1), true), Poll::Ready(2));
        assert_eq!(c.poll(&mut out, 2, Some(1), true), Poll::Ready(1));
        assert_eq!(out.iter().map(|s| s.counter).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!((c.delivered(), c.queued(), c.dropped()), (3, 0, 0));
        assert_eq!(c.reader(), None);
    }

    #[test]
    fn no_device_and_nothing_queued() {
        let mut c: Class<u32> = Class::new();
        assert_eq!(sleep(&mut c, 1), Poll::NoDevice);
        assert_eq!(c.poll(&mut Vec::new(), 8, None, false), Poll::NoDevice);
        assert_eq!(c.reader(), None);
    }

    #[test]
    fn a_reader_takes_the_place_of_the_sleeping_one() {
        let (mut c, _) = one();
        assert_eq!(sleep(&mut c, 1), Poll::Sleep { displaced: None });
        assert_eq!(c.reader(), Some(1));
        assert_eq!(sleep(&mut c, 2), Poll::Sleep { displaced: Some(1) });
        assert_eq!(c.reader(), Some(2));
        assert_eq!(
            sleep(&mut c, 2),
            Poll::Sleep { displaced: None },
            "not ourselves"
        );
    }

    #[test]
    fn a_reader_that_leaves_clears_only_its_own_slot() {
        let (mut c, _) = one();
        sleep(&mut c, 1);
        assert_eq!(
            c.poll(&mut Vec::new(), 8, Some(1), false),
            Poll::Ready(0),
            "its second attempt"
        );
        assert_eq!(c.reader(), None);
        sleep(&mut c, 1);
        assert_eq!(c.poll(&mut Vec::new(), 8, Some(2), false), Poll::Ready(0));
        assert_eq!(c.reader(), Some(1));
        c.push(KEY, 0);
        assert_eq!(c.poll(&mut Vec::new(), 8, Some(1), true), Poll::Ready(1));
        assert_eq!(c.reader(), None);
    }

    #[test]
    fn a_reader_that_is_forgotten_clears_only_its_own_slot() {
        let (mut c, _) = one();
        sleep(&mut c, 1);
        c.forget(Some(2));
        c.forget(None);
        assert_eq!(c.reader(), Some(1));
        c.forget(Some(1));
        assert_eq!(c.reader(), None);
    }

    #[test]
    fn a_caller_that_cannot_sleep_leaves_the_reader_alone() {
        let (mut c, _) = one();
        sleep(&mut c, 1);
        assert_eq!(c.poll(&mut Vec::new(), 8, None, true), Poll::Ready(0));
        assert_eq!(c.poll(&mut Vec::new(), 8, None, false), Poll::Ready(0));
        assert_eq!(c.reader(), Some(1));
    }

    #[test]
    fn the_driver_takes_the_reader_after_pushing() {
        let (mut c, _) = one();
        sleep(&mut c, 1);
        c.push(KEY, 0);
        assert_eq!(c.take_reader(), Some(1));
        assert_eq!(c.take_reader(), None);
    }

    #[test]
    fn only_the_last_removal_wakes_the_reader() {
        let (mut c, a) = one();
        let b = c.register(Arc::new(Fake("b")));
        sleep(&mut c, 1);
        let (gone, woken) = c.unregister(a);
        assert_eq!(gone.map(|d| d.path() == "a"), Some(true));
        assert_eq!(woken, None);
        assert_eq!(c.reader(), Some(1));
        let (gone, woken) = c.unregister(a);
        assert!(gone.is_none() && woken.is_none(), "unknown id");
        assert_eq!(c.device_count(), 1);
        let (gone, woken) = c.unregister(b);
        assert!(gone.is_some());
        assert_eq!(woken, Some(1));
        assert_eq!(c.reader(), None);
    }

    #[test]
    fn an_unknown_id_wakes_nobody_even_with_no_device() {
        let mut c: Class<u32> = Class::new();
        assert!(matches!(c.unregister(Id(9)), (None, None)));
    }

    #[test]
    fn queued_events_survive_the_last_removal() {
        let (mut c, a) = one();
        c.push(KEY, 7);
        c.unregister(a);
        let mut out = Vec::new();
        assert_eq!(c.poll(&mut out, 8, Some(1), true), Poll::Ready(1));
        assert_eq!(c.poll(&mut out, 8, Some(1), true), Poll::NoDevice);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn devices_are_listed_in_order_and_ids_are_not_reused() {
        let (mut c, a) = one();
        c.register(Arc::new(Fake("b")));
        c.unregister(a);
        let again = c.register(Arc::new(Fake("a")));
        assert_ne!(again, a);
        let paths: Vec<_> = c.devices().map(|d| d.path()).collect();
        assert_eq!(paths, ["b", "a"]);
    }

    #[test]
    fn a_full_queue_drops_and_counts_and_never_grows() {
        let (mut c, _) = one();
        let capacity = c.capacity();
        assert!(capacity >= QUEUE_CAP);
        for i in 0..QUEUE_CAP + 3 {
            c.push(KEY, i as u64);
        }
        assert_eq!((c.queued(), c.dropped()), (QUEUE_CAP, 3));
        let mut out = Vec::new();
        assert_eq!(
            c.poll(&mut out, QUEUE_CAP, None, false),
            Poll::Ready(QUEUE_CAP)
        );
        c.push(KEY, 0);
        c.reserve().unwrap();
        assert_eq!(c.capacity(), capacity);
    }

    #[test]
    fn an_unreserved_queue_drops_instead_of_allocating() {
        let mut c: Class<u32> = Class::new();
        c.push(KEY, 0);
        assert_eq!((c.queued(), c.capacity(), c.dropped()), (0, 0, 1));
    }
}
