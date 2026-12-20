//! The virtio-mmio transport, version 2 ("modern") only.
//!
//! Register offsets: VIRTIO 1.2 §4.2.2 "MMIO Device Register Layout" (as Linux v6.12
//! `include/uapi/linux/virtio_mmio.h`). Initialisation order: §3.1.1 "Driver Requirements:
//! Device Initialization" and §4.2.3 "MMIO-specific Initialization And Device Operation".
//! Status bits and VIRTIO_F_VERSION_1: §2.1 and §6 (Linux `virtio_config.h`).
//!
//! Legacy (version 1) devices are refused rather than half-supported: they need a different
//! queue layout (QueuePFN, one contiguous ring). QEMU offers version 2 with
//! `-global virtio-mmio.force-legacy=false`.

use mmio::Io;
use mmio::dma::{self, DmaMemory};

use crate::queue::Virtqueue;
use crate::{Error, Identity, identify};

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

pub mod status {
    pub const ACKNOWLEDGE: u32 = 1;
    pub const DRIVER: u32 = 2;
    pub const DRIVER_OK: u32 = 4;
    pub const FEATURES_OK: u32 = 8;
    pub const NEEDS_RESET: u32 = 0x40;
    pub const FAILED: u32 = 0x80;
}

/// Feature bit 32: the device follows VIRTIO 1.x (required).
pub const F_VERSION_1: u64 = 1 << 32;

/// InterruptStatus bits (§4.2.2): a used buffer, or a configuration change.
pub const INT_VRING: u32 = 1;
pub const INT_CONFIG: u32 = 2;

/// Reads of Status after a reset before giving up (QEMU resets synchronously).
const RESET_POLLS: usize = 10_000;
/// Re-reads of a multi-word config field while the device keeps changing it.
const CONFIG_RETRIES: usize = 16;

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

/// A device being driven. Dropping it resets the device, so a driver that keeps its
/// `Transport` as its first field (fields drop in order) stops the device before its DMA
/// buffers are freed.
pub struct Transport<I: Io> {
    io: I,
    id: Identity,
}

impl<I: Io> Drop for Transport<I> {
    fn drop(&mut self) {
        // Nothing more can be done if the device ignores the reset.
        let _ = self.reset();
    }
}

impl<I: Io> Transport<I> {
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

    pub fn device_id(&self) -> u32 {
        self.id.device_id
    }

    pub fn status(&self) -> u32 {
        self.io.read32(STATUS)
    }

    fn set_status(&self, bits: u32) {
        self.io.write32(STATUS, self.status() | bits);
    }

    /// Resets the device, then negotiates features: the result is the device's features
    /// masked by `supported` plus VERSION_1, which is required. Queues are set up next with
    /// [`Self::attach_queue`], and [`Self::driver_ok`] finishes initialisation.
    pub fn negotiate(&self, supported: u64) -> Result<u64, Error> {
        self.reset()?;
        self.set_status(status::ACKNOWLEDGE);
        self.set_status(status::DRIVER);
        let device = self.features();
        if device & F_VERSION_1 == 0 {
            self.fail();
            return Err(Error::FeaturesRejected);
        }
        let wanted = device & (supported | F_VERSION_1);
        for sel in 0..2 {
            self.io.write32(DRIVER_FEATURES_SEL, sel);
            self.io
                .write32(DRIVER_FEATURES, (wanted >> (32 * sel)) as u32);
        }
        self.set_status(status::FEATURES_OK);
        if self.status() & status::FEATURES_OK == 0 {
            self.fail();
            return Err(Error::FeaturesRejected);
        }
        Ok(wanted)
    }

    /// The device's feature bits (both 32-bit words).
    pub fn features(&self) -> u64 {
        (0..2).fold(0, |acc, sel| {
            self.io.write32(DEVICE_FEATURES_SEL, sel);
            acc | u64::from(self.io.read32(DEVICE_FEATURES)) << (32 * sel)
        })
    }

