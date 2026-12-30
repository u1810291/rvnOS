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

    /// Whether a unit of `start..end` is not available; one past the last unit is not either.
    pub fn any_used(&self, start: usize, end: usize) -> bool {
        start < end && (end > self.units || self.last_used(start, end).is_some())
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
        if let Some(unit) = self.first_free(start, end) {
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
    ///
    /// Runs with interrupts masked, so no pattern of used units may make it look at them one by
    /// one: both searches below read each word a few times at most.
    fn search(&self, from: usize, until: usize, count: usize, align: usize) -> Option<usize> {
        let first = from.checked_next_multiple_of(align)?;
        let end = first.checked_add(count)?;
        if first >= until || end > self.units {
            return None;
        }
        // Next fit: mostly the units after the last allocation are free.
        if self.last_used(first, end).is_none() {
            return Some(first);
        }
        if count <= 64 {
            self.search_words(first, until, count, align)
        } else {
            self.search_jumping(first, until, count, align)
        }
    }

    /// [`Self::search`] for up to 64 units: tests the 64 starts in a word at once.
    fn search_words(&self, from: usize, until: usize, count: usize, align: usize) -> Option<usize> {
        // The bits of a word at multiples of `align`; from 64 on only the first one, in some words.
        let aligned = if align < 64 {
            !0 / ((1u64 << align) - 1)
        } else {
            1
        };
        let mut allowed = !0u64 << (from % 64);
        for at in from / 64..until.div_ceil(64) {
            let word = self.words[at];
            if word != !0 && (at * 64).is_multiple_of(align.max(64)) {
                // What follows the last word counts as used.
                let next = self.words.get(at + 1).copied().unwrap_or(!0);
                // Bit `i` of `runs`: the `length` units from `i` on are free.
                let mut runs = !(u128::from(word) | u128::from(next) << 64);
                let mut length = 1;
                while length < count {
                    let more = length.min(count - length);
                    runs &= runs >> more;
                    length += more;
                }
                let starts = runs as u64 & aligned & allowed;
                if starts != 0 {
                    let start = at * 64 + starts.trailing_zeros() as usize;
                    return (start < until).then_some(start);
                }
            }
            allowed = !0;
        }
        None
    }

    /// [`Self::search`] for many units: no run that contains a used unit will do, so the next one to
    /// try starts after the last used unit of this one.
    fn search_jumping(
        &self,
        from: usize,
        until: usize,
        count: usize,
        align: usize,
    ) -> Option<usize> {
        let mut candidate = from;
        while candidate < until {
            let end = candidate.checked_add(count)?;
            if end > self.units {
                return None;
            }
            let Some(used) = self.last_used(candidate, end) else {
                return Some(candidate);
            };
            candidate = self
                .first_free(used + 1, self.units)?
                .checked_next_multiple_of(align)?;
        }
        None
    }

    /// First unavailable unit in `start..end`, skipping full words of free units.
    fn first_used(&self, start: usize, end: usize) -> Option<usize> {
        self.first_set(start, end, 0)
    }

    /// First available unit in `start..end`, skipping full words of used units.
    fn first_free(&self, start: usize, end: usize) -> Option<usize> {
        self.first_set(start, end, !0)
    }

    /// First unit in `start..end` whose bit is set after its word is XORed with `flip`.
    fn first_set(&self, start: usize, end: usize, flip: u64) -> Option<usize> {
        let mut unit = start;
        while unit < end {
            let word = (self.words[unit / 64] ^ flip) >> (unit % 64);
            if word == 0 {
                unit = (unit / 64 + 1) * 64;
                continue;
            }
            let hit = unit + word.trailing_zeros() as usize;
            return (hit < end).then_some(hit);
        }
        None
    }

    /// Last unavailable unit in `start..end`, skipping full words of free units.
    fn last_used(&self, start: usize, end: usize) -> Option<usize> {
        let mut end = end;
        while start < end {
            let last = end - 1;
            let word = self.words[last / 64] << (63 - last % 64);
            if word == 0 {
                end = last / 64 * 64;
                continue;
            }
            let hit = last - word.leading_zeros() as usize;
            return (hit >= start).then_some(hit);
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

    impl BitmapAllocator<'_> {
        /// [`BitmapAllocator::search`] by its definition, one unit after the other.
        fn reference_search(
            &self,
            from: usize,
            until: usize,
            count: usize,
            align: usize,
        ) -> Option<usize> {
            (from..until)
                .filter(|start| start.is_multiple_of(align))
                .find(|&start| (start..start + count).all(|u| self.is_free(u)))
        }
    }

    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    /// Runs of used and free units of up to `longest`, in a bitmap that may have a spare word.
    fn patterned(rng: &mut Rng, storage: &mut Vec<u64>, longest: usize) -> usize {
        let units = 1 + rng.below(700);
        storage.resize(words_for(units) + rng.below(2), 0);
        let mut a = BitmapAllocator::new(storage, units);
        let mut at = 0;
        while at < units {
            let len = (1 + rng.below(longest)).min(units - at);
            if rng.below(2) == 0 {
                a.release(at, len).unwrap();
            }
            at += len;
        }
        units
    }

    #[test]
    fn every_search_finds_what_the_definition_says() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for round in 0..20_000 {
            let mut storage = Vec::new();
            let units = patterned(&mut rng, &mut storage, [2, 20, 70, 150, 400][round % 5]);
            let a = BitmapAllocator {
                words: &mut storage,
                units,
                free: 0,
                hint: 0,
            };
            for _ in 0..5 {
                let (from, until) = (rng.below(units + 1), rng.below(units + 1));
                let most = [2, 8, 64, 66, 300][rng.below(5)];
                let count = 1 + rng.below(most);
                let align = 1 << rng.below(9);
                assert_eq!(
                    a.search(from, until, count, align),
                    a.reference_search(from, until, count, align),
                    "{units} units, {count} from {from}..{until} at multiples of {align}: {:x?}",
                    a.words
                );
            }
        }
    }

    #[test]
    fn random_use_never_overlaps_and_wrong_frees_change_nothing() {
        let mut rng = Rng(42);
        for units in [1, 63, 64, 65, 128, 1000, 4096] {
            let mut storage = Vec::new();
            let mut a = allocator(&mut storage, units);
            let mut used = vec![false; units];
            let mut held: Vec<(usize, usize)> = Vec::new();
            for _ in 0..4000 {
                if rng.below(5) < 3 {
                    let most = [4, 64, 200][rng.below(3)];
                    let count = 1 + rng.below(most);
                    let align = 1 << rng.below(8);
                    let Some(start) = a.alloc(count, align) else {
                        // Refused only if no place exists.
                        assert_eq!(a.reference_search(0, units, count, align), None);
                        continue;
                    };
                    assert!(start.is_multiple_of(align));
                    assert!(!used[start..start + count].contains(&true), "overlap");
                    used[start..start + count].fill(true);
                    held.push((start, count));
                } else if !held.is_empty() {
                    let (start, count) = held.swap_remove(rng.below(held.len()));
                    a.free(start, count).unwrap();
                    used[start..start + count].fill(false);
                    assert_eq!(
                        a.free(start, count),
                        Err(Error::NotAllocated { unit: start })
                    );
                }
                assert_eq!(a.free_units(), used.iter().filter(|u| !**u).count());
            }
            assert!((0..units).all(|u| a.is_free(u) != used[u]));
        }
    }

    #[test]
    fn a_free_unit_inside_a_wrong_free_is_named() {
        let mut s = Vec::new();
        let mut a = allocator(&mut s, 300);
        assert_eq!(a.alloc(300, 1), Some(0));
        a.free(200, 1).unwrap();
        assert_eq!(a.free(10, 280), Err(Error::NotAllocated { unit: 200 }));
        assert_eq!(a.free_units(), 1, "nothing changed");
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
