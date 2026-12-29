//! MMU, physical frames and the kernel heap: the unsafe glue around the `mm` crate.
//!
//! [`enable`] runs once on the boot CPU, before interrupts are unmasked:
//! 1. builds an identity map in a small early pool of page-table frames (no allocator yet):
//!    - kernel text RX, rodata R, data/BSS/stack RW+XN (W^X, with SCTLR_EL1.WXN as backstop);
//!    - the rest of mappable RAM RW+XN;
//!    - MMIO claimed so far as Device-nGnRE;
//!    - nothing else, so stray accesses fault;
//! 2. invalidates the data cache over everything written with caches off, then enables the
//!    MMU and data cache;
//! 3. builds the frame allocator (one bitmap zone per DT memory range), now with caches on;
//! 4. carves the heap from frames and installs the global allocator.
//!
//! The map is an identity map (VA == PA): every `MmioRegion` and physical address handed out
//! before the MMU was on stays valid. The high-half kernel layout arrives with user space (K6).

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::arch::asm;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use mm::PAGE_SIZE;
use mm::bitmap::{self, BitmapAllocator};
use mm::heap::{BLOCK, GRANULE, Heap};
use mm::paging::{self, Attributes, ENTRIES, MapError, TableMemory};
use mm::plan::Plan;
use mm::range::{PhysRange, RangeSet};
use mm::window::{Window, WindowError};
use mm::zones::{self, MAX_ZONES};

use crate::sync::IrqCell;
use crate::try_arc::TryArc;

/// Why bringing up memory management failed (`enable` and what it calls). Always fatal at boot,
/// but typed so the report, the tests and the caller can tell the causes apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MmuError {
    AlreadyEnabled,
    /// The CPU has no 4 KiB translation granule.
    NoGranule4K,
    /// No usable RAM range is large enough for the early page-table pool.
    NoEarlyPool,
    /// The root translation table could not be allocated.
    NoRootTable,
    /// A range set ran out of room.
    RangeCapacity,
    /// Building the kernel's page tables failed.
    PageMap(MapError),
    Zones(zones::ZoneError),
    /// Two released frame ranges overlap.
    FrameOverlap,
    NoHeapMemory,
    NoHeapMetadata,
}

impl core::fmt::Display for MmuError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::AlreadyEnabled => f.write_str("MMU already enabled"),
            Self::NoGranule4K => f.write_str("CPU does not support the 4 KiB translation granule"),
            Self::NoEarlyPool => f.write_str("no usable RAM for the early page-table pool"),
            Self::NoRootTable => f.write_str("page map: no root table"),
            Self::RangeCapacity => f.write_str("memory map: too many ranges"),
            Self::PageMap(e) => f.write_str(match e {
                MapError::Unaligned => "page map: unaligned range",
                MapError::OutOfRange => "page map: address beyond 48 bits",
                MapError::WritableAndExecutable => "page map: W^X violation",
                MapError::ExecutableDevice => "page map: executable device memory",
                MapError::UserDevice => "page map: device memory in user space",
                MapError::OutOfTables => "page map: out of page-table frames",
                MapError::Conflict { .. } => "page map: conflicting mapping",
            }),
            Self::Zones(e) => core::fmt::Display::fmt(e, f),
            Self::FrameOverlap => f.write_str("frame zone: overlapping usable ranges"),
            Self::NoHeapMemory => f.write_str("no RAM for the heap"),
            Self::NoHeapMetadata => f.write_str("no RAM for heap metadata"),
        }
    }
}

impl From<MapError> for MmuError {
    fn from(e: MapError) -> Self {
        Self::PageMap(e)
    }
}

impl From<zones::ZoneError> for MmuError {
    fn from(e: zones::ZoneError) -> Self {
        Self::Zones(e)
    }
}

/// [`probe_unmapped`] refused: the address is mapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappedError;

/// Why a user mapping or a write into a user address space failed. Recoverable: the caller
/// (the process loader, `fb_map`) decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserMapError {
    /// `pages * PAGE_SIZE` overflows.
    TooLarge,
    /// Not page aligned, outside the user range, or without user attributes.
    BadRange,
    /// No frame for a user page or a page table, or no heap to record it.
    OutOfMemory,
    /// The range collides with an existing mapping.
    Conflict,
    /// A write reached a user address that is not mapped.
    Unmapped,
    /// A write reached a page that another address space maps too.
    Shared,
    /// No free ASID for one more address space ([`AddressSpace::fork`]).
    NoAsid,
    /// [`AddressSpace::map`]: no gap in the window is large enough, or the limit is reached.
    NoRoom,
    /// [`AddressSpace::unmap`]: not all of the range was mapped by [`AddressSpace::map`].
    NotMapped,
    /// [`AddressSpace::map_shared`]: the address space holds [`MAX_SHARED`] of them already.
    TooManyShared,
}

impl core::fmt::Display for UserMapError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "mapping too large",
            Self::BadRange => "not a page-aligned user range with user attributes",
            Self::OutOfMemory => "out of memory for user pages or page tables",
            Self::Conflict => "user mapping conflicts or out of page tables",
            Self::Unmapped => "write to an unmapped user address",
            Self::Shared => "write to a shared user page",
            Self::NoAsid => "out of address space identifiers",
            Self::NoRoom => "no room for one more mapping",
            Self::NotMapped => "not a mapped range",
            Self::TooManyShared => "too many shared mappings",
        })
    }
}

pub mod kstack;
pub use kstack::KernelStack;

/// Page tables for the initial map come from here (raven-sized RAM needs about 20).
const EARLY_POOL_PAGES: u64 = 64;
pub const MAX_FRAME_ALIGN_PAGES: usize = (zones::ZONE_ALIGN / PAGE_SIZE) as usize;
const HEAP_MIN: u64 = 256 << 10;
const HEAP_MAX: u64 = 4 << 20;

const SCTLR_M: u64 = 1 << 0;
const SCTLR_C: u64 = 1 << 2;
const SCTLR_I: u64 = 1 << 12;
const SCTLR_WXN: u64 = 1 << 19;

/// Offset of the kernel's linear map: virtual address = physical address + `PHYS_OFFSET`.
pub const PHYS_OFFSET: u64 = mmio::PHYS_OFFSET as u64;

/// Virtual address at which the kernel reaches physical address `pa`.
pub const fn phys_to_virt(pa: u64) -> u64 {
    pa + PHYS_OFFSET
}

/// Physical address behind a linear-map virtual address.
pub const fn virt_to_phys(va: u64) -> u64 {
    va - PHYS_OFFSET
}

unsafe extern "C" {
    static __image_start: u8;
    static __rodata_start: u8;
    static __data_start: u8;
    static __image_end: u8;
    /// Early translation tables (entry.s): the all-zero level 0 sits 12 KiB in.
    static kcore_early_pt: u8;
}

struct ImageLayout {
    whole: PhysRange,
    text: PhysRange,
    rodata: PhysRange,
    data: PhysRange,
}

fn image_layout() -> ImageLayout {
    let start = virt_to_phys(&raw const __image_start as u64);
    let rodata = virt_to_phys(&raw const __rodata_start as u64);
    let data = virt_to_phys(&raw const __data_start as u64);
    let end = virt_to_phys(&raw const __image_end as u64);
    ImageLayout {
        whole: PhysRange { start, end },
        text: PhysRange { start, end: rodata },
        rodata: PhysRange {
            start: rodata,
            end: data,
        },
        data: PhysRange { start: data, end },
    }
}

fn isb() {
    // SAFETY: barrier only.
    unsafe { asm!("isb", options(nostack, preserves_flags)) };
}

/// Translation tables accessed by physical address. Valid because the MMU is either off or
/// identity-maps all RAM, and table frames come only from `alloc` (early pool or frames).
struct PhysTables<A: FnMut() -> Option<u64>> {
    alloc: A,
    allocated: usize,
}

impl<A: FnMut() -> Option<u64>> TableMemory for PhysTables<A> {
    fn alloc_table(&mut self) -> Option<u64> {
        let pa = (self.alloc)()?;
        for i in 0..ENTRIES {
            self.write(pa, i, 0);
        }
        self.allocated += 1;
        Some(pa)
    }

