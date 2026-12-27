//! Disks: every virtio block device (virtio-mmio or virtio-pci).
//!
//! Each device has its own [`Disk`] with its own lock, waiter, IOMMU domain and interrupt
//! handler, so disks work independently and at the same time. All of them are in the block
//! class registry (`crate::disks`). The functions of this module act on the primary disk, the
//! first one bound.
//!
//! Requests run one at a time under a [`SleepLock`]: the caller starts a request, then sleeps
//! until the device interrupt (or spins, before the scheduler runs). A request that takes
//! longer than [`TIMEOUT_MS`], or that the device fails (NEEDS_RESET), is abandoned and the
//! device reset, so it cannot write into the buffers later; that disk is then out of service
//! until it is rebound ([`Disk::unbind`], [`Disk::rebind`]).
//!
//! Behind an IOMMU every binding gets a fresh domain; unbinding resets the device, drops the
//! driver (unmapping its buffers) and detaches the domain, so the device reaches nothing
//! until it is bound again.

use alloc::boxed::Box;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use kcore::sync::{BootCell, IrqCell};
pub use virtio_blk::SECTOR_SIZE;
use virtio_blk::{Kind, MAX_SECTORS, VirtioBlk};

use crate::dma::{self, Buffer};
use crate::iommu::Domain;
use crate::virtio::{Device, Transport};
use crate::wait::{SleepLock, Waiter, deadline_ms};

type Blk = VirtioBlk<Transport, Buffer>;

const TIMEOUT_MS: u64 = 1000;

/// The first disk bound. Set during the boot probes, never replaced.
static PRIMARY: BootCell<&'static Disk> = BootCell::new();

/// One virtio disk. Lives for the whole boot (its interrupt handler refers to it), whether or
/// not a driver is installed.
pub struct Disk {
    dev: &'static Device,
    /// The driver; absent while the disk is unbound.
    driver: SleepLock<Blk>,
    domain: IrqCell<Option<Domain>>,
    waiter: Waiter,
    capacity: AtomicU64,
    read_only: AtomicBool,
    /// The disk's entry in the block class registry while it is in service.
    class_id: IrqCell<Option<blockdev::Id>>,
}

/// Why a disk operation failed. Recoverable for a request (the caller decides), contained for a
/// bind (the disk stays unbound).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockError {
    /// This disk is already in service.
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
            Self::AlreadyBound => "disk already bound",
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

/// Creates a disk for `dev` and puts it in service (at boot). The first to succeed is the
/// primary disk; a device that fails is not a disk at all.
pub fn bind(dev: &'static Device) -> Result<(), BlockError> {
    let disk: &'static Disk = Box::leak(Box::new(Disk {
        dev,
        driver: SleepLock::new(),
        domain: IrqCell::new(None),
        waiter: Waiter::new(),
        capacity: AtomicU64::new(0),
        read_only: AtomicBool::new(false),
        class_id: IrqCell::new(None),
    }));
    dev.register_handler(disk)?;
    disk.attach()?;
    if PRIMARY.get().is_none() {
        PRIMARY.set(disk);
    }
    Ok(())
}

impl Disk {
    /// Builds a driver with fresh DMA memory and installs it.
    fn attach(&'static self) -> Result<(), BlockError> {
        let dma = self.dev.dma()?;
        self.dev.set_bus_master(true);
        let blk = self
            .dev
            .transport()
            .map_err(BlockError::from)
            .and_then(|t| Blk::new(t, &dma).map_err(BlockError::from));
        let blk = match blk {
            Ok(blk) => blk,
            Err(e) => {
                self.dev.set_bus_master(false);
                if let Some(domain) = dma.domain() {
                    let _ = crate::iommu::detach(domain);
                }
                return Err(e);
            }
        };
        kprintln!(
            "  disk       : {} {} sectors ({} KiB){}{}{}",
            self.dev.label,
            blk.capacity(),
            blk.capacity() * SECTOR_SIZE as u64 / 1024,
            if blk.read_only() { ", read-only" } else { "" },
            if blk.can_flush() { ", flush" } else { "" },
            match dma.domain() {
                Some(d) => alloc::format!(", DMA through IOMMU stream {:#x}", d.stream()),
                None => alloc::string::String::new(),
            }
        );
        self.capacity.store(blk.capacity(), Ordering::Relaxed);
        self.read_only.store(blk.read_only(), Ordering::Relaxed);
        self.domain.with(|d| *d = dma.domain());
        self.driver.install(blk);
        let id = crate::disks::register(Arc::new(Handle(self)));
        self.class_id.with(|c| *c = Some(id));
        Ok(())
    }

