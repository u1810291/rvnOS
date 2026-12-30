//! Read-only ext2 over [`blockdev::BlockDevice`] (P1 in docs/design/filesystem.md).
//!
//! On-disk format: "The Second Extended File System", D. Poirier,
//! <https://www.nongnu.org/ext2-doc/ext2.html> ("the spec" below, with its section names).
//! All fields are little-endian. Nothing read from the disk is trusted: every number is
//! checked before it is used, and a contradiction is an error, never a panic or an endless
//! loop. Nothing is ever written, so any number of readers may run at once. Two things are
//! remembered between calls: where the inode table of each group is, and the pointer blocks of
//! a few readers. File data, directories and inodes are read from the disk every time.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use blockdev::{BlockDevice, SECTOR_SIZE};
use vfs::Error;

mod dir;
mod inode;

/// Spec, "Superblock": it starts at byte 1024 and is 1024 bytes long.
const SUPERBLOCK_AT: u64 = 1024;
const SUPERBLOCK_LEN: usize = 1024;
/// Spec, "s_magic".
const MAGIC: u16 = 0xEF53;
/// Spec, "s_feature_incompat": the only one accepted (entries record their type).
const INCOMPAT_FILETYPE: u32 = 0x2;
/// The incompatible features the spec lists.
const INCOMPAT_NAMES: [(u32, &str); 4] = [
    (0x1, "compression"),
    (0x4, "recover"),
    (0x8, "journal_dev"),
    (0x10, "meta_bg"),
];
/// Spec, "Block Group Descriptor Table".
const DESCRIPTOR_LEN: u64 = 32;
/// Spec, "Defined Reserved Inodes": the root directory.
const ROOT_INODE: u32 = 2;
/// Bytes of an inode that are read (the revision 0 inode size).
const INODE_LEN: u32 = 128;
/// The most groups whose inode table is remembered (4 KiB); the rest is read each time.
const TABLES_MAX: u32 = 1024;

/// Why a disk did not mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountError {
    /// No ext2 magic number.
    NotExt2,
    /// Incompatible features this driver does not have: their bits.
    Incompatible(u32),
    /// Made for another system than Linux: its `s_creator_os`.
    Creator(u32),
    /// The superblock contradicts itself or the disk.
    BadGeometry(&'static str),
    Io(blockdev::Error),
    NoMemory,
}

impl core::fmt::Display for MountError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotExt2 => f.write_str("not an ext2 filesystem"),
            Self::Incompatible(bits) => {
                write!(f, "unsupported incompatible features {bits:#x}")?;
                for (_, name) in INCOMPAT_NAMES.iter().filter(|(b, _)| bits & b != 0) {
                    write!(f, " {name}")?;
                }
                Ok(())
            }
            Self::Creator(os) => write!(f, "made for another system than Linux: creator OS {os}"),
            Self::BadGeometry(why) => write!(f, "bad superblock: {why}"),
            Self::Io(e) => write!(f, "disk: {e}"),
            Self::NoMemory => f.write_str("out of memory"),
        }
    }
}

fn bytes<const N: usize>(data: &[u8], at: usize) -> Result<[u8; N], Error> {
    at.checked_add(N)
        .and_then(|end| data.get(at..end))
        .and_then(|s| s.try_into().ok())
        .ok_or(Error::Corrupt)
}

fn le16(data: &[u8], at: usize) -> Result<u16, Error> {
    bytes(data, at).map(u16::from_le_bytes)
}

fn le32(data: &[u8], at: usize) -> Result<u32, Error> {
    bytes(data, at).map(u32::from_le_bytes)
}

/// A zeroed buffer; `len` must already be checked, as it is not bounded here.
fn buffer(len: usize) -> Result<Vec<u8>, Error> {
    let mut b = Vec::new();
    b.try_reserve_exact(len).map_err(|_| Error::NoMemory)?;
    b.resize(len, 0);
    Ok(b)
}

/// The mounted disk and the checked numbers of its superblock.
struct Volume {
    disk: Arc<dyn BlockDevice>,
    /// 1024, 2048 or 4096.
    block_size: u32,
    blocks_count: u32,
    inodes_count: u32,
    first_data_block: u32,
    inodes_per_group: u32,
    inode_size: u32,
    /// Revision 1: regular files have 64-bit sizes.
    large_size: bool,
    /// Directory entries record the file type.
    filetype: bool,
    /// The checked first block of each group's inode table, for the first [`TABLES_MAX`]
    /// groups; 0 is not known yet. Relaxed ordering is enough: each number stands alone, and
    /// the disk is never written, so whoever fills one in writes the same number.
    inode_tables: Vec<AtomicU32>,
    /// How many readers keep pointer blocks between calls (`inode::Keep`).
    keeping: AtomicUsize,
    /// What [`Ext2::mount`] was given.
    may_take: fn() -> bool,
}

