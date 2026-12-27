//! DMA buffers: owned frames handed to a device by bus address.
//!
//! A [`DmaBuffer`] owns its frames for its whole life, so the memory cannot be reused while
//! the buffer exists. Drivers keep their buffers for as long as the device may access them;
//! devices are never unbound yet, so in practice that is forever. When IOMMUs are programmed
//! (K8), the bus address becomes an IOMMU mapping kept in a core-owned table and torn down
//! on unbind (docs/design/kernel-architecture.md §4), instead of the physical address used here.
//!
//! Only `dma-coherent` devices may use these buffers: nothing here cleans or invalidates
//! caches.

use core::cell::Cell;
use core::marker::PhantomData;

use mmio::dma::{DmaAllocator, DmaMemory, check_range};

use crate::mm::{self, OwnedFrames};

/// Zeroed, page-aligned, physically contiguous memory for one device.
///
/// `Send` but not `Sync`: writes go through `&self`, so one CPU at a time may hold it (the
/// kernel keeps drivers behind locks).
#[derive(Debug)]
pub struct DmaBuffer {
    frames: OwnedFrames,
    size: usize,
    _not_sync: PhantomData<Cell<()>>,
}

impl DmaBuffer {
    /// Physical address of the first byte (what a process mapping this buffer needs; devices
    /// behind an IOMMU use an IOVA instead, see `bus_address` of the wrapping type).
    pub fn phys(&self) -> u64 {
        self.frames.phys()
    }

    /// `None` before the MMU is on or when no contiguous run of frames is free.
    pub fn new(size: usize) -> Option<Self> {
        Self::new_aligned(size, ::mm::PAGE_SIZE as usize)
    }

    /// As [`Self::new`], with the physical address a multiple of `align` (a power of two;
    /// at least a page).
    pub fn new_aligned(size: usize, align: usize) -> Option<Self> {
        let page = ::mm::PAGE_SIZE as usize;
        let pages = size.max(1).div_ceil(page);
        let mut frames = mm::alloc_frames(pages, align.max(page) / page)?;
        frames.as_bytes_mut().fill(0);
        Some(Self {
            frames,
            size,
            _not_sync: PhantomData,
        })
    }

    #[track_caller]
    fn ptr(&self, offset: usize, len: usize, align: usize) -> *mut u8 {
        check_range(self.size, offset, len, align);
        (crate::mm::phys_to_virt(self.frames.phys()) as usize + offset) as *mut u8
    }
}

/// Allocates [`DmaBuffer`]s from the frame allocator.
pub struct FrameDma;

impl DmaAllocator for FrameDma {
    type Memory = DmaBuffer;
    fn alloc(&self, size: usize) -> Option<DmaBuffer> {
        DmaBuffer::new(size)
    }
    fn alloc_aligned(&self, size: usize, align: usize) -> Option<DmaBuffer> {
        DmaBuffer::new_aligned(size, align)
    }
}

// SAFETY (for every access below): `ptr` checked that the range lies inside this buffer's
// frames and is aligned for the access width. The frames are RW Normal, reached through the linear map,
// memory owned by `self` until drop. Fixed-width accesses are volatile because the device
// may write the same bytes concurrently; byte copies are used only on ranges the driver
// protocol keeps away from the device at that moment.
impl DmaMemory for DmaBuffer {
    fn bus_address(&self) -> u64 {
        self.frames.phys()
    }
    fn size(&self) -> usize {
        self.size
    }
    fn read16(&self, offset: usize) -> u16 {
        // SAFETY: see above.
        unsafe { (self.ptr(offset, 2, 2) as *const u16).read_volatile() }
    }
    fn read32(&self, offset: usize) -> u32 {
        // SAFETY: see above.
        unsafe { (self.ptr(offset, 4, 4) as *const u32).read_volatile() }
    }
    fn read64(&self, offset: usize) -> u64 {
        // SAFETY: see above.
        unsafe { (self.ptr(offset, 8, 8) as *const u64).read_volatile() }
    }
    fn write16(&self, offset: usize, value: u16) {
        // SAFETY: see above.
        unsafe { (self.ptr(offset, 2, 2) as *mut u16).write_volatile(value) }
    }
    fn write32(&self, offset: usize, value: u32) {
        // SAFETY: see above.
        unsafe { (self.ptr(offset, 4, 4) as *mut u32).write_volatile(value) }
    }
    fn write64(&self, offset: usize, value: u64) {
        // SAFETY: see above.
        unsafe { (self.ptr(offset, 8, 8) as *mut u64).write_volatile(value) }
    }
    fn read_bytes(&self, offset: usize, dst: &mut [u8]) {
        let src = self.ptr(offset, dst.len(), 1);
        // SAFETY: see above; `dst` is a distinct Rust allocation, so the ranges are disjoint.
        unsafe { core::ptr::copy_nonoverlapping(src, dst.as_mut_ptr(), dst.len()) }
    }
    fn write_bytes(&self, offset: usize, src: &[u8]) {
        let dst = self.ptr(offset, src.len(), 1);
        // SAFETY: see above; `src` is a distinct Rust allocation.
        unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), dst, src.len()) }
    }
    fn fill(&self, offset: usize, len: usize, value: u8) {
        let dst = self.ptr(offset, len, 1);
        // SAFETY: see above.
        unsafe { core::ptr::write_bytes(dst, value, len) }
    }
}
