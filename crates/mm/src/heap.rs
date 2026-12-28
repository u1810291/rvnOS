//! Kernel heap logic: a bitmap of 16-byte granules over one contiguous region.
//!
//! Deliberately simple (next-fit search, a word of the bitmap at a time) and robust: no metadata
//! inside the heap, so a buffer overrun cannot corrupt allocator state, and a wrong-size or double
//! free is detected.
//! A size-class (slab) front end is a later optimisation, to be justified by measurements.

use crate::bitmap::{BitmapAllocator, Error};

pub const GRANULE: u64 = 16;

pub struct Heap<'a> {
    base: u64,
    bitmap: BitmapAllocator<'a>,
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
        Self { base, bitmap }
    }

    pub fn size(&self) -> u64 {
        self.bitmap.units() as u64 * GRANULE
    }

    pub fn free_bytes(&self) -> u64 {
        self.bitmap.free_units() as u64 * GRANULE
    }

    fn units(size: usize) -> usize {
        size.max(1).div_ceil(GRANULE as usize)
    }

    pub fn alloc(&mut self, size: usize, align: usize) -> Option<u64> {
        if align as u64 > crate::PAGE_SIZE {
            return None;
        }
        let align_units = (align / GRANULE as usize).max(1);
        let unit = self.bitmap.alloc(Self::units(size), align_units)?;
        Some(self.base + unit as u64 * GRANULE)
    }

    pub fn free(&mut self, addr: u64, size: usize) -> Result<(), Error> {
        let offset = addr.checked_sub(self.base).ok_or(Error::OutOfRange)?;
        if offset % GRANULE != 0 {
            return Err(Error::OutOfRange);
        }
        self.bitmap
            .free((offset / GRANULE) as usize, Self::units(size))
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
}