    /// Takes the disk out of service: resets the device, frees (and unmaps) its buffers, and
    /// detaches its IOMMU domain.
    pub fn unbind(&self) -> Result<(), BlockError> {
        // Out of the registry first, so nobody finds a disk that is about to go.
        if let Some(id) = self.class_id.with(|c| c.take()) {
            crate::disks::unregister(id);
        }
        let blk = self.driver.take().ok_or(BlockError::NotBound)?;
        self.teardown(blk)
    }

    /// Takes the disk out of service for good before power-off: makes completed writes
    /// durable, then tears down as [`Disk::unbind`] does, whether or not the flush worked.
    /// The driver is taken out first (waiting for a request in progress), so no write can
    /// slip in between the flush and the disk going away.
    pub fn shutdown(&self) -> Result<(), BlockError> {
        if let Some(id) = self.class_id.with(|c| c.take()) {
            crate::disks::unregister(id);
        }
        let mut blk = self.driver.take().ok_or(BlockError::NotBound)?;
        let flushed = if blk.can_flush() && !blk.read_only() {
            self.waiter.arm();
            blk.start_flush()
                .map_err(BlockError::from)
                .and_then(|()| self.finish(&mut blk).map(|_| ()))
        } else {
            Ok(())
        };
        let torn_down = self.teardown(blk);
        flushed.and(torn_down)
    }

    /// Resets the device by dropping the driver, then cuts it off from memory.
    fn teardown(&self, blk: Blk) -> Result<(), BlockError> {
        drop(blk); // transport first: the device is reset before its buffers are freed
        self.dev.set_bus_master(false);
        match self.domain.with(|d| d.take()) {
            Some(domain) => {
                Ok(crate::iommu::detach(domain).map_err(crate::virtio::DeviceError::from)?)
            }
            None => Ok(()),
        }
    }

    /// Binds the disk again after [`Disk::unbind`].
    pub fn rebind(&'static self) -> Result<(), BlockError> {
        if self.driver.is_installed() {
            return Err(BlockError::AlreadyBound);
        }
        self.attach()
    }

    /// The disk's IOMMU domain, if it has one.
    pub fn domain(&self) -> Option<Domain> {
        self.domain.with(|d| *d)
    }

    /// Size in 512-byte sectors (`None`: not in service).
    pub fn capacity(&self) -> Option<u64> {
        self.driver
            .is_installed()
            .then(|| self.capacity.load(Ordering::Relaxed))
    }

    /// Waits for the request just started on `disk`.
    fn finish(&self, disk: &mut Blk) -> Result<Kind, BlockError> {
        let deadline = deadline_ms(TIMEOUT_MS);
        loop {
            if let Some(result) = disk.poll() {
                return Ok(result?);
            }
            if !self.waiter.step(deadline) {
                disk.abandon();
                return Err(BlockError::TimedOut);
            }
        }
    }

    /// Reads whole sectors starting at `sector` into `buf`.
    pub fn read(&self, sector: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        if !buf.len().is_multiple_of(SECTOR_SIZE) {
            return Err(BlockError::NotWholeSectors);
        }
        let mut disk = self.driver.lock().ok_or(BlockError::NotBound)?;
        for (i, chunk) in buf.chunks_mut(MAX_SECTORS * SECTOR_SIZE).enumerate() {
            self.waiter.arm();
            let at = sector + (i * MAX_SECTORS) as u64;
            disk.start_read(at, chunk.len() / SECTOR_SIZE)?;
            self.finish(&mut disk)?;
            disk.read_data(chunk)?;
        }
        Ok(())
    }

    /// Reads whole sectors from `sector` straight into `target` (no bounce copy) and hands it
    /// back with the result. The device writes `target` at its bus address: a buffer it was not
    /// given (not mapped in its IOMMU domain) is out of its reach, and the request fails.
    pub fn read_into(
        &self,
        sector: u64,
        target: Buffer,
    ) -> (Result<(), BlockError>, Option<Buffer>) {
        let Some(mut disk) = self.driver.lock() else {
            return (Err(BlockError::NotBound), Some(target));
        };
        self.waiter.arm();
        if let Err((e, target)) = disk.start_read_into(sector, target) {
            return (Err(e.into()), Some(target));
        }
        let result = self.finish(&mut disk).map(|_| ());
        (result, disk.take_target())
    }

    /// Writes whole sectors from `data` starting at `sector`.
    pub fn write(&self, sector: u64, data: &[u8]) -> Result<(), BlockError> {
        if !data.len().is_multiple_of(SECTOR_SIZE) {
            return Err(BlockError::NotWholeSectors);
        }
        let mut disk = self.driver.lock().ok_or(BlockError::NotBound)?;
        for (i, chunk) in data.chunks(MAX_SECTORS * SECTOR_SIZE).enumerate() {
            self.waiter.arm();
            let at = sector + (i * MAX_SECTORS) as u64;
            disk.start_write(at, chunk)?;
            self.finish(&mut disk)?;
        }
        Ok(())
    }

