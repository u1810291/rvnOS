//! The disk: the first virtio block device.
//!
//! Requests run one at a time under a [`SleepLock`]: the caller starts a request, then sleeps
//! until the device interrupt (or spins, before the scheduler runs). A request that takes
//! longer than [`TIMEOUT_MS`] is abandoned and the device reset, so it cannot write into the
//! bounce buffer later; the disk is then out of service.

use core::sync::atomic::{AtomicU64, Ordering};

use devgraph::ProbeError;
use kcore::dma::{DmaBuffer, FrameDma};
use kcore::sync::BootCell;
use mmio::MmioRegion;
pub use virtio_blk::SECTOR_SIZE;
use virtio_blk::{Kind, MAX_SECTORS, VirtioBlk};

use crate::devices::Probe;
use crate::wait::{SleepLock, Waiter, deadline_ms};

type Blk = VirtioBlk<&'static MmioRegion, DmaBuffer>;

const TIMEOUT_MS: u64 = 1000;

static REGS: BootCell<MmioRegion> = BootCell::new();
static DISK: SleepLock<Blk> = SleepLock::new();
static WAITER: Waiter = Waiter::new();
static CAPACITY: AtomicU64 = AtomicU64::new(0);

pub fn probe(p: &Probe, io: MmioRegion) -> Result<(), ProbeError> {
    if REGS.get().is_some() {
        return Err(ProbeError::Failed("only one disk is supported"));
    }
    let regs = REGS.set(io);
    let blk = Blk::new(regs, &FrameDma).map_err(|e| ProbeError::Failed(e.as_str()))?;
    crate::interrupts::register_irq(p.node, 0, on_irq)?;
    kprintln!(
        "  disk       : {} {} sectors ({} KiB){}{}",
        p.node.path(),
        blk.capacity(),
        blk.capacity() * SECTOR_SIZE as u64 / 1024,
        if blk.read_only() { ", read-only" } else { "" },
        if blk.can_flush() { ", flush" } else { "" }
    );
    CAPACITY.store(blk.capacity(), Ordering::Relaxed);
    DISK.install(blk);
    Ok(())
}

fn on_irq() {
    if let Some(regs) = REGS.get() {
        virtio_mmio::transport::ack_interrupt(regs);
    }
    WAITER.wake();
}

/// Size in 512-byte sectors (`None`: no disk).
pub fn capacity() -> Option<u64> {
    DISK.is_installed()
        .then(|| CAPACITY.load(Ordering::Relaxed))
}

/// Waits for the request just started on `disk`.
fn finish(disk: &mut Blk) -> Result<Kind, &'static str> {
    let deadline = deadline_ms(TIMEOUT_MS);
    loop {
        if let Some(result) = disk.poll() {
            return result.map_err(|e| e.as_str());
        }
        if !WAITER.step(deadline) {
            disk.abandon();
            return Err("request timed out (device reset)");
        }
    }
}

/// Reads whole sectors starting at `sector` into `buf`.
pub fn read(sector: u64, buf: &mut [u8]) -> Result<(), &'static str> {
    if !buf.len().is_multiple_of(SECTOR_SIZE) {
        return Err("length is not whole sectors");
    }
    let mut disk = DISK.lock().ok_or("no disk")?;
    for (i, chunk) in buf.chunks_mut(MAX_SECTORS * SECTOR_SIZE).enumerate() {
        WAITER.arm();
        let at = sector + (i * MAX_SECTORS) as u64;
        disk.start_read(at, chunk.len() / SECTOR_SIZE)
            .map_err(|e| e.as_str())?;
        finish(&mut disk)?;
        disk.read_data(chunk).map_err(|e| e.as_str())?;
    }
    Ok(())
}

/// Writes whole sectors from `data` starting at `sector`.
pub fn write(sector: u64, data: &[u8]) -> Result<(), &'static str> {
    if !data.len().is_multiple_of(SECTOR_SIZE) {
        return Err("length is not whole sectors");
    }
    let mut disk = DISK.lock().ok_or("no disk")?;
    for (i, chunk) in data.chunks(MAX_SECTORS * SECTOR_SIZE).enumerate() {
        WAITER.arm();
        let at = sector + (i * MAX_SECTORS) as u64;
        disk.start_write(at, chunk).map_err(|e| e.as_str())?;
        finish(&mut disk)?;
    }
    Ok(())
}

/// Makes completed writes durable.
pub fn flush() -> Result<(), &'static str> {
    let mut disk = DISK.lock().ok_or("no disk")?;
    WAITER.arm();
    disk.start_flush().map_err(|e| e.as_str())?;
    finish(&mut disk).map(|_| ())
}
