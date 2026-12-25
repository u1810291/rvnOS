//! Memory shared with DMA-capable devices.
//!
//! Drivers see DMA memory only through [`DmaMemory`]: bounds- and alignment-checked accesses
//! at offsets, plus the bus address to hand to the device. Fixed-width accesses are single
//! volatile loads and stores, so a field the device updates concurrently (a virtqueue index)
//! is read whole. Two backends implement it:
//!
//! * `kcore::dma::DmaBuffer`: frames owned by the kernel, Normal memory in the linear map.
//! * [`crate::mock::MockDma`] (feature `mock`): a window into a host-side fake RAM that a
//!   device model reads and writes by bus address.
//!
//! Ordering between CPU accesses to DMA memory and the device is the driver's job, with
//! [`wmb`], [`rmb`] and [`mb`]. These are outer-shareable barriers, as Linux's
//! `dma_wmb`/`dma_rmb` on arm64 (`arch/arm64/include/asm/barrier.h`: `dmb oshst`,
//! `dmb oshld`), so they also order Normal-memory stores before a later Device-memory store
//! such as a doorbell.
//!
//! Coherency: only devices the DT marks `dma-coherent` may be given these buffers. There is
//! no cache maintenance here.

/// A buffer the device can address. Offsets are relative to the buffer.
pub trait DmaMemory {
    /// Address the device uses for offset 0. With no IOMMU programmed (until K8) this is the
    /// physical address.
    fn bus_address(&self) -> u64;
    /// Size in bytes.
    fn size(&self) -> usize;
    fn read16(&self, offset: usize) -> u16;
    fn read32(&self, offset: usize) -> u32;
    fn read64(&self, offset: usize) -> u64;
    fn write16(&self, offset: usize, value: u16);
    fn write32(&self, offset: usize, value: u32);
    fn write64(&self, offset: usize, value: u64);
    /// Copies out bytes the device is not accessing (for example, a completed buffer).
    fn read_bytes(&self, offset: usize, dst: &mut [u8]);
    /// Copies in bytes the device is not accessing (a buffer not yet handed over).
    fn write_bytes(&self, offset: usize, src: &[u8]);
    /// Sets `len` bytes to `value`.
    fn fill(&self, offset: usize, len: usize, value: u8);
}

impl<T: DmaMemory + ?Sized> DmaMemory for &T {
    fn bus_address(&self) -> u64 {
        (**self).bus_address()
    }
    fn size(&self) -> usize {
        (**self).size()
    }
    fn read16(&self, offset: usize) -> u16 {
        (**self).read16(offset)
    }
    fn read32(&self, offset: usize) -> u32 {
        (**self).read32(offset)
    }
    fn read64(&self, offset: usize) -> u64 {
        (**self).read64(offset)
    }
    fn write16(&self, offset: usize, value: u16) {
        (**self).write16(offset, value)
    }
    fn write32(&self, offset: usize, value: u32) {
        (**self).write32(offset, value)
    }
    fn write64(&self, offset: usize, value: u64) {
        (**self).write64(offset, value)
    }
    fn read_bytes(&self, offset: usize, dst: &mut [u8]) {
        (**self).read_bytes(offset, dst)
    }
    fn write_bytes(&self, offset: usize, src: &[u8]) {
        (**self).write_bytes(offset, src)
    }
    fn fill(&self, offset: usize, len: usize, value: u8) {
        (**self).fill(offset, len, value)
    }
}

/// Alignment every [`DmaAllocator`] guarantees: one 4 KiB page.
pub const PAGE_ALIGN: usize = 4096;

/// Hands out zeroed, page-aligned DMA buffers.
pub trait DmaAllocator {
    type Memory: DmaMemory;
    /// `None` when out of memory.
    fn alloc(&self, size: usize) -> Option<Self::Memory>;

    /// A buffer whose bus address is a multiple of `align` (a power of two), for structures
    /// a device requires aligned to their size (an SMMU stream table). The default handles
    /// page alignment only.
    fn alloc_aligned(&self, size: usize, align: usize) -> Option<Self::Memory> {
        if align <= PAGE_ALIGN {
            self.alloc(size)
        } else {
            None
        }
    }
}

impl<T: DmaAllocator + ?Sized> DmaAllocator for &T {
    type Memory = T::Memory;
    fn alloc(&self, size: usize) -> Option<Self::Memory> {
        (**self).alloc(size)
    }
    fn alloc_aligned(&self, size: usize, align: usize) -> Option<Self::Memory> {
        (**self).alloc_aligned(size, align)
    }
}

/// Panics unless `offset..offset + len` lies inside a buffer of `size` bytes and `offset` is
/// a multiple of `align`.
#[track_caller]
pub fn check_range(size: usize, offset: usize, len: usize, align: usize) {
    let end = offset.checked_add(len);
    if end.is_none_or(|end| end > size) {
        panic!("DMA access {offset:#x}+{len} outside a {size:#x}-byte buffer");
    }
    if !offset.is_multiple_of(align) {
        panic!("misaligned {align}-byte DMA access at {offset:#x}");
    }
}

/// Orders earlier stores to DMA memory before later stores (to DMA memory or a device
/// register), as seen by the device.
#[inline(always)]
pub fn wmb() {
    imp::wmb()
}

/// Orders earlier loads from DMA memory (an index the device advanced) before later loads
/// (the data it covers).
#[inline(always)]
pub fn rmb() {
    imp::rmb()
}

/// Full barrier between earlier and later accesses, as seen by the device.
#[inline(always)]
pub fn mb() {
    imp::mb()
}

#[cfg(target_arch = "aarch64")]
mod imp {
    use core::arch::asm;

    #[inline(always)]
    pub fn wmb() {
        // SAFETY: a barrier has no effect besides ordering.
        unsafe { asm!("dmb oshst", options(nostack, preserves_flags)) };
    }
    #[inline(always)]
    pub fn rmb() {
        // SAFETY: as above.
        unsafe { asm!("dmb oshld", options(nostack, preserves_flags)) };
    }
    #[inline(always)]
    pub fn mb() {
        // SAFETY: as above.
        unsafe { asm!("dmb osh", options(nostack, preserves_flags)) };
    }
}

#[cfg(not(target_arch = "aarch64"))]
mod imp {
    use core::sync::atomic::{Ordering, fence};

    pub fn wmb() {
        fence(Ordering::Release)
    }
    pub fn rmb() {
        fence(Ordering::Acquire)
    }
    pub fn mb() {
        fence(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::check_range;

    #[test]
    fn ranges_inside_pass() {
        check_range(0x100, 0xfe, 2, 2);
        check_range(0x100, 0, 0x100, 8);
    }

    #[test]
    #[should_panic(expected = "outside")]
    fn overrun_panics() {
        check_range(0x100, 0xfc, 8, 4);
    }

    #[test]
    #[should_panic(expected = "outside")]
    fn offset_overflow_panics() {
        check_range(0x100, usize::MAX, 2, 1);
    }

    #[test]
    #[should_panic(expected = "misaligned")]
    fn misaligned_panics() {
        check_range(0x100, 0x3, 2, 2);
    }
}
