//! An open file: the reader of an inode and the position in it.

use alloc::boxed::Box;
use alloc::sync::Arc;

use crate::{DirEntry, Error, Inode, Kind, Metadata, Reader};

/// Where a seek counts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whence {
    Start,
    Current,
    End,
}

/// The largest position: offsets are signed in the system calls.
const OFFSET_MAX: u64 = i64::MAX as u64;

/// The offset of a directory is a cookie from [`DirEntry::next`], not a byte count.
pub struct OpenFile {
    reader: Box<dyn Reader>,
    offset: u64,
}

impl OpenFile {
    /// Opens a file or a directory. Symbolic links, devices and the like are refused.
    pub fn open(inode: Arc<dyn Inode>) -> Result<Self, Error> {
        match inode.metadata().kind {
            Kind::File | Kind::Directory => Ok(Self {
                reader: inode.reader(),
                offset: 0,
            }),
            Kind::Symlink | Kind::Other => Err(Error::Unsupported),
        }
    }

    pub fn metadata(&self) -> Metadata {
        self.reader.metadata()
    }

    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// Reads at the offset without moving it: the caller calls [`advance`](Self::advance) once
    /// the bytes are where they belong.
    pub fn peek(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        if self.reader.metadata().kind == Kind::Directory {
            return Err(Error::IsDirectory);
        }
        self.reader.read_at(self.offset, buf)
    }

    pub fn advance(&mut self, count: usize) {
        self.offset = self.offset.saturating_add(count as u64).min(OFFSET_MAX);
    }

    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let n = self.peek(buf)?;
        self.advance(n);
        Ok(n)
    }

    /// Moves the offset. Past the end is allowed for a file; a directory can only be rewound.
    pub fn seek(&mut self, whence: Whence, delta: i64) -> Result<u64, Error> {
        let meta = self.reader.metadata();
        if meta.kind == Kind::Directory {
            if whence != Whence::Start || delta != 0 {
                return Err(Error::Invalid);
            }
            self.offset = 0;
            return Ok(0);
        }
        let base = match whence {
            Whence::Start => 0,
            Whence::Current => self.offset,
            Whence::End => meta.size,
        };
        let target = base.checked_add_signed(delta).ok_or(Error::Invalid)?;
        if target > OFFSET_MAX {
            return Err(Error::Invalid);
        }
        self.offset = target;
        Ok(target)
    }

    /// Calls `visit` with the directory entries from the offset on, as [`Reader::read_dir`]
    /// does, without moving the offset: the caller calls [`advance_to`](Self::advance_to) with
    /// the cookie of the last entry it is done with.
    pub fn entries(
        &mut self,
        visit: &mut dyn FnMut(&DirEntry<'_>) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        self.reader.read_dir(self.offset, visit)
    }

    pub fn advance_to(&mut self, cookie: u64) {
        self.offset = cookie;
    }
}