    /// Makes completed writes durable.
    pub fn flush(&self) -> Result<(), BlockError> {
        let mut disk = self.driver.lock().ok_or(BlockError::NotBound)?;
        self.waiter.arm();
        disk.start_flush()?;
        self.finish(&mut disk).map(|_| ())
    }
}

/// Each disk is its own interrupt handler.
impl crate::interrupts::IrqHandler for Disk {
    fn handle(&self) {
        self.dev.ack_interrupt();
        self.waiter.wake();
    }
}

fn primary() -> Result<&'static Disk, BlockError> {
    PRIMARY.get().copied().ok_or(BlockError::NoDisk)
}

/// [`Disk::unbind`] on the primary disk.
pub fn unbind() -> Result<(), BlockError> {
    primary()?.unbind()
}

/// [`Disk::rebind`] on the primary disk.
pub fn rebind() -> Result<(), BlockError> {
    primary()?.rebind()
}

/// The primary disk's entry in the block class registry, if it is in service. After a rebind
/// it is not necessarily the first entry.
pub fn primary_handle() -> Option<(blockdev::Id, Arc<dyn blockdev::BlockDevice>)> {
    let id = primary().ok()?.class_id.with(|c| *c)?;
    crate::disks::get(id).map(|d| (id, d))
}

/// The primary disk's IOMMU domain, if it has one.
pub fn domain() -> Option<Domain> {
    primary().ok()?.domain()
}

/// The primary disk's size in 512-byte sectors (`None`: no disk in service).
pub fn capacity() -> Option<u64> {
    primary().ok()?.capacity()
}

/// [`Disk::read`] on the primary disk.
pub fn read(sector: u64, buf: &mut [u8]) -> Result<(), BlockError> {
    primary()?.read(sector, buf)
}

/// [`Disk::read_into`] on the primary disk.
pub fn read_into(sector: u64, target: Buffer) -> (Result<(), BlockError>, Option<Buffer>) {
    match primary() {
        Ok(disk) => disk.read_into(sector, target),
        Err(e) => (Err(e), Some(target)),
    }
}

/// [`Disk::write`] on the primary disk.
pub fn write(sector: u64, data: &[u8]) -> Result<(), BlockError> {
    primary()?.write(sector, data)
}

/// [`Disk::flush`] on the primary disk.
pub fn flush() -> Result<(), BlockError> {
    primary()?.flush()
}

/// Allocates a buffer the way the primary disk's own buffers are (for tests).
pub fn allocator() -> dma::Allocator {
    match domain() {
        Some(d) => dma::Allocator::Mapped(d),
        None => dma::Allocator::Direct,
    }
}

/// A disk as a member of the block device class.
struct Handle(&'static Disk);

impl Handle {
    /// The disk's size, or `NotBound` once it is out of service: a request to a disk that is
    /// gone must say so, not claim its range is wrong (its capacity reads as 0).
    fn in_service(&self) -> Result<u64, blockdev::Error> {
        self.0.capacity().ok_or(blockdev::Error::NotBound)
    }
}

impl From<BlockError> for blockdev::Error {
    fn from(e: BlockError) -> Self {
        match e {
            BlockError::NoDisk | BlockError::NotBound => Self::NotBound,
            BlockError::NotWholeSectors => Self::NotWholeSectors,
            BlockError::TimedOut => Self::TimedOut,
            other => Self::Device(other.as_str()),
        }
    }
}

impl blockdev::BlockDevice for Handle {
    fn capacity(&self) -> u64 {
        self.0.capacity().unwrap_or(0)
    }

    fn read_only(&self) -> bool {
        self.0.read_only.load(Ordering::Relaxed)
    }

    fn read(&self, sector: u64, buf: &mut [u8]) -> Result<(), blockdev::Error> {
        blockdev::check_request(
            self.in_service()?,
            sector,
            buf.len(),
            false,
            self.read_only(),
        )?;
        self.0.read(sector, buf).map_err(Into::into)
    }

    fn write(&self, sector: u64, data: &[u8]) -> Result<(), blockdev::Error> {
        blockdev::check_request(
            self.in_service()?,
            sector,
            data.len(),
            true,
            self.read_only(),
        )?;
        self.0.write(sector, data).map_err(Into::into)
    }

    fn flush(&self) -> Result<(), blockdev::Error> {
        self.0.flush().map_err(Into::into)
    }

    fn shutdown(&self) -> Result<(), blockdev::Error> {
        self.0.shutdown().map_err(Into::into)
    }
}
