//! Bitmap allocator over abstract units (4 KiB frames, 16-byte heap granules, ...).
//! A set bit means "not available": allocated, reserved, or not memory at all.
//! Metadata is fixed (one bit per unit), so frees can never fail for lack of space.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    OutOfRange,
    /// Freeing units that are already free: a double free or a wrong size.
    NotAllocated {
        unit: usize,
    },
    /// Reserving units that are already unavailable.
    NotFree {
        unit: usize,
    },
}

pub struct BitmapAllocator<'a> {
    words: &'a mut [u64],
    units: usize,
    free: usize,
    /// Next-fit starting point.
    hint: usize,
}

/// Words of storage needed for `units` units.
pub const fn words_for(units: usize) -> usize {
    units.div_ceil(64)
}

impl<'a> BitmapAllocator<'a> {
    /// All units start unavailable; make memory available with [`Self::release`].
    pub fn new(words: &'a mut [u64], units: usize) -> Self {
        assert!(words.len() >= words_for(units), "bitmap storage too small");
        words.fill(!0);
        Self {
            words,
            units,
            free: 0,
            hint: 0,
        }
    }

    pub fn units(&self) -> usize {
        self.units
    }

    pub fn free_units(&self) -> usize {
        self.free
    }

    pub fn is_free(&self, unit: usize) -> bool {
        unit < self.units && self.words[unit / 64] & (1 << (unit % 64)) == 0
    }

    fn check(&self, start: usize, count: usize) -> Result<usize, Error> {
        let end = start.checked_add(count).ok_or(Error::OutOfRange)?;
        if end > self.units {
            Err(Error::OutOfRange)
        } else {
            Ok(end)
        }
    }

    /// Marks `start..start + count` available. Fails (changing nothing) if any is already free.
    pub fn release(&mut self, start: usize, count: usize) -> Result<(), Error> {
        let end = self.check(start, count)?;
        if let Some(unit) = (start..end).find(|&u| self.is_free(u)) {
            return Err(Error::NotAllocated { unit });
        }
        self.set_range(start, end, false);
        self.free += count;
        Ok(())
    }

    /// Marks `start..start + count` unavailable. Fails (changing nothing) if any is not free.
    pub fn reserve(&mut self, start: usize, count: usize) -> Result<(), Error> {
        let end = self.check(start, count)?;
        if let Some(unit) = self.first_used(start, end) {
            return Err(Error::NotFree { unit });
        }
        self.set_range(start, end, true);
        self.free -= count;
        Ok(())
    }

    /// Finds and reserves `count` contiguous units starting at a multiple of `align`
    /// (a power of two).
    pub fn alloc(&mut self, count: usize, align: usize) -> Option<usize> {
        if count == 0 || !align.is_power_of_two() || count > self.free {
            return None;
        }
        let start = self
            .search(self.hint, self.units, count, align)
            .or_else(|| self.search(0, self.hint.min(self.units), count, align))?;
        self.set_range(start, start + count, true);
        self.free -= count;
        self.hint = start + count;
        Some(start)
    }

    pub fn free(&mut self, start: usize, count: usize) -> Result<(), Error> {
        self.release(start, count)
    }

    /// First aligned run of `count` free units starting in `from..until`.
    fn search(&self, from: usize, until: usize, count: usize, align: usize) -> Option<usize> {
        let mut candidate = from.checked_next_multiple_of(align)?;
        while candidate < until {
            let end = candidate.checked_add(count)?;
            if end > self.units {
                return None;
            }
            match self.first_used(candidate, end) {
                None => return Some(candidate),
                Some(used) => candidate = (used + 1).checked_next_multiple_of(align)?,
            }
        }
        None
    }

    /// First unavailable unit in `start..end`, skipping full words of free units.
    fn first_used(&self, start: usize, end: usize) -> Option<usize> {
        let mut unit = start;
        while unit < end {
            let word = self.words[unit / 64] >> (unit % 64);
            if word == 0 {
                unit = (unit / 64 + 1) * 64;
                continue;
            }
            let hit = unit + word.trailing_zeros() as usize;
            return (hit < end).then_some(hit);
        }
        None
    }

    fn set_range(&mut self, start: usize, end: usize, used: bool) {
        let mut unit = start;
        while unit < end {
            let bit = unit % 64;
            let n = (64 - bit).min(end - unit);
            let mask = if n == 64 {
                !0
            } else {
                ((1u64 << n) - 1) << bit
            };
            let w = &mut self.words[unit / 64];
            if used {
                *w |= mask
            } else {
                *w &= !mask
            }
            unit += n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allocator(storage: &mut Vec<u64>, units: usize) -> BitmapAllocator<'_> {
        storage.resize(words_for(units), 0);
        let mut a = BitmapAllocator::new(storage, units);
        a.release(0, units).unwrap();
        a
    }

    #[test]
    fn alloc_free_round_trip() {
        let mut s = Vec::new();
        let mut a = allocator(&mut s, 1000);
        let x = a.alloc(10, 1).unwrap();
        let y = a.alloc(10, 1).unwrap();
        assert!(x + 10 <= y || y + 10 <= x);
        assert_eq!(a.free_units(), 980);
        a.free(x, 10).unwrap();
        a.free(y, 10).unwrap();
        assert_eq!(a.free_units(), 1000);
    }

    #[test]
    fn alignment_and_contiguity() {
        let mut s = Vec::new();
        let mut a = allocator(&mut s, 4096);
        a.alloc(3, 1).unwrap();
        let x = a.alloc(64, 64).unwrap();
        assert_eq!(x % 64, 0);
        assert!((x..x + 64).all(|u| !a.is_free(u)));
        let big = a.alloc(200, 128).unwrap();
        assert_eq!(big % 128, 0);
    }

    #[test]
    fn double_free_and_bad_reserve_are_rejected() {
        let mut s = Vec::new();
        let mut a = allocator(&mut s, 128);
        let x = a.alloc(4, 1).unwrap();
        a.free(x, 4).unwrap();
        assert_eq!(a.free(x, 4), Err(Error::NotAllocated { unit: x }));
        let y = a.alloc(4, 1).unwrap();
        assert_eq!(a.reserve(y + 2, 1), Err(Error::NotFree { unit: y + 2 }));
        assert_eq!(a.free(120, 20), Err(Error::OutOfRange));
    }

    #[test]
    fn exhaustion_and_wraparound() {
        let mut s = Vec::new();
        let mut a = allocator(&mut s, 130);
        let all: Vec<_> = (0..130).map(|_| a.alloc(1, 1).unwrap()).collect();
        assert_eq!(a.alloc(1, 1), None);
        a.free(all[5], 1).unwrap();
        assert_eq!(a.alloc(1, 1), Some(5), "next-fit wraps to the freed unit");
    }

    #[test]
    fn only_released_ranges_are_allocated() {
        let mut s = vec![0; words_for(256)];
        let mut a = BitmapAllocator::new(&mut s, 256);
        a.release(100, 50).unwrap();
        let mut got = Vec::new();
        while let Some(u) = a.alloc(1, 1) {
            got.push(u);
        }
        assert_eq!(got, (100..150).collect::<Vec<_>>());
    }
}
