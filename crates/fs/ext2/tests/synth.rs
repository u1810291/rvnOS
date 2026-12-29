//! Filesystems built in memory, too large or too hostile to commit as images: the limits of a
//! directory, the boundaries of the block map and the disk requests of one call.

mod common;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use blockdev::{BlockDevice, SECTOR_SIZE, check_request};
use common::*;
use ext2::Ext2;
use vfs::{Error, FileSystem, Inode, Reader};

/// A disk of which only the blocks written by [`Synth`] use memory; the rest reads as zeros.
struct SparseDisk {
    block_size: usize,
    sectors: u64,
    blocks: HashMap<u32, Vec<u8>>,
    reads: AtomicU32,
    /// Requests from this one on fail.
    fail_from: AtomicU32,
}

impl SparseDisk {
    fn reads(&self) -> u32 {
        self.reads.load(Ordering::Relaxed)
    }

    /// Runs `call` and returns its result and disk requests. At most `limit` succeed, so a
    /// call that does far too much work ends quickly.
    fn count<R>(&self, limit: u32, call: impl FnOnce() -> R) -> (R, u32) {
        let before = self.reads();
        self.fail_from.store(before + limit, Ordering::Relaxed);
        let result = call();
        self.fail_from.store(u32::MAX, Ordering::Relaxed);
        (result, self.reads() - before)
    }
}

impl BlockDevice for SparseDisk {
    fn capacity(&self) -> u64 {
        self.sectors
    }

    fn read_only(&self) -> bool {
        true
    }

