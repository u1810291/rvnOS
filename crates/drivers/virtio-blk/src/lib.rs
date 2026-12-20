//! virtio block device (VIRTIO 1.2 §5.2; constants as Linux v6.12
//! `include/uapi/linux/virtio_blk.h`).
//!
//! One request is in flight at a time. Data goes through a DMA bounce buffer owned by the
//! driver, so callers pass ordinary slices and never hand their own memory to the device.
//! The interface is start/poll: [`VirtioBlk::start_read`] and friends queue a request,
//! [`VirtioBlk::poll`] reports its completion, and the kernel decides how to wait (polling
//! at boot, sleeping on the interrupt later).
//!
//! Request layout (§5.2.6): a device-readable header `le32 type, le32 reserved, le64 sector`,
//! the data (device-writable for reads, readable for writes), then one device-writable
//! status byte. Sectors are always 512 bytes, whatever the device's `blk_size` (§5.2.4).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use mmio::Io;
use mmio::dma::{DmaAllocator, DmaMemory};
use virtio_mmio::{Buffer, Transport, Virtqueue};

pub const DEVICE_ID: u32 = 2;
pub const SECTOR_SIZE: usize = 512;
/// Largest transfer one request carries (size of the bounce buffer).
pub const MAX_SECTORS: usize = 128;

const F_RO: u64 = 1 << 5;
const F_FLUSH: u64 = 1 << 9;

const T_IN: u32 = 0;
const T_OUT: u32 = 1;
const T_FLUSH: u32 = 4;

const S_OK: u8 = 0;
const S_IOERR: u8 = 1;
const S_UNSUPP: u8 = 2;

/// Config offset of `le64 capacity` (in 512-byte sectors).
const CFG_CAPACITY: usize = 0;

const QUEUE_SIZE: u16 = 16;
/// Bounce-buffer layout: header, status byte, then the data from a sector boundary.
const HEADER: usize = 0;
const STATUS: usize = 16;
const DATA: usize = SECTOR_SIZE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Transport(virtio_mmio::Error),
    NotABlockDevice(u32),
    /// Sector range beyond the end of the disk.
    OutOfRange,
    /// Zero sectors, more than [`MAX_SECTORS`], or a length that is not whole sectors.
    BadLength,
    ReadOnly,
    /// The device does not support flushing.
    NoFlush,
    /// A request is already in flight.
    Busy,
    /// The device reported VIRTIO_BLK_S_IOERR.
    IoError,
    /// The device reported VIRTIO_BLK_S_UNSUPP.
    Unsupported,
    /// The device returned an unknown status byte.
    BadStatus(u8),
    /// A request was abandoned and the device reset: the driver is out of service.
    Broken,
}

impl From<virtio_mmio::Error> for Error {
    fn from(e: virtio_mmio::Error) -> Self {
        Error::Transport(e)
    }
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Error::Transport(e) => e.as_str(),
            Error::NotABlockDevice(_) => "not a block device",
            Error::OutOfRange => "sector out of range",
            Error::BadLength => "bad transfer length",
            Error::ReadOnly => "device is read-only",
            Error::NoFlush => "device cannot flush",
            Error::Busy => "request in flight",
            Error::IoError => "I/O error",
            Error::Unsupported => "request unsupported",
            Error::BadStatus(_) => "unknown status",
            Error::Broken => "device reset after a timeout",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Read,
    Write,
    Flush,
}

#[derive(Debug, Clone, Copy)]
struct Inflight {
    head: u16,
    kind: Kind,
    sectors: usize,
}

/// Field order matters: `transport` drops first, resetting the device before the DMA
/// buffers are freed.
pub struct VirtioBlk<I: Io, M: DmaMemory> {
    transport: Transport<I>,
    queue: Virtqueue<M>,
    buf: M,
    capacity: u64,
    read_only: bool,
    can_flush: bool,
    inflight: Option<Inflight>,
    /// Sectors held by the bounce buffer after the last completed read.
    ready: usize,
    broken: bool,
}

