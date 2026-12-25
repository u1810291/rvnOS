//! virtio: split virtqueues ([`queue`]), the [`Transport`] interface device drivers use, and
//! two transports: virtio-mmio version 2 ([`mmio`]) and modern virtio-pci ([`pci`]). Device
//! IDs: Virtual I/O Device (VIRTIO) Version 1.2, §5 "Device Types". Device drivers (block,
//! GPU, input) are separate crates on top of this one; [`mock`] (feature `mock`) is the
//! virtio-mmio device model they are tested against.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod mmio;
#[cfg(any(test, feature = "mock"))]
pub mod mock;
pub mod pci;
pub mod queue;
pub mod transport;

pub use mmio::MmioTransport;
pub use pci::PciTransport;
pub use queue::{Buffer, Used, Virtqueue};
pub use transport::Transport;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// virtio-mmio Version: 1 = legacy, 2 = modern.
    pub version: u32,
    pub device_id: u32,
    pub vendor_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    BadMagic(u32),
    UnsupportedVersion(u32),
    /// An empty slot (DeviceID 0).
    NoDevice,
    /// Version 1 transport: not supported.
    LegacyTransport,
    /// Status did not read back 0 after a reset.
    ResetTimeout,
    /// The device lacks VERSION_1 or did not accept the driver's features.
    FeaturesRejected,
    /// The device has no queue with this index.
    NoQueue(u16),
    QueueInUse(u16),
    BadQueueSize(u16),
    OutOfMemory,
    /// Empty, oversized, or device-writable buffers before device-readable ones.
    BadRequest,
    QueueFull,
    /// The device returned a used element that is not an outstanding request.
    BadUsedId(u32),
    /// A multi-word config field kept changing while being read.
    ConfigUnstable,
    /// virtio-pci: not a virtio function, or a transitional (legacy-capable) device ID.
    NotModernPci,
    /// virtio-pci: a required capability (common, notify, ISR, device) is missing or names
    /// a range outside its BAR.
    BadCapability,
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Error::BadMagic(_) => "no virtio-mmio magic",
            Error::UnsupportedVersion(_) => "unknown virtio-mmio version",
            Error::NoDevice => "empty slot",
            Error::LegacyTransport => "legacy (version 1) transport not supported",
            Error::ResetTimeout => "device did not reset",
            Error::FeaturesRejected => "feature negotiation failed",
            Error::NoQueue(_) => "device lacks a required queue",
            Error::QueueInUse(_) => "queue already in use",
            Error::BadQueueSize(_) => "bad queue size",
            Error::OutOfMemory => "out of DMA memory",
            Error::BadRequest => "malformed request",
            Error::QueueFull => "queue full",
            Error::BadUsedId(_) => "device returned an unknown request",
            Error::ConfigUnstable => "configuration kept changing",
            Error::NotModernPci => "not a modern virtio-pci device",
            Error::BadCapability => "virtio-pci capability missing or outside its BAR",
        }
    }
}

