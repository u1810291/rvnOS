//! The calls on descriptors (1, 11 to 16, 28 and 29; docs/design/filesystem.md,
//! docs/design/threads-pipes-signals.md). User memory is reached only through the checked copies,
//! and the descriptor table only to clone, insert or remove an [`Object`] (`crate::process`).

use alloc::sync::Arc;
use alloc::vec::Vec;

use cred::Access;
use kcore::try_arc::TryArc;
use vfs::{Error, Kind, Metadata, PATH_MAX, Whence};

use crate::fs::File;
use crate::memory;
use crate::pipe::{self, ReadEnd, WriteEnd};
use crate::process::{self, sys};

/// Most bytes of one `read` or `getdents` call.
const CALL_MAX: u64 = 256 * 1024;
/// Size of the kernel buffer the bytes pass through.
pub(crate) const CHUNK: usize = 4096;
/// Most bytes of one `write` to the console.
const CONSOLE_MAX: u64 = 4096;

/// What a descriptor stands for. A clone is another holder of the same object: a file is closed
/// and a pipe's end shut when the last one is dropped, which must happen with no lock held.
#[derive(Clone)]
pub enum Object {
    Console,
    File(Arc<File>),
    Reader(TryArc<ReadEnd>),
    Writer(TryArc<WriteEnd>),
}

impl Object {
    /// Whether both are the same end of the same pipe.
    fn is_same_end(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Reader(a), Self::Reader(b)) => core::ptr::eq::<ReadEnd>(&**a, &**b),
            (Self::Writer(a), Self::Writer(b)) => core::ptr::eq::<WriteEnd>(&**a, &**b),
            _ => false,
        }
    }
}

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
        Error::Denied => sys::EACCES,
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

fn object(fd: u64) -> Result<Object, i64> {
    process::object(number(fd)?).map_err(errno)
}

/// What a call gives that failed with `errno` after `done` bytes: those, if there are any, and the
/// error is left for the next call to report.
pub(crate) fn partial(done: u64, errno: i64) -> Result<u64, i64> {
    if done == 0 { Err(errno) } else { Ok(done) }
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
    process::with_ids(|who, seen| {
        let file = crate::fs::open(&name, who, Access::Read);
        // Before a refusal too: it was judged by the IDs as well.
        process::race_pause(true);
        let file = file.map_err(errno)?;
        // If the table is full or the IDs have changed, the file closes here, outside its lock.
        let fd = process::add_object_unchanged(&Object::File(file), seen)?;
        Ok(i64::from(fd))
    })
}

pub fn read(fd: u64, buf: u64, len: u64) -> i64 {
    result(try_read(fd, buf, len))
}

