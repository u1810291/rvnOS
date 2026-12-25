//! Memory-mapped I/O access.
//!
//! Drivers are written against the [`Io`] trait and never see raw pointers, so every driver
//! crate can be `#![forbid(unsafe_code)]`. Two backends implement it:
//!
//! * [`MmioRegion`]: real device registers. Creating one is `unsafe` and happens only in the
//!   trusted core (`kcore::resources`), which hands out each physical range at most once.
//! * [`mock::MockIo`] (feature `mock`): a recording register file for host unit tests.
//!
//! Every access is bounds- and alignment-checked against the region, so a driver bug becomes a
//! panic with a register offset instead of a stray write to some other device. Most devices
//! take 32- and 64-bit accesses only; 8- and 16-bit accesses exist for register files that
//! require their natural width (PCI configuration space, virtio-pci structures: VIRTIO 1.2
//! §4.1.3.1).
//!
//! Memory shared with devices (DMA) has the same shape: the [`dma::DmaMemory`] trait, with
//! the real buffers in `kcore::dma` and a fake RAM in [`mock::MockRam`].

#![cfg_attr(not(test), no_std)]

pub mod dma;

/// Offset between a physical address and the virtual address the kernel reaches it at (the
/// kernel's linear map). Register regions are described by physical address (device tree);
/// every access adds this. Zero on the host, where tests use real pointers.
pub const PHYS_OFFSET: usize = if cfg!(target_os = "none") {
    0xffff_0000_0000_0000
} else {
    0
};

#[cfg(any(test, feature = "mock"))]
pub mod mock;

/// Register-level access to one device's MMIO window. Offsets are relative to the window base.
pub trait Io {
    /// Size of the window in bytes.
    fn size(&self) -> usize;
    fn read8(&self, offset: usize) -> u8;
    fn write8(&self, offset: usize, value: u8);
    fn read16(&self, offset: usize) -> u16;
    fn write16(&self, offset: usize, value: u16);
    fn read32(&self, offset: usize) -> u32;
    fn write32(&self, offset: usize, value: u32);
    fn read64(&self, offset: usize) -> u64;
    fn write64(&self, offset: usize, value: u64);
}

impl<T: Io + ?Sized> Io for &T {
    fn size(&self) -> usize {
        (**self).size()
    }
    fn read8(&self, offset: usize) -> u8 {
        (**self).read8(offset)
    }
    fn write8(&self, offset: usize, value: u8) {
        (**self).write8(offset, value)
    }
    fn read16(&self, offset: usize) -> u16 {
        (**self).read16(offset)
    }
    fn write16(&self, offset: usize, value: u16) {
        (**self).write16(offset, value)
    }
    fn read32(&self, offset: usize) -> u32 {
        (**self).read32(offset)
    }
    fn write32(&self, offset: usize, value: u32) {
        (**self).write32(offset, value)
    }
    fn read64(&self, offset: usize) -> u64 {
        (**self).read64(offset)
    }
    fn write64(&self, offset: usize, value: u64) {
        (**self).write64(offset, value)
    }
}

/// Panics unless `offset..offset + width` lies inside a window of `size` bytes and is
/// naturally aligned. Device registers fault (or silently misbehave) on unaligned access.
#[track_caller]
pub fn check_access(size: usize, offset: usize, width: usize) {
    assert!(
        offset.is_multiple_of(width),
        "misaligned {width}-byte MMIO access at offset {offset:#x}"
    );
    assert!(
        offset.checked_add(width).is_some_and(|end| end <= size),
        "MMIO access at offset {offset:#x} outside a {size:#x}-byte region"
    );
}

/// An exclusively owned window of device registers.
///
/// Not `Clone`: uniqueness is what lets the core promise that no two drivers program the same
/// registers. Sub-windows are carved out by consuming the parent ([`MmioRegion::into_subregion`]).
#[derive(Debug)]
pub struct MmioRegion {
    base: usize,
    size: usize,
}

impl MmioRegion {
    /// # Safety
    ///
    /// `base..base + size` must be device memory that is accessible at these addresses for the
    /// rest of the program (mapped as Device memory, or the MMU is off), and no other
    /// `MmioRegion` or pointer may be used to access any byte of it.
    pub const unsafe fn new(base: usize, size: usize) -> Self {
        Self { base, size }
    }

    /// Address of the first register (virtual address; equal to physical while the MMU is off).
    pub fn base(&self) -> usize {
        self.base
    }

