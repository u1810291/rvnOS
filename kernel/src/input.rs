//! Input: every virtio input device (virtio-mmio or virtio-pci), delivered to user space
//! through one event queue.
//!
//! Each device has its own [`InputDevice`] with its own IOMMU domain and interrupt handler. The
//! handler drains the device's events into the bounded queue, stamped with the counter at
//! interrupt time, and wakes the reader. When the queue is full, new events are dropped and
//! counted.
//!
//! One thread reads at a time (the `read_input` system call). A reader that goes to sleep while
//! another one sleeps takes its place and wakes it: the displaced one returns with nothing, as
//! after any wake-up. When the last device is removed the sleeping reader is woken and told
//! there is no device, after whatever was still queued has been delivered.
//!
//! A device is one instance of [`Driver`]: removing it gives back its registers and interrupt
//! line.
//!
//! Metric M4 in QEMU (key press → response on screen): when a key press is handed to user
//! space, its interrupt time is kept until the next frame user space flushes, and the
//! difference is printed as `METRIC M4`. On the Pixel the same path starts at a touch-down.

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

use kcore::sync::IrqCell;
use virtio_input::{EV_KEY, Event, VirtioInput};

use crate::devices::Driver;
use crate::dma::Buffer;
use crate::interrupts::IrqHandler;
use crate::iommu::Domain;
use crate::sched::{self, Tid};
use crate::virtio::{Device, Parts, Transport};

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
    /// Devices in service. Kept with `reader`, so that no reader can find a device, miss its
    /// removal and then sleep for good.
    devices: usize,
    delivered: u64,
    dropped: u64,
}

/// The devices in service. A reference to one is only had from here, so once it is delisted no
/// new one can appear, and [`crate::devices::unbind`] can wait for the last one.
static INPUTS: IrqCell<Vec<Arc<InputDevice>>> = IrqCell::new(Vec::new());
static QUEUE: IrqCell<Queue> = IrqCell::new(Queue {
    events: VecDeque::new(),
    reader: None,
    devices: 0,
    delivered: 0,
    dropped: 0,
});
/// Counter value of the oldest key press given to user space and not yet answered by a
/// frame (0 = none).
static PENDING_PRESS: AtomicU64 = AtomicU64::new(0);

/// One virtio input device. The device graph and its interrupt line hold it while it is bound.
pub struct InputDevice {
    /// The driver; absent while out of service. Declared before `dev`, so that it is dropped
    /// (and the device reset) while the device's registers still answer.
    input: IrqCell<Option<Input>>,
    dev: Device,
    domain: IrqCell<Option<Domain>>,
}

/// Why the input service could not bind a device. Contained: the device stays unbound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    /// No memory for the event queue.
    NoMemory,
    Device(crate::virtio::DeviceError),
    Driver(virtio_input::Error),
}