impl Volume {
    /// `NoMemory` while the caller of [`Ext2::mount`] says that no more may be taken.
    fn ask(&self) -> Result<(), Error> {
        if !(self.may_take)() {
            return Err(Error::NoMemory);
        }
        Ok(())
    }

    /// A buffer of one block. It is taken in the middle of a call and held while the disk
    /// answers, so it is asked for first.
    fn block_buffer(&self) -> Result<Vec<u8>, Error> {
        self.ask()?;
        buffer(self.block_size as usize)
    }

    fn read_disk(&self, sector: u64, buf: &mut [u8]) -> Result<(), Error> {
        self.disk.read(sector, buf).map_err(|_| Error::Io)
    }

    fn sector_of(&self, block: u32) -> u64 {
        u64::from(block) * u64::from(self.block_size / SECTOR_SIZE as u32)
    }

    /// Refuses a block number outside the filesystem. 0 is a hole, never a block to read.
    fn check_block(&self, block: u32) -> Result<(), Error> {
        if block == 0 || block < self.first_data_block || block >= self.blocks_count {
            return Err(Error::Corrupt);
        }
        Ok(())
    }

    /// The bytes of inode `ino` (spec, "Locating an Inode").
    fn raw_inode(&self, ino: u32) -> Result<[u8; INODE_LEN as usize], Error> {
        if ino == 0 || ino > self.inodes_count {
            return Err(Error::Corrupt);
        }
        let group = (ino - 1) / self.inodes_per_group;
        let index = (ino - 1) % self.inodes_per_group;
        let table = self.inode_table(group)?;
        // An inode size is a power of two of at least 128: the bytes are in one sector.
        let at = u64::from(table) * u64::from(self.block_size)
            + u64::from(index) * u64::from(self.inode_size);
        let mut sector = [0u8; SECTOR_SIZE];
        self.read_disk(at / SECTOR_SIZE as u64, &mut sector)?;
        bytes(&sector, (at % SECTOR_SIZE as u64) as usize)
    }

    /// The first block of the inode table of `group`, a group of an inode in range. It is
    /// remembered only once it has passed the checks.
    fn inode_table(&self, group: u32) -> Result<u32, Error> {
        let known = self.inode_tables.get(group as usize);
        if let Some(table) = known.map(|t| t.load(Ordering::Relaxed))
            && table != 0
        {
            return Ok(table);
        }
        let block_size = u64::from(self.block_size);
        // Mount checked that the descriptor table holds every group of `inodes_count`.
        let descriptor =
            (u64::from(self.first_data_block) + 1) * block_size + u64::from(group) * DESCRIPTOR_LEN;
        let mut sector = [0u8; SECTOR_SIZE];
        self.read_disk(descriptor / SECTOR_SIZE as u64, &mut sector)?;
        // Spec, "bg_inode_table".
        let table = le32(&sector, (descriptor % SECTOR_SIZE as u64) as usize + 8)?;
        let table_blocks =
            (u64::from(self.inodes_per_group) * u64::from(self.inode_size)).div_ceil(block_size);
        self.check_block(table)?;
        if u64::from(table) + table_blocks > u64::from(self.blocks_count) {
            return Err(Error::Corrupt);
        }
        if let Some(known) = known {
            known.store(table, Ordering::Relaxed);
        }
        Ok(table)
    }
}

/// A mounted ext2 filesystem.
pub struct Ext2 {
    volume: Arc<Volume>,
}

impl Ext2 {
    /// Reads and checks the superblock. Nothing is ever written to `disk`.
    ///
    /// `may_take` says whether memory may still be taken, so that calls that have slept cannot
    /// use up what their caller keeps. It is asked before each buffer, and before an object that
    /// cannot be refused once the disk has been read for it; `false` is `NoMemory`.
    pub fn mount(
        disk: Arc<dyn BlockDevice>,
        may_take: fn() -> bool,
    ) -> Result<Arc<Self>, MountError> {
        let capacity = disk.capacity();
        let first = SUPERBLOCK_AT / SECTOR_SIZE as u64;
        if capacity < first + (SUPERBLOCK_LEN / SECTOR_SIZE) as u64 {
            return Err(MountError::NotExt2);
        }
        if !may_take() {
            return Err(MountError::NoMemory);
        }
        let mut sb = buffer(SUPERBLOCK_LEN).map_err(|_| MountError::NoMemory)?;
        disk.read(first, &mut sb).map_err(MountError::Io)?;
        let volume = Volume::parse(disk, &sb, may_take)?;
        Ok(Arc::new(Self {
            volume: Arc::new(volume),
        }))
    }
}

