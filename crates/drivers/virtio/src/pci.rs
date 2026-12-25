//! The modern virtio-pci transport (VIRTIO 1.2 §4.1; layouts as Linux v6.12
//! `include/uapi/linux/virtio_pci.h`).
//!
//! A modern function has vendor 0x1af4 and device ID 0x1040 + the virtio device ID
//! (§4.1.2.1). Transitional IDs (0x1000–0x103f) are refused, as legacy virtio-mmio is:
//! QEMU builds modern-only functions with `disable-legacy=on`.
//!
//! The device's structures are found through vendor-specific capabilities
//! (`struct virtio_pci_cap`, §4.1.4): `cap_vndr` 0x09, then `cfg_type` at +3, `bar` at +4,
//! `offset` at +8 and `length` at +12; the notify capability adds `notify_off_multiplier` at
//! +16. Types: 1 common configuration, 2 notifications, 3 ISR status, 4 device
//! configuration. The first capability of each type is used (§4.1.4.1). The caller maps each
//! structure as an [`Io`] window inside its BAR.
//!
//! Every field is accessed at its natural width (§4.1.3.1); 64-bit queue addresses are
//! written as two 32-bit halves, which the spec allows. Notifications write the 16-bit queue
//! index at `notify offset + queue_notify_off × notify_off_multiplier` (§4.1.4.4). Reading
//! the ISR status acknowledges it and deasserts INTx (§4.1.4.5).

use core::cell::Cell;

use ::mmio::{Io, dma};
use pci::{CAP_ID_VNDR, Function};

use crate::{Error, Transport};

pub const VENDOR: u16 = 0x1af4;
const MODERN_FIRST: u16 = 0x1040;
const MODERN_LAST: u16 = 0x107f;

const CAP_COMMON: u8 = 1;
const CAP_NOTIFY: u8 = 2;
const CAP_ISR: u8 = 3;
const CAP_DEVICE: u8 = 4;

// struct virtio_pci_common_cfg
const DEVICE_FEATURE_SELECT: usize = 0x00;
const DEVICE_FEATURE: usize = 0x04;
const DRIVER_FEATURE_SELECT: usize = 0x08;
const DRIVER_FEATURE: usize = 0x0c;
const DEVICE_STATUS: usize = 0x14;
const CONFIG_GENERATION: usize = 0x15;
const QUEUE_SELECT: usize = 0x16;
const QUEUE_SIZE: usize = 0x18;
const QUEUE_ENABLE: usize = 0x1c;
const QUEUE_NOTIFY_OFF: usize = 0x1e;
const QUEUE_DESC: usize = 0x20;
const QUEUE_DRIVER: usize = 0x28;
const QUEUE_DEVICE: usize = 0x30;
/// Size of `struct virtio_pci_common_cfg`.
const COMMON_SIZE: u64 = 0x38;

/// Queues whose notification offsets are remembered (the drivers use at most 2).
const CACHED_QUEUES: usize = 8;

/// The virtio device ID of a modern virtio-pci function.
pub fn device_id<C: Io>(func: &Function<C>) -> Result<u32, Error> {
    let id = func.device_id();
    if func.vendor_id() != VENDOR || !(MODERN_FIRST..=MODERN_LAST).contains(&id) {
        return Err(Error::NotModernPci);
    }
    Ok(u32::from(id - MODERN_FIRST))
}

/// One virtio structure: `length` bytes at `offset` in BAR `bar`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub bar: u8,
    pub offset: u64,
    pub length: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub common: Region,
    pub notify: Region,
    pub notify_multiplier: u32,
    pub isr: Region,
    pub device: Option<Region>,
}

impl Layout {
    /// Reads the virtio capabilities of `func`.
    pub fn read<C: Io>(func: &Function<C>) -> Result<Self, Error> {
        let cfg = func.config();
        let (mut common, mut notify, mut isr, mut device) = (None, None, None, None);
        let mut multiplier = 0;
        for cap in func.capabilities().filter(|c| c.id == CAP_ID_VNDR) {
            let at = cap.offset;
            if at + 16 > pci::FUNCTION_CONFIG_SIZE {
                continue;
            }
            let bar = cfg.read8(at + 4);
            if bar > 5 {
                continue; // reserved values (§4.1.4.1)
            }
            let region = Region {
                bar,
                offset: u64::from(cfg.read32(at + 8)),
                length: u64::from(cfg.read32(at + 12)),
            };
            let slot = match cfg.read8(at + 3) {
                CAP_COMMON => &mut common,
                CAP_NOTIFY => {
                    if notify.is_none() && at + 20 <= pci::FUNCTION_CONFIG_SIZE {
                        multiplier = cfg.read32(at + 16);
                    }
                    &mut notify
                }
                CAP_ISR => &mut isr,
                CAP_DEVICE => &mut device,
                _ => continue,
            };
            if slot.is_none() {
                *slot = Some(region);
            }
        }
        let layout = Self {
            common: common.ok_or(Error::BadCapability)?,
            notify: notify.ok_or(Error::BadCapability)?,
            notify_multiplier: multiplier,
            isr: isr.ok_or(Error::BadCapability)?,
            device,
        };
        if layout.common.length < COMMON_SIZE || layout.isr.length < 1 {
            return Err(Error::BadCapability);
        }
        Ok(layout)
    }
}