    fn read(&self, table: u64, index: usize) -> u64 {
        assert!(index < ENTRIES && table.is_multiple_of(PAGE_SIZE));
        // SAFETY: `table` is a table frame owned by the translation tables (from `alloc` or a
        // descriptor written by `mm::paging`), accessible at its physical address.
        unsafe { ptr::read_volatile((phys_to_virt(table) as *const u64).add(index)) }
    }

    fn write(&mut self, table: u64, index: usize, value: u64) {
        assert!(index < ENTRIES && table.is_multiple_of(PAGE_SIZE));
        // SAFETY: as in `read`; nothing else holds references into table frames.
        unsafe { ptr::write_volatile((phys_to_virt(table) as *mut u64).add(index), value) }
    }

    fn publish(&mut self) {
        // Without a barrier others may see stores to different places in any order. A table walk
        // counts as an observer of its own (Arm ARM DDI 0487C.a, page D4-2218, "Ordering and completion
        // of TLB maintenance instructions").
        // Linux does the same before it links a table (`pmd_install`, v6.12 mm/memory.c).
        // SAFETY: barrier only.
        unsafe { asm!("dmb ishst", options(nostack, preserves_flags)) };
    }
}

/// Maps physical range `r` at its linear-map address (`phys_to_virt`).
fn map_linear<M: TableMemory>(
    mem: &mut M,
    root: u64,
    r: PhysRange,
    attrs: Attributes,
) -> Result<usize, MmuError> {
    if r.is_empty() {
        return Ok(0);
    }
    Ok(paging::map(
        mem,
        root,
        phys_to_virt(r.start),
        r.start,
        r.len(),
        attrs,
    )?)
}

struct Zone {
    base: u64,
    frames: BitmapAllocator<'static>,
}

struct FrameState {
    zones: [Option<Zone>; MAX_ZONES],
}

static FRAMES: IrqCell<FrameState> = IrqCell::new(FrameState {
    zones: [const { None }; MAX_ZONES],
});
/// TTBR0 root of the kernel identity map once the MMU is on.
static ROOT: IrqCell<Option<u64>> = IrqCell::new(None);
static HEAP: IrqCell<Option<Heap<'static>>> = IrqCell::new(None);

#[derive(Debug, Clone, Copy)]
pub struct Report {
    /// CNTVCT_EL0 right after SCTLR_EL1.M was set.
    pub mmu_on_at: u64,
    pub pa_bits: u32,
    pub early_tables: usize,
    pub mapped_entries: usize,
    pub zones: usize,
    pub frames_total: usize,
    pub frames_free: usize,
    pub heap_bytes: u64,
}

/// Whether the kernel's real tables are installed (the MMU itself is on from the first
/// instructions, with the early 1 GiB blocks; see `entry.s`).
pub fn is_enabled() -> bool {
    ROOT.with(|r| r.is_some())
}

/// Builds the kernel's address space from `plan` and enables the MMU, frames and heap.
pub fn enable(plan: &Plan) -> Result<Report, MmuError> {
    if is_enabled() {
        return Err(MmuError::AlreadyEnabled);
    }
    assert!(
        crate::irq::are_masked(),
        "mm::enable with interrupts unmasked"
    );
    let mmfr0 = read_sysreg!("id_aa64mmfr0_el1");
    if (mmfr0 >> 28) & 0xf == 0xf {
        return Err(MmuError::NoGranule4K);
    }
    // TCR_EL1.IPS uses the PARange encoding; capped at 48 bits (no 52-bit descriptors).
    let pa_range = (mmfr0 & 0xf).min(5);
    let pa_bits = [32, 36, 40, 42, 44, 48][pa_range as usize];

    let pool = plan
        .usable
        .as_slice()
        .iter()
        .find(|r| r.len() >= EARLY_POOL_PAGES * PAGE_SIZE)
        .map(|r| PhysRange {
            start: r.start,
            end: r.start + EARLY_POOL_PAGES * PAGE_SIZE,
        })
        .ok_or(MmuError::NoEarlyPool)?;
    let mut next = pool.start;
    let mut tables = PhysTables {
        alloc: || {
            let pa = next;
            (pa < pool.end).then(|| {
                next = pa + PAGE_SIZE;
                pa
            })
        },
        allocated: 0,
    };

    let root = paging::new_root(&mut tables).map_err(|_| MmuError::NoRootTable)?;
    let image = image_layout();
    let mut mapped = 0;
    mapped += map_linear(&mut tables, root, image.text, Attributes::KERNEL_TEXT)?;
    mapped += map_linear(&mut tables, root, image.rodata, Attributes::KERNEL_RODATA)?;
    mapped += map_linear(&mut tables, root, image.data, Attributes::KERNEL_DATA)?;
    let mut ram: RangeSet<{ mm::plan::MAX_RANGES }> = plan.map;
    ram.remove(image.whole)
        .map_err(|_| MmuError::RangeCapacity)?;
    for r in ram.as_slice() {
        mapped += map_linear(&mut tables, root, *r, Attributes::KERNEL_DATA)?;
    }
    let mut device_result = Ok(0);
    crate::resources::for_each_claim(|r| {
        if device_result.is_ok() {
            device_result = map_linear(
                &mut tables,
                root,
                r.align_outward(PAGE_SIZE),
                Attributes::DEVICE,
            );
        }
    });
    mapped += device_result?;
    let early_tables = tables.allocated;
    let consumed = PhysRange {
        start: pool.start,
        end: pool.start + early_tables as u64 * PAGE_SIZE,
    };

    // Everything written so far went straight to memory (caches off). Drop any stale lines
    // for those addresses so enabling the cache cannot resurrect old contents.
    invalidate_dcache(image.whole);
    invalidate_dcache(consumed);
    // SAFETY: the tables identity-map the running code, its stack and data with the right
    // permissions, MAIR/TCR match the descriptor format, and the D-cache was invalidated.
    unsafe { enable_mmu(root) };
    let mmu_on_at = crate::timer::counter();
    crate::sync::enable_atomics();
    ROOT.with(|r| *r = Some(root));

    let (zones, frames_total) = init_frames(plan, consumed)?;
    let heap_bytes = init_heap()?;
    let (frames_free, _) = frame_stats();
    Ok(Report {
        mmu_on_at,
        pa_bits,
        early_tables,
        mapped_entries: mapped,
        zones,
        frames_total,
        frames_free,
        heap_bytes,
    })
}

fn dcache_line() -> u64 {
    4 << ((read_sysreg!("ctr_el0") >> 16) & 0xf)
}

fn invalidate_dcache(r: PhysRange) {
    let line = dcache_line();
    let mut addr = phys_to_virt(r.start) & !(line - 1);
    let end = phys_to_virt(r.end);
    while addr < end {
        // SAFETY: invalidating lines of memory the kernel owns and has written uncached.
        unsafe { asm!("dc ivac, {}", in(reg) addr, options(nostack, preserves_flags)) };
        addr += line;
    }
    // SAFETY: barrier only.
    unsafe { asm!("dsb sy", options(nostack, preserves_flags)) };
}

/// Cleans data-cache lines covering `pa..pa + len` to the point of coherency, so a CPU or
/// device reading with caches off sees the current contents.
pub(crate) fn clean_dcache(pa: u64, len: u64) {
    let line = dcache_line();
    let mut addr = phys_to_virt(pa) & !(line - 1);
    while addr < phys_to_virt(pa) + len {
        // SAFETY: cleaning (write-back) lines of memory the kernel owns has no other effect.
        unsafe { asm!("dc cvac, {}", in(reg) addr, options(nostack, preserves_flags)) };
        addr += line;
    }
    // SAFETY: barrier only.
    unsafe { asm!("dsb ish", options(nostack, preserves_flags)) };
}

