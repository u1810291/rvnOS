//! Input: the first virtio input device (virtio-mmio or virtio-pci), delivered to user
//! space.
//!
//! The interrupt handler drains the device's events into a bounded queue, stamped with the
//! counter at interrupt time, and wakes the reader. One process reads at a time (the
//! `read_input` system call); when the queue is full, new events are dropped and counted.
//!
//! Metric M4 in QEMU (key press → response on screen): when a key press is handed to user
//! space, its interrupt time is kept until the next frame user space flushes, and the
//! difference is printed as `METRIC M4`. On the Pixel the same path starts at a touch-down.

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use kcore::sync::IrqCell;
use virtio_input::{EV_KEY, Event, VirtioInput};

use crate::devices::Driver;
use crate::dma::Buffer;
use crate::interrupts::IrqHandler;
use crate::sched::{self, Tid};
use crate::virtio::{Device, Transport};

type Input = VirtioInput<Transport, Buffer>;

const QUEUE_CAP: usize = 256;
/// Key value of a press (evdev: 0 release, 1 press, 2 repeat).
const PRESS: u32 = 1;

#[derive(Debug, Clone, Copy)]
pub struct Stamped {
    pub event: Event,
    /// Counter value when the interrupt delivered it.
    pub counter: u64,
}

struct Queue {
    events: VecDeque<Stamped>,
    reader: Option<Tid>,
    delivered: u64,
    dropped: u64,
}

/// Set by the first input device offered, whether or not it starts.
static BOUND: AtomicBool = AtomicBool::new(false);
static DEVICE: IrqCell<Option<Input>> = IrqCell::new(None);
static QUEUE: IrqCell<Queue> = IrqCell::new(Queue {
    events: VecDeque::new(),
    reader: None,
    delivered: 0,
    dropped: 0,
});
/// Counter value of the oldest key press given to user space and not yet answered by a
/// frame (0 = none).
static PENDING_PRESS: AtomicU64 = AtomicU64::new(0);

/// Why the input service could not bind its device. Contained: the device stays unbound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    AlreadyBound,
    /// No memory for the event queue.
    NoMemory,
    Device(crate::virtio::DeviceError),
    Driver(virtio_input::Error),
}

impl BindError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AlreadyBound => "only one input device is supported",
            Self::NoMemory => "no memory for the input event queue",
            Self::Device(e) => e.as_str(),
            Self::Driver(e) => e.as_str(),
        }
    }
}

impl core::fmt::Display for BindError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<crate::virtio::DeviceError> for BindError {
    fn from(e: crate::virtio::DeviceError) -> Self {
        Self::Device(e)
    }
}

/// The input device as the device graph sees it. Its state is still in statics, so it cannot
/// be removed and its device is leaked.
struct Instance {
    dev: &'static Device,
}

impl Driver for Instance {
    fn remove(&self) -> Result<(), &'static str> {
        Err("the input driver cannot be removed yet")
    }
}

impl IrqHandler for Instance {
    fn handle(&self) {
        self.dev.ack_interrupt();
        drain();
    }
}

pub fn bind(dev: Device) -> Result<Arc<dyn Driver>, BindError> {
    let dev: &'static Device = Box::leak(Box::new(dev));
    if BOUND.swap(true, Ordering::Relaxed) {
        return Err(BindError::AlreadyBound);
    }
    let dma = dev.dma()?;
    dev.set_bus_master(true);
    let input = dev
        .transport()
        .map_err(BindError::from)
        .and_then(|t| Input::new(t, &dma).map_err(BindError::Driver));
    let input = match input {
        Ok(input) => input,
        Err(e) => {
            dev.set_bus_master(false);
            if let Some(domain) = dma.domain() {
                let _ = crate::iommu::detach(domain);
            }
            return Err(e);
        }
    };
    kprintln!(
        "  input      : {} {} event buffers posted{}",
        dev.label,
        input.posted(),
        match dma.domain() {
            Some(d) => alloc::format!(", DMA through IOMMU stream {:#x}", d.stream()),
            None => alloc::string::String::new(),
        }
    );
    // The interrupt handler pushes into the queue: reserve it now so that never allocates.
    if QUEUE
        .with(|q| q.events.try_reserve_exact(QUEUE_CAP))
        .is_err()
    {
        dev.set_bus_master(false);
        return Err(BindError::NoMemory);
    }
    DEVICE.with(|d| *d = Some(input));
    let instance = Arc::new(Instance { dev });
    dev.attach(instance.clone())?;
    Ok(instance)
}

/// Moves the device's events into the queue and wakes the reader. Interrupt context.
fn drain() {
    let now = kcore::timer::counter();
    let mut drained = 0;
    DEVICE.with(|d| {
        if let Some(input) = d {
            // A device error leaves the remaining events in the ring; the next interrupt
            // retries.
            drained = input
                .drain(|event| {
                    QUEUE.with(|q| {
                        if q.events.len() < QUEUE_CAP {
                            q.events.push_back(Stamped {
                                event,
                                counter: now,
                            });
                        } else {
                            q.dropped += 1;
                        }
                    })
                })
                .unwrap_or(0);
        }
    });
    if drained > 0
        && let Some(tid) = QUEUE.with(|q| q.reader.take())
    {
        sched::unpark(tid);
    }
}

/// Why [`read`] gave nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    NoDevice,
    /// The buffer for the events could not be allocated. Nothing was taken from the queue.
    NoMemory,
}

pub fn is_present() -> bool {
    DEVICE.with(|d| d.is_some())
}

/// Moves up to `max` queued events into `out`. With none queued, sleeps until one arrives
/// (or a wake-up such as a kill) and returns what is there then, possibly nothing.
pub fn read(out: &mut Vec<Stamped>, max: usize) -> Result<usize, ReadError> {
    if !is_present() {
        return Err(ReadError::NoDevice);
    }
    if max == 0 {
        return Ok(0);
    }
    // Everything that can fail happens before an event leaves the queue, and outside its lock.
    out.try_reserve(max).map_err(|_| ReadError::NoMemory)?;
    for attempt in 0..2 {
        let me = sched::current();
        let n = QUEUE.with(|q| {
            let n = q.events.len().min(max);
            out.extend(q.events.drain(..n));
            q.delivered += n as u64;
            if n == 0 {
                q.reader = me;
            }
            n
        });
        if n > 0 || attempt == 1 || me.is_none() {
            for s in &out[out.len() - n..] {
                if s.event.kind == EV_KEY && s.event.value == PRESS {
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
        sched::park();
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

/// `(posted buffers, delivered, dropped)`.
pub fn stats() -> Option<(u16, u64, u64)> {
    let posted = DEVICE.with(|d| d.as_ref().map(|i| i.posted()))?;
    Some(QUEUE.with(|q| (posted, q.delivered, q.dropped)))
}

/// Test hook (REL-003): queues `n` synthetic key events, as if the device had delivered them.
pub fn test_enqueue(n: usize) {
    let now = kcore::timer::counter();
    QUEUE.with(|q| {
        for i in 0..n.min(QUEUE_CAP.saturating_sub(q.events.len())) {
            q.events.push_back(Stamped {
                event: Event {
                    kind: EV_KEY,
                    code: 30 + i as u16,
                    value: 0,
                },
                counter: now,
            });
        }
    });
}

/// Events waiting in the queue.
pub fn queued() -> usize {
    QUEUE.with(|q| q.events.len())
}
