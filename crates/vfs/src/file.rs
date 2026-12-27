//! An open file: an inode and the position in it.

use alloc::sync::Arc;

use crate::{DirEntry, Error, Inode, Kind, Metadata};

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
    inode: Arc<dyn Inode>,
    offset: u64,
}

impl OpenFile {
    /// Opens a file or a directory. Symbolic links, devices and the like are refused.
    pub fn open(inode: Arc<dyn Inode>) -> Result<Self, Error> {
        match inode.metadata().kind {
            Kind::File | Kind::Directory => Ok(Self { inode, offset: 0 }),
            Kind::Symlink | Kind::Other => Err(Error::Unsupported),
        }
    }

    pub fn metadata(&self) -> Metadata {
        self.inode.metadata()
    }

    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// Reads at the offset without moving it: the caller calls [`advance`](Self::advance) once
    /// the bytes are where they belong.
    pub fn peek(&self, buf: &mut [u8]) -> Result<usize, Error> {
        if self.inode.metadata().kind == Kind::Directory {
            return Err(Error::IsDirectory);
        }
        self.inode.read_at(self.offset, buf)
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
        let meta = self.inode.metadata();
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

    /// The directory entry at the offset, without moving it; see
    /// [`advance_to`](Self::advance_to).
    pub fn next_entry(&self) -> Result<Option<DirEntry>, Error> {
        self.inode.read_dir(self.offset)
    }

    pub fn advance_to(&mut self, cookie: u64) {
        self.offset = cookie;
    }
}
