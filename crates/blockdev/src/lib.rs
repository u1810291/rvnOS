//! The block device class (D2.1 in docs/driver-framework/IMPLEMENTATION-PLAN.md).
//!
//! A disk driver implements [`BlockDevice`]; a filesystem or any other consumer finds disks
//! in a [`Registry`] and uses only the trait, so it works with any disk (virtio, UFS later)
//! and is testable on the host against [`ram::RamDisk`].
//!
//! The class owns the checks every disk needs (whole sectors, inside the device, writable
//! when written: [`check_request`]) so a driver cannot forget one and a consumer sees the same
//! typed error from every disk.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::sync::Arc;

#[cfg(any(test, feature = "mock"))]
pub mod ram;

/// Bytes in a sector. Fixed for the class: every driver here uses 512 (virtio-blk, VIRTIO 1.2
/// §5.2.6 defines its sector as 512 bytes).
pub const SECTOR_SIZE: usize = 512;

/// Why a request failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A buffer length that is not a whole number of sectors.
    NotWholeSectors,
    /// The request reaches past the end of the device.
    OutOfRange,
    /// A write to a read-only device.
    ReadOnly,
    /// The device is not in service (never bound, or unbound).
    NotBound,
    /// The device did not answer in time.
    TimedOut,
    /// The driver refused or the device failed; the driver's own description.
    Device(&'static str),
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NotWholeSectors => "length is not whole sectors",
            Self::OutOfRange => "request reaches past the end of the device",
            Self::ReadOnly => "device is read-only",
            Self::NotBound => "device not in service",
            Self::TimedOut => "request timed out",
            Self::Device(why) => why,
        }
    }
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A disk. Methods take `&self`: the implementation serialises requests itself.
pub trait BlockDevice: Send + Sync {
    /// Size in sectors of [`SECTOR_SIZE`] bytes.
    fn capacity(&self) -> u64;
    fn read_only(&self) -> bool;
    /// Reads `buf.len() / SECTOR_SIZE` sectors starting at `sector`.
    fn read(&self, sector: u64, buf: &mut [u8]) -> Result<(), Error>;
    /// Writes `data.len() / SECTOR_SIZE` sectors starting at `sector`.
    fn write(&self, sector: u64, data: &[u8]) -> Result<(), Error>;
    /// Makes completed writes durable.
    fn flush(&self) -> Result<(), Error>;
    /// Makes completed writes durable and takes the disk out of service: every later request,
    /// and a second `shutdown`, gets [`Error::NotBound`]. On an error the disk is out of
    /// service anyway, because the machine is about to power off.
    fn shutdown(&self) -> Result<(), Error>;
}

/// Validates a request of `len` bytes at `sector` on a device of `capacity` sectors. Drivers
/// call this first, so the refusal is the same on every disk.
pub fn check_request(
    capacity: u64,
    sector: u64,
    len: usize,
    write: bool,
    read_only: bool,
) -> Result<(), Error> {
    if !len.is_multiple_of(SECTOR_SIZE) {
        return Err(Error::NotWholeSectors);
    }
    if write && read_only {
        return Err(Error::ReadOnly);
    }
    let sectors = (len / SECTOR_SIZE) as u64;
    match sector.checked_add(sectors) {
        Some(end) if end <= capacity => Ok(()),
        _ => Err(Error::OutOfRange),
    }
}

/// Identifies a registered device. Never reused within one registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Id(pub u32);

/// The disks currently in service.
#[derive(Default)]
pub struct Registry {
    next: u32,
    devices: BTreeMap<Id, Arc<dyn BlockDevice>>,
}

impl Registry {
    pub const fn new() -> Self {
        Self {
            next: 0,
            devices: BTreeMap::new(),
        }
    }

    pub fn register(&mut self, device: Arc<dyn BlockDevice>) -> Id {
        let id = Id(self.next);
        self.next += 1;
        self.devices.insert(id, device);
        id
    }

    /// Removes a device; consumers holding its `Arc` keep working until they drop it, and the
    /// driver decides what its methods do once unbound ([`Error::NotBound`]).
    pub fn unregister(&mut self, id: Id) -> Option<Arc<dyn BlockDevice>> {
        self.devices.remove(&id)
    }

