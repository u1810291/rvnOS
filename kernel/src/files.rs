//! The file system calls (11 to 16; docs/design/filesystem.md). User memory is reached only
//! through the checked copies, and the descriptor table only to clone, insert or remove an
//! `Arc` (`crate::process`).

use alloc::sync::Arc;
use alloc::vec::Vec;

use vfs::{Error, Kind, PATH_MAX, Whence};

use crate::fs::File;
use crate::process::{self, sys};

/// Most bytes of one `read` or `getdents` call.
const CALL_MAX: u64 = 64 * 1024;
/// Size of the kernel buffer the bytes pass through.
const CHUNK: usize = 4096;

/// The errno a file failure becomes. Exhaustive on purpose: a new variant must be given an
/// errno here.
pub(crate) fn errno(e: Error) -> i64 {
    match e {
        Error::NotFound => sys::ENOENT,
        Error::Io | Error::Corrupt => sys::EIO,
        Error::BadDescriptor => sys::EBADF,
        Error::NoMemory => sys::ENOMEM,
        Error::NotDirectory => sys::ENOTDIR,
        Error::IsDirectory => sys::EISDIR,
        Error::Invalid => sys::EINVAL,
        Error::TooManyFiles => sys::EMFILE,
        Error::ReadOnly => sys::EROFS,
        Error::NameTooLong => sys::ENAMETOOLONG,
        Error::Unsupported => sys::EOPNOTSUPP,
    }
}

/// A zeroed heap buffer, or `ENOMEM`.
pub(crate) fn buffer(len: usize) -> Result<Vec<u8>, i64> {
    let mut b = Vec::new();
    b.try_reserve_exact(len).map_err(|_| sys::ENOMEM)?;
    b.resize(len, 0);
    Ok(b)
}

/// A descriptor number as it arrives: never truncated.
fn number(fd: u64) -> Result<u32, i64> {
    u32::try_from(fd).map_err(|_| sys::EBADF)
}

fn file(fd: u64) -> Result<Arc<File>, i64> {
    process::file(number(fd)?).map_err(errno)
}

fn result(r: Result<i64, i64>) -> i64 {
    r.unwrap_or_else(|e| e)
}

pub fn open(path: u64, len: u64, flags: u64) -> i64 {
    result(try_open(path, len, flags))
}

fn try_open(path: u64, len: u64, flags: u64) -> Result<i64, i64> {
    if flags != 0 {
        return Err(sys::EROFS);
    }
    if len == 0 {
        return Err(sys::ENOENT);
    }
    if len > PATH_MAX as u64 {
        return Err(sys::ENAMETOOLONG);
    }
    let mut name = buffer(len as usize)?;
    kcore::user::copy_from_user(&mut name, path).map_err(|_| sys::EFAULT)?;
    let file = crate::fs::open(&name).map_err(errno)?;
    // If the table is full, `file` closes here, outside its lock.
    process::add_file(&file).map(i64::from).map_err(errno)
}

pub fn read(fd: u64, buf: u64, len: u64) -> i64 {
    result(try_read(fd, buf, len))
}

fn try_read(fd: u64, buf: u64, len: u64) -> Result<i64, i64> {
    let file = file(fd)?;
    if len == 0 {
        return Ok(0);
    }
    let len = len.min(CALL_MAX) as usize;
    let mut chunk = buffer(len.min(CHUNK))?;
    // Held for the whole call, so two readers never get the same bytes.
    let mut open = file.lock().map_err(errno)?;
    let mut done = 0;
    // An error after some bytes were delivered is left for the next call to report.
    let partial = |done: usize, e: i64| if done == 0 { Err(e) } else { Ok(done as i64) };
    while done < len {
        let want = (len - done).min(chunk.len());
        let part = chunk.get_mut(..want).ok_or(sys::EIO)?;
        let got = match open.peek(part) {
            Ok(0) => break,
            Ok(got) => got,
            Err(e) => return partial(done, errno(e)),
        };
        let bytes = part.get(..got).ok_or(sys::EIO)?;
        if kcore::user::copy_to_user(buf.saturating_add(done as u64), bytes).is_err() {
            return partial(done, sys::EFAULT);
        }
        open.advance(got);
        done += got;
    }
    Ok(done as i64)
}

pub fn close(fd: u64) -> i64 {
    result(
        number(fd)
            .and_then(|fd| process::remove_file(fd).map_err(errno))
            .map(|file| {
                drop(file); // outside the table's lock
                0
            }),
    )
}

pub fn lseek(fd: u64, offset: i64, whence: u64) -> i64 {
    result(try_lseek(fd, offset, whence))
}

fn try_lseek(fd: u64, offset: i64, whence: u64) -> Result<i64, i64> {
    let file = file(fd)?;
    let whence = match whence {
        0 => Whence::Start,
        1 => Whence::Current,
        2 => Whence::End,
        _ => return Err(sys::EINVAL),
    };
    let mut open = file.lock().map_err(errno)?;
    // At most `i64::MAX`.
    open.seek(whence, offset).map(|at| at as i64).map_err(errno)
}

pub fn fstat(fd: u64, buf: u64) -> i64 {
    result(try_fstat(fd, buf))
}

fn try_fstat(fd: u64, buf: u64) -> Result<i64, i64> {
    let file = file(fd)?;
    let meta = file.lock().map_err(errno)?.metadata();
    kcore::user::copy_to_user(buf, &vfs::abi::stat_record(&meta)).map_err(|_| sys::EFAULT)?;
    Ok(0)
}

pub fn getdents(fd: u64, buf: u64, len: u64) -> i64 {
    result(try_getdents(fd, buf, len))
}

fn try_getdents(fd: u64, buf: u64, len: u64) -> Result<i64, i64> {
    let file = file(fd)?;
    let mut open = file.lock().map_err(errno)?;
    if open.metadata().kind != Kind::Directory {
        return Err(sys::ENOTDIR);
    }
    // One chunk at most: returning fewer entries than would fit is allowed.
    let limit = len.min(CALL_MAX).min(CHUNK as u64) as usize;
    let mut records = Vec::new();
    records.try_reserve_exact(limit).map_err(|_| sys::ENOMEM)?;
    // The offset walks ahead while the lock is held and goes back if nothing is delivered.
    let start = open.offset();
    let failure = loop {
        let entry = match open.next_entry() {
            Ok(Some(entry)) => entry,
            Ok(None) => break None,
            Err(e) => break Some(errno(e)),
        };
        match vfs::abi::push_dirent(&mut records, limit, &entry) {
            Ok(true) => open.advance_to(entry.next),
            Ok(false) => break Some(sys::EINVAL),
            Err(e) => break Some(errno(e)),
        }
    };
    if records.is_empty() {
        return failure.map_or(Ok(0), Err);
    }
    if kcore::user::copy_to_user(buf, &records).is_err() {
        open.advance_to(start);
        return Err(sys::EFAULT);
    }
    Ok(records.len() as i64)
}
