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

use core::alloc::{GlobalAlloc, Layout};
use core::arch::asm;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use mm::PAGE_SIZE;
use mm::bitmap::{self, BitmapAllocator};
use mm::heap::{GRANULE, Heap};
use mm::paging::{self, Attributes, ENTRIES, MapError, TableMemory};
use mm::plan::Plan;
use mm::range::{PhysRange, RangeSet};
use mm::zones::{self, MAX_ZONES};

use crate::sync::IrqCell;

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
}

impl core::fmt::Display for UserMapError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "mapping too large",
            Self::BadRange => "not a page-aligned user range with user attributes",
            Self::OutOfMemory => "out of memory for user pages or page tables",
            Self::Conflict => "user mapping conflicts or out of page tables",
            Self::Unmapped => "write to an unmapped user address",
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

/// TTBR0 value of the kernel-only address space (ASID 0): an all-zero level 0, so nothing
/// below 2^48 is mapped. Kernel threads run on it; the kernel itself lives in TTBR1.
pub fn kernel_ttbr0() -> u64 {
    virt_to_phys(&raw const kcore_early_pt as u64) + 3 * PAGE_SIZE
}

/// ASIDs 1..=255 (8-bit ASIDs, TCR_EL1.AS = 0); 0 is the kernel's.
static ASIDS: IrqCell<[u64; 4]> = IrqCell::new([1, 0, 0, 0]);

fn alloc_asid() -> Option<u16> {
    ASIDS.with(|bits| {
        let i = (1..256).find(|&i| bits[i / 64] & (1 << (i % 64)) == 0)?;
        bits[i / 64] |= 1 << (i % 64);
        Some(i as u16)
    })
}

fn free_asid(asid: u16) {
    let i = usize::from(asid);
    ASIDS.with(|bits| bits[i / 64] &= !(1 << (i % 64)));
}

struct UserFrames {
    tables: alloc::vec::Vec<u64>,
    pages: alloc::vec::Vec<u64>,
    /// The pages of `pages` mapped executable (see [`AddressSpace::sync_instructions`]).
    text: alloc::vec::Vec<u64>,
}

/// A user address space: a private root table plus private tables and zero-filled pages for
/// `USER_BASE..USER_TOP`, all freed on drop. It contains no kernel mapping.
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

