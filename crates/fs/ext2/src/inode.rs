//! Inodes, the block map and reading file data.

use alloc::sync::Arc;
use alloc::vec::Vec;

use blockdev::SECTOR_SIZE;
use vfs::{DirEntry, Error, Kind, Metadata};

use crate::{Volume, buffer, le16, le32};

/// Spec, "i_block": 12 direct blocks, then single, double and triple indirect.
const DIRECT: u64 = 12;
const POINTERS: usize = 15;
/// The most bytes of one disk request.
const REQUEST_MAX: usize = 64 * 1024;

pub(crate) struct Inode {
    volume: Arc<Volume>,
    number: u32,
    kind: Kind,
    mode: u16,
    links: u16,
    size: u64,
    block: [u32; POINTERS],
}

/// The buffers of one call: the last pointer block read at each depth, and one block for
/// partial reads and directories. Nothing is kept between calls.
#[derive(Default)]
pub(crate) struct Cursor {
    pointers: [(u32, Vec<u8>); 3],
    pub(crate) data: Vec<u8>,
}

impl Inode {
    pub(crate) fn load(volume: &Arc<Volume>, number: u32) -> Result<Self, Error> {
        let raw = volume.raw_inode(number)?;
        // Spec, "Inode Table": field offsets.
        let mode = le16(&raw, 0)?;
        let links = le16(&raw, 26)?;
        if mode == 0 || links == 0 {
            return Err(Error::Corrupt);
        }
        // Spec, "i_mode": the file format bits.
        let kind = match mode & 0xF000 {
            0x8000 => Kind::File,
            0x4000 => Kind::Directory,
            0xA000 => Kind::Symlink,
            0xC000 | 0x6000 | 0x2000 | 0x1000 => Kind::Other,
            _ => return Err(Error::Corrupt),
        };
        let mut size = u64::from(le32(&raw, 4)?);
        // Spec, "i_dir_acl": the high half of a regular file's size in revision 1.
        if kind == Kind::File && volume.large_size {
            size |= u64::from(le32(&raw, 108)?) << 32;
        }
        let mut block = [0u32; POINTERS];
        for (i, pointer) in block.iter_mut().enumerate() {
            *pointer = le32(&raw, 40 + 4 * i)?;
        }
        let block_size = u64::from(volume.block_size);
        let per_block = block_size / 4;
        let addressable = (DIRECT + per_block + per_block.pow(2) + per_block.pow(3)) * block_size;
        if matches!(kind, Kind::File | Kind::Directory) && size > addressable {
            return Err(Error::Corrupt);
        }
        // This bounds every walk of a directory, whatever its pointers say.
        if kind == Kind::Directory
            && (!size.is_multiple_of(block_size)
                || size > u64::from(volume.blocks_count) * block_size)
        {
            return Err(Error::Corrupt);
        }
        Ok(Self {
            volume: volume.clone(),
            number,
            kind,
            mode,
            links,
            size,
            block,
        })
    }

    pub(crate) fn volume(&self) -> &Arc<Volume> {
        &self.volume
    }

    pub(crate) fn size(&self) -> u64 {
        self.size
    }

    /// The disk block holding file block `index`, or `None` for a hole (spec, "i_block").
    pub(crate) fn map(&self, cursor: &mut Cursor, index: u64) -> Result<Option<u32>, Error> {
        let per_block = u64::from(self.volume.block_size / 4);
        let mut rest = index;
        // Which of the 15 pointers to start from, and the blocks below each pointer of the
        // first indirect block.
        let (slot, depth, mut span) = if rest < DIRECT {
            (rest as usize, 0, 0)
        } else {
            rest -= DIRECT;
            if rest < per_block {
                (12, 1, 1)
            } else {
                rest -= per_block;
                if rest < per_block.pow(2) {
                    (13, 2, per_block)
                } else {
                    rest -= per_block.pow(2);
                    if rest >= per_block.pow(3) {
                        return Err(Error::Corrupt);
                    }
                    (14, 3, per_block.pow(2))
                }
            }
        };
        let mut block = *self.block.get(slot).ok_or(Error::Corrupt)?;
        for (held, data) in cursor.pointers.iter_mut().take(depth) {
            if block == 0 {
                return Ok(None);
            }
            self.volume.check_block(block)?;
            if *held != block {
                if data.is_empty() {
                    *data = buffer(self.volume.block_size as usize)?;
                }
                // Not valid while it is being overwritten.
                *held = 0;
                self.volume.read_disk(self.volume.sector_of(block), data)?;
                *held = block;
            }
            let entry = (rest / span) % per_block;
            block = le32(data, entry as usize * 4)?;
            span = (span / per_block).max(1);
        }
        if block == 0 {
            return Ok(None);
        }
        self.volume.check_block(block)?;
        Ok(Some(block))
    }

