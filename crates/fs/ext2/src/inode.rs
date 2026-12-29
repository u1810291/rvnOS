//! Inodes, the block map and reading file data.

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use blockdev::SECTOR_SIZE;
use vfs::{DirEntry, Error, Kind, Metadata};

use crate::{Volume, le16, le32};

/// Spec, "i_block": 12 direct blocks, then single, double and triple indirect.
const DIRECT: u64 = 12;
const POINTERS: usize = 15;
/// The most bytes of one disk request, as many as the disk driver takes at once.
const REQUEST_MAX: usize = 256 * 1024;
/// The most bytes of a directory. A lookup reads the whole of it, and a damaged one may hold
/// nothing anywhere, so this bounds the work of the call.
const DIRECTORY_MAX: u64 = 1 << 20;
/// The most readers of a mount that keep pointer blocks between calls: at most three blocks
/// each, so 192 KiB with 4 KiB blocks. The others read them again in each call.
const KEEP_MAX: usize = 16;

pub(crate) struct Inode {
    volume: Arc<Volume>,
    number: u32,
    kind: Kind,
    mode: u16,
    links: u16,
    user: u32,
    group: u32,
    size: u64,
    block: [u32; POINTERS],
}

/// The buffers of a call: the last pointer block read at each depth, and one block for partial
/// reads and directories. What a [`Reader`] keeps of them between calls is up to it.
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
        // Spec, "Inode Table" and "Inode i_osd2 Structure: Linux": the low and high halves of the
        // IDs, joined as Linux's `ext2_iget` does. Mounting checked that the creator is Linux.
        let id = |low, high| -> Result<u32, Error> {
            Ok(u32::from(le16(&raw, low)?) | u32::from(le16(&raw, high)?) << 16)
        };
        let user = id(2, 120)?;
        let group = id(24, 122)?;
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
        // A valid disk can hold a larger one.
        if kind == Kind::Directory && size > DIRECTORY_MAX {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            volume: volume.clone(),
            number,
            kind,
            mode,
            links,
            user,
            group,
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
                    *data = self.volume.block_buffer()?;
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
            cursor.data = self.volume.block_buffer()?;
        }
        self.volume
            .read_disk(self.volume.sector_of(block), &mut cursor.data)
    }

    /// An error after some bytes were read ends the read there: the next call meets it.
    fn read_data(&self, cursor: &mut Cursor, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        let left = self.size.saturating_sub(offset);
        let length = usize::try_from(left).map_or(out.len(), |l| l.min(out.len()));
        let out = out.get_mut(..length).ok_or(Error::Invalid)?;
        let mut done = 0;
        while done < length {
            let rest = out.get_mut(done..).ok_or(Error::Invalid)?;
            match self.read_some(cursor, offset + done as u64, rest) {
                Ok(count) => done += count,
                Err(e) if done == 0 => return Err(e),
                Err(_) => break,
            }
        }
        Ok(done)
    }

    /// Reads the next bytes of the file at `at`, inside its size, into the start of `out`:
    /// a hole, part of a block, or one request of blocks that follow each other on the disk.
    fn read_some(&self, cursor: &mut Cursor, at: u64, out: &mut [u8]) -> Result<usize, Error> {
        let block_size = self.volume.block_size as usize;
        let index = at / block_size as u64;
        let start = (at % block_size as u64) as usize;
        let rest = out.len();
        let block = self.map(cursor, index)?;
        let mut count = rest.min(block_size - start);
        match block {
            None => out.get_mut(..count).ok_or(Error::Invalid)?.fill(0),
            // Whole sectors go straight into the caller's buffer, and blocks that follow
            // each other on the disk into the same request.
            Some(block) if start.is_multiple_of(SECTOR_SIZE) && rest >= SECTOR_SIZE => {
                let want = (rest - rest % SECTOR_SIZE).min(REQUEST_MAX);
                count = want.min(block_size - start);
                let mut blocks = 1;
                // An error ahead only ends the run: the blocks before it are still read, and
                // the next step maps that block again.
                while count < want
                    && matches!(
                        self.map(cursor, index + blocks),
                        Ok(Some(next)) if u64::from(next) == u64::from(block) + blocks
                    )
                {
                    count += (want - count).min(block_size);
                    blocks += 1;
                }
                let sector = self.volume.sector_of(block) + (start / SECTOR_SIZE) as u64;
                let into = out.get_mut(..count).ok_or(Error::Invalid)?;
                self.volume.read_disk(sector, into)?;
            }
            Some(block) => {
                self.load_block(cursor, block)?;
                let from = cursor
                    .data
                    .get(start..start + count)
                    .ok_or(Error::Corrupt)?;
                out.get_mut(..count)
                    .ok_or(Error::Invalid)?
                    .copy_from_slice(from);
            }
        }
        Ok(count)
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
            user: self.user,
            group: self.group,
        }
    }

    fn lookup(&self, name: &[u8]) -> Result<Arc<dyn vfs::Inode>, Error> {
        if self.kind != Kind::Directory {
            return Err(Error::NotDirectory);
        }
        let number = self.find(name)?.ok_or(Error::NotFound)?;
        let found = Self::load(&self.volume, number)?;
        // The disk has been read for it. The `Arc`, and the `Box` of a reader that may follow
        // with no disk read between, cannot be refused: asked here.
        self.volume.ask()?;
        Ok(Arc::new(found))
    }

    fn reader(self: Arc<Self>) -> Box<dyn vfs::Reader> {
        Box::new(Reader::new(self))
    }
}