fn try_read(fd: u64, buf: u64, len: u64) -> Result<i64, i64> {
    let file = match object(fd)? {
        Object::Writer(_) => return Err(sys::EBADF),
        Object::Console => return Ok(0), // always at its end, for now
        Object::Reader(_) | Object::File(_) if len == 0 => return Ok(0),
        Object::Reader(end) => {
            return process::with_irqs(|| end.read(buf, len.min(CALL_MAX))).map(|n| n as i64);
        }
        Object::File(file) => file,
    };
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
    let partial = |done: usize, e: i64| partial(done as u64, e).map(|n| n as i64);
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

/// write(fd, buf, len): the bytes written. To a pipe that is all of them, unless something fails.
pub fn write(fd: u64, buf: u64, len: u64) -> i64 {
    result(try_write(fd, buf, len))
}

fn try_write(fd: u64, buf: u64, len: u64) -> Result<i64, i64> {
    let written = match object(fd)? {
        Object::File(_) | Object::Reader(_) => return Err(sys::EBADF),
        Object::Console => write_console(buf, len),
        Object::Writer(_) if len == 0 => Ok(0),
        Object::Writer(end) => process::with_irqs(|| end.write(buf, len)),
    };
    written.map(|n| n as i64)
}

/// Copies through the checked user-copy path. A caller that is not user 0 gets printable text
/// only, whoever opened the descriptor. That is judged for each chunk once it is copied, so after
/// `set_ids` returns at most the chunk under way appears as it was.
fn write_console(buf: u64, len: u64) -> Result<u64, i64> {
    let len = len.min(CONSOLE_MAX);
    let mut chunk = [0u8; 256];
    let mut done = 0;
    while done < len {
        let n = (len - done).min(chunk.len() as u64) as usize;
        if kcore::user::copy_from_user(&mut chunk[..n], buf + done).is_err() {
            return partial(done, sys::EFAULT);
        }
        if !process::is_root() {
            cmdline::to_printable(&mut chunk[..n]);
        }
        crate::console::write_bytes(&chunk[..n]);
        done += n as u64;
    }
    Ok(done)
}

pub fn close(fd: u64) -> i64 {
    result(
        number(fd)
            .and_then(|fd| process::remove_object(fd, |_| true).map_err(errno))
            .map(|object| {
                drop(object); // outside the table's lock
                0
            }),
    )
}

pub fn pipe(fds: u64) -> i64 {
    result(try_pipe(fds))
}

fn try_pipe(fds: u64) -> Result<i64, i64> {
    let (reader, writer) = pipe::new().ok_or(sys::ENOMEM)?;
    let (reader, writer) = (Object::Reader(reader), Object::Writer(writer));
    // Another thread may have closed the number and got it for something else, which stays.
    let take_back = |fd, end: &Object| drop(process::remove_object(fd, |o| o.is_same_end(end)));
    let read_fd = process::add_object(&reader).map_err(errno)?;
    let given = process::add_object(&writer)
        .map_err(errno)
        .and_then(|write_fd| {
            let mut record = [0; 8];
            record[..4].copy_from_slice(&read_fd.to_le_bytes());
            record[4..].copy_from_slice(&write_fd.to_le_bytes());
            kcore::user::copy_to_user(fds, &record).map_err(|_| {
                take_back(write_fd, &writer);
                sys::EFAULT
            })
        });
    if given.is_err() {
        take_back(read_fd, &reader);
    }
    given.map(|()| 0)
}

pub fn dup(old: u64, new: u64) -> i64 {
    result(try_dup(old, new))
}

fn try_dup(old: u64, new: u64) -> Result<i64, i64> {
    let (old, new) = (number(old)?, number(new)?);
    let replaced = process::dup(old, new).map_err(errno)?;
    drop(replaced); // outside the table's lock
    Ok(i64::from(new))
}

pub fn lseek(fd: u64, offset: i64, whence: u64) -> i64 {
    result(try_lseek(fd, offset, whence))
}

fn try_lseek(fd: u64, offset: i64, whence: u64) -> Result<i64, i64> {
    let Object::File(file) = object(fd)? else {
        return Err(sys::ESPIPE);
    };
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
    // The console is a character device, the others are pipes (the mode bits of Linux).
    let no_file = |mode| Metadata {
        inode: 0,
        kind: Kind::Other,
        size: 0,
        mode,
        links: 1,
        user: 0,
        group: 0,
    };
    let meta = match object(fd)? {
        Object::File(file) => file.lock().map_err(errno)?.metadata(),
        Object::Console => no_file(0o020600),
        Object::Reader(_) | Object::Writer(_) => no_file(0o010600),
    };
    kcore::user::copy_to_user(buf, &vfs::abi::stat_record(&meta)).map_err(|_| sys::EFAULT)?;
    Ok(0)
}

pub fn getdents(fd: u64, buf: u64, len: u64) -> i64 {
    result(try_getdents(fd, buf, len))
}

fn try_getdents(fd: u64, buf: u64, len: u64) -> Result<i64, i64> {
    let Object::File(file) = object(fd)? else {
        return Err(sys::ENOTDIR);
    };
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