/// Switches the kernel's mappings (TTBR1) from the early 1 GiB blocks to `root` and turns on
/// the data cache and write-xor-execute enforcement.
///
/// # Safety
/// `root` must map everything the CPU touches across this call (the running code, stack and
/// data) at the same virtual addresses as the early tables, and the data cache must have been
/// invalidated for memory written with it off. TCR_EL1 and MAIR_EL1 were set by entry.s.
unsafe fn enable_mmu(root: u64) {
    write_sysreg!("ttbr1_el1", root);
    // SAFETY: barriers and local TLB invalidation only.
    unsafe {
        asm!(
            "dsb ish",
            "isb",
            "tlbi vmalle1",
            "dsb ish",
            "isb",
            options(nostack, preserves_flags)
        )
    };
    let sctlr = read_sysreg!("sctlr_el1") | SCTLR_M | SCTLR_C | SCTLR_I | SCTLR_WXN;
    write_sysreg!("sctlr_el1", sctlr);
    isb();
}

fn init_frames(plan: &Plan, consumed: PhysRange) -> Result<(usize, usize), MmuError> {
    let layout = zones::layout(plan.ram.as_slice(), &plan.usable, consumed)?;
    let mut total = 0;
    FRAMES.with(|state| {
        for (slot, zone) in state.zones.iter_mut().zip(layout.zones()) {
            // SAFETY: `zone.storage` is mapped RAM (usable ⊆ map), page aligned, large
            // enough for `words_for(pages)` u64s, and `zones::layout` removed it from the
            // memory released below, so this slice is its only owner from now on.
            let words = unsafe {
                core::slice::from_raw_parts_mut(
                    phys_to_virt(zone.storage.start) as *mut u64,
                    bitmap::words_for(zone.pages),
                )
            };
            let mut frames = BitmapAllocator::new(words, zone.pages);
            for (first, count) in layout.releases(zone) {
                frames
                    .release(first, count)
                    .map_err(|_| MmuError::FrameOverlap)?;
            }
            total += frames.free_units();
            *slot = Some(Zone {
                base: zone.base,
                frames,
            });
        }
        Ok((layout.zones().len(), total))
    })
}

fn alloc_pages_raw(count: usize, align: usize) -> Option<u64> {
    if align > MAX_FRAME_ALIGN_PAGES {
        return None;
    }
    FRAMES.with(|f| {
        f.zones.iter_mut().flatten().find_map(|z| {
            z.frames
                .alloc(count, align)
                .map(|unit| z.base + unit as u64 * PAGE_SIZE)
        })
    })
}

fn free_pages_raw(pa: u64, count: usize) -> Result<(), bitmap::Error> {
    FRAMES.with(|f| {
        let zone = f
            .zones
            .iter_mut()
            .flatten()
            .find(|z| pa >= z.base && ((pa - z.base) / PAGE_SIZE) < z.frames.units() as u64)
            .ok_or(bitmap::Error::OutOfRange)?;
        zone.frames
            .free(((pa - zone.base) / PAGE_SIZE) as usize, count)
    })
}

/// `(free, total)` frames.
pub fn frame_stats() -> (usize, usize) {
    FRAMES.with(|f| {
        let free = f
            .zones
            .iter()
            .flatten()
            .map(|z| z.frames.free_units())
            .sum();
        let total = f.zones.iter().flatten().map(|z| z.frames.units()).sum();
        (free, total)
    })
}

/// Physically contiguous frames, exclusively owned; freed on drop.
#[derive(Debug)]
pub struct OwnedFrames {
    pa: u64,
    pages: usize,
}

impl OwnedFrames {
    pub fn phys(&self) -> u64 {
        self.pa
    }

    pub fn pages(&self) -> usize {
        self.pages
    }

    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: the frames are mapped RW normal memory (usable ⊆ mapped RAM) and owned
        // exclusively by `self` until drop; any byte value is a valid u8.
        unsafe {
            core::slice::from_raw_parts(
                phys_to_virt(self.pa) as *const u8,
                self.pages * PAGE_SIZE as usize,
            )
        }
    }

    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: as in `as_bytes`, and `&mut self` makes the access unique.
        unsafe {
            core::slice::from_raw_parts_mut(
                phys_to_virt(self.pa) as *mut u8,
                self.pages * PAGE_SIZE as usize,
            )
        }
    }
}

impl OwnedFrames {
    /// Gives up ownership without freeing (memory handed to another CPU for good).
    pub fn leak(self) -> u64 {
        let pa = self.pa;
        core::mem::forget(self);
        pa
    }
}

impl Drop for OwnedFrames {
    fn drop(&mut self) {
        if let Err(e) = free_pages_raw(self.pa, self.pages) {
            panic!("freeing frames {:#x}+{}: {e:?}", self.pa, self.pages);
        }
    }
}

/// `pages` contiguous frames whose physical address is a multiple of `align_pages` pages
/// (power of two, at most [`MAX_FRAME_ALIGN_PAGES`]). `None` before [`enable`] or when out
/// of memory.
pub fn alloc_frames(pages: usize, align_pages: usize) -> Option<OwnedFrames> {
    let pa = alloc_pages_raw(pages, align_pages)?;
    Some(OwnedFrames { pa, pages })
}

fn init_heap() -> Result<u64, MmuError> {
    let (free, _) = frame_stats();
    let size = (free as u64 * PAGE_SIZE / 8).clamp(HEAP_MIN, HEAP_MAX) & !(PAGE_SIZE - 1);
    let units = (size / GRANULE) as usize;
    let words = bitmap::words_for(units);
    let meta_pages = ((words * 8) as u64).div_ceil(PAGE_SIZE) as usize;
    let base = alloc_pages_raw((size / PAGE_SIZE) as usize, 1).ok_or(MmuError::NoHeapMemory)?;
    let meta = alloc_pages_raw(meta_pages, 1).ok_or(MmuError::NoHeapMetadata)?;
    // SAFETY: freshly allocated, mapped RW frames that are never freed: this slice is their
    // only owner.
    let storage = unsafe { core::slice::from_raw_parts_mut(phys_to_virt(meta) as *mut u64, words) };
    HEAP.with(|h| *h = Some(Heap::new(phys_to_virt(base), storage, units)));
    Ok(size)
}

/// `(free, total)` heap bytes.
pub fn heap_stats() -> (u64, u64) {
    HEAP.with(|h| h.as_ref().map_or((0, 0), |h| (h.free_bytes(), h.size())))
}

/// Whether less than `1 / fraction` of the heap is free in whole blocks ([`Heap::whole_bytes`]):
/// what is kept for allocations that cannot be refused must be of use to them, and free bytes can
/// all be gaps that programs left between small objects.
pub fn heap_below(fraction: u64) -> bool {
    !heap_leaves(0, fraction)
}

/// Whether the whole blocks are still `1 / fraction` of the heap after an allocation of `size`.
pub fn heap_leaves(size: u64, fraction: u64) -> bool {
    HEAP.with(|h| {
        h.as_ref().is_some_and(|h| {
            // It may start and end inside a block.
            let taken = if size == 0 { 0 } else { size + 2 * BLOCK };
            h.whole_bytes() >= taken + h.size() / fraction
        })
    })
}

/// Allocation-failure injection (test only, `docs/design/overflow-and-allocation-failure.md`): the `N`th heap
/// allocation made by the arming CPU after [`inject_arm`] returns null, as if the heap were
/// exhausted. 0 = off. One relaxed load per allocation when off.
static INJECT_AT: AtomicU64 = AtomicU64::new(0);
/// Heap allocations the arming CPU has made since [`inject_arm`].
static INJECT_COUNT: AtomicU64 = AtomicU64::new(0);
static INJECT_CPU: AtomicUsize = AtomicUsize::new(0);
static INJECT_FIRED: AtomicBool = AtomicBool::new(false);

fn inject_hit(fail_at: u64) -> bool {
    // Other CPUs' allocations are not counted: the sweep must be deterministic.
    if crate::cpu::id() != INJECT_CPU.load(Ordering::Relaxed) {
        return false;
    }
    if INJECT_COUNT.fetch_add(1, Ordering::Relaxed) + 1 != fail_at {
        return false;
    }
    INJECT_FIRED.store(true, Ordering::Relaxed);
    true
}

