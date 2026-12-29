//! The test images and what is in them (tools/make-ext2-images.sh).

#![allow(dead_code)] // each test binary uses a part

use cred::{Access, Credentials};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use blockdev::ram::RamDisk;
use blockdev::{BlockDevice, Error, SECTOR_SIZE, check_request};
use ext2::{Ext2, MountError};
use vfs::{DirEntry, FileSystem, Inode, Kind, OpenFile, Reader};

/// The ext2 images and their block sizes.
pub const IMAGES: [(&str, u64); 5] = [
    ("ext2-1k-groups.img", 1024),
    ("ext2-1k.img", 1024),
    ("ext2-2k.img", 2048),
    ("ext2-4k.img", 4096),
    ("ext2-rev0.img", 1024),
];

pub const HELLO: &[u8] = b"Hello from ext2!\n";
pub const PATTERN_LEN: usize = 100_000;
/// Where sparse.bin has its 1 KiB of data: direct, single, double and triple indirect.
pub const SPARSE_AT: [u64; 4] = [0, 20 << 10, 400 << 10, 70 << 20];
pub const SPARSE_LEN: u64 = (70 << 20) + 1024;

pub fn pattern(i: usize) -> u8 {
    ((i * 7 + i / 251) % 256) as u8
}

pub fn sparse(at: u64) -> u8 {
    for (k, start) in SPARSE_AT.iter().enumerate() {
        if let Some(j) = at.checked_sub(*start)
            && j < 1024
        {
            return ((k + 1) * 40 + j as usize % 37) as u8;
        }
    }
    0
}

pub fn long_names() -> Vec<String> {
    (0..80)
        .map(|n| {
            let mut name = format!("entry-{n:02}-");
            let length = if n == 79 { 255 } else { 100 };
            while name.len() < length {
                name.push('x');
            }
            name
        })
        .collect()
}

pub fn image(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/images/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).unwrap()
}

/// A disk that counts the requests and refuses to be written. It may show one byte of its
/// data changed, and may be made to fail.
pub struct TestDisk {
    data: Arc<Vec<u8>>,
    changed: Mutex<Option<(usize, u8)>>,
    pub reads: AtomicU32,
    /// Requests from this one on fail.
    pub fail_from: AtomicU32,
    /// This one request fails.
    pub fail_only: AtomicU32,
}

impl TestDisk {
    pub fn new(data: Arc<Vec<u8>>, changed: Option<(usize, u8)>) -> Arc<Self> {
        Arc::new(Self {
            data,
            changed: Mutex::new(changed),
            reads: AtomicU32::new(0),
            fail_from: AtomicU32::new(u32::MAX),
            fail_only: AtomicU32::new(u32::MAX),
        })
    }

    pub fn reads(&self) -> u32 {
        self.reads.load(Ordering::Relaxed)
    }

    /// Shows another byte changed, or none.
    pub fn change(&self, changed: Option<(usize, u8)>) {
        *self.changed.lock().unwrap() = changed;
    }

    /// The result of `call` and its disk requests.
    pub fn count<R>(&self, call: impl FnOnce() -> R) -> (R, u32) {
        let before = self.reads();
        let result = call();
        (result, self.reads() - before)
    }
}

impl BlockDevice for TestDisk {
    fn capacity(&self) -> u64 {
        (self.data.len() / SECTOR_SIZE) as u64
    }

    fn read_only(&self) -> bool {
        true
    }

    fn read(&self, sector: u64, buf: &mut [u8]) -> Result<(), Error> {
        let n = self.reads.fetch_add(1, Ordering::Relaxed);
        if n >= self.fail_from.load(Ordering::Relaxed)
            || n == self.fail_only.load(Ordering::Relaxed)
        {
            return Err(Error::TimedOut);
        }
        check_request(self.capacity(), sector, buf.len(), false, true)?;
        let at = sector as usize * SECTOR_SIZE;
        buf.copy_from_slice(&self.data[at..at + buf.len()]);
        if let Some((changed, value)) = *self.changed.lock().unwrap()
            && let Some(b) = changed.checked_sub(at).and_then(|i| buf.get_mut(i))
        {
            *b = value;
        }
        Ok(())
    }

    fn write(&self, _: u64, _: &[u8]) -> Result<(), Error> {
        panic!("a read-only filesystem wrote");
    }

    fn flush(&self) -> Result<(), Error> {
        panic!("a read-only filesystem flushed");
    }

    fn shutdown(&self) -> Result<(), Error> {
        panic!("a filesystem shut a disk down");
    }
}

pub fn mount_bytes(data: Vec<u8>) -> Result<Arc<Ext2>, MountError> {
    Ext2::mount(Arc::new(RamDisk::from_bytes(data)), || true)
}

pub fn mount(name: &str) -> Arc<Ext2> {
    mount_bytes(image(name)).unwrap()
}

