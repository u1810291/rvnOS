//! The ranges a program has mapped inside a fixed window of its address space (the `map` and
//! `unmap` calls): which addresses are taken, and where the next mapping goes. Only numbers;
//! the pages themselves are `kcore::mm`'s. All growth of the list is fallible and happens
//! before anything changes.

use alloc::vec::Vec;

use crate::PAGE_SIZE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowError {
    /// Not page aligned, empty, or not wholly inside one mapped range.
    Invalid,
    /// No gap is large enough, or the mapped bytes would exceed the limit.
    Full,
    /// No heap for the list.
    NoMemory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: u64,
    end: u64,
}

/// The mapped ranges of the window `base..end`. There is at least one unmapped page between any
/// two of them, so they never touch.
#[derive(Debug)]
pub struct Window {
    base: u64,
    end: u64,
    limit: u64,
    used: u64,
    /// Sorted by address.
    spans: Vec<Span>,
}

impl Window {
    /// An empty window `base..end` (page aligned) in which at most `limit` bytes are mapped.
    pub const fn new(base: u64, end: u64, limit: u64) -> Self {
        Self {
            base,
            end,
            limit,
            used: 0,
            spans: Vec::new(),
        }
    }

    /// Bytes mapped.
    pub fn used(&self) -> u64 {
        self.used
    }

    /// The bytes of heap that [`Self::try_clone`] takes.
    pub fn size(&self) -> usize {
        self.spans.len() * size_of::<Span>()
    }

    /// The bytes of heap that one more range takes now, 0 while there is room: for a caller that
    /// asks for them before [`Self::insert`] or [`Self::reserve_split`].
    pub fn growth(&self) -> usize {
        let held = self.spans.capacity();
        if self.spans.len() < held {
            return 0;
        }
        (2 * held).max(4) * size_of::<Span>()
    }

    /// A copy, or [`WindowError::NoMemory`].
    pub fn try_clone(&self) -> Result<Self, WindowError> {
        let mut spans = Vec::new();
        spans
            .try_reserve_exact(self.spans.len())
            .map_err(|_| WindowError::NoMemory)?;
        spans.extend_from_slice(&self.spans);
        Ok(Self {
            base: self.base,
            end: self.end,
            limit: self.limit,
            used: self.used,
            spans,
        })
    }

    /// Takes `len` bytes (whole pages) in the highest gap that leaves an unmapped page between
    /// the new range and each of its neighbours, and returns where they start. The window's
    /// own ends need no such page: what lies outside is never mapped next to them.
    pub fn insert(&mut self, len: u64) -> Result<u64, WindowError> {
        if len == 0 || !len.is_multiple_of(PAGE_SIZE) {
            return Err(WindowError::Invalid);
        }
        if len > self.limit.saturating_sub(self.used) {
            return Err(WindowError::Full);
        }
        // The gaps from the top down: `at` is the place in the list, `top` where the gap ends.
        let mut top = self.end;
        let mut at = self.spans.len();
        let start = loop {
            let below = at.checked_sub(1).and_then(|i| self.spans.get(i)).copied();
            let bottom = below.map_or(self.base, |s| s.end.saturating_add(PAGE_SIZE));
            if let Some(start) = top.checked_sub(len).filter(|&start| start >= bottom) {
                break start;
            }
            let Some(below) = below else {
                return Err(WindowError::Full);
            };
            top = below.start.saturating_sub(PAGE_SIZE);
            at -= 1;
        };
        self.spans
            .try_reserve(1)
            .map_err(|_| WindowError::NoMemory)?;
        self.spans.insert(
            at,
            Span {
                start,
                end: start + len,
            },
        );
        self.used += len;
        Ok(start)
    }

    /// The index of the range that holds all of `start..start + len`.
    fn find(&self, start: u64, len: u64) -> Result<usize, WindowError> {
        if len == 0 || !start.is_multiple_of(PAGE_SIZE) || !len.is_multiple_of(PAGE_SIZE) {
            return Err(WindowError::Invalid);
        }
        let end = start.checked_add(len).ok_or(WindowError::Invalid)?;
        let after = self.spans.partition_point(|s| s.start <= start);
        after
            .checked_sub(1)
            .filter(|&i| self.spans.get(i).is_some_and(|s| end <= s.end))
            .ok_or(WindowError::Invalid)
    }

    /// Whether [`Self::remove`] would accept `start..start + len`.
    pub fn contains(&self, start: u64, len: u64) -> bool {
        self.find(start, len).is_ok()
    }

    /// Room for the one more range that a [`Self::remove`] from the middle of one makes, so
    /// that the removal cannot fail for lack of memory later.
    pub fn reserve_split(&mut self) -> Result<(), WindowError> {
        self.spans.try_reserve(1).map_err(|_| WindowError::NoMemory)
    }

