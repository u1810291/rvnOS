//! Frame-zone layout: one bitmap zone per RAM range, plus where each zone's bitmap lives.
//!
//! Pure address arithmetic; `kcore::mm` turns each `storage` range into the bitmap's backing
//! slice. All storage is carved before any memory is released, so a bitmap can never also be
//! handed out as a frame.

use crate::PAGE_SIZE;
use crate::bitmap::words_for;
use crate::plan::Ranges;
use crate::range::PhysRange;

pub const MAX_ZONES: usize = 8;
/// Zone bases are aligned down to this, so frame-index alignment equals physical alignment
/// (up to this many bytes).
pub const ZONE_ALIGN: u64 = 2 << 20;

/// Why [`layout`] could not carve the frame zones. Always fatal at boot (no memory manager
/// without it), but typed so the report and the tests can tell the causes apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneError {
    /// More RAM ranges than [`MAX_ZONES`].
    TooManyRanges,
    /// A range set ran out of room while removing the consumed or bitmap storage.
    RangeCapacity,
    /// No free range is large enough for a zone's bitmap.
    NoBitmapStorage,
}

impl ZoneError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TooManyRanges => "more DT memory ranges than frame zones",
            Self::RangeCapacity => "memory map: too many ranges",
            Self::NoBitmapStorage => "no RAM for a frame bitmap",
        }
    }
}

impl core::fmt::Display for ZoneError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ZonePlan {
    /// The RAM range the zone manages.
    pub ram: PhysRange,
    /// `ram.start` aligned down to [`ZONE_ALIGN`]; frame index 0.
    pub base: u64,
    pub pages: usize,
    /// Where the zone's bitmap lives (`words_for(pages)` u64s, page-rounded).
    pub storage: PhysRange,
}

#[derive(Debug, Clone, Copy)]
pub struct ZoneLayout {
    zones: [ZonePlan; MAX_ZONES],
    count: usize,
    /// Memory to release into the zones: usable minus `consumed` minus every bitmap.
    pub free: Ranges,
}

impl ZoneLayout {
    pub fn zones(&self) -> &[ZonePlan] {
        &self.zones[..self.count]
    }

    /// `(first_page, pages)` runs of free memory belonging to `zone`, as bitmap indices.
    pub fn releases(&self, zone: &ZonePlan) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (ram, base) = (zone.ram, zone.base);
        self.free.as_slice().iter().filter_map(move |f| {
            let part = f.intersect(&ram);
            (!part.is_empty()).then(|| {
                (
                    ((part.start - base) / PAGE_SIZE) as usize,
                    (part.len() / PAGE_SIZE) as usize,
                )
            })
        })
    }
}

pub fn layout(
    ram: &[PhysRange],
    usable: &Ranges,
    consumed: PhysRange,
) -> Result<ZoneLayout, ZoneError> {
    if ram.len() > MAX_ZONES {
        return Err(ZoneError::TooManyRanges);
    }
    let mut free = *usable;
    free.remove(consumed)
        .map_err(|_| ZoneError::RangeCapacity)?;
    let mut zones = [ZonePlan::default(); MAX_ZONES];
    for (zone, &r) in zones.iter_mut().zip(ram) {
        let base = r.start & !(ZONE_ALIGN - 1);
        let pages = ((r.end - base) / PAGE_SIZE) as usize;
        let need = ((words_for(pages) * 8) as u64).next_multiple_of(PAGE_SIZE);
        // Prefer storage inside the zone itself; fall back to any free range.
        let fits = |f: &&PhysRange| f.len() >= need;
        let host = free
            .as_slice()
            .iter()
            .filter(|f| r.contains_range(f))
            .find(fits)
            .or_else(|| free.as_slice().iter().find(fits))
            .ok_or(ZoneError::NoBitmapStorage)?;
        let storage = PhysRange {
            start: host.start,
            end: host.start + need,
        };
        free.remove(storage).map_err(|_| ZoneError::RangeCapacity)?;
        *zone = ZonePlan {
            ram: r,
            base,
            pages,
            storage,
        };
    }
    Ok(ZoneLayout {
        zones,
        count: ram.len(),
        free,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitmap::BitmapAllocator;

    const MIB: u64 = 1 << 20;

    fn r(start: u64, end: u64) -> PhysRange {
        PhysRange { start, end }
    }

    /// Two discontiguous banks (HYPOTHETICAL, phone-like: one below 4 GiB, one high) with
    /// holes from reservations, an unaligned bank start, and a consumed page-table pool.
    #[test]
    fn discontiguous_banks_allocate_only_usable_memory() {
        let ram = [r(0x8010_0000, 0x8800_0000), r(0x8_8000_0000, 0x8_9000_0000)];
        let mut usable = Ranges::new();
        for b in ram {
            usable.add(b).unwrap();
        }
        usable.remove(r(0x8020_0000, 0x8030_0000)).unwrap(); // kernel image
        usable.remove(r(0x8_8400_0000, 0x8_8500_0000)).unwrap(); // no-map firmware
        let consumed = r(0x8010_0000, 0x8010_6000); // 6 page tables
        let layout = layout(&ram, &usable, consumed).unwrap();
        assert_eq!(layout.zones().len(), 2);

        let mut seen = std::collections::HashSet::new();
        for zone in layout.zones() {
            assert_eq!(zone.base % ZONE_ALIGN, 0);
            assert!(
                zone.ram.contains_range(&zone.storage),
                "bitmap stored in its own zone"
            );
            let mut words = vec![0; words_for(zone.pages)];
            let mut alloc = BitmapAllocator::new(&mut words, zone.pages);
            for (first, n) in layout.releases(zone) {
                alloc.release(first, n).unwrap();
            }
            while let Some(i) = alloc.alloc(1, 1) {
                let pa = zone.base + i as u64 * PAGE_SIZE;
                let page = r(pa, pa + PAGE_SIZE);
                assert!(usable.contains_range(&page), "{pa:#x} not usable");
                assert!(!consumed.overlaps(&page), "{pa:#x} is a page table");
                for z in layout.zones() {
                    assert!(!z.storage.overlaps(&page), "{pa:#x} is a bitmap");
                }
                assert!(seen.insert(pa), "{pa:#x} handed out twice");
            }
        }
        let bitmaps: u64 = layout.zones().iter().map(|z| z.storage.len()).sum();
        assert_eq!(
            seen.len() as u64 * PAGE_SIZE,
            usable.total() - consumed.len() - bitmaps
        );
        assert!(layout.zones().iter().all(|z| z.storage.len() <= MIB));
    }

    #[test]
    fn too_many_banks() {
        let ram: Vec<_> = (0..9)
            .map(|i| r(i * 0x1000_0000, i * 0x1000_0000 + MIB))
            .collect();
        assert_eq!(
            layout(&ram, &Ranges::new(), PhysRange::default()).unwrap_err(),
            ZoneError::TooManyRanges
        );
    }

    #[test]
    fn no_room_for_a_bitmap() {
        let ram = [r(0x8000_0000, 0x8800_0000)];
        // Nothing usable: the bitmap has nowhere to live.
        assert_eq!(
            layout(&ram, &Ranges::new(), PhysRange::default()).unwrap_err(),
            ZoneError::NoBitmapStorage
        );
    }

    #[test]
    fn error_text_is_unchanged() {
        // Boot reports print these; scripts and people grep them.
        assert_eq!(
            ZoneError::TooManyRanges.to_string(),
            "more DT memory ranges than frame zones"
        );
        assert_eq!(
            ZoneError::NoBitmapStorage.to_string(),
            "no RAM for a frame bitmap"
        );
    }
}