impl<I: Io, M: DmaMemory> VirtioBlk<I, M> {
    /// Initialises the device behind `io`, with DMA memory from `alloc`.
    pub fn new<A: DmaAllocator<Memory = M>>(io: I, alloc: &A) -> Result<Self, Error> {
        let transport = Transport::new(io)?;
        if transport.device_id() != DEVICE_ID {
            return Err(Error::NotABlockDevice(transport.device_id()));
        }
        let features = transport.negotiate(F_RO | F_FLUSH)?;
        let size = transport.queue_size(0, QUEUE_SIZE)?;
        let queue = Virtqueue::new(alloc, size)?;
        let buf = alloc
            .alloc(DATA + MAX_SECTORS * SECTOR_SIZE)
            .ok_or(virtio_mmio::Error::OutOfMemory)?;
        // From here an error drops `blk`, which resets the device before freeing the queue.
        let mut blk = Self {
            transport,
            queue,
            buf,
            capacity: 0,
            read_only: features & F_RO != 0,
            can_flush: features & F_FLUSH != 0,
            inflight: None,
            ready: 0,
            broken: false,
        };
        blk.transport.attach_queue(0, &blk.queue)?;
        blk.capacity = blk.transport.config64(CFG_CAPACITY)?;
        blk.transport.driver_ok();
        Ok(blk)
    }

    /// Gives up on the in-flight request (the caller's deadline passed): the device is reset,
    /// so it no longer touches the buffers, and every later request fails with
    /// [`Error::Broken`].
    pub fn abandon(&mut self) {
        let _ = self.transport.reset();
        self.inflight = None;
        self.ready = 0;
        self.broken = true;
    }

    /// Size in 512-byte sectors.
    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    pub fn can_flush(&self) -> bool {
        self.can_flush
    }

    pub fn busy(&self) -> bool {
        self.inflight.is_some()
    }

    fn check(&self, sector: u64, sectors: usize) -> Result<(), Error> {
        if self.broken {
            return Err(Error::Broken);
        }
        if self.inflight.is_some() {
            return Err(Error::Busy);
        }
        if sectors == 0 || sectors > MAX_SECTORS {
            return Err(Error::BadLength);
        }
        let end = sector
            .checked_add(sectors as u64)
            .ok_or(Error::OutOfRange)?;
        if end > self.capacity {
            return Err(Error::OutOfRange);
        }
        Ok(())
    }

    fn submit(&mut self, kind: Kind, sector: u64, sectors: usize) -> Result<(), Error> {
        let (ty, data_writable) = match kind {
            Kind::Read => (T_IN, true),
            Kind::Write => (T_OUT, false),
            Kind::Flush => (T_FLUSH, false),
        };
        self.buf.write32(HEADER, ty);
        self.buf.write32(HEADER + 4, 0);
        self.buf.write64(HEADER + 8, sector);
        self.buf.fill(STATUS, 1, 0xff);
        let base = self.buf.bus_address();
        let header = Buffer::readable(base + HEADER as u64, 16);
        let status = Buffer::writable(base + STATUS as u64, 1);
        let data = Buffer {
            addr: base + DATA as u64,
            len: (sectors * SECTOR_SIZE) as u32,
            device_writes: data_writable,
        };
        let head = if kind == Kind::Flush {
            self.queue.add(&[header, status])?
        } else {
            self.queue.add(&[header, data, status])?
        };
        self.inflight = Some(Inflight {
            head,
            kind,
            sectors,
        });
        self.ready = 0;
        self.transport.notify(0);
        Ok(())
    }

    /// Starts reading `sectors` sectors from `sector`; [`Self::read_data`] copies them out
    /// once [`Self::poll`] reports success.
    pub fn start_read(&mut self, sector: u64, sectors: usize) -> Result<(), Error> {
        self.check(sector, sectors)?;
        self.submit(Kind::Read, sector, sectors)
    }