    /// Gives back `start..start + len`, which lies wholly inside one mapped range (ranges never
    /// touch, so it cannot lie in two). On an error nothing changes.
    pub fn remove(&mut self, start: u64, len: u64) -> Result<(), WindowError> {
        let i = self.find(start, len)?;
        let end = start + len;
        let span = *self.spans.get(i).ok_or(WindowError::Invalid)?;
        match (span.start < start, end < span.end) {
            (false, false) => {
                self.spans.remove(i);
            }
            (true, false) => self.set(i, span.start, start),
            (false, true) => self.set(i, end, span.end),
            (true, true) => {
                self.reserve_split()?;
                self.set(i, span.start, start);
                self.spans.insert(
                    i + 1,
                    Span {
                        start: end,
                        end: span.end,
                    },
                );
            }
        }
        self.used -= len;
        Ok(())
    }

    fn set(&mut self, i: usize, start: u64, end: u64) {
        if let Some(s) = self.spans.get_mut(i) {
            *s = Span { start, end };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: u64 = PAGE_SIZE;
    const BASE: u64 = 0x100 * P;

    fn window(pages: u64, limit: u64) -> Window {
        Window::new(BASE, BASE + pages * P, limit * P)
    }

    #[test]
    fn highest_gap_with_an_unmapped_page_between() {
        let mut w = window(10, 10);
        assert_eq!(w.insert(2 * P), Ok(BASE + 8 * P));
        assert_eq!(w.insert(3 * P), Ok(BASE + 4 * P));
        assert_eq!(w.insert(3 * P), Ok(BASE));
        assert_eq!(w.insert(P), Err(WindowError::Full));
        // A hole in the middle is taken again, if it fits with its neighbours' pages.
        assert_eq!(w.remove(BASE + 4 * P, 3 * P), Ok(()));
        assert_eq!(w.insert(4 * P), Err(WindowError::Full));
        assert_eq!(w.insert(3 * P), Ok(BASE + 4 * P));
    }

    #[test]
    fn remove_splits_and_refuses() {
        let mut w = window(16, 16);
        let a = w.insert(5 * P).unwrap();
        for (start, len) in [
            (a, 0),
            (a + 1, P),
            (a, P + 1),
            (a - P, 2 * P),
            (a + 4 * P, 2 * P),
            (0, P),
            (u64::MAX - P + 1, P),
            (a, u64::MAX - P + 1),
        ] {
            assert_eq!(w.remove(start, len), Err(WindowError::Invalid));
        }
        assert_eq!(w.used(), 5 * P);
        assert_eq!(w.reserve_split(), Ok(()));
        assert_eq!(w.remove(a + 2 * P, P), Ok(()));
        assert!(w.contains(a, 2 * P) && w.contains(a + 3 * P, 2 * P));
        assert!(!w.contains(a, 5 * P) && !w.contains(a + 2 * P, P));
        assert_eq!(w.remove(a, P), Ok(()));
        assert_eq!(w.remove(a + 4 * P, P), Ok(()));
        assert_eq!(w.used(), 2 * P);
    }

    #[test]
    fn limit_and_hostile_lengths() {
        let mut w = window(64, 8);
        for len in [0, 1, P + 1, u64::MAX] {
            assert_eq!(w.insert(len), Err(WindowError::Invalid));
        }
        assert_eq!(w.insert(u64::MAX - P + 1), Err(WindowError::Full));
        assert_eq!(w.insert(9 * P), Err(WindowError::Full));
        assert!(w.insert(8 * P).is_ok());
        assert_eq!(w.insert(P), Err(WindowError::Full));
        let copy = w.try_clone().unwrap();
        assert_eq!((copy.used(), &copy.spans), (w.used(), &w.spans));
    }

    /// Against one flag per page.
    #[test]
    fn random_calls_match_a_page_map() {
        const PAGES: u64 = 48;
        const LIMIT: u64 = 30;
        let mut w = window(PAGES, LIMIT);
        let mut mapped = [false; PAGES as usize];
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut random = |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % below
        };
        let (mut inserted, mut removed) = (0, 0);
        for _ in 0..200_000 {
            let used = mapped.iter().filter(|&&m| m).count() as u64;
            assert_eq!(w.used(), used * P);
            if random(2) == 0 {
                let n = 1 + random(9);
                let free = |i: u64| !mapped[i as usize];
                let want = (0..=PAGES - n)
                    .rev()
                    .find(|&s| {
                        (s..s + n).all(free)
                            && (s == 0 || free(s - 1))
                            && (s + n == PAGES || free(s + n))
                    })
                    .filter(|_| used + n <= LIMIT);
                assert_eq!(
                    w.insert(n * P),
                    want.map(|s| BASE + s * P).ok_or(WindowError::Full)
                );
                if let Some(s) = want {
                    mapped[s as usize..(s + n) as usize].fill(true);
                    inserted += 1;
                }
            } else {
                let (s, n) = (random(PAGES), 1 + random(5));
                let ok = s + n <= PAGES && (s..s + n).all(|i| mapped[i as usize]);
                assert_eq!(w.remove(BASE + s * P, n * P).is_ok(), ok, "{s}+{n}");
                if ok {
                    mapped[s as usize..(s + n) as usize].fill(false);
                    removed += 1;
                }
            }
        }
        assert!(inserted > 1000 && removed > 1000, "{inserted} {removed}");
    }
}
