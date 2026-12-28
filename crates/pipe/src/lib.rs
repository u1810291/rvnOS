//! The state of a pipe as pure code (docs/design/threads-pipes-signals.md, "P3.4: pipes"): where
//! in its ring the bytes are, which ends are open and who sleeps at them. The bytes themselves,
//! the lock and the sleeping are the caller's, so all of this is tested on the host.
//!
//! Every change that lets the other side go on returns all sleepers of that side, to be woken
//! once the caller has released its lock. They look again, and may find that another was faster.
//! So nobody is on a list while there is something for them to do.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;
use core::ops::Range;

/// What a reader finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readable {
    /// This many bytes, at least one.
    Bytes(usize),
    /// Nothing, and nothing will come: the end to write is closed.
    End,
    /// Nothing yet.
    Nothing,
}

/// What a writer finds for one piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writable {
    /// There is room for all of it.
    Room,
    /// Nobody will read it: the end to read is closed.
    Broken,
    /// Not yet.
    Full,
}

/// What came of asking to sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sleep {
    /// There is something to do after all: look again.
    Ready,
    /// On the list, until the next change or [`Pipe::forget`].
    Queued,
    /// The list was refused memory: nobody will wake the caller.
    NoMemory,
}

/// `W` names a sleeper.
#[derive(Debug)]
pub struct Pipe<W> {
    capacity: usize,
    /// Where the oldest byte is; below `capacity`.
    start: usize,
    /// How many bytes there are; at most `capacity`.
    len: usize,
    reader_open: bool,
    writer_open: bool,
    readers: Vec<W>,
    writers: Vec<W>,
}

impl<W: Copy + Eq> Pipe<W> {
    /// An empty pipe with both ends open. `capacity` is not 0.
    pub const fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "a pipe without room");
        Self {
            capacity,
            start: 0,
            len: 0,
            reader_open: true,
            writer_open: true,
            readers: Vec::new(),
            writers: Vec::new(),
        }
    }

    pub fn readable(&self) -> Readable {
        match self.len {
            0 if self.writer_open => Readable::Nothing,
            0 => Readable::End,
            len => Readable::Bytes(len),
        }
    }

    /// Whether `piece` bytes can enter now. A piece above the capacity never can, so callers
    /// cut what they write into smaller ones.
    pub fn writable(&self, piece: usize) -> Writable {
        if !self.reader_open {
            Writable::Broken
        } else if piece <= self.capacity - self.len {
            Writable::Room
        } else {
            Writable::Full
        }
    }

    /// Where in the ring the oldest `n` bytes are, in order; no more than there are.
    pub fn filled(&self, n: usize) -> [Range<usize>; 2] {
        self.span(self.start, n.min(self.len))
    }

    /// Where in the ring the next `n` bytes go, in order; no more than there is room for.
    pub fn free(&self, n: usize) -> [Range<usize>; 2] {
        let end = (self.start + self.len) % self.capacity;
        self.span(end, n.min(self.capacity - self.len))
    }

    /// `n` bytes from `from` on: up to the end of the ring, and the rest from its beginning.
    fn span(&self, from: usize, n: usize) -> [Range<usize>; 2] {
        let first = n.min(self.capacity - from);
        [from..from + first, 0..n - first]
    }

    /// The oldest `n` bytes have been read. Returns the writers to wake.
    #[must_use = "the sleepers must be woken"]
    pub fn consume(&mut self, n: usize) -> Vec<W> {
        let n = n.min(self.len);
        if n == 0 {
            return Vec::new();
        }
        self.start = (self.start + n) % self.capacity;
        self.len -= n;
        core::mem::take(&mut self.writers)
    }

    /// `n` bytes have been put where [`free`](Self::free) said. Returns the readers to wake.
    #[must_use = "the sleepers must be woken"]
    pub fn commit(&mut self, n: usize) -> Vec<W> {
        let n = n.min(self.capacity - self.len);
        if n == 0 {
            return Vec::new();
        }
        self.len += n;
        core::mem::take(&mut self.readers)
    }

    /// Puts `me` on the readers' list if there is still nothing to read.
    pub fn sleep_reader(&mut self, me: W) -> Sleep {
        match self.readable() {
            Readable::Nothing => enter(&mut self.readers, me),
            _ => Sleep::Ready,
        }
    }

    /// Puts `me` on the writers' list if there is still no room for `piece` bytes.
    pub fn sleep_writer(&mut self, me: W, piece: usize) -> Sleep {
        match self.writable(piece) {
            Writable::Full => enter(&mut self.writers, me),
            _ => Sleep::Ready,
        }
    }

    /// Takes `me` off the lists; harmless if it is on none.
    pub fn forget(&mut self, me: W) {
        self.readers.retain(|&w| w != me);
        self.writers.retain(|&w| w != me);
    }

    /// Closes the end to read. Returns the writers to wake; nobody the second time.
    #[must_use = "the sleepers must be woken"]
    pub fn close_reader(&mut self) -> Vec<W> {
        self.reader_open = false;
        core::mem::take(&mut self.writers)
    }

    /// Closes the end to write. Returns the readers to wake; nobody the second time.
    #[must_use = "the sleepers must be woken"]
    pub fn close_writer(&mut self) -> Vec<W> {
        self.writer_open = false;
        core::mem::take(&mut self.readers)
    }
}

/// Once each, however often it asks.
fn enter<W: Copy + Eq>(list: &mut Vec<W>, me: W) -> Sleep {
    if !list.contains(&me) {
        if list.try_reserve(1).is_err() {
            return Sleep::NoMemory;
        }
        list.push(me);
    }
    Sleep::Queued
}

#[cfg(test)]
mod tests;
