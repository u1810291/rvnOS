//! The physical memory plan: which RAM the kernel maps and which it may allocate.
//!
//! * `ram`: every DT `/memory` range (page-aligned inward).
//! * `map`: RAM minus `no-map` reservations. Firmware/secure regions (on GS101: GSA, AoC, TPU
//!   firmware, ABL, the splash framebuffer, Track 2 §5) must never appear in the kernel's
//!   translation tables, or speculative accesses can reach them.
//! * `usable`: `map` minus every other reservation (`/memreserve/`, `/reserved-memory`
//!   without `no-map`) and the kernel's own image and DTB.

use crate::PAGE_SIZE;
use crate::range::{CapacityError, PhysRange, RangeSet};

pub const MAX_RANGES: usize = 32;
pub type Ranges = RangeSet<MAX_RANGES>;

#[derive(Debug, Clone, Copy)]
pub struct Reservation {
    pub range: PhysRange,
    pub no_map: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Plan {
    pub ram: Ranges,
    pub map: Ranges,
    pub usable: Ranges,
}

pub fn compute(
    ram: impl IntoIterator<Item = PhysRange>,
    reservations: impl IntoIterator<Item = Reservation>,
    kernel_owned: &[PhysRange],
) -> Result<Plan, CapacityError> {
    let mut all = Ranges::new();
    for r in ram {
        all.add(r.align_inward(PAGE_SIZE))?;
    }
    let mut map = all;
    let mut usable = all;
    for res in reservations {
        let r = res.range.align_outward(PAGE_SIZE);
        usable.remove(r)?;
        if res.no_map {
            map.remove(r)?;
        }
    }
    for k in kernel_owned {
        usable.remove(k.align_outward(PAGE_SIZE))?;
    }
    Ok(Plan {
        ram: all,
        map,
        usable,
    })
}
