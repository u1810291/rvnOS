//! The descriptor table of one process.

use alloc::vec::Vec;

use crate::Error;

/// Descriptor numbers run from 0 to `MAX_DESCRIPTORS - 1`.
pub const MAX_DESCRIPTORS: u32 = 64;

/// Open objects by descriptor number. `T` is a handle that is cheap to clone, so a caller can
/// use it without holding the table.
pub struct Descriptors<T: Clone> {
    /// Slot `i` is descriptor `i`.
    slots: Vec<Option<T>>,
}

impl<T: Clone> Descriptors<T> {
    pub const fn new() -> Self {
        Self { slots: Vec::new() }
    }

    /// The bytes of heap that [`Self::insert`] (`None`) or [`Self::set`] of `number` takes now, 0
    /// while there is room: for a caller that asks for them before the call.
    pub fn growth(&self, number: Option<u32>) -> usize {
        let len = self.slots.len();
        let need = match number {
            None if self.slots.iter().any(Option::is_none) => 0,
            None => len + 1,
            Some(number) => number as usize + 1,
        };
        let held = self.slots.capacity();
        if need <= held || need > MAX_DESCRIPTORS as usize {
            return 0;
        }
        need.max(2 * held).max(4) * size_of::<Option<T>>()
    }

    /// Stores `value` under the lowest free number.
    pub fn insert(&mut self, value: T) -> Result<u32, Error> {
        let free = self.slots.iter().position(Option::is_none);
        let index = match free {
            Some(index) => index,
            None => {
                let len = self.slots.len();
                if len >= MAX_DESCRIPTORS as usize {
                    return Err(Error::TooManyFiles);
                }
                self.slots.try_reserve(1).map_err(|_| Error::NoMemory)?;
                self.slots.push(None);
                len
            }
        };
        let slot = self.slots.get_mut(index).ok_or(Error::BadDescriptor)?;
        *slot = Some(value);
        Ok(index as u32)
    }

    /// Stores `value` under `number`, whether that is free or not. Returns what was there, so
    /// that the caller can close it.
    pub fn set(&mut self, number: u32, value: T) -> Result<Option<T>, Error> {
        if number >= MAX_DESCRIPTORS {
            return Err(Error::BadDescriptor);
        }
        let index = number as usize;
        if index >= self.slots.len() {
            let more = index + 1 - self.slots.len();
            self.slots.try_reserve(more).map_err(|_| Error::NoMemory)?;
            self.slots.resize(index + 1, None);
        }
        let slot = self.slots.get_mut(index).ok_or(Error::BadDescriptor)?;
        Ok(slot.replace(value))
    }

    pub fn get(&self, number: u32) -> Result<T, Error> {
        self.slots
            .get(number as usize)
            .and_then(Clone::clone)
            .ok_or(Error::BadDescriptor)
    }

    pub fn remove(&mut self, number: u32) -> Result<T, Error> {
        self.slots
            .get_mut(number as usize)
            .and_then(Option::take)
            .ok_or(Error::BadDescriptor)
    }

    /// A second table with the same objects under the same numbers, independent from then on.
    /// The objects are clones of the handles: an open file and its offset are shared.
    pub fn try_clone(&self) -> Result<Self, Error> {
        self.try_clone_first(MAX_DESCRIPTORS)
    }

    /// [`try_clone`](Self::try_clone) of the numbers below `n` only.
    pub fn try_clone_first(&self, n: u32) -> Result<Self, Error> {
        let first = &self.slots[..self.slots.len().min(n as usize)];
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(first.len())
            .map_err(|_| Error::NoMemory)?;
        slots.extend_from_slice(first);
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