    /// Narrows the window to `offset..offset + size`, giving up the rest.
    #[track_caller]
    pub fn into_subregion(self, offset: usize, size: usize) -> MmioRegion {
        assert!(
            offset.checked_add(size).is_some_and(|end| end <= self.size),
            "subregion {offset:#x}+{size:#x} outside a {:#x}-byte region",
            self.size
        );
        MmioRegion {
            base: self.base + offset,
            size,
        }
    }
}

impl MmioRegion {
    /// A borrowed window `offset..offset + size` (e.g. one CPU's GIC redistributor frame
    /// inside the shared region). The parent stays usable; views may overlap.
    #[track_caller]
    pub fn view(&self, offset: usize, size: usize) -> MmioView<'_> {
        assert!(
            offset.checked_add(size).is_some_and(|end| end <= self.size),
            "view {offset:#x}+{size:#x} outside a {:#x}-byte region",
            self.size
        );
        MmioView {
            base: self.base + offset,
            size,
            _region: core::marker::PhantomData,
        }
    }
}

/// A borrowed part of an [`MmioRegion`].
#[derive(Debug)]
pub struct MmioView<'a> {
    base: usize,
    size: usize,
    _region: core::marker::PhantomData<&'a MmioRegion>,
}

impl Io for MmioView<'_> {
    fn size(&self) -> usize {
        self.size
    }

    #[track_caller]
    fn read32(&self, offset: usize) -> u32 {
        check_access(self.size, offset, 4);
        // SAFETY: in bounds of a sub-window of a live MmioRegion (whose contract covers it).
        unsafe { raw::read32(self.base + offset) }
    }

    #[track_caller]
    fn write32(&self, offset: usize, value: u32) {
        check_access(self.size, offset, 4);
        // SAFETY: as in `read32`.
        unsafe { raw::write32(self.base + offset, value) }
    }

    #[track_caller]
    fn read64(&self, offset: usize) -> u64 {
        check_access(self.size, offset, 8);
        // SAFETY: as in `read32`.
        unsafe { raw::read64(self.base + offset) }
    }

    #[track_caller]
    fn write64(&self, offset: usize, value: u64) {
        check_access(self.size, offset, 8);
        // SAFETY: as in `read32`.
        unsafe { raw::write64(self.base + offset, value) }
    }

    #[track_caller]
    fn read8(&self, offset: usize) -> u8 {
        check_access(self.size, offset, 1);
        // SAFETY: as in `read32`.
        unsafe { raw::read8(self.base + offset) }
    }

    #[track_caller]
    fn write8(&self, offset: usize, value: u8) {
        check_access(self.size, offset, 1);
        // SAFETY: as in `read32`.
        unsafe { raw::write8(self.base + offset, value) }
    }

    #[track_caller]
    fn read16(&self, offset: usize) -> u16 {
        check_access(self.size, offset, 2);
        // SAFETY: as in `read32`.
        unsafe { raw::read16(self.base + offset) }
    }

    #[track_caller]
    fn write16(&self, offset: usize, value: u16) {
        check_access(self.size, offset, 2);
        // SAFETY: as in `read32`.
        unsafe { raw::write16(self.base + offset, value) }
    }
}

impl Io for MmioRegion {
    fn size(&self) -> usize {
        self.size
    }

    #[track_caller]
    fn read32(&self, offset: usize) -> u32 {
        check_access(self.size, offset, 4);
        // SAFETY: in bounds and aligned (checked above); `new`'s contract makes the address
        // valid, exclusively ours, device memory.
        unsafe { raw::read32(self.base + offset) }
    }

    #[track_caller]
    fn write32(&self, offset: usize, value: u32) {
        check_access(self.size, offset, 4);
        // SAFETY: as in `read32`.
        unsafe { raw::write32(self.base + offset, value) }
    }

    #[track_caller]
    fn read64(&self, offset: usize) -> u64 {
        check_access(self.size, offset, 8);
        // SAFETY: as in `read32`.
        unsafe { raw::read64(self.base + offset) }
    }

    #[track_caller]
    fn write64(&self, offset: usize, value: u64) {
        check_access(self.size, offset, 8);
        // SAFETY: as in `read32`.
        unsafe { raw::write64(self.base + offset, value) }
    }

    #[track_caller]
    fn read8(&self, offset: usize) -> u8 {
        check_access(self.size, offset, 1);
        // SAFETY: as in `read32`.
        unsafe { raw::read8(self.base + offset) }
    }

