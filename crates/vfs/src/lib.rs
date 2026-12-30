//! Files as the kernel sees them (P1 in docs/design/filesystem.md).
//!
//! A filesystem implements [`FileSystem`], [`Inode`] and [`Reader`]; the system call layer uses
//! [`walk`], [`OpenFile`] and [`Descriptors`]. Nothing here touches hardware, so it is tested on
//! the host.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

use cred::{Access, Credentials, may_access};

pub mod abi;
mod file;
mod table;

pub use file::{OpenFile, Whence};
pub use table::{Descriptors, MAX_DESCRIPTORS};

/// Longest path component, in bytes.
pub const NAME_MAX: usize = 255;
/// Longest path, in bytes.
pub const PATH_MAX: usize = 4096;
/// Most names that one [`walk`] looks up.
pub const LOOKUPS_MAX: usize = 128;

/// Why a file operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NotFound,
    NotDirectory,
    IsDirectory,
    NameTooLong,
    /// The disk failed.
    Io,
    /// What is on the disk contradicts itself.
    Corrupt,
    Unsupported,
    NoMemory,
    BadDescriptor,
    TooManyFiles,
    Invalid,
    ReadOnly,
    /// The permission bits do not allow it.
    Denied,
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NotFound => "no such file or directory",
            Self::NotDirectory => "not a directory",
            Self::IsDirectory => "is a directory",
            Self::NameTooLong => "name too long",
            Self::Io => "input/output error",
            Self::Corrupt => "filesystem is corrupt",
            Self::Unsupported => "not supported",
            Self::NoMemory => "out of memory",
            Self::BadDescriptor => "bad file descriptor",
            Self::TooManyFiles => "too many open files",
            Self::Invalid => "invalid argument",
            Self::ReadOnly => "read-only filesystem",
            Self::Denied => "permission denied",
        }
    }
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Directory,
    Symlink,
    /// Devices, pipes and sockets.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metadata {
    pub inode: u64,
    pub kind: Kind,
    pub size: u64,
    /// The mode word as the filesystem stores it (type and permission bits).
    pub mode: u16,
    pub links: u16,
    /// The owner.
    pub user: u32,
    pub group: u32,
}

impl Metadata {
    /// [`Error::Denied`] unless the permission bits give `who` this `access`.
    fn check(&self, who: &Credentials, access: Access) -> Result<(), Error> {
        if may_access(who, self.user, self.group, self.mode, access) {
            Ok(())
        } else {
            Err(Error::Denied)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirEntry<'a> {
    pub inode: u64,
    /// `None` when the directory does not record the type.
    pub kind: Option<Kind>,
    pub name: &'a [u8],
    /// The cookie of the following entry.
    pub next: u64,
}

/// A file, directory or other object of a filesystem. Methods take `&self`: any number of
/// callers may read at once.
pub trait Inode: Send + Sync {
    fn metadata(&self) -> Metadata;
    fn lookup(&self, name: &[u8]) -> Result<Arc<dyn Inode>, Error>;
    /// Starts reading a file or directory. For another kind the calls of the reader fail.
    fn reader(self: Arc<Self>) -> Box<dyn Reader>;
}

/// One reader of an inode. It may remember between calls where things are on the disk, so it
/// belongs to one caller; an inode can have any number of them.
pub trait Reader: Send {
    fn metadata(&self) -> Metadata;
    /// Reads at `offset`, returning the bytes read. May be short; 0 only at or past the end,
    /// or for an empty `buf`. An error after some bytes were read is left for the next call,
    /// which starts after them.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, Error>;
    /// Calls `visit` with each entry at or after `cookie` (0 is the start), in order, until it
    /// returns `Ok(false)` or an error, which is returned as it is, or the directory ends. The
    /// entries before an error of the disk or the format were already visited.
    fn read_dir(
        &mut self,
        cookie: u64,
        visit: &mut dyn FnMut(&DirEntry<'_>) -> Result<bool, Error>,
    ) -> Result<(), Error>;
}

pub trait FileSystem: Send + Sync {
    fn root(&self) -> Result<Arc<dyn Inode>, Error>;
}

/// Finds the inode named by an absolute `path`, on behalf of `who`, who needs search permission on
/// each directory in which a name is looked up, `.` and `..` included. The access to what is found
/// is not looked at: that is [`OpenFile::open`]'s.
///
/// `..` returns to a directory already walked, never asking the disk, so a damaged directory
/// cannot make a loop. A directory that holds itself can still be entered again and again, so
/// a path that needs more than [`LOOKUPS_MAX`] lookups is [`Error::NameTooLong`]. Symbolic links
/// are not followed.
pub fn walk(fs: &dyn FileSystem, path: &[u8], who: &Credentials) -> Result<Arc<dyn Inode>, Error> {
    if path.is_empty() {
        return Err(Error::NotFound);
    }
    if path.len() > PATH_MAX {
        return Err(Error::NameTooLong);
    }
    if path.first() != Some(&b'/') || path.contains(&0) {
        return Err(Error::Invalid);
    }
    let mut current = fs.root()?;
    let mut parents: Vec<Arc<dyn Inode>> = Vec::new();
    let mut lookups = 0;
    for name in path.split(|&b| b == b'/') {
        // Anything after a slash, even nothing, needs a directory before it.
        let directory = current.metadata();
        if directory.kind != Kind::Directory {
            return Err(Error::NotDirectory);
        }
        // Empty components, from `//` or a slash at the end, name nothing.
        if !name.is_empty() {
            directory.check(who, Access::Search)?;
        }
        match name {
            b"" | b"." => {}
            b".." => {
                if let Some(parent) = parents.pop() {
                    current = parent;
                }
            }
            _ => {
                if name.len() > NAME_MAX {
                    return Err(Error::NameTooLong);
                }
                if lookups == LOOKUPS_MAX {
                    return Err(Error::NameTooLong);
                }
                lookups += 1;
                let next = current.lookup(name)?;
                if next.metadata().kind == Kind::Symlink {
                    return Err(Error::Unsupported);
                }
                parents.try_reserve(1).map_err(|_| Error::NoMemory)?;
                parents.push(core::mem::replace(&mut current, next));
            }
        }
    }
    Ok(current)
}

#[cfg(test)]
mod tests;