impl Volume {
    /// Spec, "Superblock" and the sections of each field.
    fn parse(
        disk: Arc<dyn BlockDevice>,
        sb: &[u8],
        may_take: fn() -> bool,
    ) -> Result<Self, MountError> {
        use MountError::BadGeometry;
        let short = |_| BadGeometry("short superblock");
        let word = |at| le32(sb, at).map_err(short);
        if le16(sb, 56).map_err(short)? != MAGIC {
            return Err(MountError::NotExt2);
        }
        let revision = word(76)?;
        if revision > 1 {
            return Err(BadGeometry("unknown revision"));
        }
        // Spec, "s_creator_os"; 0 is Linux. The specification defines the high halves of the
        // owner's IDs for each system separately, so those of another would be read wrongly, and a
        // wrong owner gives access. Linux's ext2 does not look at the field; `mke2fs -o linux`
        // makes such a disk again.
        let creator = word(72)?;
        if creator != 0 {
            return Err(MountError::Creator(creator));
        }
        // Revision 0 has neither feature flags nor an inode size field.
        let (incompatible, inode_size) = if revision == 0 {
            (0, INODE_LEN)
        } else {
            (word(96)?, u32::from(le16(sb, 88).map_err(short)?))
        };
        if incompatible & !INCOMPAT_FILETYPE != 0 {
            return Err(MountError::Incompatible(incompatible & !INCOMPAT_FILETYPE));
        }
        let log_block_size = word(24)?;
        if log_block_size > 2 {
            return Err(BadGeometry("block size is not 1, 2 or 4 KiB"));
        }
        let block_size = 1024u32 << log_block_size;
        let inodes_count = word(0)?;
        let blocks_count = word(4)?;
        let first_data_block = word(20)?;
        let blocks_per_group = word(32)?;
        let inodes_per_group = word(40)?;
        if first_data_block != u32::from(block_size == 1024) {
            return Err(BadGeometry(
                "first data block does not match the block size",
            ));
        }
        if blocks_per_group == 0 || blocks_per_group > 8 * block_size {
            return Err(BadGeometry("blocks per group"));
        }
        if inodes_per_group == 0 || inodes_per_group > 8 * block_size {
            return Err(BadGeometry("inodes per group"));
        }
        if !inode_size.is_power_of_two() || !(INODE_LEN..=block_size).contains(&inode_size) {
            return Err(BadGeometry("inode size"));
        }
        if blocks_count <= first_data_block {
            return Err(BadGeometry("no data blocks"));
        }
        if u64::from(blocks_count) * u64::from(block_size)
            > disk.capacity().saturating_mul(SECTOR_SIZE as u64)
        {
            return Err(BadGeometry("filesystem is larger than the disk"));
        }
        let groups = (blocks_count - first_data_block).div_ceil(blocks_per_group);
        let table_blocks = (u64::from(groups) * DESCRIPTOR_LEN).div_ceil(u64::from(block_size));
        if u64::from(first_data_block) + 1 + table_blocks > u64::from(blocks_count) {
            return Err(BadGeometry("group descriptor table outside the filesystem"));
        }
        if u64::from(inodes_count) > u64::from(groups) * u64::from(inodes_per_group) {
            return Err(BadGeometry("more inodes than the groups hold"));
        }
        let remembered = groups.min(TABLES_MAX) as usize;
        let mut inode_tables = Vec::new();
        inode_tables
            .try_reserve_exact(remembered)
            .map_err(|_| MountError::NoMemory)?;
        inode_tables.resize_with(remembered, || AtomicU32::new(0));
        Ok(Self {
            disk,
            block_size,
            blocks_count,
            inodes_count,
            first_data_block,
            inodes_per_group,
            inode_size,
            large_size: revision >= 1,
            filetype: incompatible & INCOMPAT_FILETYPE != 0,
            inode_tables,
            keeping: AtomicUsize::new(0),
            may_take,
        })
    }
}

impl vfs::FileSystem for Ext2 {
    fn root(&self) -> Result<Arc<dyn vfs::Inode>, Error> {
        let root = inode::Inode::load(&self.volume, ROOT_INODE)?;
        if vfs::Inode::metadata(&root).kind != vfs::Kind::Directory {
            return Err(Error::Corrupt);
        }
        // As in `lookup`.
        self.volume.ask()?;
        Ok(Arc::new(root))
    }
}