/// A modern virtio-pci function being driven. Dropping it resets the device.
pub struct PciTransport<I: Io> {
    common: I,
    notify: I,
    isr: I,
    device: Option<I>,
    notify_multiplier: u32,
    device_id: u32,
    notify_offs: [Cell<u16>; CACHED_QUEUES],
}

impl<I: Io> Drop for PciTransport<I> {
    fn drop(&mut self) {
        // Nothing more can be done if the device ignores the reset.
        let _ = self.reset();
    }
}

/// Reads and acknowledges the ISR status of a function whose ISR structure is `isr`. For an
/// interrupt handler: touches only that byte.
pub fn ack_interrupt<I: Io>(isr: &I) -> u32 {
    u32::from(isr.read8(0))
}

impl<I: Io> PciTransport<I> {
    /// Builds the transport for a function with virtio device ID `device_id` and capability
    /// layout `layout`. `window(region)` returns an [`Io`] window onto `region`, or `None`
    /// when the region lies outside its BAR (or the BAR is not mapped).
    pub fn new(
        device_id: u32,
        layout: &Layout,
        mut window: impl FnMut(Region) -> Option<I>,
    ) -> Result<Self, Error> {
        let mut map = |r: Region| window(r).ok_or(Error::BadCapability);
        Ok(Self {
            common: map(layout.common)?,
            notify: map(layout.notify)?,
            isr: map(layout.isr)?,
            device: layout.device.map(&mut map).transpose()?,
            notify_multiplier: layout.notify_multiplier,
            device_id,
            notify_offs: [const { Cell::new(0) }; CACHED_QUEUES],
        })
    }

    fn select(&self, index: u16) {
        self.common.write16(QUEUE_SELECT, index);
    }

    fn write64_split(&self, offset: usize, value: u64) {
        self.common.write32(offset, value as u32);
        self.common.write32(offset + 4, (value >> 32) as u32);
    }

    fn notify_off(&self, index: u16) -> u16 {
        match self.notify_offs.get(usize::from(index)) {
            Some(cached) => cached.get(),
            None => {
                self.select(index);
                self.common.read16(QUEUE_NOTIFY_OFF)
            }
        }
    }
}

impl<I: Io> Transport for PciTransport<I> {
    fn device_id(&self) -> u32 {
        self.device_id
    }

    fn read_status(&self) -> u32 {
        u32::from(self.common.read8(DEVICE_STATUS))
    }

    fn write_status(&self, status: u32) {
        self.common.write8(DEVICE_STATUS, status as u8);
    }

    fn device_features(&self) -> u64 {
        (0..2).fold(0, |acc, sel| {
            self.common.write32(DEVICE_FEATURE_SELECT, sel);
            acc | u64::from(self.common.read32(DEVICE_FEATURE)) << (32 * sel)
        })
    }

    fn write_driver_features(&self, features: u64) {
        for sel in 0..2 {
            self.common.write32(DRIVER_FEATURE_SELECT, sel);
            self.common
                .write32(DRIVER_FEATURE, (features >> (32 * sel)) as u32);
        }
    }

    fn queue_max(&self, index: u16) -> u16 {
        self.select(index);
        self.common.read16(QUEUE_SIZE).min(crate::queue::MAX_SIZE)
    }

    fn queue_enabled(&self, index: u16) -> bool {
        self.select(index);
        self.common.read16(QUEUE_ENABLE) != 0
    }

    fn enable_queue(&self, index: u16, size: u16, desc: u64, avail: u64, used: u64) {
        self.select(index);
        self.common.write16(QUEUE_SIZE, size);
        self.write64_split(QUEUE_DESC, desc);
        self.write64_split(QUEUE_DRIVER, avail);
        self.write64_split(QUEUE_DEVICE, used);
        if let Some(cached) = self.notify_offs.get(usize::from(index)) {
            cached.set(self.common.read16(QUEUE_NOTIFY_OFF));
        }
        self.common.write16(QUEUE_ENABLE, 1);
    }