/// Starts counting this CPU's heap allocations and makes the `nth` (1-based) fail, once.
/// `u64::MAX` only counts. Pair with [`inject_disarm`].
pub fn inject_arm(nth: u64) {
    INJECT_CPU.store(crate::cpu::id(), Ordering::Relaxed);
    INJECT_COUNT.store(0, Ordering::Relaxed);
    INJECT_FIRED.store(false, Ordering::Relaxed);
    INJECT_AT.store(nth, Ordering::Release);
}

/// Stops injecting; returns the allocations counted and whether the injected failure happened.
pub fn inject_disarm() -> (u64, bool) {
    INJECT_AT.store(0, Ordering::Release);
    (
        INJECT_COUNT.load(Ordering::Relaxed),
        INJECT_FIRED.load(Ordering::Relaxed),
    )
}

struct KernelAllocator;

// SAFETY: `Heap` returns disjoint, in-bounds, suitably aligned ranges of mapped RW memory
// that nothing else owns, and frees only what it handed out (it rejects anything else).
unsafe impl GlobalAlloc for KernelAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let fail_at = INJECT_AT.load(Ordering::Relaxed);
        if fail_at != 0 && inject_hit(fail_at) {
            return ptr::null_mut();
        }
        HEAP.with(|h| {
            h.as_mut()
                .and_then(|h| h.alloc(layout.size(), layout.align()))
        })
        .map_or(ptr::null_mut(), |addr| addr as *mut u8)
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        let result = HEAP.with(|h| h.as_mut().map(|h| h.free(p as u64, layout.size())));
        if let Some(Err(e)) = result {
            panic!("heap: invalid free of {p:p} ({layout:?}): {e:?}");
        }
    }
}

#[global_allocator]
static ALLOCATOR: KernelAllocator = KernelAllocator;

/// Maps a newly claimed MMIO range as Device memory. No-op while the MMU is off.
pub(crate) fn map_device(r: PhysRange) -> Result<(), MmuError> {
    ROOT.with(|root| {
        let Some(root) = *root else { return Ok(()) };
        let mut tables = PhysTables {
            alloc: || alloc_pages_raw(1, 1),
            allocated: 0,
        };
        map_linear(
            &mut tables,
            root,
            r.align_outward(PAGE_SIZE),
            Attributes::DEVICE,
        )?;
        // New entries only (never a live one changed): make them visible to the walker.
        // SAFETY: barriers only.
        unsafe { asm!("dsb ishst", "isb", options(nostack, preserves_flags)) };
        Ok(())
    })
}

fn par(va: u64, write: bool) -> Option<u64> {
    let par: u64;
    // SAFETY: address translation instructions only update PAR_EL1.
    unsafe {
        if write {
            asm!("at s1e1w, {va}", "isb", "mrs {par}, par_el1", va = in(reg) va, par = out(reg) par,
                 options(nostack, preserves_flags));
        } else {
            asm!("at s1e1r, {va}", "isb", "mrs {par}, par_el1", va = in(reg) va, par = out(reg) par,
                 options(nostack, preserves_flags));
        }
    }
    (par & 1 == 0).then_some((par & 0x0000_ffff_ffff_f000) | (va & 0xfff))
}

/// Physical address of `va` as the hardware translates it for an EL1 read.
pub fn translate(va: u64) -> Option<u64> {
    par(va, false)
}

/// Whether an EL1 write to `va` would be permitted.
pub fn is_writable(va: u64) -> bool {
    par(va, true).is_some()
}

/// Loads from `va`, which must be unmapped, so the load takes a translation fault. Lets the
/// self-test prove that unmapped memory really faults. Refuses mapped addresses (a load from
/// mapped MMIO could have side effects).
pub fn probe_unmapped(va: u64) -> Result<(), MappedError> {
    if translate(va).is_some() {
        return Err(MappedError);
    }
    // SAFETY: `va` is unmapped, so the load faults and touches no memory or device; the
    // synchronous exception path decides what happens next.
    unsafe { asm!("ldr {tmp}, [{va}]", va = in(reg) va, tmp = out(reg) _, options(nostack)) };
    Ok(())
}

// ---- User address spaces (K6) ----

/// User mappings live in `USER_BASE..USER_TOP`: level-0 entry 1 (512 GiB) of TTBR0. The
/// kernel lives in TTBR1 (the linear map at `PHYS_OFFSET`), so a user table maps nothing of
/// it.
pub const USER_BASE: u64 = 0x0000_0080_0000_0000;
pub const USER_TOP: u64 = 0x0000_0100_0000_0000;

/// Pages of a program's stack, and its top, with an unmapped guard region above it.
pub const STACK_PAGES: usize = 16;
pub const STACK_TOP: u64 = USER_TOP - 0x10_0000;
/// The window in which [`AddressSpace::map`] places its pages: 256 MiB that end below two
/// unmapped pages under the stack. Programs' images lie below it, and `fb_map` refuses it. Its
/// size bounds the page tables a program can make, as they are not freed before the address
/// space is.
pub const MAP_END: u64 = STACK_TOP - (STACK_PAGES as u64 + 2) * PAGE_SIZE;
pub const MAP_BASE: u64 = MAP_END - (256 << 20);
/// The most bytes mapped there at once: the records of the pages take kernel heap.
pub const MAP_LIMIT: u64 = 32 << 20;

/// TTBR0 value of the kernel-only address space (ASID 0): an all-zero level 0, so nothing
/// below 2^48 is mapped. Kernel threads run on it; the kernel itself lives in TTBR1.
pub fn kernel_ttbr0() -> u64 {
    virt_to_phys(&raw const kcore_early_pt as u64) + 3 * PAGE_SIZE
}

/// ASIDs 1..=255 (8-bit ASIDs, TCR_EL1.AS = 0); 0 is the kernel's.
static ASIDS: IrqCell<[u64; 4]> = IrqCell::new([1, 0, 0, 0]);

/// ASIDs that programs may not take. Their entries do not limit them: a thread that loads a program
/// holds one more address space, so without this the kernel's table entries could be useless
/// (docs/design/users-and-permissions.md, section 4).
pub const ASIDS_KEPT_FOR_THE_KERNEL: usize = 8;

/// A free ASID, unless `kept` or fewer are free. Counted and taken in one hold of the lock.
fn alloc_asid(kept: usize) -> Option<u16> {
    ASIDS.with(|bits| {
        let taken: u32 = bits.iter().map(|word| word.count_ones()).sum();
        if 256 - taken as usize <= kept {
            return None;
        }
        let i = (1..256).find(|&i| bits[i / 64] & (1 << (i % 64)) == 0)?;
        bits[i / 64] |= 1 << (i % 64);
        Some(i as u16)
    })
}

fn free_asid(asid: u16) {
    let i = usize::from(asid);
    ASIDS.with(|bits| bits[i / 64] &= !(1 << (i % 64)));
}

/// One frame of user memory, shared by the address spaces that map it (`fork`, copy on write)
/// and freed by the last one to drop it.
struct UserPage {
    pa: u64,
}

impl Drop for UserPage {
    fn drop(&mut self) {
        let _ = free_pages_raw(self.pa, 1);
    }
}

/// A page of one address space. `attrs` are what the program may do with it, which the table
/// entry does not show while the page is shared: a writable one is then mapped read-only.
struct Mapped {
    va: u64,
    page: TryArc<UserPage>,
    attrs: Attributes,
}

/// Shared mappings ([`AddressSpace::map_shared`]) one address space holds at most.
pub const MAX_SHARED: usize = 4;

/// What an address space calls, with the token, once its translations of a shared mapping are
/// gone for good: the owner of the frames may use them again.
pub type Release = (fn(u64), u64);

/// Everything that changes in an address space. Its lock covers the page tables too: every
/// change of an entry is made under it, together with the list.
struct UserFrames {
    tables: Vec<u64>,
    /// Sorted by `va` whenever the lock is free. Shared mappings are not in it.
    pages: Vec<Mapped>,
    /// What [`AddressSpace::map`] has taken of its window.
    window: Window,
    /// Shared mappings made, and what to call for them when the address space goes.
    shared: usize,
    releases: [Option<Release>; MAX_SHARED],
    /// Faults resolved: writes to copy-on-write pages, and translation faults tried again.
    write_faults: u64,
    translation_faults: u64,
}

