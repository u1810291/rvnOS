//! The disk: the first virtio block device (virtio-mmio or virtio-pci).
//!
//! Requests run one at a time under a [`SleepLock`]: the caller starts a request, then sleeps
//! until the device interrupt (or spins, before the scheduler runs). A request that takes
//! longer than [`TIMEOUT_MS`], or that the device fails (NEEDS_RESET), is abandoned and the
//! device reset, so it cannot write into the buffers later; the disk is then out of service
//! until it is rebound ([`unbind`], [`rebind`]).
//!
//! Behind an IOMMU every binding gets a fresh domain; unbinding resets the device, drops the
//! driver (unmapping its buffers) and detaches the domain, so the device reaches nothing
//! until it is bound again.

use core::sync::atomic::{AtomicU64, Ordering};

use kcore::sync::{BootCell, IrqCell};
pub use virtio_blk::SECTOR_SIZE;
use virtio_blk::{Kind, MAX_SECTORS, VirtioBlk};

use crate::dma::{self, Buffer};
use crate::iommu::Domain;
use crate::virtio::{Device, Transport};
use crate::wait::{SleepLock, Waiter, deadline_ms};

type Blk = VirtioBlk<Transport, Buffer>;

const TIMEOUT_MS: u64 = 1000;

static DEV: BootCell<&'static Device> = BootCell::new();
static DISK: SleepLock<Blk> = SleepLock::new();
static DOMAIN: IrqCell<Option<Domain>> = IrqCell::new(None);
static WAITER: Waiter = Waiter::new();
static CAPACITY: AtomicU64 = AtomicU64::new(0);

/// Why a disk operation failed. Recoverable for a request (the caller decides), contained for a
/// bind (the disk stays unbound).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockError {
    /// A disk is already bound.
    AlreadyBound,
    /// No disk device is present.
    NoDisk,
    /// The disk is not in service (after `unbind`).
    NotBound,
    /// A buffer length that is not a whole number of sectors.
    NotWholeSectors,
    /// The request timed out and the device was reset.
    TimedOut,
    /// Setting up the virtio device failed.
    Device(crate::virtio::DeviceError),
    /// The disk driver refused.
    Driver(virtio_blk::Error),
}

impl BlockError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AlreadyBound => "only one disk is supported",
            Self::NoDisk => "no disk",
            Self::NotBound => "no disk bound",
            Self::NotWholeSectors => "length is not whole sectors",
            Self::TimedOut => "request timed out (device reset)",
            Self::Device(e) => e.as_str(),
            Self::Driver(e) => e.as_str(),
        }
    }
}

impl core::fmt::Display for BlockError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<crate::virtio::DeviceError> for BlockError {
    fn from(e: crate::virtio::DeviceError) -> Self {
        Self::Device(e)
    }
}

impl From<virtio_blk::Error> for BlockError {
    fn from(e: virtio_blk::Error) -> Self {
        Self::Driver(e)
    }
}

/// Binds the disk service to `dev` (at boot).
pub fn bind(dev: &'static Device) -> Result<(), BlockError> {
    if DEV.get().is_some() {
        return Err(BlockError::AlreadyBound);
    }
    DEV.set(dev);
    dev.register_irq(on_irq)?;
    attach(dev)
}

/// Builds a driver for `dev` with fresh DMA memory and installs it.
fn attach(dev: &'static Device) -> Result<(), BlockError> {
    let dma = dev.dma()?;
    dev.set_bus_master(true);
    let blk = dev
        .transport()
        .map_err(BlockError::from)
        .and_then(|t| Blk::new(t, &dma).map_err(BlockError::from));
    let blk = match blk {
        Ok(blk) => blk,
        Err(e) => {
            dev.set_bus_master(false);
            if let Some(domain) = dma.domain() {
                let _ = crate::iommu::detach(domain);
            }
            return Err(e);
        }
    };
    kprintln!(
        "  disk       : {} {} sectors ({} KiB){}{}{}",
        dev.label,
        blk.capacity(),
        blk.capacity() * SECTOR_SIZE as u64 / 1024,
        if blk.read_only() { ", read-only" } else { "" },
        if blk.can_flush() { ", flush" } else { "" },
        match dma.domain() {
            Some(d) => alloc::format!(", DMA through IOMMU stream {:#x}", d.stream()),
            None => alloc::string::String::new(),
        }
    );
    CAPACITY.store(blk.capacity(), Ordering::Relaxed);
    DOMAIN.with(|d| *d = dma.domain());
    DISK.install(blk);
    Ok(())
}

