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
//! until it is rebound ([`unbind`], [`rebind`]).
//!
//! A disk is one instance of [`Driver`]: removing it gives back its registers and interrupt
//! line. Behind an IOMMU every binding gets a fresh domain; removing resets the device, drops
//! the driver (unmapping its buffers) and detaches the domain, so the device reaches nothing
//! until it is bound again.

use alloc::string::String;
use alloc::sync::{Arc, Weak};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use kcore::sync::IrqCell;
pub use virtio_blk::SECTOR_SIZE;
use virtio_blk::{Kind, MAX_SECTORS, VirtioBlk};

use crate::devices::{Driver, LifecycleError};
use crate::dma::{self, Buffer};
use crate::interrupts::{IrqHandler, Line};
use crate::iommu::Domain;
use crate::virtio::{Device, Transport};
use crate::wait::{SleepLock, Waiter, deadline_ms};

type Blk = VirtioBlk<Transport, Buffer>;

const TIMEOUT_MS: u64 = 1000;

/// The first disk bound stays the primary device for the whole boot, known by its path: it is
/// the primary again after a rebind.
struct Primary {
    path: String,
    link: Link,
}

static PRIMARY: IrqCell<Option<Primary>> = IrqCell::new(None);

/// The way from outside to one disk, shared by its registry handle and [`PRIMARY`]; empty while
/// the disk is out of service. It is upgraded under the cell's lock, so once it is emptied no
/// new reference can appear, and [`crate::devices::unbind`] can wait for the last one.
type Link = Arc<IrqCell<Weak<Disk>>>;

fn upgrade(link: &Link) -> Option<Arc<Disk>> {
    // Returned, so that it is never dropped under the lock.
    link.with(|disk| disk.upgrade())
}

fn point(link: &Link, disk: Weak<Disk>) {
    let old = link.with(|l| core::mem::replace(l, disk));
    drop(old); // outside the lock
}

/// One virtio disk. The device graph and its interrupt line hold it while it is bound.
pub struct Disk {
    /// The driver; absent once shut down. Declared before `dev`, so that it is dropped (and
    /// the device reset) while the device's registers still answer.
    driver: SleepLock<Blk>,
    dev: Device,
    domain: IrqCell<Option<Domain>>,
    waiter: Waiter,
    capacity: AtomicU64,
    read_only: AtomicBool,
    /// The disk's entry in the block class registry while it is in service.
    class_id: IrqCell<Option<blockdev::Id>>,
    link: Link,
    /// Itself, to fill `link`.
    me: Weak<Disk>,
}

/// Why a disk operation failed. Recoverable for a request (the caller decides), contained for a
/// bind (the disk stays unbound).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockError {
    /// No disk device is present.
    NoDisk,
    /// The disk is not in service (removed or shut down).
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

/// Creates a disk for `dev` and puts it in service. A device that fails is not a disk at all.
pub fn probe(dev: Device) -> Result<Arc<dyn Driver>, BlockError> {
    let disk = Arc::new_cyclic(|me| Disk {
        driver: SleepLock::new(),
        dev,
        domain: IrqCell::new(None),
        waiter: Waiter::new(),
        capacity: AtomicU64::new(0),
        read_only: AtomicBool::new(false),
        class_id: IrqCell::new(None),
        link: Arc::new(IrqCell::new(Weak::new())),
        me: me.clone(),
    });
    disk.dev.attach(disk.clone())?;
    if let Err(e) = disk.start() {
        // The line holds a reference: without this the disk and its registers would leak.
        if let Err(release) = disk.dev.line.release() {
            kprintln!("  disk       : {}: {release}", disk.dev.label);
        }
        return Err(e);
    }
    remember(&disk);
    disk.publish();
    Ok(disk)
}

/// Makes `disk` the primary if there is none yet, or if it is the primary device bound again.
fn remember(disk: &Arc<Disk>) {
    let path = disk.dev.path.clone();
    let link = disk.link.clone();
    // What is replaced or unused drops outside the lock.
    let unused = PRIMARY.with(|p| match p {
        None => {
            *p = Some(Primary { path, link });
            None
        }
        Some(primary) if primary.path == path => {
            let old = core::mem::replace(&mut primary.link, link);
            Some((path, old))
        }
        Some(_) => Some((path, link)),
    });
    drop(unused);
}

impl Disk {
    /// Builds a driver with fresh DMA memory and installs it.
    fn start(&self) -> Result<(), BlockError> {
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
        Ok(())
    }

    /// Lists the disk in the block class registry.
    fn publish(&self) {
        point(&self.link, self.me.clone());
        let id = crate::disks::register(Arc::new(Handle(self.link.clone())));
        self.class_id.with(|c| *c = Some(id));
    }

    /// Takes the disk out of the registry and empties its link, so nobody reaches a disk that
    /// is about to go.
    fn withdraw(&self) {
        point(&self.link, Weak::new());
        if let Some(id) = self.class_id.with(|c| c.take()) {
            crate::disks::unregister(id);
        }
    }