impl UserFrames {
    fn find(&self, va: u64) -> Option<usize> {
        self.pages
            .binary_search_by_key(&(va & !(PAGE_SIZE - 1)), |p| p.va)
            .ok()
    }
}

/// What [`AddressSpace::resolve_write`] made of a write fault (and
/// [`AddressSpace::resolve_translation`] of a translation fault).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolved {
    /// The page is writable now: the access can be tried again.
    Yes,
    /// Not a write this address space allows.
    NotOurs,
    /// No memory for a copy of the page. Nothing changed.
    OutOfMemory,
}

/// No page is mapped and no `fork` made once less than this fraction of the kernel heap is
/// free. Page lists and records are allocated with a way to be refused, but one program must
/// not eat what the kernel keeps for allocations that cannot be (an address space, a thread,
/// map nodes). The kernel's process start keeps the same reserve.
const HEAP_RESERVE_FRACTION: u64 = 8;
/// A copy on write is refused only further down: its record takes a few tens of bytes, and the
/// writer is killed by a refusal, although somebody else may have filled the heap. Copies are
/// still refused, so that they cannot use up all of the reserve.
const COPY_RESERVE_FRACTION: u64 = 16;

/// Whether a list may grow by `bytes`: the reserve is there after it. 0, for a list that has room,
/// takes nothing and is never refused.
fn may_grow(bytes: usize) -> bool {
    bytes == 0 || heap_leaves(bytes as u64, HEAP_RESERVE_FRACTION)
}

/// Room for `more` entries in `list`, asked for before it is taken: a `Vec` doubles.
fn room_for<T>(list: &mut Vec<T>, more: usize) -> Result<(), UserMapError> {
    let (need, held) = (list.len() + more, list.capacity());
    if need > held && !may_grow(need.max(2 * held).max(4) * size_of::<T>()) {
        return Err(UserMapError::OutOfMemory);
    }
    list.try_reserve(more)
        .map_err(|_| UserMapError::OutOfMemory)
}

/// Pages mapped, unmapped or shared by `fork` per critical section, which masks IRQs.
const BATCH: usize = 16;

/// A user address space: a private root table plus private tables for `USER_BASE..USER_TOP`, and
/// pages that are private or shared copy-on-write with address spaces forked from or into it.
/// It contains no kernel mapping. Threads on several CPUs may run on it and call into it at once.
pub struct AddressSpace {
    root: u64,
    asid: u16,
    frames: IrqCell<UserFrames>,
}

impl core::fmt::Debug for AddressSpace {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "AddressSpace(asid {}, root {:#x})", self.asid, self.root)
    }
}

fn zero_frame(pa: u64) {
    // SAFETY: `pa` is a frame just taken from the allocator, mapped RW and owned by the caller.
    unsafe { core::ptr::write_bytes(phys_to_virt(pa) as *mut u8, 0, PAGE_SIZE as usize) };
}

/// Removes the translation of the page at `va` under `asid` from every CPU's TLB, after the
/// table writes before it: DSB ISHST, TLBI VAE1IS (ASID in bits 63:48, VA bits 55:12 in bits
/// 43:0), DSB ISH, ISB (Arm ARM, TLBI VAE1IS and "TLB maintenance").
fn invalidate_page(asid: u16, va: u64) {
    let operand = u64::from(asid) << 48 | ((va >> 12) & 0x0fff_ffff_ffff);
    // SAFETY: TLB maintenance and barriers only.
    unsafe {
        asm!("dsb ishst", "tlbi vae1is, {}", "dsb ish", "isb", in(reg) operand, options(nostack, preserves_flags))
    };
}

/// Tables of an existing address space, to change entries: nothing is allocated.
fn user_tables() -> PhysTables<fn() -> Option<u64>> {
    PhysTables {
        alloc: || None,
        allocated: 0,
    }
}

/// [`fits_a_block`] for the address space, which is allocated without a way to be refused.
const _: () = assert!(fits_a_block::<AddressSpace>());

/// Whether an `Arc` or `Box` of `T` always finds a place while a whole block of the heap is free,
/// as the reserve ([`heap_below`]) promises.
pub(crate) const fn fits_a_block<T>() -> bool {
    // An `Arc` puts two counters before the value, padded to its alignment.
    let counters = if align_of::<T>() > 16 {
        align_of::<T>()
    } else {
        16
    };
    (size_of::<T>() + counters) as u64 <= BLOCK
}

impl AddressSpace {
    /// For the kernel itself and for tests: may take any free ASID.
    pub fn new() -> Option<Arc<Self>> {
        Self::try_new(0).ok()
    }

    /// For what a program asks for (`spawn`, `exec`, `fork`): refused while
    /// [`ASIDS_KEPT_FOR_THE_KERNEL`] or fewer ASIDs are free.
    pub fn new_for_program() -> Option<Arc<Self>> {
        Self::try_new(ASIDS_KEPT_FOR_THE_KERNEL).ok()
    }

    fn try_new(kept: usize) -> Result<Arc<Self>, UserMapError> {
        // The kernel's tables exist (MMU enabled).
        ROOT.with(|r| *r).ok_or(UserMapError::OutOfMemory)?;
        let asid = alloc_asid(kept).ok_or(UserMapError::NoAsid)?;
        let Some(root) = alloc_pages_raw(1, 1) else {
            free_asid(asid);
            return Err(UserMapError::OutOfMemory);
        };
        zero_frame(root);
        Ok(Arc::new(Self {
            root,
            asid,
            frames: IrqCell::new(UserFrames {
                tables: Vec::new(),
                pages: Vec::new(),
                window: Window::new(MAP_BASE, MAP_END, MAP_LIMIT),
                shared: 0,
                releases: [None; MAX_SHARED],
                write_faults: 0,
                translation_faults: 0,
            }),
        }))
    }

    pub fn asid(&self) -> u16 {
        self.asid
    }

    /// TTBR0_EL1 value: root table with the ASID in bits 63:48.
    pub fn ttbr0(&self) -> u64 {
        self.root | (u64::from(self.asid) << 48)
    }

    /// Maps `pages` fresh zero-filled pages at `va` with user attributes `attrs`. On an error
    /// the pages mapped before it stay (a loader drops the whole address space).
    pub fn map_zeroed(&self, va: u64, pages: usize, attrs: Attributes) -> Result<(), UserMapError> {
        let len = (pages as u64)
            .checked_mul(PAGE_SIZE)
            .ok_or(UserMapError::TooLarge)?;
        if !attrs.user
            || !va.is_multiple_of(PAGE_SIZE)
            || va < USER_BASE
            || va.checked_add(len).is_none_or(|e| e > USER_TOP)
        {
            return Err(UserMapError::BadRange);
        }
        for first in (0..pages).step_by(BATCH) {
            // Made and zeroed with no lock held.
            let mut batch = [const { None }; BATCH];
            let batch = &mut batch[..BATCH.min(pages - first)];
            for page in batch.iter_mut() {
                *page = Some(Self::zeroed_page()?);
            }
            self.insert(va + first as u64 * PAGE_SIZE, batch, attrs)?;
        }
        Ok(())
    }

    /// A zeroed frame and its record. Refused below the heap's reserve.
    fn zeroed_page() -> Result<TryArc<UserPage>, UserMapError> {
        if heap_below(HEAP_RESERVE_FRACTION) {
            return Err(UserMapError::OutOfMemory);
        }
        let pa = alloc_pages_raw(1, 1).ok_or(UserMapError::OutOfMemory)?;
        zero_frame(pa);
        // Refused: the frame goes back.
        TryArc::try_new(UserPage { pa }).map_err(|_| UserMapError::OutOfMemory)
    }

