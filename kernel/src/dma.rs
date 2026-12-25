//! DMA memory handed to drivers: direct, or translated through the device's IOMMU domain.
//!
//! A device the DT puts behind an IOMMU gets [`Allocator::Mapped`]: every buffer is mapped
//! into that device's domain only, and the device is given the IOVA. Any other device gets
//! [`Allocator::Direct`] (physical bus addresses, as in K7), because nothing could restrict
//! it anyway (QEMU's virtio-mmio slots).

use mmio::dma::{DmaAllocator, DmaMemory};

use kcore::dma::{DmaBuffer, FrameDma};

use crate::iommu;

#[derive(Debug)]
pub enum Buffer {
    Direct(DmaBuffer),
    Mapped(iommu::Mapped),
}

impl Buffer {
    /// Whether the device sees this buffer through an IOMMU.
    pub fn is_translated(&self) -> bool {
        matches!(self, Buffer::Mapped(_))
    }

    /// Physical address of the buffer's first byte (not the IOVA the device uses).
    pub fn phys(&self) -> u64 {
        self.mem().phys()
    }

    fn mem(&self) -> &DmaBuffer {
        match self {
            Buffer::Direct(b) => b,
            Buffer::Mapped(m) => m.memory(),
        }
    }
}

impl DmaMemory for Buffer {
    fn bus_address(&self) -> u64 {
        match self {
            Buffer::Direct(b) => b.bus_address(),
            Buffer::Mapped(m) => m.iova(),
        }
    }
    fn size(&self) -> usize {
        self.mem().size()
    }
    fn read16(&self, offset: usize) -> u16 {
        self.mem().read16(offset)
    }
    fn read32(&self, offset: usize) -> u32 {
        self.mem().read32(offset)
    }
    fn read64(&self, offset: usize) -> u64 {
        self.mem().read64(offset)
    }
    fn write16(&self, offset: usize, value: u16) {
        self.mem().write16(offset, value)
    }
    fn write32(&self, offset: usize, value: u32) {
        self.mem().write32(offset, value)
    }
    fn write64(&self, offset: usize, value: u64) {
        self.mem().write64(offset, value)
    }
    fn read_bytes(&self, offset: usize, dst: &mut [u8]) {
        self.mem().read_bytes(offset, dst)
    }
    fn write_bytes(&self, offset: usize, src: &[u8]) {
        self.mem().write_bytes(offset, src)
    }
    fn fill(&self, offset: usize, len: usize, value: u8) {
        self.mem().fill(offset, len, value)
    }
}

/// Where a device's DMA buffers come from.
#[derive(Debug, Clone, Copy)]
pub enum Allocator {
    Direct,
    Mapped(iommu::Domain),
}

impl Allocator {
    pub fn domain(&self) -> Option<iommu::Domain> {
        match self {
            Allocator::Direct => None,
            Allocator::Mapped(d) => Some(*d),
        }
    }
}

impl DmaAllocator for Allocator {
    type Memory = Buffer;

    fn alloc(&self, size: usize) -> Option<Buffer> {
        self.alloc_aligned(size, mmio::dma::PAGE_ALIGN)
    }

    fn alloc_aligned(&self, size: usize, align: usize) -> Option<Buffer> {
        match self {
            Allocator::Direct => FrameDma.alloc_aligned(size, align).map(Buffer::Direct),
            Allocator::Mapped(domain) => domain.alloc(size, align).map(Buffer::Mapped),
        }
    }
}
