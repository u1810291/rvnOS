//! The descriptor table of one process.

use alloc::vec::Vec;

use crate::Error;

/// Descriptor numbers run from 0 to `MAX_DESCRIPTORS - 1`.
pub const MAX_DESCRIPTORS: u32 = 64;
/// The numbers below this are the console: never handed out, never closed.
pub const FIRST_DESCRIPTOR: u32 = 3;

/// Open objects by descriptor number. `T` is a handle that is cheap to clone, so a caller can
/// use it without holding the table.
pub struct Descriptors<T: Clone> {
    /// Slot `i` is descriptor `i + FIRST_DESCRIPTOR`.
    slots: Vec<Option<T>>,
}

impl<T: Clone> Descriptors<T> {
    pub const fn new() -> Self {
        Self { slots: Vec::new() }
    }

    /// Stores `value` under the lowest free number.
    pub fn insert(&mut self, value: T) -> Result<u32, Error> {
        let free = self.slots.iter().position(Option::is_none);
        let index = match free {
            Some(index) => index,
            None => {
                let len = self.slots.len();
                if len >= (MAX_DESCRIPTORS - FIRST_DESCRIPTOR) as usize {
                    return Err(Error::TooManyFiles);
                }
                self.slots.try_reserve(1).map_err(|_| Error::NoMemory)?;
                self.slots.push(None);
                len
            }
        };
        let slot = self.slots.get_mut(index).ok_or(Error::BadDescriptor)?;
        *slot = Some(value);
        Ok(index as u32 + FIRST_DESCRIPTOR)
    }

    fn slot(&mut self, number: u32) -> Option<&mut Option<T>> {
        let index = number.checked_sub(FIRST_DESCRIPTOR)?;
        self.slots.get_mut(index as usize)
    }

    pub fn get(&self, number: u32) -> Result<T, Error> {
        number
            .checked_sub(FIRST_DESCRIPTOR)
            .and_then(|i| self.slots.get(i as usize))
            .and_then(Clone::clone)
            .ok_or(Error::BadDescriptor)
    }

    pub fn remove(&mut self, number: u32) -> Result<T, Error> {
        self.slot(number)
            .and_then(Option::take)
            .ok_or(Error::BadDescriptor)
    }

    /// A second table with the same objects under the same numbers, independent from then on.
    /// The objects are clones of the handles: an open file and its offset are shared.
    pub fn try_clone(&self) -> Result<Self, Error> {
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(self.slots.len())
            .map_err(|_| Error::NoMemory)?;
        slots.extend_from_slice(&self.slots);
        Ok(Self { slots })
    }

    /// Empties the table, returning everything that was open so that it can be closed.
    pub fn drain(&mut self) -> impl Iterator<Item = T> + use<T> {
        core::mem::take(&mut self.slots).into_iter().flatten()
    }
}

impl<T: Clone> Default for Descriptors<T> {
    fn default() -> Self {
        Self::new()
    }
}
