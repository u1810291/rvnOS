//! The virtio GPU driver, for the display class ([`crate::displays`]): every virtio GPU
//! (virtio-mmio or virtio-pci) shows one framebuffer.
//!
//! Each GPU has its own [`Display`] with its own lock, waiter, IOMMU domain and interrupt
//! handler, registered in the class while it is in service.
//!
//! The probe draws the boot splash and flushes it; the first such flush to complete after boot
//! is the `first-frame` timeline mark (metric M3: kernel entry → first frame). A framebuffer is
//! mapped into one process at a time (the compositor, K9): it draws into the pixels directly
//! and asks for a flush. The `fill_rect` system call remains for processes that are not the
//! compositor, and is refused while one owns the framebuffer.
//!
//! A display is one instance of [`Driver`]: removing it gives back its registers and interrupt
//! line. It is refused while a process owns the framebuffer, whose frames would be freed under
//! the process's mapping.

use alloc::string::String;
use alloc::sync::Arc;
use core::any::Any;
use core::sync::atomic::{AtomicU64, Ordering};

use displaydev::{DisplayDevice, Error, Framebuffer, Id, Rect};
use kcore::sync::IrqCell;
use mmio::dma::DmaMemory;
use virtio_gpu::VirtioGpu;

use crate::devices::Driver;
use crate::dma::Buffer;
use crate::interrupts::IrqHandler;
use crate::iommu::Domain;
use crate::virtio::{Device, Parts, Transport};
use crate::wait::{SleepLock, Waiter, deadline_ms};

type Gpu = VirtioGpu<Transport, Buffer>;

/// Per command; QEMU answers in well under a millisecond.
const TIMEOUT_MS: u64 = 500;
/// Boot splash colours (`0x00RRGGBB`), checked by scripts/test-qemu.sh in a screenshot.
pub const SPLASH_BACKGROUND: u32 = 0x0010_1828;
pub const SPLASH_BAR: u32 = 0x00f0_a030;

/// One virtio GPU. The device graph and its interrupt line hold it while it is bound.
pub struct Display {
    /// The driver; absent while out of service. Declared before `dev`, so that it is dropped
    /// (and the device reset) while the device's registers still answer.
    gpu: SleepLock<Gpu>,
    dev: Device,
    domain: IrqCell<Option<Domain>>,
    waiter: Waiter,
    /// `width << 32 | height`.
    size: AtomicU64,
    /// The display's entry in the class registry while it is in service.
    class_id: IrqCell<Option<Id>>,
}

/// Why the display service could not bind a device. Contained: the device stays unbound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    Device(crate::virtio::DeviceError),
    Gpu(virtio_gpu::Error),
}

impl BindError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Device(e) => e.as_str(),
            Self::Gpu(e) => e.as_str(),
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

/// Creates a display for `dev` and puts it in service. A device that fails is not a display at
/// all.
pub fn probe(dev: Device) -> Result<Arc<dyn Driver>, BindError> {
    let display = Arc::new(Display {
        gpu: SleepLock::new(),
        dev,
        domain: IrqCell::new(None),
        waiter: Waiter::new(),
        size: AtomicU64::new(0),
        class_id: IrqCell::new(None),
    });
    display.dev.attach(display.clone())?;
    if let Err(e) = display.start() {
        // The line holds a reference: without this the display and its registers would leak.
        if let Err(release) = display.dev.line.release() {
            kprintln!("  display    : {}: {release}", display.dev.label);
        }
        return Err(e);
    }
    let id = crate::displays::register(display.clone());
    display.class_id.with(|c| *c = Some(id));
    Ok(display)
}

impl Display {
    /// Builds a driver with fresh DMA memory, shows the boot splash and installs it.
    fn start(&self) -> Result<(), BindError> {
        let dma = self.dev.dma()?;
        self.dev.set_bus_master(true);
        let deadline = deadline_ms(TIMEOUT_MS);
        let mut wait = || self.waiter.step(deadline);
        // A probe after boot runs in a thread, which sleeps until the interrupt.
        self.waiter.arm();
        let gpu = self
            .dev
            .transport()
            .map_err(BindError::from)
            .and_then(|t| Gpu::new(t, &dma, &mut wait).map_err(BindError::Gpu))
            .and_then(|mut gpu| {
                let (w, h) = gpu.size();
                gpu.fill_rect(Rect::new(0, 0, w, h), SPLASH_BACKGROUND);
                gpu.fill_rect(Rect::new(w / 3, h / 2 - h / 48, w / 3, h / 24), SPLASH_BAR);
                self.waiter.arm();
                gpu.flush(Rect::new(0, 0, w, h), &mut wait)
                    .map_err(BindError::Gpu)?;
                Ok(gpu)
            });
        let gpu = match gpu {
            Ok(gpu) => gpu,
            Err(e) => {
                // The driver is gone, so the device is reset.
                let _ = self.dev.cut_off(dma.domain());
                return Err(e);
            }
        };
        let (w, h) = gpu.size();
        let first_frame = if crate::timeline::since_entry_us("first-frame") == 0 {
            crate::timeline::mark("first-frame");
            alloc::format!(
                ", first frame {} us after kernel entry (M3)",
                crate::timeline::since_entry_us("first-frame")
            )
        } else {
            String::new()
        };
        kprintln!(
            "  display    : {} {}x{}{first_frame}{}",
            self.dev.label,
            w,
            h,
            match dma.domain() {
                Some(d) => alloc::format!(", DMA through IOMMU stream {:#x}", d.stream()),
                None => String::new(),
            }
        );
        self.size
            .store(u64::from(w) << 32 | u64::from(h), Ordering::Relaxed);
        self.domain.with(|d| *d = dma.domain());
        self.gpu.install(gpu);
        Ok(())
    }
}

