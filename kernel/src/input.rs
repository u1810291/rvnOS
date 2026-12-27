//! The virtio input driver, for the input class ([`crate::inputs`]): every virtio input device
//! (virtio-mmio or virtio-pci) feeds the class's event queue.
//!
//! Each device has its own [`InputDevice`] with its own IOMMU domain and interrupt handler. The
//! handler drains the device's events into the queue, stamped with the counter at interrupt
//! time, and wakes the reader.
//!
//! A device is one instance of [`Driver`]: removing it gives back its registers and interrupt
//! line.

use alloc::string::String;
use alloc::sync::Arc;
use core::any::Any;

use inputdev::Id;
use kcore::sync::IrqCell;
use virtio_input::VirtioInput;

use crate::devices::Driver;
use crate::dma::Buffer;
use crate::interrupts::IrqHandler;
use crate::iommu::Domain;
use crate::virtio::{Device, Parts, Transport};

type Input = VirtioInput<Transport, Buffer>;

/// One virtio input device. The device graph and its interrupt line hold it while it is bound.
pub struct InputDevice {
    /// The driver; absent while out of service. Declared before `dev`, so that it is dropped
    /// (and the device reset) while the device's registers still answer.
    input: IrqCell<Option<Input>>,
    dev: Device,
    domain: IrqCell<Option<Domain>>,
    /// The device's entry in the class while it is in service.
    class_id: IrqCell<Option<Id>>,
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
        class_id: IrqCell::new(None),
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
    let id = crate::inputs::register(device.clone());
    device.class_id.with(|c| *c = Some(id));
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
                crate::inputs::reserve().map_err(|_| BindError::NoMemory)?;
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
                    .drain(|event| crate::inputs::push(event, now))
                    .unwrap_or(0);
            }
        });
        if drained > 0 {
            crate::inputs::wake_reader();
        }
    }
}

impl Driver for InputDevice {
    fn remove(&self) -> Result<(), &'static str> {
        // First, as it can be refused: nothing has changed then. It waits for a running handler.
        self.dev.line.release().map_err(|e| e.as_str())?;
        // Delisted before returning, as `devices::unbind` then waits for the last reference.
        if let Some(id) = self.class_id.with(|c| c.take()) {
            crate::inputs::unregister(id);
        }
        let input = self.input.with(|i| i.take());
        drop(input); // the device is reset before its buffers are freed
        if let Err(e) = self.dev.cut_off(self.domain.with(|d| d.take())) {
            // The device is reset and iommu.rs has isolated its context: it is removed.
            kprintln!("  input      : {}: {e}", self.dev.label);
        }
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

impl inputdev::InputDevice for InputDevice {
    fn path(&self) -> &str {
        &self.dev.path
    }

    fn buffers(&self) -> u16 {
        self.input.with(|i| i.as_ref().map_or(0, |i| i.posted()))
    }
}

/// The first device's [`Parts`], for the self-tests; `None` if it is another kind.
pub fn first_parts() -> Option<Parts> {
    let any: Arc<dyn Any + Send + Sync> = crate::inputs::first()?;
    let device = any.downcast::<InputDevice>().ok()?;
    Some(Parts {
        line: device.dev.line,
        iommu: device.dev.iommu,
        handler: device,
    })
}