fn on_irq() {
    if let Some(dev) = DEV.get() {
        dev.ack_interrupt();
    }
    WAITER.wake();
}

/// Takes the disk out of service: resets the device, frees (and unmaps) its buffers, and
/// detaches its IOMMU domain.
pub fn unbind() -> Result<(), BlockError> {
    let dev = DEV.get().ok_or(BlockError::NoDisk)?;
    let blk = DISK.take().ok_or(BlockError::NotBound)?;
    drop(blk); // transport first: the device is reset before its buffers are freed
    dev.set_bus_master(false);
    match DOMAIN.with(|d| d.take()) {
        Some(domain) => Ok(crate::iommu::detach(domain).map_err(crate::virtio::DeviceError::from)?),
        None => Ok(()),
    }
}

/// Binds the disk again after [`unbind`].
pub fn rebind() -> Result<(), BlockError> {
    attach(DEV.get().ok_or(BlockError::NoDisk)?)
}

/// The disk's IOMMU domain, if it has one.
pub fn domain() -> Option<Domain> {
    DOMAIN.with(|d| *d)
}

/// Size in 512-byte sectors (`None`: no disk).
pub fn capacity() -> Option<u64> {
    DISK.is_installed()
        .then(|| CAPACITY.load(Ordering::Relaxed))
}

/// Waits for the request just started on `disk`.
fn finish(disk: &mut Blk) -> Result<Kind, BlockError> {
    let deadline = deadline_ms(TIMEOUT_MS);
    loop {
        if let Some(result) = disk.poll() {
            return Ok(result?);
        }
        if !WAITER.step(deadline) {
            disk.abandon();
            return Err(BlockError::TimedOut);
        }
    }
}

/// Reads whole sectors starting at `sector` into `buf`.
pub fn read(sector: u64, buf: &mut [u8]) -> Result<(), BlockError> {
    if !buf.len().is_multiple_of(SECTOR_SIZE) {
        return Err(BlockError::NotWholeSectors);
    }
    let mut disk = DISK.lock().ok_or(BlockError::NoDisk)?;
    for (i, chunk) in buf.chunks_mut(MAX_SECTORS * SECTOR_SIZE).enumerate() {
        WAITER.arm();
        let at = sector + (i * MAX_SECTORS) as u64;
        disk.start_read(at, chunk.len() / SECTOR_SIZE)?;
        finish(&mut disk)?;
        disk.read_data(chunk)?;
    }
    Ok(())
}

/// Reads whole sectors from `sector` straight into `target` (no bounce copy) and hands it
/// back with the result. The device writes `target` at its bus address: a buffer it was not
/// given (not mapped in its IOMMU domain) is out of its reach, and the request fails.
pub fn read_into(sector: u64, target: Buffer) -> (Result<(), BlockError>, Option<Buffer>) {
    let Some(mut disk) = DISK.lock() else {
        return (Err(BlockError::NoDisk), Some(target));
    };
    WAITER.arm();
    if let Err((e, target)) = disk.start_read_into(sector, target) {
        return (Err(e.into()), Some(target));
    }
    let result = finish(&mut disk).map(|_| ());
    (result, disk.take_target())
}

/// Writes whole sectors from `data` starting at `sector`.
pub fn write(sector: u64, data: &[u8]) -> Result<(), BlockError> {
    if !data.len().is_multiple_of(SECTOR_SIZE) {
        return Err(BlockError::NotWholeSectors);
    }
    let mut disk = DISK.lock().ok_or(BlockError::NoDisk)?;
    for (i, chunk) in data.chunks(MAX_SECTORS * SECTOR_SIZE).enumerate() {
        WAITER.arm();
        let at = sector + (i * MAX_SECTORS) as u64;
        disk.start_write(at, chunk)?;
        finish(&mut disk)?;
    }
    Ok(())
}

/// Makes completed writes durable.
pub fn flush() -> Result<(), BlockError> {
    let mut disk = DISK.lock().ok_or(BlockError::NoDisk)?;
    WAITER.arm();
    disk.start_flush()?;
    finish(&mut disk).map(|_| ())
}

/// Allocates a buffer the way the disk's own buffers are (for tests).
pub fn allocator() -> dma::Allocator {
    match domain() {
        Some(d) => dma::Allocator::Mapped(d),
        None => dma::Allocator::Direct,
    }
}