    /// Takes the disk out of service for good before power-off: makes completed writes
    /// durable, then tears down as removing does, whether or not the flush worked. The disk
    /// stays bound in the device graph.
    /// The driver is taken out first (waiting for a request in progress), so no write can
    /// slip in between the flush and the disk going away.
    pub fn shutdown(&self) -> Result<(), BlockError> {
        self.withdraw();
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

impl Driver for Disk {
    fn remove(&self) -> Result<(), &'static str> {
        self.withdraw();
        // Waits for the request in progress, which still needs the interrupt. Already gone
        // after a shutdown.
        let blk = self.driver.take();
        if let Err(e) = self.dev.line.release() {
            // A refused removal leaves the disk working.
            if let Some(blk) = blk {
                self.driver.install(blk);
                self.publish();
            }
            return Err(e.as_str());
        }
        // The registers go back when the last reference to the disk drops.
        if let Some(blk) = blk
            && let Err(e) = self.teardown(blk)
        {
            // The device is reset and iommu.rs has isolated its context: it is removed.
            kprintln!("  disk       : {}: {e}", self.dev.label);
        }
        Ok(())
    }
}

/// Each disk is its own interrupt handler.
impl IrqHandler for Disk {
    fn handle(&self) {
        self.dev.ack_interrupt();
        self.waiter.wake();
    }
}

fn primary() -> Result<Arc<Disk>, BlockError> {
    let link = PRIMARY.with(|p| p.as_ref().map(|p| p.link.clone()));
    upgrade(&link.ok_or(BlockError::NoDisk)?).ok_or(BlockError::NotBound)
}

/// The primary disk's path in the device graph, once a disk has been bound.
pub fn path() -> Option<String> {
    PRIMARY.with(|p| p.as_ref().map(|p| p.path.clone()))
}

/// Removes the primary disk's driver ([`crate::devices::unbind`]).
pub fn unbind() -> Result<(), LifecycleError> {
    crate::devices::unbind(&path().ok_or(LifecycleError::NoDevice)?)
}

/// Binds the primary disk again ([`crate::devices::bind`]).
pub fn rebind() -> Result<(), LifecycleError> {
    crate::devices::bind(&path().ok_or(LifecycleError::NoDevice)?)
}

/// The primary disk's entry in the block class registry, if it is in service. After a rebind
/// it is not necessarily the first entry.
pub fn primary_handle() -> Option<(blockdev::Id, Arc<dyn blockdev::BlockDevice>)> {
    let id = primary().ok()?.class_id.with(|c| *c)?;
    crate::disks::get(id).map(|d| (id, d))
}

/// What the self-tests of refused removals and failed probes take hold of.
pub struct Parts {
    pub line: Line,
    /// The disk's handler on `line`. Drop it before [`unbind`], which waits for it.
    pub handler: Arc<dyn IrqHandler>,
    /// The IOMMU (phandle) and stream of the disk's DMA.
    pub iommu: Option<(u32, u32)>,
}

/// The primary disk's [`Parts`].
pub fn primary_parts() -> Option<Parts> {
    let disk = primary().ok()?;
    Some(Parts {
        line: disk.dev.line,
        iommu: disk.dev.iommu,
        handler: disk,
    })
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

/// A disk as a member of the block device class. It does not keep a removed disk (and the
/// claim on its registers) alive.
struct Handle(Link);

impl Handle {
    fn disk(&self) -> Result<Arc<Disk>, blockdev::Error> {
        upgrade(&self.0).ok_or(blockdev::Error::NotBound)
    }
}

/// The disk's size, or `NotBound` once it is out of service: a request to a disk that is gone
/// must say so, not claim its range is wrong (its capacity reads as 0).
fn in_service(disk: &Disk) -> Result<u64, blockdev::Error> {
    disk.capacity().ok_or(blockdev::Error::NotBound)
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
        self.disk().ok().and_then(|d| d.capacity()).unwrap_or(0)
    }

    fn read_only(&self) -> bool {
        self.disk()
            .is_ok_and(|d| d.read_only.load(Ordering::Relaxed))
    }

    fn read(&self, sector: u64, buf: &mut [u8]) -> Result<(), blockdev::Error> {
        let disk = self.disk()?;
        blockdev::check_request(
            in_service(&disk)?,
            sector,
            buf.len(),
            false,
            disk.read_only.load(Ordering::Relaxed),
        )?;
        disk.read(sector, buf).map_err(Into::into)
    }

    fn write(&self, sector: u64, data: &[u8]) -> Result<(), blockdev::Error> {
        let disk = self.disk()?;
        blockdev::check_request(
            in_service(&disk)?,
            sector,
            data.len(),
            true,
            disk.read_only.load(Ordering::Relaxed),
        )?;
        disk.write(sector, data).map_err(Into::into)
    }

    fn flush(&self) -> Result<(), blockdev::Error> {
        self.disk()?.flush().map_err(Into::into)
    }

    fn shutdown(&self) -> Result<(), blockdev::Error> {
        self.disk()?.shutdown().map_err(Into::into)
    }
}
