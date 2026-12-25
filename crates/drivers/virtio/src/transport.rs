//! What a device driver needs from a transport (VIRTIO 1.2 §4 "Virtio Transport Options").
//!
//! The block, GPU and input drivers are written against [`Transport`], so the same driver
//! runs over virtio-mmio ([`crate::mmio::MmioTransport`]) and virtio-pci
//! ([`crate::pci::PciTransport`]). A transport implements the register-level accessors; the
//! initialisation sequence that is the same for every transport is provided here:
//! §3.1.1 "Driver Requirements: Device Initialization" (reset, ACKNOWLEDGE, DRIVER, features,
//! FEATURES_OK, queues, DRIVER_OK). Status bits and feature bits: §2.1 and §6, as Linux v6.12
//! `include/uapi/linux/virtio_config.h`.
//!
//! **Reset on drop.** Every transport resets its device when dropped. A driver keeps its
//! transport as its first field (fields drop in order), so the device is stopped before the
//! driver's DMA buffers are freed or unmapped.

use ::mmio::dma::DmaMemory;

use crate::Error;
use crate::queue::Virtqueue;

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
/// Feature bit 33: the device's memory accesses go through the platform's IOMMU, so it is
/// given bus addresses (IOVAs), never physical ones (§6.1). Always accepted when offered:
/// the drivers only ever hand the device addresses from their DMA allocator. A device that
/// offers it refuses FEATURES_OK without it (QEMU 8.2 `virtio_validate_features`).
pub const F_ACCESS_PLATFORM: u64 = 1 << 33;

/// Interrupt causes, the same bits in virtio-mmio InterruptStatus (§4.2.2) and the virtio-pci
/// ISR status (§4.1.4.5): a used buffer, or a configuration change.
pub const INT_VRING: u32 = 1;
pub const INT_CONFIG: u32 = 2;

/// Reads of the device status after a reset before giving up (QEMU resets synchronously).
const RESET_POLLS: usize = 10_000;
/// Re-reads of a multi-word config field while the device keeps changing it.
const CONFIG_RETRIES: usize = 16;

pub trait Transport {
    fn device_id(&self) -> u32;
    /// The device status (§2.1).
    fn read_status(&self) -> u32;
    fn write_status(&self, status: u32);
    /// The device's feature bits, both 32-bit words.
    fn device_features(&self) -> u64;
    fn write_driver_features(&self, features: u64);
    /// Largest size queue `index` accepts (0: the queue does not exist).
    fn queue_max(&self, index: u16) -> u16;
    /// Whether queue `index` is enabled (in use).
    fn queue_enabled(&self, index: u16) -> bool;
    /// Gives queue `index` its size and ring addresses, then enables it. Checked by
    /// [`Self::attach_queue`] beforehand.
    fn enable_queue(&self, index: u16, size: u16, desc: u64, avail: u64, used: u64);
    /// Tells the device queue `index` has new buffers (after a barrier: ring updates must
    /// reach the device before the doorbell).
    fn notify(&self, index: u16);
    /// Reads and acknowledges pending interrupt causes ([`INT_VRING`], [`INT_CONFIG`]).
    fn ack_interrupt(&self) -> u32;
    fn config_generation(&self) -> u32;
    /// Fields of the device-specific configuration, at their natural width.
    fn config8(&self, offset: usize) -> u8;
    fn write_config8(&self, offset: usize, value: u8);
    fn config32(&self, offset: usize) -> u32;
    fn write_config32(&self, offset: usize, value: u32);

    /// Resets the device: once the status reads back 0 it no longer touches its queues or any
    /// buffer it was given (§2.1, §2.4).
    fn reset(&self) -> Result<(), Error> {
        self.write_status(0);
        if (0..RESET_POLLS).any(|_| self.read_status() == 0) {
            Ok(())
        } else {
            Err(Error::ResetTimeout)
        }
    }

    /// Adds `bits` to the device status.
    fn set_status(&self, bits: u32) {
        self.write_status(self.read_status() | bits);
    }

    /// Resets the device, then negotiates features: the result is the device's features
    /// masked by `supported`, plus VERSION_1 (required) and ACCESS_PLATFORM (if offered).
    /// Queues are set up next with [`Self::attach_queue`], and [`Self::driver_ok`] finishes
    /// initialisation.
    fn negotiate(&self, supported: u64) -> Result<u64, Error> {
        self.reset()?;
        self.set_status(status::ACKNOWLEDGE);
        self.set_status(status::DRIVER);
        let device = self.device_features();
        if device & F_VERSION_1 == 0 {
            self.fail();
            return Err(Error::FeaturesRejected);
        }
        let wanted = device & (supported | F_VERSION_1 | F_ACCESS_PLATFORM);
        self.write_driver_features(wanted);
        self.set_status(status::FEATURES_OK);
        if self.read_status() & status::FEATURES_OK == 0 {
            self.fail();
            return Err(Error::FeaturesRejected);
        }
        Ok(wanted)
    }

    /// The largest power-of-two size, at most `wanted`, that queue `index` accepts.
    fn queue_size(&self, index: u16, wanted: u16) -> Result<u16, Error> {
        let max = self.queue_max(index).min(wanted);
        if max == 0 {
            return Err(Error::NoQueue(index));
        }
        Ok(1 << max.ilog2())
    }

    /// Gives `queue` to the device as queue `index`.
    fn attach_queue<M: DmaMemory>(&self, index: u16, queue: &Virtqueue<M>) -> Result<(), Error> {
        if self.queue_enabled(index) {
            return Err(Error::QueueInUse(index));
        }
        let max = self.queue_max(index);
        if max == 0 {
            return Err(Error::NoQueue(index));
        }
        if queue.size() > max {
            return Err(Error::BadQueueSize(queue.size()));
        }
        self.enable_queue(
            index,
            queue.size(),
            queue.desc_address(),
            queue.avail_address(),
            queue.used_address(),
        );
        Ok(())
    }

    /// Ends initialisation: the device may now use its queues.
    fn driver_ok(&self) {
        self.set_status(status::DRIVER_OK);
    }

    /// Tells the device the driver gave up on it.
    fn fail(&self) {
        self.set_status(status::FAILED);
    }

    /// Whether the device reports an internal error and must be reset (§2.1.1). QEMU sets it
    /// when a request names memory the device cannot reach (`virtio_error`).
    fn needs_reset(&self) -> bool {
        self.read_status() & status::NEEDS_RESET != 0
    }

    /// A 64-bit configuration field, read as two 32-bit halves and retried until the
    /// configuration generation shows no change in between (§2.5.1).
    fn config64(&self, offset: usize) -> Result<u64, Error> {
        for _ in 0..CONFIG_RETRIES {
            let before = self.config_generation();
            let low = self.config32(offset);
            let high = self.config32(offset + 4);
            if self.config_generation() == before {
                return Ok(u64::from(high) << 32 | u64::from(low));
            }
        }
        Err(Error::ConfigUnstable)
    }
}