pub fn device_name(id: u32) -> &'static str {
    match id {
        1 => "network",
        2 => "block",
        3 => "console",
        4 => "entropy",
        5 => "memory balloon",
        9 => "9P transport",
        16 => "GPU",
        18 => "input",
        19 => "socket",
        26 => "file system",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mmio::{MAGIC_VALUE, identify};
    use crate::mock::MockDevice;
    use crate::transport::{F_ACCESS_PLATFORM, F_VERSION_1, INT_VRING, status};
    use ::mmio::dma::DmaMemory;
    use ::mmio::mock::MockIo;

    #[test]
    fn initialisation_follows_the_spec_sequence() {
        let dev = MockDevice::new(2, 1 << 9 | 1 << 6, &[128]);
        let t = MmioTransport::new(&dev.io).unwrap();
        assert_eq!(t.device_id(), 2);
        // Ask for FLUSH (9) and an unoffered bit (5): only the offered one is taken.
        let features = t.negotiate(1 << 9 | 1 << 5).unwrap();
        assert_eq!(features, 1 << 9 | F_VERSION_1);
        assert_eq!(dev.driver_features(), features);
        let size = t.queue_size(0, 1024).unwrap();
        assert_eq!(size, 128);
        let q = Virtqueue::new(&dev.ram, size).unwrap();
        t.attach_queue(0, &q).unwrap();
        assert_eq!(t.attach_queue(0, &q), Err(Error::QueueInUse(0)));
        assert_eq!(t.queue_size(1, 8), Err(Error::NoQueue(1)));
        t.driver_ok();
        assert_eq!(
            dev.status(),
            status::ACKNOWLEDGE | status::DRIVER | status::FEATURES_OK | status::DRIVER_OK
        );
        assert!(dev.queue_ready(0));
        assert_eq!(dev.queue_num(0), 128);
        // Status went 0 (reset), then gained one bit per write, in order.
        let statuses: Vec<u64> = dev
            .io
            .writes()
            .into_iter()
            .filter(|w| w.0 == 0x070)
            .map(|w| w.1)
            .collect();
        assert_eq!(statuses, [0, 1, 3, 11, 15]);
    }

    #[test]
    fn access_platform_is_accepted_when_offered() {
        let dev = MockDevice::new(2, F_ACCESS_PLATFORM, &[8]);
        let t = MmioTransport::new(&dev.io).unwrap();
        assert_eq!(t.negotiate(0), Ok(F_VERSION_1 | F_ACCESS_PLATFORM));
        let plain = MockDevice::new(2, 0, &[8]);
        let t = MmioTransport::new(&plain.io).unwrap();
        assert_eq!(
            t.negotiate(0),
            Ok(F_VERSION_1),
            "never requested unless offered"
        );
    }

    #[test]
    fn dropping_the_transport_resets_the_device() {
        let dev = MockDevice::new(2, 0, &[8]);
        let t = MmioTransport::new(&dev.io).unwrap();
        t.negotiate(0).unwrap();
        let q = Virtqueue::new(&dev.ram, 8).unwrap();
        t.attach_queue(0, &q).unwrap();
        t.driver_ok();
        drop(t);
        assert_eq!(dev.status(), 0);
        assert!(!dev.queue_ready(0));
    }

    #[test]
    fn requests_round_trip_through_the_device_model() {
        let dev = MockDevice::new(4, 0, &[8]);
        dev.on_request(|ram, queue, descs| {
            assert_eq!(queue, 0);
            let mut word = [0; 4];
            ram.read(descs[0].addr, &mut word);
            word.reverse();
            ram.write(descs[1].addr, &word);
            Some(4)
        });
        let t = MmioTransport::new(&dev.io).unwrap();
        t.negotiate(0).unwrap();
        let mut q = Virtqueue::new(&dev.ram, 8).unwrap();
        t.attach_queue(0, &q).unwrap();
        t.driver_ok();
        let buf = ::mmio::dma::DmaAllocator::alloc(&dev.ram, 8).unwrap();
        buf.write_bytes(0, &[1, 2, 3, 4]);
        let head = q
            .add(&[
                Buffer::readable(buf.bus_address(), 4),
                Buffer::writable(buf.bus_address() + 4, 4),
            ])
            .unwrap();
        assert_eq!(q.pop_used(), Ok(None), "not notified yet");
        t.notify(0);
        assert_eq!(t.ack_interrupt(), INT_VRING);
        assert_eq!(t.ack_interrupt(), 0, "acknowledged");
        assert_eq!(q.pop_used(), Ok(Some(Used { head, written: 4 })));
        let mut out = [0; 4];
        buf.read_bytes(4, &mut out);
        assert_eq!(out, [4, 3, 2, 1]);
    }

    #[test]
    fn devices_without_version_1_or_modern_transport_are_refused() {
        let dev = MockDevice::new(2, 0, &[8]);
        dev.io.set(0x004, 1);
        assert_eq!(
            MmioTransport::new(&dev.io).err(),
            Some(Error::LegacyTransport)
        );
        dev.io.set(0x004, 2);
        dev.io.set(0x008, 0);
        assert_eq!(MmioTransport::new(&dev.io).err(), Some(Error::NoDevice));
        let io = MockIo::new(0x200);
        io.set(0x000, MAGIC_VALUE.into());
        io.set(0x004, 2);
        io.set(0x008, 2); // DeviceFeatures reads 0: no VERSION_1
        let t = MmioTransport::new(&io).unwrap();
        assert_eq!(t.negotiate(0), Err(Error::FeaturesRejected));
        assert_ne!(io.get(0x070) as u32 & status::FAILED, 0);
    }

    #[test]
    fn a_device_that_never_resets_is_reported() {
        let io = MockIo::new(0x200).on_write(|off, _, regs| {
            if off == 0x070 {
                regs.insert(0x070, 1);
            }
        });
        io.set(0x000, MAGIC_VALUE.into());
        io.set(0x004, 2);
        io.set(0x008, 2);
        let t = MmioTransport::new(&io).unwrap();
        assert_eq!(t.negotiate(0), Err(Error::ResetTimeout));
    }

    #[test]
    fn wide_config_fields_are_read_consistently() {
        let dev = MockDevice::new(2, 0, &[8]);
        dev.set_config32(0, 0x89ab_cdef);
        dev.set_config32(4, 0x0123_4567);
        let t = MmioTransport::new(&dev.io).unwrap();
        assert_eq!(t.config64(0), Ok(0x0123_4567_89ab_cdef));
        // The generation changes once mid-read: the read is retried.
        dev.io.script_reads(0x0fc, [0, 1, 1, 1]);
        assert_eq!(t.config64(0), Ok(0x0123_4567_89ab_cdef));
        assert_eq!(dev.io.reads_of(0x100), 3);
        dev.io.script_reads(0x0fc, (0..64).collect::<Vec<_>>());
        assert_eq!(t.config64(0), Err(Error::ConfigUnstable));
    }

    #[test]
    fn identifies_slots() {
        let io = MockIo::new(0x200);
        assert_eq!(identify(&io), Err(Error::BadMagic(0)));
        io.set(0x000, MAGIC_VALUE.into());
        io.set(0x004, 2);
        assert_eq!(identify(&io), Ok(None));
        io.set(0x008, 4);
        io.set(0x00c, 0x554d_4551);
        assert_eq!(
            identify(&io),
            Ok(Some(Identity {
                version: 2,
                device_id: 4,
                vendor_id: 0x554d_4551
            }))
        );
        assert_eq!(device_name(4), "entropy");
        io.set(0x004, 3);
        assert_eq!(identify(&io), Err(Error::UnsupportedVersion(3)));
    }
}