/// The right of one reader to keep pointer blocks between calls; dropping it gives it back.
struct Keep(Arc<Volume>);

impl Keep {
    /// `None` while [`KEEP_MAX`] others have it.
    fn take(volume: &Arc<Volume>) -> Option<Self> {
        // Relaxed: the count guards no other memory.
        volume
            .keeping
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < KEEP_MAX).then_some(n + 1)
            })
            .ok()?;
        Some(Self(volume.clone()))
    }
}

impl Drop for Keep {
    fn drop(&mut self) {
        self.0.keeping.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Reads one inode. Between calls it keeps only the pointer blocks, and only with a [`Keep`]:
/// they say where data is and are never handed out. The block of data or of directory entries
/// is dropped at the end of each call, so data always comes from the disk, and once the disk is
/// gone the next call that needs any fails.
struct Reader {
    inode: Arc<Inode>,
    cursor: Cursor,
    keep: Option<Keep>,
}

impl Reader {
    fn new(inode: Arc<Inode>) -> Self {
        Self {
            inode,
            cursor: Cursor::default(),
            keep: None,
        }
    }

    /// Ends a call: drops what must not outlive it.
    fn finish(&mut self) {
        self.cursor.data = Vec::new();
        if self.keep.is_some() || self.cursor.pointers.iter().all(|(_, b)| b.is_empty()) {
            return;
        }
        self.keep = Keep::take(&self.inode.volume);
        if self.keep.is_none() {
            self.cursor = Cursor::default();
        }
    }
}

impl vfs::Reader for Reader {
    fn metadata(&self) -> Metadata {
        vfs::Inode::metadata(&*self.inode)
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, Error> {
        match self.inode.kind {
            Kind::File => {}
            Kind::Directory => return Err(Error::IsDirectory),
            Kind::Symlink | Kind::Other => return Err(Error::Unsupported),
        }
        let result = self.inode.read_data(&mut self.cursor, offset, buf);
        self.finish();
        result
    }

    fn read_dir(
        &mut self,
        cookie: u64,
        visit: &mut dyn FnMut(&DirEntry<'_>) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        if self.inode.kind != Kind::Directory {
            return Err(Error::NotDirectory);
        }
        let result = self.inode.entries_from(&mut self.cursor, cookie, visit);
        self.finish();
        result
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::AtomicU32;

    use blockdev::BlockDevice;
    use blockdev::ram::RamDisk;
    use vfs::{FileSystem, Reader as _};

    use super::*;
    use crate::Ext2;

    /// A disk that counts its requests and can fail one of them, leaving zeros in the buffer: a
    /// failed transfer may have written part of it.
    struct FailOnce {
        disk: RamDisk,
        reads: AtomicU32,
        /// The number of the request that fails.
        fail: AtomicU32,
    }

    impl FailOnce {
        /// Makes the request after `skip` others fail.
        fn fail_after(&self, skip: u32) {
            let next = self.reads.load(Ordering::Relaxed) + skip;
            self.fail.store(next, Ordering::Relaxed);
        }
    }

    impl BlockDevice for FailOnce {
        fn capacity(&self) -> u64 {
            self.disk.capacity()
        }

        fn read_only(&self) -> bool {
            true
        }

        fn read(&self, sector: u64, buf: &mut [u8]) -> Result<(), blockdev::Error> {
            let number = self.reads.fetch_add(1, Ordering::Relaxed);
            if number == self.fail.load(Ordering::Relaxed) {
                buf.fill(0);
                return Err(blockdev::Error::TimedOut);
            }
            self.disk.read(sector, buf)
        }

        fn write(&self, _: u64, _: &[u8]) -> Result<(), blockdev::Error> {
            panic!("a read-only filesystem wrote");
        }

        fn flush(&self) -> Result<(), blockdev::Error> {
            panic!("a read-only filesystem flushed");
        }

        fn shutdown(&self) -> Result<(), blockdev::Error> {
            panic!("a filesystem shut a disk down");
        }
    }

    fn mount() -> (Arc<FailOnce>, Arc<Ext2>) {
        let image = include_bytes!("../tests/images/ext2-1k.img");
        let disk = Arc::new(FailOnce {
            disk: RamDisk::from_bytes(image.to_vec()),
            reads: AtomicU32::new(0),
            fail: AtomicU32::new(u32::MAX),
        });
        let fs = Ext2::mount(disk.clone(), || true).unwrap();
        (disk, fs)
    }

    fn inode(fs: &Ext2, name: &[u8]) -> Arc<Inode> {
        let root = Inode::load(&fs.volume, crate::ROOT_INODE).unwrap();
        let number = root.find(name).unwrap().unwrap();
        Arc::new(Inode::load(&fs.volume, number).unwrap())
    }

    /// Reads the 1 KiB block `index` of `reader`: the result and the disk requests.
    fn block(disk: &FailOnce, reader: &mut Reader, index: u64) -> (Result<Vec<u8>, Error>, u32) {
        let before = disk.reads.load(Ordering::Relaxed);
        let mut buf = vec![0xAA; 1024];
        let result = reader.read_at(index * 1024, &mut buf).map(|n| {
            assert_eq!(n, 1024);
            buf
        });
        (result, disk.reads.load(Ordering::Relaxed) - before)
    }

    fn keeping(fs: &Ext2) -> usize {
        fs.volume.keeping.load(Ordering::Relaxed)
    }

    #[test]
    fn a_failed_read_leaves_no_pointer_block_in_the_cursor() {
        let (disk, fs) = mount();
        let file = inode(&fs, b"sparse.bin");
        let mut cursor = Cursor::default();
        // Block 20 is under the single indirect block, block 400 under the double one: both
        // are held at the first depth.
        let first = file.map(&mut cursor, 20).unwrap();
        assert!(first.is_some());
        disk.fail_after(0);
        assert_eq!(file.map(&mut cursor, 400), Err(Error::Io));
        assert_eq!(file.map(&mut cursor, 20), Ok(first));
    }

    #[test]
    fn a_failed_read_leaves_no_wrong_pointer_block_between_calls() {
        // Where sparse.bin has data: single, double and triple indirect, with 1, 2 and 3
        // pointer blocks before it.
        const DATA: [(u64, u32); 3] = [(20, 1), (400, 2), (70 << 10, 3)];
        let (disk, fs) = mount();
        let file = inode(&fs, b"sparse.bin");
        let want = DATA.map(|(index, _)| {
            let mut fresh = Reader::new(file.clone());
            block(&disk, &mut fresh, index).0.unwrap()
        });
        assert!(want.iter().all(|w| w.iter().all(|&b| b != 0)));
        for from in 0..DATA.len() {
            for to in 0..DATA.len() {
                let (index, pointers) = DATA[to];
                if from == to {
                    continue;
                }
                for skip in 0..pointers {
                    let mut reader = Reader::new(file.clone());
                    let first = block(&disk, &mut reader, DATA[from].0).0;
                    assert_eq!(first.as_ref(), Ok(&want[from]));
                    assert!(reader.keep.is_some());
                    disk.fail_after(skip);
                    assert_eq!(block(&disk, &mut reader, index), (Err(Error::Io), skip + 1));
                    // Either place is right afterwards, whichever is read first.
                    for i in [from, to, from] {
                        let (got, _) = block(&disk, &mut reader, DATA[i].0);
                        assert_eq!(got.as_ref(), Ok(&want[i]), "{from} to {to}, {skip}");
                    }
                }
            }
        }
        assert_eq!(keeping(&fs), 0);
    }

    #[test]
    fn only_so_many_readers_keep_pointer_blocks() {
        let (disk, fs) = mount();
        let file = inode(&fs, b"pattern.bin");
        let mut fresh = Reader::new(file.clone());
        let want = block(&disk, &mut fresh, 12).0.unwrap();
        drop(fresh);
        // Neither direct blocks nor a partial block take a place.
        let mut direct = Reader::new(file.clone());
        assert_eq!(block(&disk, &mut direct, 3).1, 1);
        assert_eq!(direct.read_at(5, &mut [0; 9]), Ok(9));
        assert!(direct.keep.is_none() && direct.cursor.data.is_empty());
        assert_eq!(keeping(&fs), 0);

        let mut readers: Vec<Reader> = (0..KEEP_MAX).map(|_| Reader::new(file.clone())).collect();
        for reader in &mut readers {
            // The indirect block and the data, then only the data.
            for requests in [2, 1, 1] {
                assert_eq!(block(&disk, reader, 12), (Ok(want.clone()), requests));
            }
        }
        assert_eq!(keeping(&fs), KEEP_MAX);
        let mut late = Reader::new(file.clone());
        for _ in 0..3 {
            assert_eq!(block(&disk, &mut late, 12), (Ok(want.clone()), 2));
            assert!(late.cursor.pointers.iter().all(|(_, b)| b.is_empty()));
        }
        assert_eq!(keeping(&fs), KEEP_MAX);
        // A place that comes free is taken at the end of the next call.
        readers.pop();
        assert_eq!(keeping(&fs), KEEP_MAX - 1);
        assert_eq!(block(&disk, &mut late, 12), (Ok(want.clone()), 2));
        assert_eq!(block(&disk, &mut late, 12), (Ok(want.clone()), 1));
        assert_eq!(keeping(&fs), KEEP_MAX);
        drop((readers, late));
        assert_eq!(keeping(&fs), 0);

        // Also after a failed first call, which leaves a buffer but no block in it.
        let mut failed = Reader::new(file);
        disk.fail_after(0);
        assert_eq!(block(&disk, &mut failed, 12), (Err(Error::Io), 1));
        assert_eq!(block(&disk, &mut failed, 12), (Ok(want), 2));
        assert_eq!(keeping(&fs), 1);
        drop(failed);
        assert_eq!(keeping(&fs), 0);
    }

    #[test]
    fn the_places_are_never_more_than_the_limit() {
        let (_, fs) = mount();
        let most = AtomicU32::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..200 {
                        let held: Vec<Keep> =
                            (0..8).filter_map(|_| Keep::take(&fs.volume)).collect();
                        most.fetch_max(keeping(&fs) as u32, Ordering::Relaxed);
                        drop(held);
                    }
                });
            }
        });
        assert!(most.into_inner() <= KEEP_MAX as u32);
        assert_eq!(keeping(&fs), 0);
        // The mount outlives its readers, whatever is dropped first.
        let mut root = fs.root().unwrap().reader();
        drop(fs);
        assert_eq!(root.read_dir(0, &mut |_| Ok(true)), Ok(()));
    }
}