    #[track_caller]
    fn write8(&self, offset: usize, value: u8) {
        check_access(self.size, offset, 1);
        // SAFETY: as in `read32`.
        unsafe { raw::write8(self.base + offset, value) }
    }

    #[track_caller]
    fn read16(&self, offset: usize) -> u16 {
        check_access(self.size, offset, 2);
        // SAFETY: as in `read32`.
        unsafe { raw::read16(self.base + offset) }
    }

    #[track_caller]
    fn write16(&self, offset: usize, value: u16) {
        check_access(self.size, offset, 2);
        // SAFETY: as in `read32`.
        unsafe { raw::write16(self.base + offset, value) }
    }
}

/// Single-instruction accessors.
///
/// On AArch64 these are inline assembly rather than `read_volatile`, which LLVM may lower to
/// load/store forms with writeback. Those set ESR.ISV=0 on a stage-2 abort, so a hypervisor
/// (KVM, or pKVM if the kernel ever runs under one) cannot emulate the access.
mod raw {
    #[cfg(target_arch = "aarch64")]
    mod imp {
        use core::arch::asm;

        pub unsafe fn read8(addr: usize) -> u8 {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            let value: u32;
            // SAFETY: caller guarantees `addr` is a valid device register.
            unsafe {
                asm!("ldrb {v:w}, [{a}]", a = in(reg) addr, v = out(reg) value,
                     options(nostack, preserves_flags))
            };
            value as u8
        }

        pub unsafe fn write8(addr: usize, value: u8) {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid device register.
            unsafe {
                asm!("strb {v:w}, [{a}]", a = in(reg) addr, v = in(reg) u32::from(value),
                     options(nostack, preserves_flags))
            };
        }

        pub unsafe fn read16(addr: usize) -> u16 {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            let value: u32;
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe {
                asm!("ldrh {v:w}, [{a}]", a = in(reg) addr, v = out(reg) value,
                     options(nostack, preserves_flags))
            };
            value as u16
        }

        pub unsafe fn write16(addr: usize, value: u16) {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe {
                asm!("strh {v:w}, [{a}]", a = in(reg) addr, v = in(reg) u32::from(value),
                     options(nostack, preserves_flags))
            };
        }

        pub unsafe fn read32(addr: usize) -> u32 {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            let value: u32;
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe {
                asm!("ldr {v:w}, [{a}]", a = in(reg) addr, v = out(reg) value,
                     options(nostack, preserves_flags))
            };
            value
        }

        pub unsafe fn write32(addr: usize, value: u32) {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe {
                asm!("str {v:w}, [{a}]", a = in(reg) addr, v = in(reg) value,
                     options(nostack, preserves_flags))
            };
        }

        pub unsafe fn read64(addr: usize) -> u64 {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            let value: u64;
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe {
                asm!("ldr {v:x}, [{a}]", a = in(reg) addr, v = out(reg) value,
                     options(nostack, preserves_flags))
            };
            value
        }

        pub unsafe fn write64(addr: usize, value: u64) {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe {
                asm!("str {v:x}, [{a}]", a = in(reg) addr, v = in(reg) value,
                     options(nostack, preserves_flags))
            };
        }
    }

    #[cfg(not(target_arch = "aarch64"))]
    mod imp {
        pub unsafe fn read8(addr: usize) -> u8 {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid device register.
            unsafe { core::ptr::read_volatile(addr as *const u8) }
        }
        pub unsafe fn write8(addr: usize, value: u8) {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid device register.
            unsafe { core::ptr::write_volatile(addr as *mut u8, value) }
        }
        pub unsafe fn read16(addr: usize) -> u16 {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe { core::ptr::read_volatile(addr as *const u16) }
        }
        pub unsafe fn write16(addr: usize, value: u16) {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe { core::ptr::write_volatile(addr as *mut u16, value) }
        }
        pub unsafe fn read32(addr: usize) -> u32 {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe { core::ptr::read_volatile(addr as *const u32) }
        }
        pub unsafe fn write32(addr: usize, value: u32) {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe { core::ptr::write_volatile(addr as *mut u32, value) }
        }
        pub unsafe fn read64(addr: usize) -> u64 {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe { core::ptr::read_volatile(addr as *const u64) }
        }
        pub unsafe fn write64(addr: usize, value: u64) {
            let addr = addr.wrapping_add(crate::PHYS_OFFSET);
            // SAFETY: caller guarantees `addr` is a valid, aligned device register.
            unsafe { core::ptr::write_volatile(addr as *mut u64, value) }
        }
    }

    pub use imp::*;
}