    /// Starts writing `data` (whole sectors) at `sector`.
    pub fn start_write(&mut self, sector: u64, data: &[u8]) -> Result<(), Error> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        if !data.len().is_multiple_of(SECTOR_SIZE) {
            return Err(Error::BadLength);
        }
        let sectors = data.len() / SECTOR_SIZE;
        self.check(sector, sectors)?;
        self.buf.write_bytes(DATA, data);
        self.submit(Kind::Write, sector, sectors)
    }

    /// Starts a cache flush: completed writes are durable once it succeeds.
    pub fn start_flush(&mut self) -> Result<(), Error> {
        if self.broken {
            return Err(Error::Broken);
        }
        if !self.can_flush {
            return Err(Error::NoFlush);
        }
        if self.inflight.is_some() {
            return Err(Error::Busy);
        }
        self.submit(Kind::Flush, 0, 0)
    }

    /// Acknowledges the device interrupt (returns the causes).
    pub fn ack_interrupt(&self) -> u32 {
        self.transport.ack_interrupt()
    }

    /// Reports the in-flight request's result once the device has finished it.
    pub fn poll(&mut self) -> Option<Result<Kind, Error>> {
        let inflight = self.inflight?;
        let used = match self.queue.pop_used() {
            Ok(None) => return None,
            Ok(Some(used)) => used,
            Err(e) => {
                self.inflight = None;
                return Some(Err(e.into()));
            }
        };
        if used.head != inflight.head {
            self.inflight = None;
            return Some(Err(virtio_mmio::Error::BadUsedId(used.head.into()).into()));
        }
        self.inflight = None;
        let mut status = [0];
        self.buf.read_bytes(STATUS, &mut status);
        Some(match status[0] {
            S_OK => {
                if inflight.kind == Kind::Read {
                    self.ready = inflight.sectors;
                }
                Ok(inflight.kind)
            }
            S_IOERR => Err(Error::IoError),
            S_UNSUPP => Err(Error::Unsupported),
            other => Err(Error::BadStatus(other)),
        })
    }

    /// Copies out the data of the last successful read (`dst` at most that many sectors).
    pub fn read_data(&self, dst: &mut [u8]) -> Result<(), Error> {
        if dst.len() > self.ready * SECTOR_SIZE {
            return Err(Error::BadLength);
        }
        self.buf.read_bytes(DATA, dst);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use virtio_mmio::mock::MockDevice;

    const SECTORS: u64 = 64;

    fn pattern(sector: u64) -> Vec<u8> {
        (0..SECTOR_SIZE)
            .map(|j| (sector as usize * 7 + j) as u8)
            .collect()
    }

    /// A disk of `SECTORS` sectors behind the device model. Returns it and its contents.
    fn disk(features: u64) -> (MockDevice, Rc<RefCell<Vec<u8>>>) {
        let dev = MockDevice::new(DEVICE_ID, features, &[256]);
        dev.set_config32(0, SECTORS as u32);
        let data: Vec<u8> = (0..SECTORS).flat_map(pattern).collect();
        let data = Rc::new(RefCell::new(data));
        let disk = data.clone();
        dev.on_request(move |ram, _, descs| {
            let ty = ram.read_u32(descs[0].addr);
            let sector = ram.read_u64(descs[0].addr + 8) as usize;
            let status = descs.last().unwrap();
            assert!(status.device_writes && status.len == 1);
            let mut d = disk.borrow_mut();
            let (code, written) = match ty {
                T_IN | T_OUT => {
                    let buf = descs[1];
                    assert_eq!(buf.device_writes, ty == T_IN);
                    let range = sector * 512..sector * 512 + buf.len as usize;
                    if range.end > d.len() {
                        (S_IOERR, 1)
                    } else if ty == T_IN {
                        ram.write(buf.addr, &d[range]);
                        (S_OK, buf.len + 1)
                    } else {
                        ram.read(buf.addr, &mut d[range]);
                        (S_OK, 1)
                    }
                }
                T_FLUSH => (S_OK, 1),
                _ => (S_UNSUPP, 1),
            };
            ram.write(status.addr, &[code]);
            Some(written)
        });
        (dev, data)
    }

    fn wait(blk: &mut VirtioBlk<&mmio::mock::MockIo, mmio::mock::MockDma>) -> Result<Kind, Error> {
        blk.poll()
            .expect("the model completes requests at notify time")
    }

    #[test]
    fn reads_whole_sectors() {
        let (dev, _) = disk(F_FLUSH);
        let mut blk = VirtioBlk::new(&dev.io, &dev.ram).unwrap();
        assert_eq!(blk.capacity(), SECTORS);
        assert!(blk.can_flush() && !blk.read_only());
        blk.start_read(5, 3).unwrap();
        assert_eq!(wait(&mut blk), Ok(Kind::Read));
        let mut out = vec![0; 3 * SECTOR_SIZE];
        blk.read_data(&mut out).unwrap();
        assert_eq!(out, [pattern(5), pattern(6), pattern(7)].concat());
        let mut too_much = vec![0; 4 * SECTOR_SIZE];
        assert_eq!(blk.read_data(&mut too_much), Err(Error::BadLength));
    }

    #[test]
    fn writes_reach_the_disk_and_read_back() {
        let (dev, data) = disk(F_FLUSH);
        let mut blk = VirtioBlk::new(&dev.io, &dev.ram).unwrap();
        let new = vec![0x5a; 2 * SECTOR_SIZE];
        blk.start_write(SECTORS - 2, &new).unwrap();
        assert_eq!(wait(&mut blk), Ok(Kind::Write));
        assert_eq!(&data.borrow()[(SECTORS as usize - 2) * 512..], &new[..]);
        blk.start_flush().unwrap();
        assert_eq!(wait(&mut blk), Ok(Kind::Flush));
        blk.start_read(SECTORS - 1, 1).unwrap();
        wait(&mut blk).unwrap();
        let mut out = vec![0; SECTOR_SIZE];
        blk.read_data(&mut out).unwrap();
        assert_eq!(out, vec![0x5a; SECTOR_SIZE]);
    }

    #[test]
    fn bad_requests_never_reach_the_device() {
        let (dev, _) = disk(0);
        let mut blk = VirtioBlk::new(&dev.io, &dev.ram).unwrap();
        let notifies = dev.notifies();
        assert_eq!(blk.start_read(SECTORS, 1), Err(Error::OutOfRange));
        assert_eq!(blk.start_read(SECTORS - 1, 2), Err(Error::OutOfRange));
        assert_eq!(blk.start_read(u64::MAX, 1), Err(Error::OutOfRange));
        assert_eq!(blk.start_read(0, 0), Err(Error::BadLength));
        assert_eq!(blk.start_read(0, MAX_SECTORS + 1), Err(Error::BadLength));
        assert_eq!(blk.start_write(0, &[0; 100]), Err(Error::BadLength));
        assert_eq!(blk.start_flush(), Err(Error::NoFlush), "FLUSH not offered");
        assert_eq!(dev.notifies(), notifies);
    }

    #[test]
    fn one_request_at_a_time() {
        let (dev, _) = disk(0);
        dev.on_request(|_, _, _| None); // the device holds requests
        let mut blk = VirtioBlk::new(&dev.io, &dev.ram).unwrap();
        blk.start_read(0, 1).unwrap();
        assert!(blk.busy());
        assert_eq!(blk.poll(), None);
        assert_eq!(blk.start_read(1, 1), Err(Error::Busy));
        assert!(dev.complete_next(0, |ram, descs| {
            ram.write(descs[2].addr, &[S_IOERR]);
            1
        }));
        assert_eq!(blk.poll(), Some(Err(Error::IoError)));
        assert!(!blk.busy());
        let mut out = [0; SECTOR_SIZE];
        assert_eq!(
            blk.read_data(&mut out),
            Err(Error::BadLength),
            "failed read: no data"
        );
    }

    #[test]
    fn an_abandoned_request_resets_the_device() {
        let (dev, _) = disk(0);
        dev.on_request(|_, _, _| None);
        let mut blk = VirtioBlk::new(&dev.io, &dev.ram).unwrap();
        blk.start_read(0, 1).unwrap();
        blk.abandon();
        assert_eq!(dev.status(), 0, "device reset");
        assert_eq!(blk.poll(), None);
        assert_eq!(blk.start_read(0, 1), Err(Error::Broken));
        assert_eq!(blk.start_flush(), Err(Error::Broken));
    }

    #[test]
    fn a_failed_initialisation_leaves_the_device_reset() {
        let (dev, _) = disk(0);
        dev.io.script_reads(0x0fc, (0..64).collect::<Vec<_>>()); // capacity never stable
        let err = VirtioBlk::new(&dev.io, &dev.ram).err();
        assert_eq!(
            err,
            Some(Error::Transport(virtio_mmio::Error::ConfigUnstable))
        );
        assert_eq!(dev.status(), 0);
        assert!(!dev.queue_ready(0));
    }

    #[test]
    fn read_only_devices_refuse_writes() {
        let (dev, _) = disk(F_RO);
        let mut blk = VirtioBlk::new(&dev.io, &dev.ram).unwrap();
        assert!(blk.read_only());
        assert_eq!(blk.start_write(0, &[0; 512]), Err(Error::ReadOnly));
    }

    #[test]
    fn wrong_device_type_is_refused() {
        let dev = MockDevice::new(16, 0, &[8]);
        assert_eq!(
            VirtioBlk::new(&dev.io, &dev.ram).err(),
            Some(Error::NotABlockDevice(16))
        );
    }

    #[test]
    fn allocation_failure_is_an_error_not_a_panic() {
        let (dev, _) = disk(0);
        dev.ram.fail_allocs_after(1);
        assert_eq!(
            VirtioBlk::new(&dev.io, &dev.ram).err(),
            Some(Error::Transport(virtio_mmio::Error::OutOfMemory))
        );
    }
}
