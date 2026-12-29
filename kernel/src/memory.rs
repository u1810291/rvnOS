//! Physical memory plan from the device tree, handed to `kcore::mm`.

use alloc::vec::Vec;
use fdt::{Fdt, Region};
use kcore::boot::BootInfo;
use kcore::sync::IrqCell;
use mm::plan::{self, Plan, Reservation};
use mm::range::PhysRange;

/// A process is not started, and no large buffer made, unless this fraction of the kernel heap
/// stays free: what is then taken without a way to be refused (a thread, an address space and
/// map nodes, about 2 KiB a process) fits, however much programs ask for.
pub const HEAP_RESERVE_FRACTION: u64 = 8;

/// Whether less than the reserve is free. Whoever makes something for a program that stays, however
/// small, asks this first.
pub fn heap_is_low() -> bool {
    kcore::mm::heap_below(HEAP_RESERVE_FRACTION)
}

/// Whether a list may grow by `bytes` for a program: the reserve is there after it. 0, for a
/// list that has room, takes nothing and is never refused.
pub fn may_grow(bytes: usize) -> bool {
    bytes == 0 || kcore::mm::heap_leaves(bytes as u64, HEAP_RESERVE_FRACTION)
}

/// An empty buffer with room for `size` bytes, for sizes a program or a disk chooses; `None`
/// if the heap left after it would go below the reserve.
///
/// One lock makes the check and the allocation a single step among the CPUs doing the same, so
/// two large buffers cannot both pass the check. It is taken only here and before the heap's
/// own lock; nothing that holds the heap's lock comes here.
pub fn large_buffer(size: usize) -> Option<Vec<u8>> {
    reserve(size, |total| total / HEAP_RESERVE_FRACTION)
}

/// An empty buffer for a call that may use a larger one to be faster but does not need it: the
/// largest of 256, 128, 64, 32, 16 and 8 KiB that is at most `size` and leaves three quarters of
/// the heap free. `None` if there is none; the caller then takes the small buffer it would have
/// used anyway, from [`large_buffer`].
///
/// The limit is high because the caller holds the buffer while it sleeps on the disk: many
/// readers at once must not use up the heap, and with the fall-back they fail no earlier than
/// if this function did not exist.
pub fn piece_buffer(size: usize) -> Option<Vec<u8>> {
    [256, 128, 64, 32, 16, 8]
        .into_iter()
        .map(|kib| kib << 10)
        .filter(|&piece| piece <= size)
        .find_map(|piece| reserve(piece, |total| total - total / 4))
}

/// An empty buffer with room for `size` bytes, if the heap left after it is at least what
/// `least` says for the size of the whole heap, and the reserve stays in any case.
fn reserve(size: usize, least: impl FnOnce(u64) -> u64) -> Option<Vec<u8>> {
    static RESERVING: IrqCell<()> = IrqCell::new(());
    RESERVING.with(|()| {
        let (free, total) = kcore::mm::heap_stats();
        free.checked_sub(size as u64)
            .filter(|&rest| rest >= least(total))?;
        if !kcore::mm::heap_leaves(size as u64, HEAP_RESERVE_FRACTION) {
            return None;
        }
        let mut buffer = Vec::new();
        buffer.try_reserve_exact(size).ok()?;
        Some(buffer)
    })
}

/// Why the memory plan could not be made or the memory manager could not start. Fatal at boot
/// (`main` panics with the text), but typed so the cause is not a string match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryError {
    BadImageRange,
    BadDtbRange,
    /// More distinct ranges than the plan can hold.
    RangeCapacity,
    /// The device tree describes no RAM left after reservations.
    NoUsableRam,
    Mmu(kcore::mm::MmuError),
}

impl core::fmt::Display for MemoryError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BadImageRange => f.write_str("bad image range"),
            Self::BadDtbRange => f.write_str("bad DTB range"),
            Self::RangeCapacity => f.write_str("memory map has too many ranges"),
            Self::NoUsableRam => f.write_str("no usable RAM in the device tree"),
            Self::Mmu(e) => core::fmt::Display::fmt(e, f),
        }
    }
}

impl From<kcore::mm::MmuError> for MemoryError {
    fn from(e: kcore::mm::MmuError) -> Self {
        Self::Mmu(e)
    }
}

fn range(r: Region) -> Option<PhysRange> {
    PhysRange::new(r.base, r.size)
}

pub fn plan(fdt: &Fdt, info: &BootInfo) -> Result<Plan, MemoryError> {
    let ram = fdt.memory().filter_map(range);
    let reservations = fdt
        .reserved_memory()
        .filter_map(|(r, no_map)| {
            Some(Reservation {
                range: range(r)?,
                no_map,
            })
        })
        .chain(fdt.reservations().filter_map(|r| {
            Some(Reservation {
                range: range(r)?,
                no_map: false,
            })
        }));
    let image =
        PhysRange::new(info.load_base, info.image_size).ok_or(MemoryError::BadImageRange)?;
    let dtb =
        PhysRange::new(info.dtb_phys, fdt.total_size() as u64).ok_or(MemoryError::BadDtbRange)?;
    let plan =
        plan::compute(ram, reservations, &[image, dtb]).map_err(|_| MemoryError::RangeCapacity)?;
    if plan.usable.total() == 0 {
        return Err(MemoryError::NoUsableRam);
    }
    Ok(plan)
}

pub fn init(fdt: &Fdt, info: &BootInfo) -> Result<(), MemoryError> {
    let plan = plan(fdt, info)?;
    let report = kcore::mm::enable(&plan)?;
    crate::timeline::record("mmu-on", report.mmu_on_at);
    kprintln!(
        "  mm         : RAM {} MiB in {} range(s), mapped {} MiB, usable {} MiB; {}-bit PA",
        plan.ram.total() >> 20,
        plan.ram.as_slice().len(),
        plan.map.total() >> 20,
        plan.usable.total() >> 20,
        report.pa_bits
    );
    kprintln!(
        "  mm         : linear map at {:#x} (TTBR1), W^X, {} leaf entries in {} early tables; {} of {} usable frames free; heap {} KiB",
        kcore::mm::PHYS_OFFSET,
        report.mapped_entries,
        report.early_tables,
        report.frames_free,
        report.frames_total,
        report.heap_bytes >> 10
    );
    Ok(())
}
