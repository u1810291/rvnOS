//! The display: every virtio GPU (virtio-mmio or virtio-pci), each showing one framebuffer.
//!
//! Each GPU has its own [`Display`] with its own lock, waiter, IOMMU domain and interrupt
//! handler. The displays in service are listed, and the first one is the active display: what
//! the functions of this module and the system calls use. A display that is bound again goes to
//! the end of the list.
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
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

use kcore::sync::IrqCell;
use virtio_gpu::VirtioGpu;

pub use virtio_gpu::Rect;

use mmio::dma::DmaMemory;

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

/// The displays in service; the first is the active one. A reference to a display is only had
/// from here, so once it is delisted no new one can appear, and [`crate::devices::unbind`] can
/// wait for the last one.
static DISPLAYS: IrqCell<Vec<Arc<Display>>> = IrqCell::new(Vec::new());

/// [`Display::owner`] while no process owns the framebuffer.
const FREE: u64 = 0;
/// [`Display::owner`] while the display is being removed, and after.
const REMOVING: u64 = u64::MAX;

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
    /// The process that owns the framebuffer, [`FREE`] or [`REMOVING`].
    owner: AtomicU64,
}

/// Why [`fill`], [`flush`] or [`claim`] failed. Recoverable: the syscall layer maps it to an errno
/// (`process.rs::display_errno`), nothing else decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayError {
    /// No display is bound.
    NoDisplay,
    /// A process already owns the framebuffer.
    Busy,
    /// The GPU did not complete the command.
    Gpu(virtio_gpu::Error),
}

impl core::fmt::Display for DisplayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoDisplay => f.write_str("no display"),
            Self::Busy => f.write_str("the framebuffer has an owner"),
            Self::Gpu(e) => f.write_str(e.as_str()),
        }
    }
}

impl From<virtio_gpu::Error> for DisplayError {
    fn from(e: virtio_gpu::Error) -> Self {
        Self::Gpu(e)
    }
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
        owner: AtomicU64::new(FREE),
    });
    display.dev.attach(display.clone())?;
    if let Err(e) = display.start() {
        // The line holds a reference: without this the display and its registers would leak.
        if let Err(release) = display.dev.line.release() {
            kprintln!("  display    : {}: {release}", display.dev.label);
        }
        return Err(e);
    }
    let listed = display.clone();
    DISPLAYS.with(|list| list.push(listed));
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

    /// Takes the display off the list.
    fn delist(&self) {
        let gone = DISPLAYS.with(|list| {
            let at = list.iter().position(|d| core::ptr::eq(&**d, self))?;
            Some(list.remove(at))
        });
        drop(gone); // outside the lock
    }
}

