//! Hand-off from `entry.s` to the kernel.

use crate::sync::BootCell;

/// Largest DTB accepted (the Linux arm64 boot protocol caps it at 2 MiB).
const MAX_DTB_SIZE: usize = 2 << 20;

/// What the boot CPU knows at kernel entry. Built once, immutable afterwards.
#[derive(Debug)]
pub struct BootInfo {
    /// The DTB, if `x0` pointed at a well-formed header that does not overlap the image.
    pub dtb: Option<&'static [u8]>,
    pub dtb_phys: u64,
    /// Exception level the bootloader entered the kernel at (the kernel itself runs at EL1).
    pub entry_el: u8,
    /// CNTVCT_EL0 at the first kernel instruction.
    pub t0: u64,
    pub load_base: u64,
    /// Memory footprint from the load base: image, BSS and boot stack.
    pub image_size: u64,
}

unsafe extern "Rust" {
    /// Provided by the kernel crate.
    fn kernel_main(info: &'static BootInfo) -> !;
}

unsafe extern "C" {
    static __image_end: u8;
}

static BOOT_INFO: BootCell<BootInfo> = BootCell::new();

/// Called from `entry.s` on the boot CPU: EL1, MMU off, interrupts masked, stack set, BSS
/// zeroed, relocations applied, VBAR_EL1 set.
#[unsafe(no_mangle)]
extern "C" fn kcore_boot_main(dtb_phys: u64, entry_el: u64, t0: u64, load_base: u64) -> ! {
    // Only the address of the linker-script symbol is used, never its contents.
    let image_end = crate::mm::virt_to_phys(&raw const __image_end as u64);
    let image_size = image_end - load_base;
    // SAFETY: MMU off (physical == virtual addresses), single CPU, and the bootloader placed
    // the DTB at `dtb_phys` per the boot protocol; `dtb_slice` validates what it can.
    let dtb = unsafe { dtb_slice(dtb_phys, load_base..image_end) };
    let info = BOOT_INFO.set(BootInfo {
        dtb,
        dtb_phys,
        entry_el: entry_el as u8,
        t0,
        load_base,
        image_size,
    });
    // SAFETY: `kernel_main` is the kernel's entry point with exactly this signature.
    unsafe { kernel_main(info) }
}

/// # Safety
/// Physical addresses must be directly accessible (MMU off) and, if the header is valid, the
/// bootloader must have placed a DTB of that size at `pa` that nothing will modify.
unsafe fn dtb_slice(pa: u64, image: core::ops::Range<u64>) -> Option<&'static [u8]> {
    if pa == 0 || !pa.is_multiple_of(8) {
        return None;
    }
    // SAFETY: reading the 8-byte header the bootloader promised; caller's contract.
    let head = unsafe { core::slice::from_raw_parts(crate::mm::phys_to_virt(pa) as *const u8, 8) };
    let magic = u32::from_be_bytes(head[0..4].try_into().ok()?);
    let size = u32::from_be_bytes(head[4..8].try_into().ok()?) as usize;
    if magic != 0xd00d_feed || !(40..=MAX_DTB_SIZE).contains(&size) {
        return None;
    }
    let end = pa.checked_add(size as u64)?;
    if pa < image.end && image.start < end {
        return None; // BSS zeroing would already have clobbered it
    }
    // SAFETY: size checked against the header; caller's contract covers the rest.
    Some(unsafe { core::slice::from_raw_parts(crate::mm::phys_to_virt(pa) as *const u8, size) })
}