    fn notify(&self, index: u16) {
        let at = usize::from(self.notify_off(index)) * self.notify_multiplier as usize;
        dma::wmb();
        self.notify.write16(at, index);
    }

    fn ack_interrupt(&self) -> u32 {
        ack_interrupt(&self.isr)
    }

    fn config_generation(&self) -> u32 {
        u32::from(self.common.read8(CONFIG_GENERATION))
    }

    fn config8(&self, offset: usize) -> u8 {
        self.device.as_ref().map_or(0, |d| d.read8(offset))
    }

    fn write_config8(&self, offset: usize, value: u8) {
        if let Some(d) = &self.device {
            d.write8(offset, value)
        }
    }

    fn config32(&self, offset: usize) -> u32 {
        self.device.as_ref().map_or(0, |d| d.read32(offset))
    }

    fn write_config32(&self, offset: usize, value: u32) {
        if let Some(d) = &self.device {
            d.write32(offset, value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::Virtqueue;
    use crate::transport::{F_ACCESS_PLATFORM, F_VERSION_1, status};
    use ::mmio::mock::{MockIo, MockRam};
    use std::cell::RefCell;

    /// A function's configuration space with the capability chain QEMU 8.2 builds for a
    /// modern virtio-pci device (`virtio_pci_modern_regions_init`: common at BAR 4 + 0,
    /// ISR at + 0x1000, device at + 0x2000, notify at + 0x3000 with multiplier 4).
    struct Config(RefCell<Vec<u8>>);

    impl Config {
        fn qemu(device_id: u16) -> Self {
            let c = Config(RefCell::new(vec![0; pci::FUNCTION_CONFIG_SIZE]));
            c.put16(pci::VENDOR_ID, VENDOR);
            c.put16(pci::DEVICE_ID, device_id);
            c.put16(pci::STATUS, pci::STATUS_CAP_LIST);
            c.put8(pci::CAPABILITY_LIST, 0x40);
            let caps: [(usize, u8, u32, u32); 4] = [
                (0x40, CAP_COMMON, 0x0000, 0x1000),
                (0x50, CAP_ISR, 0x1000, 0x1000),
                (0x60, CAP_DEVICE, 0x2000, 0x1000),
                (0x70, CAP_NOTIFY, 0x3000, 0x1000),
            ];
            for (i, &(at, ty, off, len)) in caps.iter().enumerate() {
                c.put8(at, CAP_ID_VNDR);
                c.put8(at + 1, caps.get(i + 1).map_or(0, |n| n.0 as u8));
                c.put8(at + 3, ty);
                c.put8(at + 4, 4);
                c.put32(at + 8, off);
                c.put32(at + 12, len);
            }
            c.put32(0x70 + 16, 4);
            c
        }
        fn put8(&self, at: usize, v: u8) {
            self.0.borrow_mut()[at] = v;
        }
        fn put16(&self, at: usize, v: u16) {
            self.0.borrow_mut()[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
        fn put32(&self, at: usize, v: u32) {
            self.0.borrow_mut()[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    impl Io for Config {
        fn size(&self) -> usize {
            pci::FUNCTION_CONFIG_SIZE
        }
        fn read8(&self, at: usize) -> u8 {
            self.0.borrow()[at]
        }
        fn write8(&self, at: usize, v: u8) {
            self.put8(at, v)
        }
        fn read16(&self, at: usize) -> u16 {
            let b = self.0.borrow();
            u16::from_le_bytes([b[at], b[at + 1]])
        }
        fn write16(&self, at: usize, v: u16) {
            self.put16(at, v)
        }
        fn read32(&self, at: usize) -> u32 {
            let b = self.0.borrow();
            u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
        }
        fn write32(&self, at: usize, v: u32) {
            self.put32(at, v)
        }
        fn read64(&self, _: usize) -> u64 {
            unreachable!()
        }
        fn write64(&self, _: usize, _: u64) {
            unreachable!()
        }
    }

    #[test]
    fn layout_is_read_from_the_capabilities() {
        let cfg = Config::qemu(0x1042);
        let func = Function::new(&cfg);
        assert_eq!(device_id(&func), Ok(2));
        let layout = Layout::read(&func).unwrap();
        let r = |offset| Region {
            bar: 4,
            offset,
            length: 0x1000,
        };
        assert_eq!(
            layout,
            Layout {
                common: r(0),
                notify: r(0x3000),
                notify_multiplier: 4,
                isr: r(0x1000),
                device: Some(r(0x2000)),
            }
        );
    }

    #[test]
    fn transitional_and_foreign_functions_are_refused() {
        let cfg = Config::qemu(0x1001);
        assert_eq!(
            device_id(&Function::new(&cfg)),
            Err(Error::NotModernPci),
            "transitional block device"
        );
        cfg.put16(pci::VENDOR_ID, 0x8086);
        cfg.put16(pci::DEVICE_ID, 0x1042);
        assert_eq!(device_id(&Function::new(&cfg)), Err(Error::NotModernPci));
        let missing = Config::qemu(0x1042);
        missing.put8(0x70 + 3, 9); // the notify capability becomes another type
        assert_eq!(
            Layout::read(&Function::new(&missing)),
            Err(Error::BadCapability)
        );
    }

    /// The common configuration of one device with one queue (QueueSize 64 after select 0),
    /// offering ACCESS_PLATFORM; `queue_notify_off` reads 3.
    fn device() -> (MockIo, MockIo, MockIo, MockIo) {
        let features = F_VERSION_1 | F_ACCESS_PLATFORM | 1 << 9;
        let common = MockIo::new(0x1000).on_write(move |off, val, regs| match off {
            DEVICE_FEATURE_SELECT => {
                regs.insert(DEVICE_FEATURE, (features >> (32 * (val & 1))) & 0xffff_ffff);
            }
            QUEUE_SELECT => {
                let exists = val == 0;
                regs.insert(QUEUE_SIZE, if exists { 64 } else { 0 });
                regs.insert(QUEUE_NOTIFY_OFF, if exists { 3 } else { 0 });
            }
            _ => {}
        });
        let isr = MockIo::new(0x1000);
        isr.set(0, 1);
        let dev = MockIo::new(0x1000);
        dev.set(0, 0x1000);
        dev.set(4, 0);
        (common, MockIo::new(0x1000), isr, dev)
    }

    #[test]
    fn initialisation_and_notification_through_the_structures() {
        let (common, notify, isr, dev) = device();
        let layout = Layout::read(&Function::new(&Config::qemu(0x1042))).unwrap();
        let regions = [
            (0x0000, &common),
            (0x3000, &notify),
            (0x1000, &isr),
            (0x2000, &dev),
        ];
        let t = PciTransport::new(2, &layout, |r| {
            regions
                .iter()
                .find(|(off, _)| *off == r.offset)
                .map(|&(_, io)| io)
        })
        .unwrap();
        assert_eq!(t.device_id(), 2);
        assert_eq!(
            t.negotiate(1 << 9),
            Ok(F_VERSION_1 | F_ACCESS_PLATFORM | 1 << 9)
        );
        assert_eq!(t.queue_size(0, 128), Ok(64));
        assert_eq!(t.queue_size(1, 128), Err(Error::NoQueue(1)));
        let ram = MockRam::new(1 << 20);
        let q = Virtqueue::new(&ram, 16).unwrap();
        t.attach_queue(0, &q).unwrap();
        t.driver_ok();
        assert_eq!(
            common.get(DEVICE_STATUS) as u32,
            status::ACKNOWLEDGE | status::DRIVER | status::FEATURES_OK | status::DRIVER_OK
        );
        assert_eq!(common.get(QUEUE_SIZE), 16, "driver wrote its size");
        assert_eq!(common.get(QUEUE_DESC), q.desc_address() & 0xffff_ffff);
        assert_eq!(common.get(QUEUE_DESC + 4), q.desc_address() >> 32);
        assert_eq!(common.get(QUEUE_DEVICE), q.used_address() & 0xffff_ffff);
        assert_eq!(common.get(QUEUE_ENABLE), 1);
        assert_eq!(
            t.config64(0),
            Ok(0x1000),
            "capacity through the device window"
        );
        t.notify(0);
        assert_eq!(
            notify.writes(),
            [(3 * 4, 0)],
            "queue_notify_off x multiplier"
        );
        assert_eq!(t.ack_interrupt(), 1);
        // Every common-configuration access used the field's width.
        assert!(common.log().iter().all(|a| match *a {
            ::mmio::mock::Access::Read8 { offset, .. }
            | ::mmio::mock::Access::Write8 { offset, .. } =>
                offset == DEVICE_STATUS || offset == CONFIG_GENERATION,
            ::mmio::mock::Access::Read16 { offset, .. }
            | ::mmio::mock::Access::Write16 { offset, .. } => (0x10..0x20).contains(&offset),
            ::mmio::mock::Access::Read32 { offset, .. }
            | ::mmio::mock::Access::Write32 { offset, .. } => !(0x10..QUEUE_DESC).contains(&offset),
            _ => false,
        }));
        drop(t);
        assert_eq!(common.get(DEVICE_STATUS), 0, "reset on drop");
    }
}
