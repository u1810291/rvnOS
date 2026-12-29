//! Kernel heap logic: a bitmap of 16-byte granules over one contiguous region.
//!
//! Deliberately simple (next-fit search, a word of the bitmap at a time) and robust: no metadata
//! inside the heap, so a buffer overrun cannot corrupt allocator state, and a wrong-size or double
//! free is detected.
//! A size-class (slab) front end is a later optimisation, to be justified by measurements.

use crate::bitmap::{BitmapAllocator, Error};

pub const GRANULE: u64 = 16;

/// The heap is also counted in blocks of this size: see [`Heap::whole_bytes`].
pub const BLOCK: u64 = 2048;
const BLOCK_UNITS: usize = (BLOCK / GRANULE) as usize;

pub struct Heap<'a> {
    base: u64,
    bitmap: BitmapAllocator<'a>,
    /// Blocks in which nothing is allocated.
    whole: usize,
}

impl<'a> Heap<'a> {
    /// Heap over `base..base + units * GRANULE`. `base` must be page aligned (alignments up to
    /// a page are supported).
    pub fn new(base: u64, words: &'a mut [u64], units: usize) -> Self {
        assert!(
            base.is_multiple_of(crate::PAGE_SIZE),
            "heap base must be page aligned"
        );
        let mut bitmap = BitmapAllocator::new(words, units);
        bitmap.release(0, units).expect("fresh bitmap");
        Self {
            base,
            bitmap,
            whole: units / BLOCK_UNITS,
        }
    }

    pub fn size(&self) -> u64 {
        self.bitmap.units() as u64 * GRANULE
    }

    pub fn free_bytes(&self) -> u64 {
        self.bitmap.free_units() as u64 * GRANULE
    }

    /// Bytes in blocks of [`BLOCK`] that are free as a whole. As long as there is one, an allocation
    /// of up to [`BLOCK`] succeeds, whatever its alignment up to that. [`Self::free_bytes`] does not
    /// promise this: all of them can be gaps between small allocations.
    pub fn whole_bytes(&self) -> u64 {
        self.whole as u64 * BLOCK
    }

    /// The blocks that `start..end` lies in and that are free but for it.
    fn blocks_of(&self, start: usize, end: usize) -> usize {
        let (first, last) = (start / BLOCK_UNITS, (end - 1) / BLOCK_UNITS);
        let before = !self.bitmap.any_used(first * BLOCK_UNITS, start);
        let after = !self.bitmap.any_used(end, (last + 1) * BLOCK_UNITS);
        if first == last {
            usize::from(before && after)
        } else {
            last - first - 1 + usize::from(before) + usize::from(after)
        }
    }

    fn units(size: usize) -> usize {
        size.max(1).div_ceil(GRANULE as usize)
    }

    pub fn alloc(&mut self, size: usize, align: usize) -> Option<u64> {
        if align as u64 > crate::PAGE_SIZE {
            return None;
        }
        let align_units = (align / GRANULE as usize).max(1);
        let units = Self::units(size);
        let unit = self.bitmap.alloc(units, align_units)?;
        self.whole -= self.blocks_of(unit, unit + units);
        Some(self.base + unit as u64 * GRANULE)
    }

    pub fn free(&mut self, addr: u64, size: usize) -> Result<(), Error> {
        let offset = addr.checked_sub(self.base).ok_or(Error::OutOfRange)?;
        if offset % GRANULE != 0 {
            return Err(Error::OutOfRange);
        }
        let (unit, units) = ((offset / GRANULE) as usize, Self::units(size));
        self.bitmap.free(unit, units)?;
        self.whole += self.blocks_of(unit, unit + units);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignment_and_accounting() {
        let mut words = vec![0; crate::bitmap::words_for(4096)];
        let mut heap = Heap::new(0x10_0000, &mut words, 4096);
        let a = heap.alloc(1, 1).unwrap();
        let b = heap.alloc(100, 64).unwrap();
        assert_eq!(b % 64, 0);
        let c = heap.alloc(4096, 4096).unwrap();
        assert_eq!(c % 4096, 0);
        assert_eq!(
            heap.alloc(8, 8192),
            None,
            "larger than page alignment unsupported"
        );
        heap.free(a, 1).unwrap();
        heap.free(b, 100).unwrap();
        heap.free(c, 4096).unwrap();
        assert_eq!(heap.free_bytes(), heap.size());
        assert_eq!(heap.free(a, 1), Err(Error::NotAllocated { unit: 0 }));
    }

    #[test]
    fn gaps_are_free_bytes_but_not_whole_blocks() {
        let units = 512 * BLOCK_UNITS;
        let mut words = vec![0; crate::bitmap::words_for(units)];
        let mut heap = Heap::new(0x10_0000, &mut words, units);
        // One byte at each multiple of 512: nearly all is free, and nothing of 512 bytes fits.
        while heap.alloc(1, 512).is_some() {}
        assert!(heap.free_bytes() > heap.size() * 9 / 10);
        assert_eq!(heap.whole_bytes(), 0);
        assert_eq!(heap.alloc(512, 16), None);
    }

    #[test]
    fn whole_blocks_are_counted_right_and_can_be_allocated() {
        // The last sizes end in the middle of a block and of a word.
        for units in [64 * BLOCK_UNITS, 5 * BLOCK_UNITS + 70, 60] {
            let mut words = vec![0; crate::bitmap::words_for(units)];
            let mut heap = Heap::new(0x10_0000, &mut words, units);
            let mut held: Vec<(u64, usize)> = Vec::new();
            let mut seed = 0x9e37_79b9_7f4a_7c15u64;
            let mut below = |n: usize| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed % n as u64) as usize
            };
            for _ in 0..20_000 {
                if below(5) < 3 {
                    let most = [64, 600, 9000][below(3)];
                    let size = 1 + below(most);
                    if let Some(at) = heap.alloc(size, 1 << below(9)) {
                        held.push((at, size));
                    }
                } else if !held.is_empty() {
                    let (at, size) = held.swap_remove(below(held.len()));
                    heap.free(at, size).unwrap();
                    let before = heap.whole_bytes();
                    assert!(heap.free(at, size).is_err());
                    assert_eq!(heap.whole_bytes(), before, "a refused free changes nothing");
                }
                let whole = (0..units / BLOCK_UNITS)
                    .filter(|b| {
                        (b * BLOCK_UNITS..(b + 1) * BLOCK_UNITS).all(|u| heap.bitmap.is_free(u))
                    })
                    .count();
                assert_eq!(heap.whole_bytes(), whole as u64 * BLOCK);
                if whole > 0 {
                    let at = heap.alloc(BLOCK as usize, BLOCK as usize).unwrap();
                    heap.free(at, BLOCK as usize).unwrap();
                }
            }
        }
    }
}