    /// Maps the pages of `batch` from `va` on and records them in their place in the list, in
    /// one critical section: a fault of another thread finds the list sorted, with every page
    /// whose entry is there.
    fn insert(
        &self,
        va: u64,
        batch: &mut [Option<TryArc<UserPage>>],
        attrs: Attributes,
    ) -> Result<(), UserMapError> {
        self.frames.with(|f| {
            room_for(&mut f.pages, batch.len())?;
            let at = f.pages.partition_point(|p| p.va < va);
            let old = f.pages.len();
            let result = (va..)
                .step_by(PAGE_SIZE as usize)
                .zip(batch.iter_mut().map_while(Option::take))
                .try_for_each(|(va, page)| {
                    // At most three new tables, recorded as they are made.
                    room_for(&mut f.tables, 3)?;
                    let tables = &mut f.tables;
                    let mut memory = PhysTables {
                        alloc: || {
                            let t = alloc_pages_raw(1, 1)?;
                            tables.push(t);
                            Some(t)
                        },
                        allocated: 0,
                    };
                    paging::map(&mut memory, self.root, va, page.pa, PAGE_SIZE, attrs).map_err(
                        |e| match e {
                            paging::MapError::OutOfTables => UserMapError::OutOfMemory,
                            _ => UserMapError::Conflict,
                        },
                    )?;
                    f.pages.push(Mapped { va, page, attrs });
                    Ok(())
                });
            // The new pages went to the end: to their place. Where one of them conflicted, those
            // before it lie below the page already there.
            let added = f.pages.len() - old;
            f.pages[at..].rotate_right(added);
            // New entries only: no TLB maintenance, as invalid entries are not cached (Arm ARM, the
            // "TLB maintenance"). The barrier, before the lock is free, makes them visible to
            // the walkers of the CPUs that will find these pages in the list.
            // SAFETY: barrier only.
            unsafe { asm!("dsb ishst", options(nostack, preserves_flags)) };
            result
        })
    }

    /// Maps `pages` existing frames starting at physical address `pa` at `va`, all or nothing:
    /// on an error no page of the range is mapped by this call. The frames stay owned by
    /// whoever allocated them and are not freed with this address space. When the address space
    /// is dropped, and its translations are gone, `release` is called; only then may the owner
    /// free the frames.
    /// `pa` must be RAM the caller owns.
    pub fn map_shared(
        &self,
        va: u64,
        pa: u64,
        pages: usize,
        attrs: Attributes,
        release: Option<Release>,
    ) -> Result<(), UserMapError> {
        let len = (pages as u64)
            .checked_mul(PAGE_SIZE)
            .ok_or(UserMapError::TooLarge)?;
        if !attrs.user
            || !(va | pa).is_multiple_of(PAGE_SIZE)
            || va < USER_BASE
            || va.checked_add(len).is_none_or(|e| e > USER_TOP)
        {
            return Err(UserMapError::BadRange);
        }
        self.frames.with(|f| {
            if f.shared == MAX_SHARED {
                return Err(UserMapError::TooManyShared);
            }
            // The level-3 tables of the range, one more at either end, and those above them.
            room_for(&mut f.tables, pages / ENTRIES + 6)?;
            let tables = &mut f.tables;
            let mut memory = PhysTables {
                alloc: || {
                    let t = alloc_pages_raw(1, 1)?;
                    tables.push(t);
                    Some(t)
                },
                allocated: 0,
            };
            if let Err(e) = paging::map_new(&mut memory, self.root, va, pa, len, attrs) {
                // Entries that were valid for a moment may be in a TLB: this address space can
                // be running. Before the lock is free for new entries at these addresses.
                self.invalidate_tlb();
                return Err(match e {
                    paging::MapError::OutOfTables => UserMapError::OutOfMemory,
                    _ => UserMapError::Conflict,
                });
            }
            f.releases[f.shared] = release;
            f.shared += 1;
            // SAFETY: barrier only.
            unsafe { asm!("dsb ishst", options(nostack, preserves_flags)) };
            Ok(())
        })
    }

    /// Takes `len` bytes (rounded up to pages) of the window [`MAP_BASE`]`..`[`MAP_END`] and
    /// maps zeroed pages there, private, writable and not executable. Returns their address;
    /// the pages on both sides of them are unmapped. All or nothing.
    pub fn map(&self, len: u64) -> Result<u64, UserMapError> {
        if len == 0 {
            return Err(UserMapError::BadRange);
        }
        let bytes = len
            .checked_next_multiple_of(PAGE_SIZE)
            .ok_or(UserMapError::NoRoom)?;
        let va = self
            .frames
            .with(|f| {
                if !may_grow(f.window.growth()) {
                    return Err(WindowError::NoMemory);
                }
                f.window.insert(bytes)
            })
            .map_err(|e| match e {
                WindowError::Invalid => UserMapError::BadRange,
                WindowError::Full => UserMapError::NoRoom,
                WindowError::NoMemory => UserMapError::OutOfMemory,
            })?;
        let pages = (bytes / PAGE_SIZE) as usize;
        if let Err(e) = self.map_zeroed(va, pages, Attributes::USER_DATA) {
            self.take_out(va, va + bytes);
            // A whole range: nothing is split, so this needs no memory.
            let _ = self.frames.with(|f| f.window.remove(va, bytes));
            return Err(e);
        }
        Ok(va)
    }

    /// Unmaps `len` bytes (rounded up to pages) at page-aligned `va`, all of which
    /// [`Self::map`] must have mapped, or nothing changes. Their frames are used again only
    /// after no CPU can reach them.
    pub fn unmap(&self, va: u64, len: u64) -> Result<(), UserMapError> {
        if !va.is_multiple_of(PAGE_SIZE) || len == 0 {
            return Err(UserMapError::BadRange);
        }
        let bytes = len
            .checked_next_multiple_of(PAGE_SIZE)
            .ok_or(UserMapError::NotMapped)?;
        self.frames.with(|f| {
            if !f.window.contains(va, bytes) {
                return Err(UserMapError::NotMapped);
            }
            // Now, so that nothing can fail half way.
            if !may_grow(f.window.growth()) {
                return Err(UserMapError::OutOfMemory);
            }
            f.window
                .reserve_split()
                .map_err(|_| UserMapError::OutOfMemory)
        })?;
        self.take_out(va, va + bytes);
        // Last, so that nothing is mapped here before the old pages are gone. It cannot fail
        // unless another thread has changed the same range meanwhile; then the range stays
        // taken or is gone already, and neither harms.
        let _ = self.frames.with(|f| f.window.remove(va, bytes));
        Ok(())
    }

    /// Removes the pages in `start..end` from the list and from the tables, a batch at a time:
    /// entries cleared under the lock, translations invalidated on all CPUs, and only then the
    /// pages dropped. Allocates nothing.
    fn take_out(&self, start: u64, end: u64) {
        loop {
            let mut batch: [Option<(u64, TryArc<UserPage>)>; BATCH] = [const { None }; BATCH];
            self.frames.with(|f| {
                let at = f.pages.partition_point(|p| p.va < start);
                let here = f.pages[at..].iter().take(BATCH);
                let n = here.take_while(|p| p.va < end).count();
                for (slot, p) in batch.iter_mut().zip(f.pages.drain(at..at + n)) {
                    paging::unmap_page(&mut user_tables(), self.root, p.va)
                        .expect("a listed page is mapped");
                    *slot = Some((p.va, p.page));
                }
            });
            if batch[0].is_none() {
                return;
            }
            for &(va, _) in batch.iter().flatten() {
                invalidate_page(self.asid, va);
            }
            drop(batch); // frees the frames nothing else maps
        }
    }

    /// Physical address and attributes of user address `va`, if mapped for EL0.
    pub fn translate(&self, va: u64) -> Option<(u64, Attributes)> {
        self.frames.with(|_| self.walk(va))
    }

    /// [`Self::translate`], with the frames lock held.
    fn walk(&self, va: u64) -> Option<(u64, Attributes)> {
        if !(USER_BASE..USER_TOP).contains(&va) {
            return None;
        }
        paging::translate(&user_tables(), self.root, va).filter(|(_, a)| a.user)
    }