    fn read(&self, sector: u64, buf: &mut [u8]) -> Result<(), blockdev::Error> {
        if self.reads.fetch_add(1, Ordering::Relaxed) >= self.fail_from.load(Ordering::Relaxed) {
            return Err(blockdev::Error::TimedOut);
        }
        check_request(self.sectors, sector, buf.len(), false, true)?;
        for (i, out) in buf.chunks_mut(SECTOR_SIZE).enumerate() {
            let at = (sector as usize + i) * SECTOR_SIZE;
            let block = (at / self.block_size) as u32;
            let start = at % self.block_size;
            match self.blocks.get(&block) {
                Some(data) => out.copy_from_slice(&data[start..start + SECTOR_SIZE]),
                None => out.fill(0),
            }
        }
        Ok(())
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

/// The inode table's first block; [`Synth::alloc`] starts past it.
const TABLE: u32 = 40;
const ROOT: u32 = 2;
/// An inode for the test's file.
const FILE: u32 = 11;

/// A revision 1 filesystem of one block group with 128-byte inodes.
struct Synth {
    block_size: usize,
    blocks_count: u32,
    blocks: HashMap<u32, Vec<u8>>,
    next: u32,
}

impl Synth {
    fn new(block_size: usize, blocks_count: u32) -> Self {
        let mut synth = Self {
            block_size,
            blocks_count,
            blocks: HashMap::new(),
            next: 64,
        };
        let first = u32::from(block_size == 1024);
        let fields = [
            (0, 16),
            (4, blocks_count),
            (20, first),
            (24, block_size.trailing_zeros() - 10),
            (32, 8 * block_size as u32),
            (40, 16),
            (56, 0xEF53),
            (76, 1),
            (88, 128),
            (96, 0x2),
        ];
        for (at, value) in fields {
            let at = 1024 + at;
            synth.put((at / block_size) as u32, at % block_size, value);
        }
        synth.put(first + 1, 8, TABLE);
        synth
    }

    fn block(&mut self, number: u32) -> &mut [u8] {
        let size = self.block_size;
        self.blocks.entry(number).or_insert_with(|| vec![0; size])
    }

    fn put(&mut self, block: u32, at: usize, value: u32) {
        self.block(block)[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn get(&mut self, block: u32, at: usize) -> u32 {
        u32::from_le_bytes(self.block(block)[at..at + 4].try_into().unwrap())
    }

    fn alloc(&mut self) -> u32 {
        self.next += 1;
        assert!(self.next < self.blocks_count);
        self.next
    }

    fn inode(&mut self, number: u32, mode: u32, size: u64, pointers: &[u32; 15]) {
        let at = (number as usize - 1) * 128;
        let block = TABLE + (at / self.block_size) as u32;
        let at = at % self.block_size;
        self.put(block, at, mode);
        self.put(block, at + 4, size as u32);
        // The link count, in the high half of its word's low two bytes.
        self.block(block)[at + 26] = 1;
        for (i, &pointer) in pointers.iter().enumerate() {
            self.put(block, at + 40 + 4 * i, pointer);
        }
        if mode & 0xF000 == 0x8000 {
            self.put(block, at + 108, (size >> 32) as u32);
        }
    }

    /// Makes file block `index` the disk block `block`, adding indirect blocks as needed.
    fn map(&mut self, pointers: &mut [u32; 15], index: u64, block: u32) {
        let p = self.block_size as u64 / 4;
        let (slot, path) = if index < 12 {
            pointers[index as usize] = block;
            return;
        } else if index - 12 < p {
            (12, vec![index - 12])
        } else if index - 12 - p < p * p {
            let i = index - 12 - p;
            (13, vec![i / p, i % p])
        } else {
            let i = index - 12 - p - p * p;
            (14, vec![i / (p * p), i / p % p, i % p])
        };
        if pointers[slot] == 0 {
            pointers[slot] = self.alloc();
        }
        let mut table = pointers[slot];
        for &entry in &path[..path.len() - 1] {
            let mut child = self.get(table, entry as usize * 4);
            if child == 0 {
                child = self.alloc();
                self.put(table, entry as usize * 4, child);
            }
            table = child;
        }
        self.put(table, path[path.len() - 1] as usize * 4, block);
    }

    fn mount(self) -> (Arc<SparseDisk>, Arc<Ext2>) {
        let disk = Arc::new(SparseDisk {
            block_size: self.block_size,
            sectors: u64::from(self.blocks_count) * (self.block_size / SECTOR_SIZE) as u64,
            blocks: self.blocks,
            reads: AtomicU32::new(0),
            fail_from: AtomicU32::new(u32::MAX),
        });
        let fs = Ext2::mount(disk.clone(), || true).unwrap();
        (disk, fs)
    }
}

/// The disk requests that a lookup and a `read_dir` in a hostile directory may take here.
const HOSTILE_REQUESTS: u32 = 1100;

/// A root directory of `size` bytes, of 1 KiB blocks on a 1 GiB disk, in which every block is
/// the same one, holding one unused entry. With `shared`, one indirect block also serves every
/// place that takes pointers to data.
fn hostile(size: u64, shared: bool) -> (Arc<SparseDisk>, Arc<Ext2>) {
    let mut synth = Synth::new(1024, 1 << 20);
    let data = synth.alloc();
    // Record length of the whole block, inode 0.
    synth.put(data, 4, 1024);
    let mut pointers = [data; 15];
    if shared {
        let single = synth.alloc();
        for i in 0..256 {
            synth.put(single, 4 * i, data);
        }
        let double = synth.alloc();
        let triple = synth.alloc();
        for i in 0..256 {
            synth.put(double, 4 * i, single);
            synth.put(triple, 4 * i, double);
        }
        pointers[12..].copy_from_slice(&[single, double, triple]);
    } else {
        pointers[12..].fill(0);
        for index in 12..(size.min(1 << 20) / 1024) {
            synth.map(&mut pointers, index, data);
        }
    }
    synth.inode(ROOT, 0x4000, size, &pointers);
    synth.mount()
}

#[test]
fn a_directory_over_one_mebibyte_is_not_supported() {
    for size in [(1 << 20) + 1024, 1 << 30] {
        let (disk, fs) = hostile(size, true);
        let (result, _) = disk.count(HOSTILE_REQUESTS, || {
            fs.root().and_then(|root| root.lookup(b"x").map(|_| ()))
        });
        assert_eq!(result, Err(Error::Unsupported), "{size}");
    }
}

#[test]
fn a_hostile_directory_of_one_mebibyte_costs_a_bounded_number_of_requests() {
    // Distinct indirect blocks give the most requests: 1024 blocks, the single and double
    // indirect blocks, and three blocks under the double one.
    for (shared, requests) in [(true, 1027), (false, 1029)] {
        let (disk, fs) = hostile(1 << 20, shared);
        let root = fs.root().unwrap();
        let (result, reads) = disk.count(HOSTILE_REQUESTS, || root.lookup(b"x").map(|_| ()));
        assert_eq!((result, reads), (Err(Error::NotFound), requests));
        let (result, reads) = disk.count(HOSTILE_REQUESTS, || read_dir(&root, 0));
        assert_eq!((result, reads), (Ok(None), requests));
    }
}

/// The content of the word `word` of file block `index`: no two are the same.
fn content(index: u64, word: usize) -> [u8; 4] {
    (((index as u32) << 10) | word as u32).to_le_bytes()
}

/// A file of which some blocks have data, and what reading it must give.
struct File {
    disk: Arc<SparseDisk>,
    inode: Arc<dyn Inode>,
    block_size: u64,
    size: u64,
    mapped: HashMap<u64, u32>,
}

impl File {
    /// `blocks` are file block indices and whether each follows the one before it on the
    /// disk; a block that is not listed is a hole.
    fn new(block_size: usize, size: u64, blocks: &[(u64, bool)]) -> Self {
        let mut synth = Synth::new(block_size, 4096);
        let mut mapped = HashMap::new();
        // The data blocks first: then only the flag decides which are neighbours.
        for &(index, joined) in blocks {
            if !joined {
                synth.alloc();
            }
            let block = synth.alloc();
            for word in 0..block_size / 4 {
                synth.block(block)[4 * word..4 * word + 4].copy_from_slice(&content(index, word));
            }
            mapped.insert(index, block);
        }
        let mut pointers = [0; 15];
        for &(index, _) in blocks {
            synth.map(&mut pointers, index, mapped[&index]);
        }
        synth.inode(FILE, 0x8000, size, &pointers);
        // The root: one block with the one name.
        let data = synth.alloc();
        synth.put(data, 0, FILE);
        synth.block(data)[4] = 0;
        synth.block(data)[5] = (block_size >> 8) as u8;
        synth.block(data)[6..9].copy_from_slice(&[1, 1, b'f']);
        let mut root = [0; 15];
        root[0] = data;
        synth.inode(ROOT, 0x4000, block_size as u64, &root);
        let (disk, fs) = synth.mount();
        let inode = find(&fs, "/f").unwrap();
        assert_eq!(inode.metadata().size, size);
        Self {
            disk,
            inode,
            block_size: block_size as u64,
            size,
            mapped,
        }
    }

    /// The reference model.
    fn byte(&self, at: u64) -> u8 {
        let index = at / self.block_size;
        let inside = (at % self.block_size) as usize;
        if self.mapped.contains_key(&index) {
            content(index, inside / 4)[inside % 4]
        } else {
            0
        }
    }

    /// One read by a fresh reader.
    fn check(&self, offset: u64, length: usize) {
        self.check_by(&mut *self.inode.clone().reader(), offset, length);
    }

    fn check_by(&self, reader: &mut dyn Reader, offset: u64, length: usize) {
        let want = self.size.saturating_sub(offset).min(length as u64) as usize;
        let mut got = vec![0xAA; length];
        assert_eq!(
            reader.read_at(offset, &mut got),
            Ok(want),
            "block size {}, offset {offset}, length {length}",
            self.block_size
        );
        for (i, &b) in got[..want].iter().enumerate() {
            let at = offset + i as u64;
            assert_eq!(
                b,
                self.byte(at),
                "block size {}, byte {at}, offset {offset}, length {length}",
                self.block_size
            );
        }
        assert!(
            got[want..].iter().all(|&b| b == 0xAA),
            "wrote past the count"
        );
    }
}

/// xorshift64.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

#[test]
fn every_boundary_of_the_block_map() {
    const SEED: u64 = 0x5EED_0B10C;
    let mut random = Random(SEED);
    for block_size in [1024usize, 2048, 4096] {
        let p = block_size as u64 / 4;
        // The first blocks under the single, double and triple indirect pointers, and the
        // first under the second indirect block of the double one.
        let boundaries = [12, 12 + p, 12 + 2 * p, 12 + p + p * p];
        let mut blocks = vec![(0, false), (1, true), (3, false)];
        for b in boundaries {
            // Around each: holes next to data, neighbours joined on the disk across the
            // boundary and not joined.
            blocks.extend([
                (b - 3, false),
                (b - 1, false),
                (b, true),
                (b + 1, false),
                (b + 3, false),
            ]);
        }
        blocks.sort_unstable();
        blocks.dedup_by_key(|&mut (index, _)| index);
        let bs = block_size as u64;
        // The file ends inside the last block of the triple indirect group.
        let size = (boundaries[3] + 5) * bs - 100;
        let file = File::new(block_size, size, &blocks);
        let mut kept = file.inode.clone().reader();
        let n = block_size;
        for b in boundaries {
            for block in b - 4..b + 4 {
                for start in [0, 1, 512, bs - 1] {
                    for length in [1, 511, 512, 513, n, n + 1, 3 * n + 700, 7 * n] {
                        file.check(block * bs + start, length);
                        file.check_by(&mut *kept, block * bs + start, length);
                    }
                }
            }
            for _ in 0..300 {
                let offset = (b - 4) * bs + random.below(8 * bs);
                let length = random.below(6 * bs) as usize;
                // Seed SEED; the failure names the offset and length.
                file.check(offset, length);
                file.check_by(&mut *kept, offset, length);
            }
        }
        file.check(0, 16 * block_size);
        file.check(size - 10, 100);
        file.check(size, 100);
    }
}

#[test]
fn a_read_takes_a_bounded_number_of_requests() {
    // The most: 1 KiB blocks, no two joined, from the last byte of a block shortly before the
    // triple indirect ones, so that one data block more than the length fills is read, a part
    // of the last of them twice, and five indirect blocks. The kernel reads 4 KiB at a time.
    let triple = 12 + 256 + 256 * 256;
    let blocks: Vec<(u64, bool)> = (triple - 300..triple + 300).map(|i| (i, false)).collect();
    let file = File::new(1024, (triple + 300) * 1024, &blocks);
    for (length, requests) in [(4096, 11), (64 * 1024, 71), (256 * 1024, 263)] {
        let mut most = 0;
        for start in triple - 270..triple {
            for inside in [0, 1, 511, 512, 1023] {
                let offset = start * 1024 + inside;
                let (_, reads) = file.disk.count(1000, || file.check(offset, length));
                most = most.max(reads);
            }
        }
        assert_eq!(most, requests, "{length} bytes");
    }
}

/// The disk requests for pointer blocks that a reader of 1 KiB blocks needs to map `blocks` one
/// after another. `held` is the pointer block it has at each depth, by the first file block
/// under it and its height.
fn pointer_requests(held: &mut [Option<(u64, u32)>; 3], blocks: impl Iterator<Item = u64>) -> u32 {
    const P: u64 = 256;
    let mut requests = 0;
    for block in blocks {
        // The first file block and the levels of the tree this one is in.
        let (first, levels) = match block {
            0..12 => continue,
            12..268 => (12, 1),
            268..65_804 => (268, 2),
            _ => (65_804, 3),
        };
        for depth in 0..levels {
            let span = P.pow(levels - depth);
            let table = (first + (block - first) / span * span, levels - depth);
            let slot = &mut held[depth as usize];
            if *slot != Some(table) {
                *slot = Some(table);
                requests += 1;
            }
        }
    }
    requests
}

/// 1 KiB blocks, no two joined, around each place where a pointer block changes.
fn windows() -> (File, Vec<u64>) {
    let windows: Vec<u64> = [12, 12 + 256, 12 + 2 * 256, 12 + 256 + 256 * 256]
        .into_iter()
        .flat_map(|b| (b & !3) - 12..(b & !3) + 40)
        .collect();
    let blocks: Vec<(u64, bool)> = windows.iter().map(|&i| (i, false)).collect();
    let size = (windows.last().unwrap() + 1) * 1024;
    (File::new(1024, size, &blocks), windows)
}

#[test]
fn one_reader_asks_for_a_pointer_block_only_when_it_changes() {
    let (file, blocks) = windows();
    let mut reader = file.inode.clone().reader();
    let mut held = [None; 3];
    let (mut kept_all, mut fresh_all) = (0, 0);
    for call in blocks.chunks(4) {
        let offset = call[0] * 1024;
        let ((), kept) = file
            .disk
            .count(100, || file.check_by(&mut *reader, offset, 4096));
        let want = pointer_requests(&mut held, call.iter().copied());
        assert_eq!(kept, 4 + want, "block {}", call[0]);
        let ((), fresh) = file.disk.count(100, || file.check(offset, 4096));
        let want = pointer_requests(&mut [None; 3], call.iter().copied());
        assert_eq!(fresh, 4 + want, "block {}", call[0]);
        kept_all += kept;
        fresh_all += fresh;
    }
    assert_eq!((blocks.len(), kept_all, fresh_all), (208, 216, 303));
}

#[test]
fn random_reads_by_one_reader_give_the_same_bytes() {
    let (file, blocks) = windows();
    let mut random = Random(0x5EED_0FF5);
    let mut reader = file.inode.clone().reader();
    for _ in 0..3000 {
        let block = blocks[random.below(blocks.len() as u64) as usize];
        let offset = block * 1024 + random.below(1024);
        let length = random.below(9000) as usize;
        let ((), kept) = file
            .disk
            .count(100, || file.check_by(&mut *reader, offset, length));
        let ((), fresh) = file.disk.count(100, || file.check(offset, length));
        assert!(kept <= fresh, "offset {offset}, length {length}");
    }
}

/// A root directory of `blocks` blocks of 1 KiB with five used entries in each, and unused ones
/// before and between them.
fn many_entries(blocks: u64) -> (Arc<SparseDisk>, Arc<Ext2>) {
    let mut synth = Synth::new(1024, 4096);
    let mut pointers = [0; 15];
    for index in 0..blocks {
        let data = synth.alloc();
        let mut at = 0;
        for i in 0..7u32 {
            let length = if i == 6 {
                1024 - at
            } else {
                16 + 4 * i as usize
            };
            // The first and the fourth are unused.
            let inode = if i % 3 == 0 && i < 6 { 0 } else { 2 + i };
            let name = format!("{index:03}-{i}");
            synth.put(data, at, inode);
            synth.put(
                data,
                at + 4,
                length as u32 | (name.len() as u32) << 16 | 1 << 24,
            );
            synth.block(data)[at + 8..at + 8 + name.len()].copy_from_slice(name.as_bytes());
            at += length;
        }
        synth.map(&mut pointers, index, data);
    }
    synth.inode(ROOT, 0x4000, blocks * 1024, &pointers);
    synth.mount()
}

#[test]
fn a_listing_asks_for_each_block_once_in_a_call() {
    const BLOCKS: u64 = 300;
    // The single and double indirect blocks, and one block under the double one.
    const POINTERS: u32 = 3;
    let (disk, fs) = many_entries(BLOCKS);
    let root = fs.root().unwrap();
    let (all, requests) = disk.count(10_000, || {
        entries(&mut *root.clone().reader(), 0, usize::MAX)
    });
    assert_eq!(requests, BLOCKS as u32 + POINTERS);
    assert_eq!((all.0.len(), all.1), (1500, Ok(())));
    let names: Vec<String> = (0..BLOCKS)
        .flat_map(|index| [1, 2, 4, 5, 6].map(|i| format!("{index:03}-{i}")))
        .collect();
    assert!(
        all.0
            .iter()
            .map(|e| &e.name[..])
            .eq(names.iter().map(|n| n.as_bytes()))
    );

    let mut counts = Vec::new();
    for step in [1, 2, 7] {
        let mut reader = root.clone().reader();
        let (mut listed, mut cookie, mut want) = (Vec::new(), 0, POINTERS);
        let (_, requests) = disk.count(10_000, || {
            loop {
                let (some, result) = entries(&mut *reader, cookie, step);
                assert_eq!(result, Ok(()));
                // The blocks from the cookie to the last entry seen, or to the end.
                let end = if some.len() < step {
                    BLOCKS * 1024
                } else {
                    some.last().unwrap().next
                };
                want += (end.div_ceil(1024) - cookie / 1024) as u32;
                let Some(last) = some.last() else {
                    break;
                };
                cookie = last.next;
                listed.extend(some);
            }
        });
        assert_eq!(listed, all.0, "{step} at a time");
        assert_eq!(requests, want, "{step} at a time");
        counts.push(requests);
    }
    // A fresh reader for each entry: every pointer block again in each call.
    let (_, fresh) = disk.count(10_000, || walk_entries(|cookie| read_dir(&root, cookie)));
    counts.push(fresh);
    assert_eq!(counts, [1503, 903, 475, 3100]);
}

#[test]
fn the_inode_tables_of_the_first_1024_groups_are_remembered() {
    // 4095 blocks in groups of 2; the 64 blocks of descriptors start at block 2.
    let mut synth = Synth::new(1024, 4096);
    synth.put(1, 0, 16 * 2048);
    synth.put(1, 32, 2);
    let data = synth.alloc();
    let mut at = 0;
    for (name, group, length) in [(b'a', 1023u32, 512), (b'b', 1024, 512)] {
        synth.put(2 + group / 32, (group % 32 * 32) as usize + 8, 2000 + group);
        synth.put(2000 + group, 0, 0x8000);
        synth.block(2000 + group)[26] = 1;
        synth.put(data, at, group * 16 + 1);
        synth.put(data, at + 4, length | 1 << 16 | 1 << 24);
        synth.block(data)[at + 8] = name;
        at += 512;
    }
    let mut pointers = [0; 15];
    pointers[0] = data;
    synth.inode(ROOT, 0x4000, 1024, &pointers);
    let (disk, fs) = synth.mount();
    let root = fs.root().unwrap();
    // The directory's block, the descriptor, the inode.
    for (name, first, second) in [(b"a", 3, 2), (b"b", 3, 3)] {
        for requests in [first, second] {
            let (found, reads) = disk.count(10, || root.lookup(name).map(|_| ()));
            assert_eq!((found, reads), (Ok(()), requests), "{name:?}");
        }
    }
}