/// Opens an inode to read it, as user 0.
pub fn open_file(inode: Arc<dyn Inode>) -> Result<OpenFile, vfs::Error> {
    OpenFile::open(inode, &Credentials::ROOT, Access::Read)
}

pub fn find(fs: &Ext2, path: &str) -> Result<Arc<dyn Inode>, vfs::Error> {
    vfs::walk(fs, path.as_bytes(), &Credentials::ROOT)
}

/// A directory entry that outlives the call that gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub inode: u64,
    pub kind: Option<Kind>,
    pub name: Vec<u8>,
    pub next: u64,
}

impl From<&DirEntry<'_>> for Entry {
    fn from(entry: &DirEntry<'_>) -> Self {
        Self {
            inode: entry.inode,
            kind: entry.kind,
            name: entry.name.to_vec(),
            next: entry.next,
        }
    }
}

/// One call of `read_dir` that stops after `most` entries.
pub fn entries(
    reader: &mut dyn Reader,
    cookie: u64,
    most: usize,
) -> (Vec<Entry>, Result<(), vfs::Error>) {
    let mut entries = Vec::new();
    let result = reader.read_dir(cookie, &mut |entry| {
        assert!(entries.len() < most, "went on after `false`");
        entries.push(Entry::from(entry));
        Ok(entries.len() < most)
    });
    (entries, result)
}

/// The first entry at or after `cookie`, by a fresh reader; `None` at the end.
pub fn read_dir(dir: &Arc<dyn Inode>, cookie: u64) -> Result<Option<Entry>, vfs::Error> {
    let (mut found, result) = entries(&mut *dir.clone().reader(), cookie, 1);
    result.map(|()| found.pop())
}

/// One read by a fresh reader.
pub fn read_at(file: &Arc<dyn Inode>, offset: u64, buf: &mut [u8]) -> Result<usize, vfs::Error> {
    file.clone().reader().read_at(offset, buf)
}

/// Every entry of a directory, in cookie order: the same from a fresh reader for each entry,
/// from one reader, and from one call.
pub fn list(dir: &Arc<dyn Inode>) -> Result<Vec<Entry>, vfs::Error> {
    let (listed, result) = list_some(dir);
    result.map(|()| listed)
}

/// [`list`], with the entries before an error too.
pub fn list_some(dir: &Arc<dyn Inode>) -> (Vec<Entry>, Result<(), vfs::Error>) {
    let (listed, result) = walk_entries(|cookie| read_dir(dir, cookie));
    let mut reader = dir.clone().reader();
    let kept = walk_entries(|cookie| {
        let (mut found, result) = entries(&mut *reader, cookie, 1);
        result.map(|()| found.pop())
    });
    assert_eq!(kept, (listed.clone(), result), "one reader");
    let whole = entries(&mut *dir.clone().reader(), 0, usize::MAX);
    assert_eq!(whole, (listed.clone(), result), "one call");
    (listed, result)
}

/// Reads a buffer at each of `offsets` that is inside the file. One reader for all gives what a
/// fresh one gives, errors included.
pub fn read_ranges(file: &Arc<dyn Inode>, offsets: &[u64]) {
    let mut reader = file.clone().reader();
    for &at in offsets.iter().filter(|&&at| at < file.metadata().size) {
        let (mut fresh, mut kept) = ([0; 1500], [0; 1500]);
        assert_eq!(
            reader.read_at(at, &mut kept),
            read_at(file, at, &mut fresh),
            "offset {at}"
        );
        assert!(kept == fresh, "offset {at}");
    }
}

/// The entries that `next` gives from cookie 0 on, and how that ended.
pub fn walk_entries(
    mut next: impl FnMut(u64) -> Result<Option<Entry>, vfs::Error>,
) -> (Vec<Entry>, Result<(), vfs::Error>) {
    let mut entries: Vec<Entry> = Vec::new();
    let mut cookie = 0;
    loop {
        match next(cookie) {
            Ok(Some(entry)) => {
                assert!(entry.next > cookie, "the cookie must move forward");
                cookie = entry.next;
                entries.push(entry);
            }
            Ok(None) => return (entries, Ok(())),
            Err(e) => return (entries, Err(e)),
        }
    }
}

/// Fills `buf` from `offset`, following short reads; returns the bytes read.
pub fn read_full(file: &Arc<dyn Inode>, offset: u64, buf: &mut [u8]) -> Result<usize, vfs::Error> {
    let mut reader = file.clone().reader();
    let mut done = 0;
    while done < buf.len() {
        match reader.read_at(offset + done as u64, &mut buf[done..])? {
            0 => break,
            n => done += n,
        }
    }
    Ok(done)
}

pub fn root(fs: &Ext2) -> Arc<dyn Inode> {
    fs.root().unwrap()
}
