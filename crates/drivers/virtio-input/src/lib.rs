//! virtio input device (VIRTIO 1.2 §5.8; structures as Linux v6.12
//! `include/uapi/linux/virtio_input.h`).
//!
//! The event queue (queue 0) is kept full of 8-byte device-writable buffers. The device
//! fills one per event, `struct virtio_input_event { le16 type; le16 code; le32 value; }`,
//! with evdev semantics (Linux `include/uapi/linux/input-event-codes.h`: `EV_SYN` 0,
//! `EV_KEY` 1, `EV_REL` 2, `EV_ABS` 3; key values 0 = release, 1 = press, 2 = repeat).
//! [`VirtioInput::drain`] hands completed events to the caller and gives the buffers back.
//!
//! Not used: the status queue (LED state back to the device) and the configuration space
//! (device name and capability bitmaps), whose `select`/`subsel` fields are 8 bits wide and
//! need 8-bit MMIO writes (§4.2.2.2) that `mmio::Io` does not offer.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use mmio::Io;
use mmio::dma::{DmaAllocator, DmaMemory};
use virtio_mmio::{Buffer, Transport, Virtqueue};

pub const DEVICE_ID: u32 = 18;

pub const EV_SYN: u16 = 0;
pub const EV_KEY: u16 = 1;
pub const EV_REL: u16 = 2;
pub const EV_ABS: u16 = 3;

const EVENTQ: u16 = 0;
const QUEUE_SIZE: u16 = 64;
const EVENT_SIZE: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub kind: u16,
    pub code: u16,
    pub value: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Transport(virtio_mmio::Error),
    NotAnInputDevice(u32),
}

impl From<virtio_mmio::Error> for Error {
    fn from(e: virtio_mmio::Error) -> Self {
        Error::Transport(e)
    }
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Error::Transport(e) => e.as_str(),
            Error::NotAnInputDevice(_) => "not an input device",
        }
    }
}

/// Field order matters: `transport` drops first, resetting the device before the DMA
/// buffers are freed.
pub struct VirtioInput<I: Io, M: DmaMemory> {
    transport: Transport<I>,
    queue: Virtqueue<M>,
    events: M,
    /// Event slot whose buffer each descriptor currently carries.
    slot_of: Vec<u16>,
    /// Completions the device reported with a length other than one event.
    short: u64,
}

impl<I: Io, M: DmaMemory> VirtioInput<I, M> {
    pub fn new<A: DmaAllocator<Memory = M>>(io: I, alloc: &A) -> Result<Self, Error> {
        let transport = Transport::new(io)?;
        if transport.device_id() != DEVICE_ID {
            return Err(Error::NotAnInputDevice(transport.device_id()));
        }
        transport.negotiate(0)?;
        let size = transport.queue_size(EVENTQ, QUEUE_SIZE)?;
        let queue = Virtqueue::new(alloc, size)?;
        let events = alloc
            .alloc(usize::from(size) * EVENT_SIZE)
            .ok_or(virtio_mmio::Error::OutOfMemory)?;
        // From here an error drops `input`, which resets the device before freeing buffers.
        let mut input = Self {
            transport,
            queue,
            events,
            slot_of: vec![0; usize::from(size)],
            short: 0,
        };
        input.transport.attach_queue(EVENTQ, &input.queue)?;
        for slot in 0..size {
            input.post(slot)?;
        }
        input.transport.driver_ok();
        input.transport.notify(EVENTQ);
        Ok(input)
    }

    /// Hands event slot `slot`'s buffer to the device.
    fn post(&mut self, slot: u16) -> Result<(), Error> {
        let addr = self.events.bus_address() + (usize::from(slot) * EVENT_SIZE) as u64;
        let head = self
            .queue
            .add(&[Buffer::writable(addr, EVENT_SIZE as u32)])?;
        self.slot_of[usize::from(head)] = slot;
        Ok(())
    }

    /// Passes every event the device has delivered to `sink`, oldest first, and returns the
    /// buffers to the device. Returns the number of events.
    pub fn drain(&mut self, mut sink: impl FnMut(Event)) -> Result<usize, Error> {
        let mut n = 0;
        while let Some(used) = self.queue.pop_used()? {
            let slot = self.slot_of[usize::from(used.head)];
            let at = usize::from(slot) * EVENT_SIZE;
            if used.written as usize == EVENT_SIZE {
                sink(Event {
                    kind: self.events.read16(at),
                    code: self.events.read16(at + 2),
                    value: self.events.read32(at + 4),
                });
                n += 1;
            } else {
                self.short += 1;
            }
            self.post(slot)?;
        }
        if self.queue.num_free() < self.queue.size() {
            self.transport.notify(EVENTQ);
        }
        Ok(n)
    }