    /// The address space of a forked process: the same pages at the same addresses, in tables of
    /// its own, and the same ranges of the window. Shared mappings ([`Self::map_shared`]) are
    /// not inherited. A writable page is mapped read-only here and in the child, until
    /// [`Self::resolve_write`] gives the writer its own.
    ///
    /// The pages are shared a batch at a time, by address, with IRQs served in between, while
    /// other threads may run on `self`: their writes reach the child or not, but none after
    /// this has returned. A caller that needs nothing to be mapped or unmapped meanwhile keeps
    /// its threads from doing so (the process's sleeping lock). The child must not run before
    /// this returns.
    ///
    /// On return, with the child or with an error, no CPU's TLB holds a writable translation of
    /// this address space from before. After an error the child is gone; pages of `self` may be
    /// left read-only although writable by intent, which the write-fault path repairs.
    pub fn fork(&self) -> Result<Arc<AddressSpace>, UserMapError> {
        let child = Self::try_new(ASIDS_KEPT_FOR_THE_KERNEL)?;
        // The child's whole list at once and its ranges: what a big program takes of the heap is
        // refused here, before it is taken, unless the reserve is there after it. A page itself is
        // not copied: sharing it only raises its count.
        let (count, window) = self.frames.with(|f| {
            let bytes = f.pages.len() * size_of::<Mapped>() + f.window.size();
            let window = may_grow(bytes).then(|| f.window.try_clone().ok());
            (f.pages.len(), window.flatten())
        });
        let window = window.ok_or(UserMapError::OutOfMemory)?;
        child
            .frames
            .with(|c| {
                c.window = window;
                c.pages.try_reserve_exact(count)
            })
            .map_err(|_| UserMapError::OutOfMemory)?;
        let mut next = 0;
        let result = loop {
            match self.share(&child, &mut next) {
                Ok(true) => {}
                done => break done,
            }
        };
        // Also after an error: entries of this address space were made read-only. The barriers
        // cover the child's new entries too.
        self.invalidate_tlb();
        result.map(|_| child)
    }

    /// Shares the next pages from address `next` on with `child`; `false` when there are none.
    fn share(&self, child: &Self, next: &mut u64) -> Result<bool, UserMapError> {
        self.frames.with(|parent| {
            child.frames.with(|c| {
                let at = parent.pages.partition_point(|p| p.va < *next);
                let rest = &parent.pages[at..];
                let batch = &rest[..rest.len().min(BATCH)];
                // Room again, should the list have grown since it was counted.
                room_for(&mut c.pages, batch.len())?;
                for p in batch {
                    let mut attrs = p.attrs;
                    if attrs.writable {
                        attrs.writable = false;
                        paging::protect_page(&mut user_tables(), self.root, p.va, attrs)
                            .map_err(|_| UserMapError::Unmapped)?;
                    }
                    room_for(&mut c.tables, 3)?;
                    let tables = &mut c.tables;
                    let mut memory = PhysTables {
                        alloc: || {
                            let t = alloc_pages_raw(1, 1)?;
                            tables.push(t);
                            Some(t)
                        },
                        allocated: 0,
                    };
                    paging::map(&mut memory, child.root, p.va, p.page.pa, PAGE_SIZE, attrs)
                        .map_err(|e| match e {
                            paging::MapError::OutOfTables => UserMapError::OutOfMemory,
                            _ => UserMapError::Conflict,
                        })?;
                    c.pages.push(Mapped {
                        va: p.va,
                        page: p.page.clone(),
                        attrs: p.attrs,
                    });
                    *next = p.va + PAGE_SIZE;
                }
                Ok(!batch.is_empty())
            })
        })
    }

    /// Acts on a write to `va` that the page's permissions refused: if the page is writable by
    /// intent, makes it so, copying it first if another address space maps it too.
    ///
    /// After `Yes` the entry of `va`'s page is writable and this CPU's TLB holds nothing older.
    ///
    /// An access that crosses into the next page needs both. `FAR_EL1` holds the lowest address
    /// that gave rise to the reported fault, so one in the page that faulted; which of two
    /// faulting pages is reported first is left open (Arm's register description of `FAR_EL1`,
    /// release 2026-03; it says so in a note). QEMU TCG and an Apple core under HVF do that.
    /// Should a CPU name the first page all the same while the second refused, the same fault
    /// comes again with the first page already writable, and then the next page is resolved too
    /// (needless, and harmless, after a stale TLB entry). So the instruction completes after at most two faults here: the first leaves
    /// `va`'s page writable, the second its neighbour, and an access is at most 16 bytes, so it
    /// touches no third one. Only a `fork` can make a page read-only again, after which the
    /// fault comes again and is resolved again: each time costs a whole `fork`.
    pub fn resolve_write(&self, va: u64) -> Resolved {
        // The replaced page is dropped after the lock, and after its translation is gone.
        let mut old = None;
        let resolved = self.frames.with(|f| {
            let Some(i) = f.find(va) else {
                return Resolved::NotOurs;
            };
            if !f.pages[i].attrs.writable {
                return Resolved::NotOurs;
            }
            match self.entry_writable(f.pages[i].va) {
                None => Resolved::NotOurs,
                Some(false) => self.make_writable(&mut f.pages[i], &mut old),
                // Resolved already, or a stale TLB entry, or the fault was the next page's.
                Some(true) => {
                    invalidate_page(self.asid, f.pages[i].va);
                    let next = f.pages[i].va + PAGE_SIZE;
                    match f.pages.get_mut(i + 1) {
                        Some(p)
                            if p.va == next
                                && p.attrs.writable
                                && self.entry_writable(next) == Some(false) =>
                        {
                            self.make_writable(p, &mut old)
                        }
                        _ => Resolved::Yes,
                    }
                }
            }
        });
        drop(old);
        if resolved == Resolved::Yes {
            self.frames.with(|f| f.write_faults += 1);
        }
        resolved
    }

    /// Acts on a data access to `va` that found no valid translation: whether it is to be tried
    /// again. It is if the page is mapped: its entry was invalid for a moment, while another
    /// thread's write replaced the page (break-before-make, [`Self::make_writable`]), or the
    /// page has only just been mapped.
    ///
    /// Both happen under the lock taken here, so what is found is the state after them. The
    /// retry cannot loop: invalid entries are not cached in a TLB (Arm ARM, "TLB
    /// maintenance"), the writer's barrier came before it freed the lock, and the return from
    /// the exception synchronises this CPU's context. It takes `va` to be an address in the
    /// page that faulted (see [`Self::resolve_write`] on accesses that cross pages). Shared
    /// mappings are not in the list and never replaced: their faults stay faults.
    pub fn resolve_translation(&self, va: u64) -> bool {
        self.frames.with(|f| {
            let valid = f
                .find(va)
                .is_some_and(|i| self.entry_writable(f.pages[i].va).is_some());
            f.translation_faults += u64::from(valid);
            valid
        })
    }

    /// `(write faults, translation faults)` resolved so far (for tests).
    pub fn faults_resolved(&self) -> (u64, u64) {
        self.frames.with(|f| (f.write_faults, f.translation_faults))
    }

    /// Whether the table entry of the user page at `va` lets it be written; `None` if unmapped.
    fn entry_writable(&self, va: u64) -> Option<bool> {
        paging::translate(&user_tables(), self.root, va).map(|(_, a)| a.writable)
    }