impl Driver for Display {
    fn remove(&self) -> Result<(), &'static str> {
        // From here no process can claim the framebuffer.
        let id = self
            .class_id
            .with(|c| *c)
            .filter(|&id| crate::displays::begin_remove(id).is_ok())
            .ok_or("its framebuffer is mapped by a process")?;
        // Waits for the command in progress, which still needs the interrupt.
        let gpu = self.gpu.take();
        if let Err(e) = self.dev.line.release() {
            // A refused removal leaves the display working, where it was.
            if let Some(gpu) = gpu {
                self.gpu.install(gpu);
            }
            crate::displays::cancel_remove(id);
            return Err(e.as_str());
        }
        // Only now that the removal cannot be refused: until here this display stays first, so
        // that no process claims the next one while this one may still stay active. It has no
        // owner to give and no driver to draw with meanwhile. Delisted before returning, as
        // `devices::unbind` then waits for the last reference.
        self.class_id.with(|c| *c = None);
        crate::displays::unregister(id);
        drop(gpu); // the device is reset before its buffers are freed
        if let Err(e) = self.dev.cut_off(self.domain.with(|d| d.take())) {
            // The device is reset and iommu.rs has isolated its context: it is removed.
            kprintln!("  display    : {}: {e}", self.dev.label);
        }
        // The registers go back when the last reference to the display drops.
        Ok(())
    }
}

/// Each display is its own interrupt handler.
impl IrqHandler for Display {
    fn handle(&self) {
        self.dev.ack_interrupt();
        self.waiter.wake();
    }
}

impl DisplayDevice for Display {
    fn path(&self) -> &str {
        &self.dev.path
    }

    fn size(&self) -> (u32, u32) {
        let s = self.size.load(Ordering::Relaxed);
        ((s >> 32) as u32, s as u32)
    }

    fn framebuffer(&self) -> Option<Framebuffer> {
        let gpu = self.gpu.lock()?;
        let (mem, width, _height) = gpu.framebuffer()?;
        Some(Framebuffer {
            phys: mem.phys(),
            bytes: mem.size(),
            width,
        })
    }

    fn fill(&self, rect: Rect, color: u32) -> Result<(), Error> {
        let mut gpu = self.gpu.lock().ok_or(Error::NoDisplay)?;
        gpu.fill_rect(rect, color);
        self.waiter.arm();
        let deadline = deadline_ms(TIMEOUT_MS);
        gpu.flush(rect, &mut || self.waiter.step(deadline))
            .map_err(device_error)
    }

    fn flush(&self, rect: Rect) -> Result<(), Error> {
        let mut gpu = self.gpu.lock().ok_or(Error::NoDisplay)?;
        self.waiter.arm();
        let deadline = deadline_ms(TIMEOUT_MS);
        gpu.flush(rect, &mut || self.waiter.step(deadline))
            .map_err(device_error)
    }

    fn pixel(&self, x: u32, y: u32) -> Option<u32> {
        self.gpu.lock()?.pixel(x, y)
    }
}

fn device_error(e: virtio_gpu::Error) -> Error {
    Error::Device(e.as_str())
}

/// `device` as this driver's [`Display`], for the self-tests; `None` for another kind.
fn concrete(device: Arc<dyn DisplayDevice>) -> Option<Arc<Display>> {
    let any: Arc<dyn Any + Send + Sync> = device;
    any.downcast().ok()
}

/// The active display's [`Parts`], for the self-tests.
pub fn active_parts() -> Option<Parts> {
    let display = concrete(crate::displays::active()?)?;
    Some(Parts {
        line: display.dev.line,
        iommu: display.dev.iommu,
        handler: display,
    })
}

/// Bus address the GPU uses for its framebuffer (an IOVA behind an IOMMU).
pub fn framebuffer_bus_address() -> Option<u64> {
    concrete(crate::displays::drawable()?)?
        .gpu
        .lock()?
        .framebuffer_bus_address()
}
