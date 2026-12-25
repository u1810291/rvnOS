//! The virtio-mmio transport, version 2 ("modern") only.
//!
//! Register offsets: VIRTIO 1.2 §4.2.2 "MMIO Device Register Layout" (as Linux v6.12
//! `include/uapi/linux/virtio_mmio.h`); MagicValue 0x000 = "virt", Version 0x004, DeviceID
//! 0x008, VendorID 0x00c. Initialisation: [`crate::Transport`] and §4.2.3
//! "MMIO-specific Initialization And Device Operation". Every register is 32 bits wide and
//! accessed as such (§4.2.2.2); the device-specific configuration is accessed at its fields'
//! natural width.
//!
//! Legacy (version 1) devices are refused rather than half-supported: they need a different
//! queue layout (QueuePFN, one contiguous ring). QEMU offers version 2 with
//! `-global virtio-mmio.force-legacy=false`.

use ::mmio::Io;
use ::mmio::dma;

use crate::{Error, Identity, Transport};

const MAGIC: usize = 0x000;
const VERSION: usize = 0x004;
const DEVICE_ID: usize = 0x008;
const VENDOR_ID: usize = 0x00c;
pub const MAGIC_VALUE: u32 = 0x7472_6976; // "virt", little-endian

const DEVICE_FEATURES: usize = 0x010;
const DEVICE_FEATURES_SEL: usize = 0x014;
const DRIVER_FEATURES: usize = 0x020;
const DRIVER_FEATURES_SEL: usize = 0x024;
const QUEUE_SEL: usize = 0x030;
const QUEUE_NUM_MAX: usize = 0x034;
const QUEUE_NUM: usize = 0x038;
const QUEUE_READY: usize = 0x044;
const QUEUE_NOTIFY: usize = 0x050;
const INTERRUPT_STATUS: usize = 0x060;
const INTERRUPT_ACK: usize = 0x064;
const STATUS: usize = 0x070;
const QUEUE_DESC_LOW: usize = 0x080;
const QUEUE_DESC_HIGH: usize = 0x084;
const QUEUE_DRIVER_LOW: usize = 0x090;
const QUEUE_DRIVER_HIGH: usize = 0x094;
const QUEUE_DEVICE_LOW: usize = 0x0a0;
const QUEUE_DEVICE_HIGH: usize = 0x0a4;
const CONFIG_GENERATION: usize = 0x0fc;
const CONFIG: usize = 0x100;

/// `Ok(None)` for an empty slot (DeviceID 0).
pub fn identify<I: Io>(io: &I) -> Result<Option<Identity>, Error> {
    let magic = io.read32(MAGIC);
    if magic != MAGIC_VALUE {
        return Err(Error::BadMagic(magic));
    }
    let version = io.read32(VERSION);
    if !(1..=2).contains(&version) {
        return Err(Error::UnsupportedVersion(version));
    }
    let device_id = io.read32(DEVICE_ID);
    Ok((device_id != 0).then(|| Identity {
        version,
        device_id,
        vendor_id: io.read32(VENDOR_ID),
    }))
}

/// Reads and acknowledges pending interrupt causes of the device behind `io`. Touches only
/// InterruptStatus and InterruptACK, so an interrupt handler may call it while a thread
/// holds the driver (the line is level-triggered and stays asserted until acknowledged).
pub fn ack_interrupt<I: Io>(io: &I) -> u32 {
    let pending = io.read32(INTERRUPT_STATUS);
    if pending != 0 {
        io.write32(INTERRUPT_ACK, pending);
    }
    pending
}

/// A virtio-mmio device being driven. Dropping it resets the device.
pub struct MmioTransport<I: Io> {
    io: I,
    id: Identity,
}

impl<I: Io> Drop for MmioTransport<I> {
    fn drop(&mut self) {
        // Nothing more can be done if the device ignores the reset.
        let _ = self.reset();
    }
}

impl<I: Io> MmioTransport<I> {
    /// Checks that `io` is a version 2 virtio-mmio device with a device behind it.
    pub fn new(io: I) -> Result<Self, Error> {
        match identify(&io)? {
            None => Err(Error::NoDevice),
            Some(id) if id.version != 2 => Err(Error::LegacyTransport),
            Some(id) => Ok(Self { io, id }),
        }
    }

    pub fn identity(&self) -> Identity {
        self.id
    }
}

impl<I: Io> Transport for MmioTransport<I> {
    fn device_id(&self) -> u32 {
        self.id.device_id
    }

    fn read_status(&self) -> u32 {
        self.io.read32(STATUS)
    }

    fn write_status(&self, status: u32) {
        self.io.write32(STATUS, status);
    }

    fn device_features(&self) -> u64 {
        (0..2).fold(0, |acc, sel| {
            self.io.write32(DEVICE_FEATURES_SEL, sel);
            acc | u64::from(self.io.read32(DEVICE_FEATURES)) << (32 * sel)
        })
    }

    fn write_driver_features(&self, features: u64) {
        for sel in 0..2 {
            self.io.write32(DRIVER_FEATURES_SEL, sel);
            self.io
                .write32(DRIVER_FEATURES, (features >> (32 * sel)) as u32);
        }
    }

    fn queue_max(&self, index: u16) -> u16 {
        self.io.write32(QUEUE_SEL, u32::from(index));
        self.io
            .read32(QUEUE_NUM_MAX)
            .min(u32::from(crate::queue::MAX_SIZE)) as u16
    }

    fn queue_enabled(&self, index: u16) -> bool {
        self.io.write32(QUEUE_SEL, u32::from(index));
        self.io.read32(QUEUE_READY) != 0
    }

    fn enable_queue(&self, index: u16, size: u16, desc: u64, avail: u64, used: u64) {
        self.io.write32(QUEUE_SEL, u32::from(index));
        self.io.write32(QUEUE_NUM, u32::from(size));
        for (low, high, addr) in [
            (QUEUE_DESC_LOW, QUEUE_DESC_HIGH, desc),
            (QUEUE_DRIVER_LOW, QUEUE_DRIVER_HIGH, avail),
            (QUEUE_DEVICE_LOW, QUEUE_DEVICE_HIGH, used),
        ] {
            self.io.write32(low, addr as u32);
            self.io.write32(high, (addr >> 32) as u32);
        }
        self.io.write32(QUEUE_READY, 1);
    }

    fn notify(&self, index: u16) {
        dma::wmb();
        self.io.write32(QUEUE_NOTIFY, u32::from(index));
    }

    fn ack_interrupt(&self) -> u32 {
        ack_interrupt(&self.io)
    }

    fn config_generation(&self) -> u32 {
        self.io.read32(CONFIG_GENERATION)
    }

    fn config8(&self, offset: usize) -> u8 {
        self.io.read8(CONFIG + offset)
    }

    fn write_config8(&self, offset: usize, value: u8) {
        self.io.write8(CONFIG + offset, value)
    }

    fn config32(&self, offset: usize) -> u32 {
        self.io.read32(CONFIG + offset)
    }

    fn write_config32(&self, offset: usize, value: u32) {
        self.io.write32(CONFIG + offset, value)
    }
}
