//! Physical memory plan from the device tree, handed to `kcore::mm`.

use fdt::{Fdt, Region};
use kcore::boot::BootInfo;
use mm::plan::{self, Plan, Reservation};
use mm::range::PhysRange;

fn range(r: Region) -> Option<PhysRange> {
    PhysRange::new(r.base, r.size)
}

pub fn plan(fdt: &Fdt, info: &BootInfo) -> Result<Plan, &'static str> {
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
    let image = PhysRange::new(info.load_base, info.image_size).ok_or("bad image range")?;
    let dtb = PhysRange::new(info.dtb_phys, fdt.total_size() as u64).ok_or("bad DTB range")?;
    let plan = plan::compute(ram, reservations, &[image, dtb])
        .map_err(|_| "memory map has too many ranges")?;
    if plan.usable.total() == 0 {
        return Err("no usable RAM in the device tree");
    }
    Ok(plan)
}

pub fn init(fdt: &Fdt, info: &BootInfo) -> Result<(), &'static str> {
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
