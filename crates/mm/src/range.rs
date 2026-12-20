//! Physical address ranges and fixed-capacity sets of them.

use core::fmt;

/// `start..end`, end exclusive.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct PhysRange {
    pub start: u64,
    pub end: u64,
}

impl fmt::Debug for PhysRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}..{:#x}", self.start, self.end)
    }
}

const fn align_down(x: u64, align: u64) -> u64 {
    x & !(align - 1)
}

fn align_up(x: u64, align: u64) -> Option<u64> {
    Some(x.checked_add(align - 1)? & !(align - 1))
}

impl PhysRange {
    /// `None` if `start + size` overflows.
    pub fn new(start: u64, size: u64) -> Option<Self> {
        Some(Self {
            start,
            end: start.checked_add(size)?,
        })
    }

    pub fn len(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    pub fn overlaps(&self, other: &PhysRange) -> bool {
        self.start < other.end && other.start < self.end
    }

    pub fn contains(&self, addr: u64) -> bool {
        self.start <= addr && addr < self.end
    }

    pub fn contains_range(&self, other: &PhysRange) -> bool {
        self.start <= other.start && other.end <= self.end
    }

    /// Largest aligned range inside `self` (possibly empty). `align` must be a power of two.
    pub fn align_inward(&self, align: u64) -> PhysRange {
        let start = align_up(self.start, align).unwrap_or(u64::MAX);
        let end = align_down(self.end, align);
        if start < end {
            PhysRange { start, end }
        } else {
            PhysRange::default()
        }
    }

    /// Smallest aligned range covering `self`. `align` must be a power of two.
    pub fn align_outward(&self, align: u64) -> PhysRange {
        PhysRange {
            start: align_down(self.start, align),
            end: align_up(self.end, align).unwrap_or(align_down(u64::MAX, align)),
        }
    }

    pub fn intersect(&self, other: &PhysRange) -> PhysRange {
        let r = PhysRange {
            start: self.start.max(other.start),
            end: self.end.min(other.end),
        };
        if r.is_empty() {
            PhysRange::default()
        } else {
            r
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapacityError;

/// Sorted, disjoint, non-adjacent ranges (adjacent ones are merged), at most `N` of them.
#[derive(Clone, Copy)]
pub struct RangeSet<const N: usize> {
    ranges: [PhysRange; N],
    len: usize,
}

impl<const N: usize> fmt::Debug for RangeSet<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.as_slice()).finish()
    }
}

impl<const N: usize> Default for RangeSet<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> RangeSet<N> {
    pub const fn new() -> Self {
        Self {
            ranges: [PhysRange { start: 0, end: 0 }; N],
            len: 0,
        }
    }

    pub fn as_slice(&self) -> &[PhysRange] {
        &self.ranges[..self.len]
    }

    pub fn total(&self) -> u64 {
        self.as_slice().iter().map(PhysRange::len).sum()
    }

    pub fn contains_range(&self, r: &PhysRange) -> bool {
        self.as_slice().iter().any(|s| s.contains_range(r))
    }

    fn rebuild(
        &mut self,
        f: impl FnOnce(&mut Builder<N>, &[PhysRange]),
    ) -> Result<(), CapacityError> {
        let mut b = Builder {
            out: [PhysRange::default(); N],
            len: 0,
            overflow: false,
        };
        f(&mut b, self.as_slice());
        if b.overflow {
            return Err(CapacityError);
        }
        self.ranges = b.out;
        self.len = b.len;
        Ok(())
    }

    /// Adds `r`, merging with overlapping or adjacent ranges. Unchanged on error.
    pub fn add(&mut self, r: PhysRange) -> Result<(), CapacityError> {
        if r.is_empty() {
            return Ok(());
        }
        self.rebuild(|b, old| {
            let mut merged = r;
            let mut placed = false;
            for &s in old {
                if s.end < merged.start {
                    b.push(s);
                } else if merged.end < s.start {
                    if !placed {
                        b.push(merged);
                        placed = true;
                    }
                    b.push(s);
                } else {
                    merged = PhysRange {
                        start: s.start.min(merged.start),
                        end: s.end.max(merged.end),
                    };
                }
            }
            if !placed {
                b.push(merged);
            }
        })
    }

    /// Removes `r`, splitting ranges as needed. Unchanged on error.
    pub fn remove(&mut self, r: PhysRange) -> Result<(), CapacityError> {
        if r.is_empty() {
            return Ok(());
        }
        self.rebuild(|b, old| {
            for &s in old {
                if !s.overlaps(&r) {
                    b.push(s);
                    continue;
                }
                if s.start < r.start {
                    b.push(PhysRange {
                        start: s.start,
                        end: r.start,
                    });
                }
                if r.end < s.end {
                    b.push(PhysRange {
                        start: r.end,
                        end: s.end,
                    });
                }
            }
        })
    }
}

struct Builder<const N: usize> {
    out: [PhysRange; N],
    len: usize,
    overflow: bool,
}

impl<const N: usize> Builder<N> {
    fn push(&mut self, r: PhysRange) {
        match self.out.get_mut(self.len) {
            Some(slot) => {
                *slot = r;
                self.len += 1;
            }
            None => self.overflow = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(start: u64, end: u64) -> PhysRange {
        PhysRange { start, end }
    }

    #[test]
    fn add_merges_overlapping_and_adjacent() {
        let mut s = RangeSet::<4>::new();
        s.add(r(10, 20)).unwrap();
        s.add(r(30, 40)).unwrap();
        s.add(r(20, 25)).unwrap(); // adjacent to the first
        assert_eq!(s.as_slice(), [r(10, 25), r(30, 40)]);
        s.add(r(0, 5)).unwrap();
        s.add(r(24, 31)).unwrap();
        assert_eq!(s.as_slice(), [r(0, 5), r(10, 40)]);
    }

    #[test]
    fn remove_splits_and_trims() {
        let mut s = RangeSet::<4>::new();
        s.add(r(0, 100)).unwrap();
        s.remove(r(10, 20)).unwrap();
        s.remove(r(90, 200)).unwrap();
        s.remove(r(0, 1)).unwrap();
        assert_eq!(s.as_slice(), [r(1, 10), r(20, 90)]);
        assert_eq!(s.total(), 9 + 70);
    }

    #[test]
    fn capacity_error_leaves_set_unchanged() {
        let mut s = RangeSet::<2>::new();
        s.add(r(0, 100)).unwrap();
        s.remove(r(10, 20)).unwrap();
        let before = s;
        assert_eq!(s.remove(r(30, 40)), Err(CapacityError));
        assert_eq!(s.as_slice(), before.as_slice());
    }

    #[test]
    fn alignment() {
        assert_eq!(r(0x1001, 0x3fff).align_inward(0x1000), r(0x2000, 0x3000));
        assert!(r(0x1001, 0x1fff).align_inward(0x1000).is_empty());
        assert_eq!(r(0x1001, 0x3fff).align_outward(0x1000), r(0x1000, 0x4000));
    }
}