impl Driver for Display {
    fn remove(&self) -> Result<(), &'static str> {
        // From here no process can claim the framebuffer.
        self.owner
            .compare_exchange(FREE, REMOVING, Ordering::AcqRel, Ordering::Relaxed)
            .map_err(|_| "its framebuffer is mapped by a process")?;
        // Waits for the command in progress, which still needs the interrupt.
        let gpu = self.gpu.take();
        if let Err(e) = self.dev.line.release() {
            // A refused removal leaves the display working, where it was.
            if let Some(gpu) = gpu {
                self.gpu.install(gpu);
            }
            self.owner.store(FREE, Ordering::Release);
            return Err(e.as_str());
        }
        // Only now that the removal cannot be refused: until here this display stays first, so
        // that no process claims the next one while this one may still stay active. It has no
        // owner to give and no driver to draw with meanwhile. Delisted before returning, as
        // `devices::unbind` then waits for the last reference.
        self.delist();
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

/// The active display. It cannot change while a process owns its framebuffer: an owned display
/// cannot be removed, and displays bound again go to the end of the list.
fn active() -> Option<Arc<Display>> {
    // Returned, so that it is never dropped under the lock.
    DISPLAYS.with(|list| list.first().cloned())
}

/// The active display, for a command to its GPU: none while it is being removed. It is still
/// listed then, and callers queueing for its GPU would starve the removal waiting to take it.
fn drawable() -> Option<Arc<Display>> {
    active().filter(|d| d.owner.load(Ordering::Acquire) != REMOVING)
}

/// Number of displays in service.
pub fn count() -> usize {
    DISPLAYS.with(|list| list.len())
}

/// The paths in the device graph of the displays in service, the active one first.
pub fn paths() -> Vec<String> {
    let displays: Vec<_> = DISPLAYS.with(|list| list.clone());
    displays.iter().map(|d| d.dev.path.clone()).collect()
}

/// The active display's [`Parts`], for the self-tests.
pub fn active_parts() -> Option<Parts> {
    let display = active()?;
    Some(Parts {
        line: display.dev.line,
        iommu: display.dev.iommu,
        handler: display,
    })
}

/// `(width, height)`, or `None` without a display.
pub fn size() -> Option<(u32, u32)> {
    let s = active()?.size.load(Ordering::Relaxed);
    Some(((s >> 32) as u32, s as u32))
}

/// Fills `rect` (clipped to the screen) with `color` and shows it.
pub fn fill(rect: Rect, color: u32) -> Result<(), DisplayError> {
    let display = drawable().ok_or(DisplayError::NoDisplay)?;
    let mut gpu = display.gpu.lock().ok_or(DisplayError::NoDisplay)?;
    gpu.fill_rect(rect, color);
    display.waiter.arm();
    let deadline = deadline_ms(TIMEOUT_MS);
    Ok(gpu.flush(rect, &mut || display.waiter.step(deadline))?)
}

/// Where the framebuffer lives, for mapping into a process.
#[derive(Debug, Clone, Copy)]
pub struct Framebuffer {
    pub phys: u64,
    pub bytes: usize,
    pub width: u32,
}

impl Framebuffer {
    /// Bytes per row (4 bytes per pixel, rows packed).
    pub fn stride(&self) -> u32 {
        self.width * 4
    }
}

/// Makes `pid` the owner of the active display's framebuffer and returns where it lives, for
/// mapping into the process. [`release`] gives it up.
pub fn claim(pid: u64) -> Result<Framebuffer, DisplayError> {
    let display = active().ok_or(DisplayError::NoDisplay)?;
    // Ownership first: from here the display cannot be removed, so the framebuffer stays.
    display
        .owner
        .compare_exchange(FREE, pid, Ordering::AcqRel, Ordering::Relaxed)
        .map_err(|owner| match owner {
            REMOVING => DisplayError::NoDisplay,
            _ => DisplayError::Busy,
        })?;
    let framebuffer = display.gpu.lock().and_then(|gpu| {
        let (mem, width, _height) = gpu.framebuffer()?;
        Some(Framebuffer {
            phys: mem.phys(),
            bytes: mem.size(),
            width,
        })
    });
    framebuffer.ok_or_else(|| {
        release(pid);
        DisplayError::NoDisplay
    })
}

/// Gives up `pid`'s framebuffer, if it has one.
pub fn release(pid: u64) {
    DISPLAYS.with(|list| {
        for display in list.iter() {
            let _ = display
                .owner
                .compare_exchange(pid, FREE, Ordering::AcqRel, Ordering::Relaxed);
        }
    });
}

/// The process that owns the active display's framebuffer, if any.
pub fn owner() -> Option<u64> {
    let owner = active()?.owner.load(Ordering::Acquire);
    (owner != FREE && owner != REMOVING).then_some(owner)
}

/// Shows `rect` (clipped) of the framebuffer, which a process has drawn into directly.
pub fn flush(rect: Rect) -> Result<(), DisplayError> {
    let display = drawable().ok_or(DisplayError::NoDisplay)?;
    let mut gpu = display.gpu.lock().ok_or(DisplayError::NoDisplay)?;
    display.waiter.arm();
    let deadline = deadline_ms(TIMEOUT_MS);
    Ok(gpu.flush(rect, &mut || display.waiter.step(deadline))?)
}

/// The framebuffer pixel at `(x, y)`.
pub fn pixel(x: u32, y: u32) -> Option<u32> {
    drawable()?.gpu.lock()?.pixel(x, y)
}

/// Bus address the GPU uses for its framebuffer (an IOVA behind an IOMMU).
pub fn framebuffer_bus_address() -> Option<u64> {
    drawable()?.gpu.lock()?.framebuffer_bus_address()
}
