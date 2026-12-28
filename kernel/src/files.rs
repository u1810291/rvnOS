//! The file system calls (11 to 16; docs/design/filesystem.md). User memory is reached only
//! through the checked copies, and the descriptor table only to clone, insert or remove an
//! `Arc` (`crate::process`).

use alloc::sync::Arc;
use alloc::vec::Vec;

use vfs::{Error, Kind, PATH_MAX, Whence};

use crate::fs::File;
use crate::memory;
use crate::process::{self, sys};

/// Most bytes of one `read` or `getdents` call.
const CALL_MAX: u64 = 256 * 1024;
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
    let mut b = memory::large_buffer(len).ok_or(sys::ENOMEM)?;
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
    // Held for the whole call, so two readers never get the same bytes.
    let mut open = file.lock().map_err(errno)?;
    // No more than the file has left, so that a small one does not cost a large buffer. At its end
    // and for a directory, `peek` below has the answer.
    let left = open.metadata().size.saturating_sub(open.offset());
    let len = len.min(CALL_MAX).min(left.max(1)) as usize;
    // A larger piece needs fewer disk requests; the small one always does.
    let mut piece = match memory::piece_buffer(len) {
        Some(mut piece) => {
            piece.resize(piece.capacity(), 0);
            piece
        }
        None => buffer(len.min(CHUNK))?,
    };
    let mut most = piece.len();
    let mut done = 0;
    // An error after some bytes were delivered is left for the next call to report.
    let partial = |done: usize, e: i64| if done == 0 { Err(e) } else { Ok(done as i64) };
    while done < len {
        let want = (len - done).min(most);
        let part = piece.get_mut(..want).ok_or(sys::EIO)?;
        let got = match open.peek(part) {
            Ok(0) => break,
            Ok(got) => got,
            // One bad block fails the whole request it is in: ask for less, to deliver the
            // chunks before it.
            Err(_) if want > CHUNK => {
                most = CHUNK;
                continue;
            }
            Err(e) => return partial(done, errno(e)),
        };
        // In steps, so that a bad page of the buffer keeps back only the chunks from it on.
        for bytes in part.get(..got).ok_or(sys::EIO)?.chunks(CHUNK) {
            if kcore::user::copy_to_user(buf.saturating_add(done as u64), bytes).is_err() {
                return partial(done, sys::EFAULT);
            }
            open.advance(bytes.len());
            done += bytes.len();
        }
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
    let mut records = memory::large_buffer(limit).ok_or(sys::ENOMEM)?;
    // The cookie after the last record that fitted.
    let mut next = None;
    let mut full = false;
    let listed = open.entries(&mut |entry| {
        if vfs::abi::push_dirent(&mut records, limit, entry)? {
            next = Some(entry.next);
        } else {
            full = true;
        }
        Ok(!full)
    });
    let Some(next) = next else {
        listed.map_err(errno)?;
        return if full { Err(sys::EINVAL) } else { Ok(0) };
    };
    // An error after some records is left for the next call, which starts after them.
    kcore::user::copy_to_user(buf, &records).map_err(|_| sys::EFAULT)?;
    open.advance_to(next);
    Ok(records.len() as i64)
}