impl BindError {
    pub fn as_str(&self) -> &'static str {
        match self {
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

/// Creates an input device for `dev` and puts it in service. A device that fails is not an
/// input device at all.
pub fn probe(dev: Device) -> Result<Arc<dyn Driver>, BindError> {
    let device = Arc::new(InputDevice {
        input: IrqCell::new(None),
        dev,
        domain: IrqCell::new(None),
    });
    device.dev.attach(device.clone())?;
    if let Err(e) = device.start() {
        // The line holds a reference: without this the device and its registers would leak.
        if let Err(release) = device.dev.line.release() {
            kprintln!("  input      : {}: {release}", device.dev.label);
        }
        return Err(e);
    }
    // An interrupt taken before the driver was installed was acknowledged with nothing to
    // drain, and an edge-triggered line (QEMU `virt`'s virtio-mmio slots) does not raise it
    // again for the same events.
    device.drain();
    let listed = device.clone();
    INPUTS.with(|list| list.push(listed));
    QUEUE.with(|q| q.devices += 1);
    Ok(device)
}

impl InputDevice {
    /// Builds a driver with fresh DMA memory and installs it.
    fn start(&self) -> Result<(), BindError> {
        let dma = self.dev.dma()?;
        self.dev.set_bus_master(true);
        let input = self
            .dev
            .transport()
            .map_err(BindError::from)
            .and_then(|t| Input::new(t, &dma).map_err(BindError::Driver))
            .and_then(|input| {
                // The interrupt handler pushes into the queue: reserve it now so that never
                // allocates. Once reserved it stays, so a later binding allocates nothing.
                QUEUE
                    .with(|q| q.events.try_reserve_exact(QUEUE_CAP - q.events.len()))
                    .map_err(|_| BindError::NoMemory)?;
                Ok(input)
            });
        let input = match input {
            Ok(input) => input,
            Err(e) => {
                // The driver is gone, so the device is reset.
                let _ = self.dev.cut_off(dma.domain());
                return Err(e);
            }
        };
        kprintln!(
            "  input      : {} {} event buffers posted{}",
            self.dev.label,
            input.posted(),
            match dma.domain() {
                Some(d) => alloc::format!(", DMA through IOMMU stream {:#x}", d.stream()),
                None => String::new(),
            }
        );
        self.domain.with(|d| *d = dma.domain());
        self.input.with(|i| *i = Some(input));
        Ok(())
    }

    /// Moves the device's events into the queue and wakes the reader. Interrupt context, and
    /// once from the probe.
    fn drain(&self) {
        let now = kcore::timer::counter();
        let mut drained = 0;
        self.input.with(|d| {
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
        if drained > 0 {
            wake(QUEUE.with(|q| q.reader.take()));
        }
    }
}

impl Driver for InputDevice {
    fn remove(&self) -> Result<(), &'static str> {
        // First, as it can be refused: nothing has changed then. It waits for a running handler.
        self.dev.line.release().map_err(|e| e.as_str())?;
        let gone = INPUTS.with(|list| {
            let at = list.iter().position(|d| core::ptr::eq(&**d, self))?;
            Some(list.remove(at))
        });
        drop(gone); // outside the lock
        let input = self.input.with(|i| i.take());
        drop(input); // the device is reset before its buffers are freed
        if let Err(e) = self.dev.cut_off(self.domain.with(|d| d.take())) {
            // The device is reset and iommu.rs has isolated its context: it is removed.
            kprintln!("  input      : {}: {e}", self.dev.label);
        }
        let reader = QUEUE.with(|q| {
            q.devices -= 1;
            (q.devices == 0).then(|| q.reader.take()).flatten()
        });
        wake(reader);
        // The registers go back when the last reference to the device drops.
        Ok(())
    }
}

/// Each device is its own interrupt handler.
impl IrqHandler for InputDevice {
    fn handle(&self) {
        self.dev.ack_interrupt();
        self.drain();
    }
}

/// Unparks a reader taken out of the queue. Call with no lock held.
fn wake(reader: Option<Tid>) {
    if let Some(tid) = reader {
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
    QUEUE.with(|q| q.devices > 0)
}

/// Moves up to `max` queued events into `out`. With none queued, sleeps until one arrives
/// (or a wake-up such as a kill, or another reader taking the place) and returns what is there
/// then, possibly nothing. What is queued is delivered even when no device is left; only then
/// is it [`ReadError::NoDevice`]. `max` 0 asks whether there is a device.
pub fn read(out: &mut Vec<Stamped>, max: usize) -> Result<usize, ReadError> {
    if max == 0 {
        return is_present().then_some(0).ok_or(ReadError::NoDevice);
    }
    // Everything that can fail happens before an event leaves the queue, and outside its lock.
    out.try_reserve(max).map_err(|_| ReadError::NoMemory)?;
    let me = sched::current();
    for attempt in 0..2 {
        let mut displaced = None;
        // Looking for a device and registering to be woken are one step: a removal comes
        // either before both or after both.
        let n = QUEUE.with(|q| {
            let n = q.events.len().min(max);
            out.extend(q.events.drain(..n));
            q.delivered += n as u64;
            if n == 0 && q.devices == 0 {
                return Err(ReadError::NoDevice);
            }
            if n == 0 && attempt == 0 {
                displaced = core::mem::replace(&mut q.reader, me).filter(|&t| Some(t) != me);
            } else if q.reader == me {
                q.reader = None;
            }
            Ok(n)
        })?;
        wake(displaced);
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

/// `(posted buffers, delivered, dropped)`, the buffers summed over the devices; `None` with
/// no device.
pub fn stats() -> Option<(u16, u64, u64)> {
    let devices = INPUTS.with(|list| list.clone());
    if devices.is_empty() {
        return None;
    }
    let posted = devices
        .iter()
        .map(|d| d.input.with(|i| i.as_ref().map_or(0, |i| i.posted())))
        .sum();
    Some(QUEUE.with(|q| (posted, q.delivered, q.dropped)))
}

/// The paths in the device graph of the devices in service.
pub fn paths() -> Vec<String> {
    let devices = INPUTS.with(|list| list.clone());
    devices.iter().map(|d| d.dev.path.clone()).collect()
}

/// The first device's [`Parts`], for the self-tests.
pub fn first_parts() -> Option<Parts> {
    let device = INPUTS.with(|list| list.first().cloned())?;
    Some(Parts {
        line: device.dev.line,
        iommu: device.dev.iommu,
        handler: device,
    })
}

/// The thread registered to be woken, for the self-tests.
pub fn waiting_reader() -> Option<Tid> {
    QUEUE.with(|q| q.reader)
}

/// How many events the queue can hold without allocating, for the self-tests.
pub fn queue_capacity() -> usize {
    QUEUE.with(|q| q.events.capacity())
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
