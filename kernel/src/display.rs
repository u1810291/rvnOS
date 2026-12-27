//! The display: the first virtio GPU (virtio-mmio or virtio-pci), showing one framebuffer.
//!
//! The probe draws the boot splash and flushes it; that flush completing is the `first-frame`
//! timeline mark (metric M3: kernel entry → first frame). The framebuffer is
//! mapped into one process at a time (the compositor, K9): it draws into the pixels directly
//! and asks for a flush. The `fill_rect` system call remains for processes that are not the
//! compositor, and is refused while one owns the framebuffer.

use alloc::boxed::Box;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use virtio_gpu::VirtioGpu;

pub use virtio_gpu::Rect;

use mmio::dma::DmaMemory;

use crate::devices::Driver;
use crate::dma::Buffer;
use crate::interrupts::IrqHandler;
use crate::virtio::{Device, Transport};
use crate::wait::{SleepLock, Waiter, deadline_ms};

type Gpu = VirtioGpu<Transport, Buffer>;

/// Per command; QEMU answers in well under a millisecond.
const TIMEOUT_MS: u64 = 500;
/// Boot splash colours (`0x00RRGGBB`), checked by scripts/test-qemu.sh in a screenshot.
pub const SPLASH_BACKGROUND: u32 = 0x0010_1828;
pub const SPLASH_BAR: u32 = 0x00f0_a030;

/// Set by the first GPU offered, whether or not it starts.
static BOUND: AtomicBool = AtomicBool::new(false);
static GPU: SleepLock<Gpu> = SleepLock::new();
static WAITER: Waiter = Waiter::new();
/// `width << 32 | height`; 0 = no display.
static SIZE: AtomicU64 = AtomicU64::new(0);

/// Why [`fill`] or [`flush`] failed. Recoverable: the syscall layer maps it to an errno
/// (`process.rs::display_errno`), nothing else decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayError {
    /// No display is bound.
    NoDisplay,
    /// The GPU did not complete the command.
    Gpu(virtio_gpu::Error),
}

impl core::fmt::Display for DisplayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoDisplay => f.write_str("no display"),
            Self::Gpu(e) => f.write_str(e.as_str()),
        }
    }
}

impl From<virtio_gpu::Error> for DisplayError {
    fn from(e: virtio_gpu::Error) -> Self {
        Self::Gpu(e)
    }
}

/// Why the display service could not bind its device. Contained: the device stays unbound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    AlreadyBound,
    Device(crate::virtio::DeviceError),
    Gpu(virtio_gpu::Error),
}

impl BindError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AlreadyBound => "only one display is supported",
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

/// The GPU as the device graph sees it. Its state is still in statics, so it cannot be removed
/// and its device is leaked.
struct Instance {
    dev: &'static Device,
}

impl Driver for Instance {
    fn remove(&self) -> Result<(), &'static str> {
        Err("the display driver cannot be removed yet")
    }
}

impl IrqHandler for Instance {
    fn handle(&self) {
        self.dev.ack_interrupt();
        WAITER.wake();
    }
}

pub fn bind(dev: Device) -> Result<Arc<dyn Driver>, BindError> {
    let dev: &'static Device = Box::leak(Box::new(dev));
    if BOUND.swap(true, Ordering::Relaxed) {
        return Err(BindError::AlreadyBound);
    }
    let instance = Arc::new(Instance { dev });
    dev.attach(instance.clone())?;
    let dma = dev.dma()?;
    dev.set_bus_master(true);
    let deadline = deadline_ms(TIMEOUT_MS);
    let mut wait = || WAITER.step(deadline);
    let gpu = dev
        .transport()
        .map_err(BindError::from)
        .and_then(|t| Gpu::new(t, &dma, &mut wait).map_err(BindError::Gpu));
    let mut gpu = match gpu {
        Ok(gpu) => gpu,
        Err(e) => {
            dev.set_bus_master(false);
            if let Some(domain) = dma.domain() {
                let _ = crate::iommu::detach(domain);
            }
            return Err(e);
        }
    };
    let (w, h) = gpu.size();
    gpu.fill_rect(Rect::new(0, 0, w, h), SPLASH_BACKGROUND);
    gpu.fill_rect(Rect::new(w / 3, h / 2 - h / 48, w / 3, h / 24), SPLASH_BAR);
    gpu.flush(Rect::new(0, 0, w, h), &mut wait)
        .map_err(BindError::Gpu)?;
    crate::timeline::mark("first-frame");
    kprintln!(
        "  display    : {} {}x{}, first frame {} us after kernel entry (M3){}",
        dev.label,
        w,
        h,
        crate::timeline::since_entry_us("first-frame"),
        match dma.domain() {
            Some(d) => alloc::format!(", DMA through IOMMU stream {:#x}", d.stream()),
            None => alloc::string::String::new(),
        }
    );
    SIZE.store(u64::from(w) << 32 | u64::from(h), Ordering::Relaxed);
    GPU.install(gpu);
    Ok(instance)
}

/// `(width, height)`, or `None` without a display.
pub fn size() -> Option<(u32, u32)> {
    let s = SIZE.load(Ordering::Relaxed);
    (s != 0).then_some(((s >> 32) as u32, s as u32))
}

/// Fills `rect` (clipped to the screen) with `color` and shows it.
pub fn fill(rect: Rect, color: u32) -> Result<(), DisplayError> {
    let mut gpu = GPU.lock().ok_or(DisplayError::NoDisplay)?;
    gpu.fill_rect(rect, color);
    WAITER.arm();
    let deadline = deadline_ms(TIMEOUT_MS);
    Ok(gpu.flush(rect, &mut || WAITER.step(deadline))?)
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

pub fn framebuffer() -> Option<Framebuffer> {
    let gpu = GPU.lock()?;
    let (mem, width, _height) = gpu.framebuffer()?;
    Some(Framebuffer {
        phys: mem.phys(),
        bytes: mem.size(),
        width,
    })
}

/// Shows `rect` (clipped) of the framebuffer, which a process has drawn into directly.
pub fn flush(rect: Rect) -> Result<(), DisplayError> {
    let mut gpu = GPU.lock().ok_or(DisplayError::NoDisplay)?;
    WAITER.arm();
    let deadline = deadline_ms(TIMEOUT_MS);
    Ok(gpu.flush(rect, &mut || WAITER.step(deadline))?)
}

/// The framebuffer pixel at `(x, y)`.
pub fn pixel(x: u32, y: u32) -> Option<u32> {
    GPU.lock()?.pixel(x, y)
}

/// Bus address the GPU uses for its framebuffer (an IOVA behind an IOMMU).
pub fn framebuffer_bus_address() -> Option<u64> {
    GPU.lock()?.framebuffer_bus_address()
}
