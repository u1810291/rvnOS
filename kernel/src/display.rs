//! The display: the first virtio GPU, showing one framebuffer.
//!
//! The probe draws the boot splash and flushes it; that flush completing is the `first-frame`
//! timeline mark (metric M3: kernel entry → first frame). User space draws with the
//! `fill_rect` system call for now; mapping the framebuffer into a compositor process comes
//! with the display service.

use core::sync::atomic::{AtomicU64, Ordering};

use devgraph::ProbeError;
use kcore::dma::{DmaBuffer, FrameDma};
use kcore::sync::BootCell;
use mmio::MmioRegion;
use virtio_gpu::VirtioGpu;

pub use virtio_gpu::Rect;

use crate::devices::Probe;
use crate::wait::{SleepLock, Waiter, deadline_ms};

type Gpu = VirtioGpu<&'static MmioRegion, DmaBuffer>;

/// Per command; QEMU answers in well under a millisecond.
const TIMEOUT_MS: u64 = 500;
/// Boot splash colours (`0x00RRGGBB`), checked by scripts/test-qemu.sh in a screenshot.
pub const SPLASH_BACKGROUND: u32 = 0x0010_1828;
pub const SPLASH_BAR: u32 = 0x00f0_a030;

static REGS: BootCell<MmioRegion> = BootCell::new();
static GPU: SleepLock<Gpu> = SleepLock::new();
static WAITER: Waiter = Waiter::new();
/// `width << 32 | height`; 0 = no display.
static SIZE: AtomicU64 = AtomicU64::new(0);

pub fn probe(p: &Probe, io: MmioRegion) -> Result<(), ProbeError> {
    if REGS.get().is_some() {
        return Err(ProbeError::Failed("only one display is supported"));
    }
    let regs = REGS.set(io);
    crate::interrupts::register_irq(p.node, 0, on_irq)?;
    let deadline = deadline_ms(TIMEOUT_MS);
    let mut wait = || WAITER.step(deadline);
    let mut gpu =
        Gpu::new(regs, &FrameDma, &mut wait).map_err(|e| ProbeError::Failed(e.as_str()))?;
    let (w, h) = gpu.size();
    gpu.fill_rect(Rect::new(0, 0, w, h), SPLASH_BACKGROUND);
    gpu.fill_rect(Rect::new(w / 3, h / 2 - h / 48, w / 3, h / 24), SPLASH_BAR);
    gpu.flush(Rect::new(0, 0, w, h), &mut wait)
        .map_err(|e| ProbeError::Failed(e.as_str()))?;
    crate::timeline::mark("first-frame");
    kprintln!(
        "  display    : {} {}x{}, first frame {} us after kernel entry (M3)",
        p.node.path(),
        w,
        h,
        crate::timeline::since_entry_us("first-frame")
    );
    SIZE.store(u64::from(w) << 32 | u64::from(h), Ordering::Relaxed);
    GPU.install(gpu);
    Ok(())
}

fn on_irq() {
    if let Some(regs) = REGS.get() {
        virtio_mmio::transport::ack_interrupt(regs);
    }
    WAITER.wake();
}

/// `(width, height)`, or `None` without a display.
pub fn size() -> Option<(u32, u32)> {
    let s = SIZE.load(Ordering::Relaxed);
    (s != 0).then_some(((s >> 32) as u32, s as u32))
}

/// Fills `rect` (clipped to the screen) with `color` and shows it.
pub fn fill(rect: Rect, color: u32) -> Result<(), &'static str> {
    let mut gpu = GPU.lock().ok_or("no display")?;
    gpu.fill_rect(rect, color);
    WAITER.arm();
    let deadline = deadline_ms(TIMEOUT_MS);
    gpu.flush(rect, &mut || WAITER.step(deadline))
        .map_err(|e| e.as_str())
}

/// The framebuffer pixel at `(x, y)`.
pub fn pixel(x: u32, y: u32) -> Option<u32> {
    GPU.lock()?.pixel(x, y)
}