impl AddressSpace {
    pub fn new() -> Option<alloc::sync::Arc<Self>> {
        ROOT.with(|r| *r)?; // the kernel's tables exist (MMU enabled)
        let asid = alloc_asid()?;
        let Some(root) = alloc_pages_raw(1, 1) else {
            free_asid(asid);
            return None;
        };
        zero_frame(root);
        Some(alloc::sync::Arc::new(Self {
            root,
            asid,
            frames: IrqCell::new(UserFrames {
                tables: alloc::vec::Vec::new(),
                pages: alloc::vec::Vec::new(),
                text: alloc::vec::Vec::new(),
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

    /// Maps `pages` fresh zero-filled pages at `va` with user attributes `attrs`.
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
        for i in 0..pages as u64 {
            // Room to record what this page takes, so nothing can be lost or abort below: one
            // page and at most three new tables.
            let mut new_tables = alloc::vec::Vec::new();
            self.frames
                .with(|f| {
                    f.pages.try_reserve(1)?;
                    f.text.try_reserve(1)?;
                    f.tables.try_reserve(3)?;
                    new_tables.try_reserve(3)
                })
                .map_err(|_| UserMapError::OutOfMemory)?;
            let page = alloc_pages_raw(1, 1).ok_or(UserMapError::OutOfMemory)?;
            zero_frame(page);
            let result = {
                let mut tables = PhysTables {
                    alloc: || {
                        let t = alloc_pages_raw(1, 1)?;
                        new_tables.push(t);
                        Some(t)
                    },
                    allocated: 0,
                };
                paging::map(
                    &mut tables,
                    self.root,
                    va + i * PAGE_SIZE,
                    page,
                    PAGE_SIZE,
                    attrs,
                )
            };
            self.frames.with(|f| {
                f.tables.extend_from_slice(&new_tables);
                if result.is_ok() {
                    f.pages.push(page);
                    if attrs.executable {
                        f.text.push(page);
                    }
                }
            });
            if let Err(e) = result {
                let _ = free_pages_raw(page, 1);
                return Err(match e {
                    paging::MapError::OutOfTables => UserMapError::OutOfMemory,
                    _ => UserMapError::Conflict,
                });
            }
        }
        // New entries only: visible to the walker after a barrier, no TLB maintenance.
        // SAFETY: barrier only.
        unsafe { asm!("dsb ishst", options(nostack, preserves_flags)) };
        Ok(())
    }

    /// Maps `pages` existing frames starting at physical address `pa` at `va`, all or nothing:
    /// on an error no page of the range is mapped by this call. The frames stay owned by
    /// whoever allocated them and are not freed with this address space. Once they can be
    /// freed, nothing may run at EL0 or access user memory in this address space (the display's
    /// framebuffer: its owner has one thread, which gives it up only when it ends or after `exec`
    /// has moved it off this address space).
    /// `pa` must be RAM the caller owns.
    pub fn map_shared(
        &self,
        va: u64,
        pa: u64,
        pages: usize,
        attrs: Attributes,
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
        let mut new_tables = alloc::vec::Vec::new();
        let result = {
            let mut tables = PhysTables {
                alloc: || {
                    let t = alloc_pages_raw(1, 1)?;
                    new_tables.push(t);
                    Some(t)
                },
                allocated: 0,
            };
            paging::map_new(&mut tables, self.root, va, pa, len, attrs)
        };
        self.frames
            .with(|f| f.tables.extend_from_slice(&new_tables));
        if let Err(e) = result {
            // Entries that were valid for a moment may be in a TLB: this address space can be
            // running.
            self.invalidate_tlb();
            return Err(match e {
                paging::MapError::OutOfTables => UserMapError::OutOfMemory,
                _ => UserMapError::Conflict,
            });
        }
        // SAFETY: barrier only.
        unsafe { asm!("dsb ishst", options(nostack, preserves_flags)) };
        Ok(())
    }

    /// Physical address and attributes of user address `va`, if mapped for EL0.
    pub fn translate(&self, va: u64) -> Option<(u64, Attributes)> {
        if !(USER_BASE..USER_TOP).contains(&va) {
            return None;
        }
        let tables = PhysTables {
            alloc: || None,
            allocated: 0,
        };
        paging::translate(&tables, self.root, va).filter(|(_, a)| a.user)
    }

    /// Writes `bytes` at user address `va` through the kernel's view of the frames (for the
    /// loader; works on read-only user pages too). Every page must be mapped for EL0.
    pub fn write(&self, va: u64, bytes: &[u8]) -> Result<(), UserMapError> {
        let mut done = 0usize;
        while done < bytes.len() {
            let addr = va + done as u64;
            let (pa, _) = self.translate(addr).ok_or(UserMapError::Unmapped)?;
            let in_page = (PAGE_SIZE - (addr % PAGE_SIZE)) as usize;
            let n = in_page.min(bytes.len() - done);
            // SAFETY: `pa..pa + n` lies in one user page owned by this address space and
            // identity-mapped RW for the kernel; `bytes[done..done + n]` is in bounds.
            unsafe {
                core::ptr::copy_nonoverlapping(
                    bytes[done..].as_ptr(),
                    phys_to_virt(pa) as *mut u8,
                    n,
                )
            };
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
        while let Some(pa) = self.frames.with(|f| f.text.get(index).copied()) {
            let mut addr = phys_to_virt(pa);
            while addr < phys_to_virt(pa) + PAGE_SIZE {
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
        let (tables, pages) = self.frames.with(|f| {
            (
                core::mem::take(&mut f.tables),
                core::mem::take(&mut f.pages),
            )
        });
        for pa in pages.into_iter().chain(tables) {
            let _ = free_pages_raw(pa, 1);
        }
        let _ = free_pages_raw(self.root, 1);
        free_asid(self.asid);
    }
}
