//! The test images and what is in them (tools/make-ext2-images.sh).

#![allow(dead_code)] // each test binary uses a part

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use blockdev::ram::RamDisk;
use blockdev::{BlockDevice, Error, SECTOR_SIZE, check_request};
use ext2::{Ext2, MountError};
use vfs::{DirEntry, FileSystem, Inode};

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
    changed: Option<(usize, u8)>,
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
            changed,
            reads: AtomicU32::new(0),
            fail_from: AtomicU32::new(u32::MAX),
            fail_only: AtomicU32::new(u32::MAX),
        })
    }

    pub fn reads(&self) -> u32 {
        self.reads.load(Ordering::Relaxed)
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
        if let Some((changed, value)) = self.changed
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
    Ext2::mount(Arc::new(RamDisk::from_bytes(data)))
}

pub fn mount(name: &str) -> Arc<Ext2> {
    mount_bytes(image(name)).unwrap()
}

pub fn find(fs: &Ext2, path: &str) -> Result<Arc<dyn Inode>, vfs::Error> {
    vfs::walk(fs, path.as_bytes())
}

/// Every entry of a directory, in cookie order.
pub fn list(dir: &dyn Inode) -> Result<Vec<DirEntry>, vfs::Error> {
    let mut entries: Vec<DirEntry> = Vec::new();
    let mut cookie = 0;
    while let Some(entry) = dir.read_dir(cookie)? {
        assert!(entry.next > cookie, "the cookie must move forward");
        cookie = entry.next;
        entries.push(entry);
    }
    Ok(entries)
}

/// Fills `buf` from `offset`, following short reads; returns the bytes read.
pub fn read_full(file: &dyn Inode, offset: u64, buf: &mut [u8]) -> Result<usize, vfs::Error> {
    let mut done = 0;
    while done < buf.len() {
        match file.read_at(offset + done as u64, &mut buf[done..])? {
            0 => break,
            n => done += n,
        }
    }
    Ok(done)
}

pub fn root(fs: &Ext2) -> Arc<dyn Inode> {
    fs.root().unwrap()
}