    pub fn get(&self, id: Id) -> Option<Arc<dyn BlockDevice>> {
        self.devices.get(&id).cloned()
    }

    /// The device registered first that is still present.
    pub fn first(&self) -> Option<(Id, Arc<dyn BlockDevice>)> {
        self.devices.iter().next().map(|(i, d)| (*i, d.clone()))
    }

    /// The devices present, in the order they were registered.
    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.devices.keys().copied()
    }

    pub fn len(&self) -> usize {
        self.devices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.devices.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ram::RamDisk;

    #[test]
    fn check_request_refuses_each_cause_distinctly() {
        assert_eq!(
            check_request(8, 0, 100, false, false),
            Err(Error::NotWholeSectors)
        );
        assert_eq!(check_request(8, 0, 512, true, true), Err(Error::ReadOnly));
        assert_eq!(
            check_request(8, 8, 512, false, false),
            Err(Error::OutOfRange)
        );
        assert_eq!(
            check_request(8, 7, 1024, false, false),
            Err(Error::OutOfRange)
        );
        assert_eq!(
            check_request(8, u64::MAX, 1024, false, false),
            Err(Error::OutOfRange)
        );
        assert_eq!(check_request(8, 7, 512, false, false), Ok(()));
        assert_eq!(check_request(8, 0, 0, false, false), Ok(()));
    }

    #[test]
    fn a_read_only_device_still_reads() {
        assert_eq!(check_request(8, 0, 512, false, true), Ok(()));
    }

    #[test]
    fn registry_hands_out_distinct_ids_and_never_reuses_them() {
        let mut r = Registry::new();
        let a = r.register(Arc::new(RamDisk::new(4)));
        let b = r.register(Arc::new(RamDisk::new(8)));
        assert_ne!(a, b);
        assert_eq!(r.len(), 2);
        assert_eq!(r.get(b).unwrap().capacity(), 8);
        assert!(r.unregister(a).is_some());
        assert!(r.get(a).is_none());
        let c = r.register(Arc::new(RamDisk::new(2)));
        assert_ne!(c, a, "an id must not be reused");
        assert_eq!(r.first().unwrap().0, b);
        assert_eq!(r.ids().collect::<Vec<_>>(), [b, c], "registration order");
    }

    #[test]
    fn unregistering_an_unknown_id_is_harmless() {
        let mut r = Registry::new();
        assert!(r.unregister(Id(9)).is_none());
        assert!(r.is_empty());
    }

    #[test]
    fn a_consumer_works_through_the_trait_only() {
        // What a filesystem would do: copy a sector from one disk to another.
        let mut r = Registry::new();
        let src = r.register(Arc::new(RamDisk::with_pattern(4)));
        let dst = r.register(Arc::new(RamDisk::new(4)));
        let (s, d) = (r.get(src).unwrap(), r.get(dst).unwrap());
        let mut buf = [0u8; SECTOR_SIZE];
        s.read(2, &mut buf).unwrap();
        d.write(1, &buf).unwrap();
        d.flush().unwrap();
        let mut back = [0u8; SECTOR_SIZE];
        d.read(1, &mut back).unwrap();
        assert_eq!(buf, back);
        assert_eq!(d.read(4, &mut back), Err(Error::OutOfRange));
    }

    #[test]
    fn a_handle_outlives_unregistration() {
        let mut r = Registry::new();
        let id = r.register(Arc::new(RamDisk::with_pattern(2)));
        let held = r.get(id).unwrap();
        r.unregister(id);
        let mut b = [0u8; SECTOR_SIZE];
        assert_eq!(held.read(0, &mut b), Ok(()));
    }

    #[test]
    fn shutdown_flushes_once_then_refuses_everything() {
        let d = RamDisk::with_pattern(4);
        let mut b = [0u8; SECTOR_SIZE];
        assert_eq!(d.shutdown(), Ok(()));
        assert_eq!(d.flushes(), 1);
        assert_eq!(d.read(0, &mut b), Err(Error::NotBound));
        assert_eq!(d.write(0, &b), Err(Error::NotBound));
        assert_eq!(d.flush(), Err(Error::NotBound));
        assert_eq!(d.shutdown(), Err(Error::NotBound));
        assert_eq!(d.flushes(), 1, "the refused calls flushed nothing");
    }
}