    /// Largest size queue `index` accepts (0: the queue does not exist).
    pub fn queue_max(&self, index: u16) -> u16 {
        self.io.write32(QUEUE_SEL, u32::from(index));
        self.io
            .read32(QUEUE_NUM_MAX)
            .min(u32::from(crate::queue::MAX_SIZE)) as u16
    }

    /// The largest power-of-two size, at most `wanted`, that queue `index` accepts.
    pub fn queue_size(&self, index: u16, wanted: u16) -> Result<u16, Error> {
        let max = self.queue_max(index).min(wanted);
        if max == 0 {
            return Err(Error::NoQueue(index));
        }
        Ok(1 << max.ilog2())
    }

    /// Gives `queue` to the device as queue `index`.
    pub fn attach_queue<M: DmaMemory>(
        &self,
        index: u16,
        queue: &Virtqueue<M>,
    ) -> Result<(), Error> {
        self.io.write32(QUEUE_SEL, u32::from(index));
        if self.io.read32(QUEUE_READY) != 0 {
            return Err(Error::QueueInUse(index));
        }
        let max = self.io.read32(QUEUE_NUM_MAX);
        if max == 0 {
            return Err(Error::NoQueue(index));
        }
        if u32::from(queue.size()) > max {
            return Err(Error::BadQueueSize(queue.size()));
        }
        self.io.write32(QUEUE_NUM, u32::from(queue.size()));
        for (low, high, addr) in [
            (QUEUE_DESC_LOW, QUEUE_DESC_HIGH, queue.desc_address()),
            (QUEUE_DRIVER_LOW, QUEUE_DRIVER_HIGH, queue.avail_address()),
            (QUEUE_DEVICE_LOW, QUEUE_DEVICE_HIGH, queue.used_address()),
        ] {
            self.io.write32(low, addr as u32);
            self.io.write32(high, (addr >> 32) as u32);
        }
        self.io.write32(QUEUE_READY, 1);
        Ok(())
    }

    /// Resets the device: once Status reads back 0 it no longer touches its queues or any
    /// buffer it was given (§2.1, §4.2.2.1).
    pub fn reset(&self) -> Result<(), Error> {
        self.io.write32(STATUS, 0);
        if (0..RESET_POLLS).any(|_| self.status() == 0) {
            Ok(())
        } else {
            Err(Error::ResetTimeout)
        }
    }

    /// Ends initialisation: the device may now use its queues.
    pub fn driver_ok(&self) {
        self.set_status(status::DRIVER_OK);
    }

    /// Tells the device the driver gave up on it.
    pub fn fail(&self) {
        self.set_status(status::FAILED);
    }

    /// Whether the device reports an internal error and must be reset (§2.1.1).
    pub fn needs_reset(&self) -> bool {
        self.status() & status::NEEDS_RESET != 0
    }

    /// Tells the device queue `index` has new buffers.
    pub fn notify(&self, index: u16) {
        // Ring updates must reach the device before the doorbell.
        dma::wmb();
        self.io.write32(QUEUE_NOTIFY, u32::from(index));
    }

    /// Reads and acknowledges pending interrupt causes ([`INT_VRING`], [`INT_CONFIG`]).
    pub fn ack_interrupt(&self) -> u32 {
        ack_interrupt(&self.io)
    }

    /// A 32-bit field of the device-specific configuration.
    pub fn config32(&self, offset: usize) -> u32 {
        self.io.read32(CONFIG + offset)
    }

    pub fn write_config32(&self, offset: usize, value: u32) {
        self.io.write32(CONFIG + offset, value)
    }

    /// A 64-bit configuration field, read as two 32-bit halves (the access width §4.2.2.2
    /// prescribes) and retried until ConfigGeneration shows no change in between (§2.5.1).
    pub fn config64(&self, offset: usize) -> Result<u64, Error> {
        for _ in 0..CONFIG_RETRIES {
            let before = self.io.read32(CONFIG_GENERATION);
            let low = self.config32(offset);
            let high = self.config32(offset + 4);
            if self.io.read32(CONFIG_GENERATION) == before {
                return Ok(u64::from(high) << 32 | u64::from(low));
            }
        }
        Err(Error::ConfigUnstable)
    }
}