    /// Completions that did not carry exactly one event (dropped).
    pub fn short_events(&self) -> u64 {
        self.short
    }

    /// Buffers currently waiting for events.
    pub fn posted(&self) -> u16 {
        self.queue.size() - self.queue.num_free()
    }

    /// Acknowledges the device interrupt (returns the causes).
    pub fn ack_interrupt(&self) -> u32 {
        self.transport.ack_interrupt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use virtio_mmio::mock::MockDevice;

    fn keyboard() -> MockDevice {
        let dev = MockDevice::new(DEVICE_ID, 0, &[64, 64]);
        dev.on_request(|_, _, _| None); // buffers wait for events
        dev
    }

    fn send(dev: &MockDevice, kind: u16, code: u16, value: u32) {
        assert!(dev.complete_next(EVENTQ, |ram, descs| {
            assert_eq!(descs.len(), 1);
            assert!(descs[0].device_writes && descs[0].len == 8);
            let mut e = [0; 8];
            e[0..2].copy_from_slice(&kind.to_le_bytes());
            e[2..4].copy_from_slice(&code.to_le_bytes());
            e[4..8].copy_from_slice(&value.to_le_bytes());
            ram.write(descs[0].addr, &e);
            8
        }));
    }

    #[test]
    fn the_event_queue_starts_full() {
        let dev = keyboard();
        let input = VirtioInput::new(&dev.io, &dev.ram).unwrap();
        assert_eq!(input.posted(), 64);
        assert_eq!(dev.pending(EVENTQ), 64, "device holds every buffer");
        assert!(!dev.queue_ready(1), "status queue unused");
    }

    #[test]
    fn key_press_and_release_arrive_in_order() {
        let dev = keyboard();
        let mut input = VirtioInput::new(&dev.io, &dev.ram).unwrap();
        send(&dev, EV_KEY, 30, 1); // KEY_A down
        send(&dev, EV_SYN, 0, 0);
        send(&dev, EV_KEY, 30, 0);
        send(&dev, EV_SYN, 0, 0);
        let mut got = vec![];
        assert_eq!(input.drain(|e| got.push(e)), Ok(4));
        assert_eq!(
            got,
            [
                Event {
                    kind: EV_KEY,
                    code: 30,
                    value: 1
                },
                Event {
                    kind: EV_SYN,
                    code: 0,
                    value: 0
                },
                Event {
                    kind: EV_KEY,
                    code: 30,
                    value: 0
                },
                Event {
                    kind: EV_SYN,
                    code: 0,
                    value: 0
                },
            ]
        );
        assert_eq!(input.posted(), 64, "buffers given back");
        assert_eq!(dev.pending(EVENTQ), 64);
        assert_eq!(input.drain(|_| panic!("no events")), Ok(0));
    }

    #[test]
    fn buffers_are_recycled_indefinitely() {
        let dev = keyboard();
        let mut input = VirtioInput::new(&dev.io, &dev.ram).unwrap();
        let mut total = 0;
        for round in 0..100u32 {
            for i in 0..40 {
                send(&dev, EV_REL, 0, round * 40 + i);
            }
            let mut values = vec![];
            total += input.drain(|e| values.push(e.value)).unwrap();
            assert_eq!(values, (round * 40..round * 40 + 40).collect::<Vec<_>>());
        }
        assert_eq!(total, 4000);
    }

    #[test]
    fn malformed_completions_are_dropped_and_counted() {
        let dev = keyboard();
        let mut input = VirtioInput::new(&dev.io, &dev.ram).unwrap();
        assert!(dev.complete_next(EVENTQ, |_, _| 3));
        send(&dev, EV_KEY, 2, 1);
        let mut got = vec![];
        assert_eq!(input.drain(|e| got.push(e)), Ok(1));
        assert_eq!(got[0].code, 2);
        assert_eq!(input.short_events(), 1);
        assert_eq!(input.posted(), 64);
    }

    #[test]
    fn wrong_device_type_is_refused() {
        let dev = MockDevice::new(2, 0, &[8]);
        assert_eq!(
            VirtioInput::new(&dev.io, &dev.ram).err(),
            Some(Error::NotAnInputDevice(2))
        );
    }
}