    /// Makes `p`, writable by intent and mapped read-only, writable, copying it if another
    /// address space holds it. A replaced page is left in `old`, for the caller to drop once it
    /// holds no lock. Called with the frames lock held.
    fn make_writable(&self, p: &mut Mapped, old: &mut Option<TryArc<UserPage>>) -> Resolved {
        // W^X: no instruction cache maintenance is needed for what is written here.
        assert!(!p.attrs.executable, "a writable and executable user page");
        let mut tables = user_tables();
        // `get_mut` orders this after the release of the last other holder, so that its reads
        // of the page happen before the writes allowed here. No second holder can appear
        // meanwhile: a page's `TryArc` is cloned only from a list that holds it, this one is
        // the only such list, and only `fork` of this address space clones from it, under the
        // frames lock held here.
        if TryArc::get_mut(&mut p.page).is_some() {
            if paging::protect_page(&mut tables, self.root, p.va, p.attrs).is_err() {
                return Resolved::NotOurs;
            }
            invalidate_page(self.asid, p.va);
            return Resolved::Yes;
        }
        // Everything that can fail comes before the entry is touched.
        if heap_below(COPY_RESERVE_FRACTION) {
            return Resolved::OutOfMemory;
        }
        let Some(pa) = alloc_pages_raw(1, 1) else {
            return Resolved::OutOfMemory;
        };
        // Refused: the frame goes back.
        let Ok(copy) = TryArc::try_new(UserPage { pa }) else {
            return Resolved::OutOfMemory;
        };
        // The output address changes, so break-before-make (Arm ARM): invalid entry, TLB
        // invalidation, new entry. The copy is made in between: a thread on another CPU may
        // still have a writable translation from before a `fork`, and what it stored after the
        // copy would be lost. Once the invalidation is complete (DSB ISH) no CPU writes the old
        // page, and a thread that touches the address takes a translation fault and waits for
        // the lock ([`Self::resolve_translation`]).
        if paging::unmap_page(&mut tables, self.root, p.va).is_err() {
            return Resolved::NotOurs;
        }
        invalidate_page(self.asid, p.va);
        // SAFETY: both are whole frames in the linear map. The new one is owned by `copy`
        // alone. The old one is mapped read-only, or not at all, by every address space that
        // holds it (a holder is given write access only once it is the sole one), and the
        // loader never writes a shared page, so nothing changes it while it is read.
        unsafe {
            core::ptr::copy_nonoverlapping(
                phys_to_virt(p.page.pa) as *const u8,
                phys_to_virt(pa) as *mut u8,
                PAGE_SIZE as usize,
            )
        };
        paging::remap_page(&mut tables, self.root, p.va, pa, p.attrs)
            .expect("the entry just made invalid");
        // SAFETY: barriers only.
        unsafe { asm!("dsb ishst", "isb", options(nostack, preserves_flags)) };
        *old = Some(core::mem::replace(&mut p.page, copy));
        Resolved::Yes
    }

    /// Writes `bytes` at user address `va` through the kernel's view of the frames (for the
    /// loader; works on read-only user pages too). Every page must be mapped for EL0, and not
    /// shared with another address space.
    pub fn write(&self, va: u64, bytes: &[u8]) -> Result<(), UserMapError> {
        let mut done = 0usize;
        while done < bytes.len() {
            let addr = va + done as u64;
            let in_page = (PAGE_SIZE - (addr % PAGE_SIZE)) as usize;
            let n = in_page.min(bytes.len() - done);
            // Under the lock, so that the page stays while it is written.
            self.frames.with(|f| {
                let (pa, _) = self.walk(addr).ok_or(UserMapError::Unmapped)?;
                if f.find(addr)
                    .is_some_and(|i| TryArc::get_mut(&mut f.pages[i].page).is_none())
                {
                    return Err(UserMapError::Shared);
                }
                // SAFETY: `pa..pa + n` lies in one page this address space maps, identity-mapped
                // RW for the kernel; `bytes[done..done + n]` is in bounds.
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        bytes[done..].as_ptr(),
                        phys_to_virt(pa) as *mut u8,
                        n,
                    )
                };
                Ok(())
            })?;
            done += n;
        }
        Ok(())
    }

    /// Reads the bytes at user address `va` through the kernel's view of the frames (for tests
    /// of an address space no thread runs on). Every page must be mapped for EL0.
    pub fn read(&self, va: u64, bytes: &mut [u8]) -> Result<(), UserMapError> {
        let mut done = 0usize;
        while done < bytes.len() {
            let addr = va + done as u64;
            let in_page = (PAGE_SIZE - (addr % PAGE_SIZE)) as usize;
            let n = in_page.min(bytes.len() - done);
            self.frames.with(|_| {
                let (pa, _) = self.walk(addr).ok_or(UserMapError::Unmapped)?;
                // SAFETY: `pa..pa + n` lies in one page this address space maps, identity-mapped
                // RW for the kernel; `bytes[done..done + n]` is in bounds.
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        phys_to_virt(pa) as *const u8,
                        bytes[done..].as_mut_ptr(),
                        n,
                    )
                };
                Ok::<_, UserMapError>(())
            })?;
            done += n;
        }
        Ok(())
    }

    /// Makes instruction fetches see what [`Self::write`] put into the executable pages. The
    /// writes went through the data cache, which instruction fetches need not look in, and the
    /// frames may still have old instructions of an earlier program in an instruction cache
    /// (Arm ARM, "Synchronization and coherency issues between data and instruction
    /// accesses"). So: clean those pages' data cache lines to the point of unification by
    /// address, DSB, invalidate all instruction caches of the inner shareable domain (which
    /// also covers a VIPT cache's aliases), DSB, ISB. A CPU that later enters this address
    /// space synchronises its context with the exception return to EL0.
    ///
    /// The loader calls this once, after all its writes (segments and relocations) and before
    /// any thread runs on this address space. Whoever writes executable pages after that must
    /// call it again.
    pub fn sync_instructions(&self) {
        let line = dcache_line();
        let mut index = 0;
        // One page per lock, as the lock masks interrupts.
        while let Some((pa, executable)) = self
            .frames
            .with(|f| f.pages.get(index).map(|p| (p.page.pa, p.attrs.executable)))
        {
            let mut addr = phys_to_virt(pa);
            while executable && addr < phys_to_virt(pa) + PAGE_SIZE {
                // SAFETY: cleaning (write-back) a line of a page this address space owns, at
                // its linear-map address, changes no data.
                unsafe { asm!("dc cvau, {}", in(reg) addr, options(nostack, preserves_flags)) };
                addr += line;
            }
            index += 1;
        }
        // SAFETY: barriers and instruction-cache invalidation only.
        unsafe {
            asm!(
                "dsb ish",
                "ic ialluis",
                "dsb ish",
                "isb",
                options(nostack, preserves_flags)
            )
        };
    }

    /// Removes every translation of this address space's ASID from every CPU's TLB, after the
    /// table writes before it: DSB, TLBI ASIDE1IS, DSB, ISB (Arm ARM, chapter D8, "TLB
    /// maintenance").
    fn invalidate_tlb(&self) {
        let operand = u64::from(self.asid) << 48;
        // SAFETY: TLB maintenance and barriers only.
        unsafe {
            asm!("dsb ishst", "tlbi aside1is, {}", "dsb ish", "isb", in(reg) operand, options(nostack, preserves_flags))
        };
    }

    /// Number of level-0 entries of this address space's root that are not the user range's.
    /// Zero means the table maps nothing but user memory (in particular, nothing of the
    /// kernel, which lives in TTBR1).
    pub fn entries_outside_user(&self) -> usize {
        let tables = PhysTables {
            alloc: || None,
            allocated: 0,
        };
        let user_index = ((USER_BASE >> 39) & 0x1ff) as usize;
        (0..ENTRIES)
            .filter(|&i| i != user_index && tables.read(self.root, i) != 0)
            .count()
    }

    /// Pages currently mapped (for tests and accounting).
    pub fn mapped_pages(&self) -> usize {
        self.frames.with(|f| f.pages.len())
    }
}

impl Drop for AddressSpace {
    fn drop(&mut self) {
        // No CPU runs this address space any more (threads hold it by Arc). Remove its
        // translations from every CPU's TLB before the ASID or frames are reused.
        self.invalidate_tlb();
        let (tables, pages, releases) = self.frames.with(|f| {
            (
                core::mem::take(&mut f.tables),
                core::mem::take(&mut f.pages),
                core::mem::take(&mut f.releases),
            )
        });
        // No lock held: the owners of shared frames may have them back.
        for (release, token) in releases.into_iter().flatten() {
            release(token);
        }
        drop(pages); // frees the frames nothing else maps
        for pa in tables {
            let _ = free_pages_raw(pa, 1);
        }
        let _ = free_pages_raw(self.root, 1);
        free_asid(self.asid);
    }
}