    /// Reads all of disk block `block` into `cursor.data`.
    pub(crate) fn load_block(&self, cursor: &mut Cursor, block: u32) -> Result<(), Error> {
        if cursor.data.is_empty() {
            cursor.data = buffer(self.volume.block_size as usize)?;
        }
        self.volume
            .read_disk(self.volume.sector_of(block), &mut cursor.data)
    }

    fn read_data(&self, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        let left = self.size.saturating_sub(offset);
        let length = usize::try_from(left).map_or(out.len(), |l| l.min(out.len()));
        let out = out.get_mut(..length).ok_or(Error::Invalid)?;
        let block_size = self.volume.block_size as usize;
        let mut cursor = Cursor::default();
        let mut done = 0;
        while done < length {
            let at = offset + done as u64;
            let index = at / block_size as u64;
            let start = (at % block_size as u64) as usize;
            let rest = length - done;
            let block = self.map(&mut cursor, index)?;
            let mut count = rest.min(block_size - start);
            match block {
                None => out
                    .get_mut(done..done + count)
                    .ok_or(Error::Invalid)?
                    .fill(0),
                // Whole sectors go straight into the caller's buffer, and blocks that follow
                // each other on the disk into the same request.
                Some(block) if start.is_multiple_of(SECTOR_SIZE) && rest >= SECTOR_SIZE => {
                    let want = (rest - rest % SECTOR_SIZE).min(REQUEST_MAX);
                    count = want.min(block_size - start);
                    let mut blocks = 1;
                    while count < want
                        && self.map(&mut cursor, index + blocks)?.map(u64::from)
                            == Some(u64::from(block) + blocks)
                    {
                        count += (want - count).min(block_size);
                        blocks += 1;
                    }
                    let sector = self.volume.sector_of(block) + (start / SECTOR_SIZE) as u64;
                    let into = out.get_mut(done..done + count).ok_or(Error::Invalid)?;
                    self.volume.read_disk(sector, into)?;
                }
                Some(block) => {
                    self.load_block(&mut cursor, block)?;
                    let from = cursor
                        .data
                        .get(start..start + count)
                        .ok_or(Error::Corrupt)?;
                    out.get_mut(done..done + count)
                        .ok_or(Error::Invalid)?
                        .copy_from_slice(from);
                }
            }
            done += count;
        }
        Ok(length)
    }
}

impl vfs::Inode for Inode {
    fn metadata(&self) -> Metadata {
        Metadata {
            inode: u64::from(self.number),
            kind: self.kind,
            size: self.size,
            mode: self.mode,
            links: self.links,
        }
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, Error> {
        match self.kind {
            Kind::File => self.read_data(offset, buf),
            Kind::Directory => Err(Error::IsDirectory),
            Kind::Symlink | Kind::Other => Err(Error::Unsupported),
        }
    }

    fn lookup(&self, name: &[u8]) -> Result<Arc<dyn vfs::Inode>, Error> {
        if self.kind != Kind::Directory {
            return Err(Error::NotDirectory);
        }
        let number = self.find(name)?.ok_or(Error::NotFound)?;
        Ok(Arc::new(Self::load(&self.volume, number)?))
    }

    fn read_dir(&self, cookie: u64) -> Result<Option<DirEntry>, Error> {
        if self.kind != Kind::Directory {
            return Err(Error::NotDirectory);
        }
        self.entry_from(cookie)
    }
}
