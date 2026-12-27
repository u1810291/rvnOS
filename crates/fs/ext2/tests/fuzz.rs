//! Damages several metadata fields at once, with values at the edges. Whatever the damage,
//! mounting and reading must answer: no panic, and no more disk requests than a fixed bound.

mod common;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use common::*;
use ext2::Ext2;
use vfs::{FileSystem, Inode, Kind};

const BLOCK: usize = 1024;
/// The bound of the one-byte test (flip.rs).
const REQUESTS: u32 = 10_000;
const ROUNDS: u32 = 400;
const SEED: u64 = 0x5EED_D15C;

/// xorshift64.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn le(data: &[u8], at: usize, width: usize) -> u32 {
    let mut bytes = [0; 4];
    bytes[..width].copy_from_slice(&data[at..at + width]);
    u32::from_le_bytes(bytes)
}

/// The fields of the metadata, as offset and width, and the block numbers in use.
fn fields(data: &[u8]) -> (Vec<(usize, usize)>, Vec<u32>) {
    let mut fields: Vec<(usize, usize)> = (0..104).step_by(4).map(|at| (1024 + at, 4)).collect();
    fields.extend([(1024 + 56, 2), (1024 + 88, 2)]);
    let mut used = Vec::new();
    let word = |at| le(data, at, 4);
    let groups = (word(1024 + 4) - word(1024 + 20)).div_ceil(word(1024 + 32)) as usize;
    let per_group = word(1024 + 40) as usize;
    let inode_size = le(data, 1024 + 88, 2) as usize;
    for group in 0..groups {
        let descriptor = 2 * BLOCK + 32 * group;
        fields.extend([0, 4, 8].map(|at| (descriptor + at, 4)));
        fields.extend([12, 14, 16].map(|at| (descriptor + at, 2)));
        let table = word(descriptor + 8);
        used.push(table);
        for index in 0..per_group {
            let at = table as usize * BLOCK + index * inode_size;
            let mode = le(data, at, 2);
            if mode == 0 {
                continue;
            }
            fields.extend([(at, 2), (at + 4, 4), (at + 26, 2), (at + 108, 4)]);
            fields.extend((0..15).map(|i| (at + 40 + 4 * i, 4)));
            let pointer = |i: usize| word(at + 40 + 4 * i);
            if mode & 0xF000 == 0x4000 {
                for i in 0..word(at + 4) as usize / BLOCK {
                    used.push(pointer(i));
                    let block = pointer(i) as usize * BLOCK;
                    let mut entry = block;
                    while entry < block + BLOCK {
                        fields.extend([(entry, 4), (entry + 4, 2), (entry + 6, 1), (entry + 7, 1)]);
                        entry += le(data, entry + 4, 2) as usize;
                    }
                }
            }
            if mode & 0xF000 == 0x8000 {
                let mut blocks: Vec<(u32, u32)> = (1..=3)
                    .map(|depth| (pointer(11 + depth as usize), depth))
                    .filter(|&(block, _)| block != 0)
                    .collect();
                while let Some((block, depth)) = blocks.pop() {
                    used.push(block);
                    let start = block as usize * BLOCK;
                    for i in 0..BLOCK / 4 {
                        let child = word(start + 4 * i);
                        if child != 0 || i < 4 {
                            fields.push((start + 4 * i, 4));
                        }
                        if child != 0 && depth > 1 {
                            blocks.push((child, depth - 1));
                        }
                    }
                }
            }
        }
    }
    (fields, used)
}

/// Lists each directory once and reads a few ranges of each file.
fn visit(dir: &dyn Inode, depth: u32, seen: &mut HashSet<u64>) {
    let mut cookie = 0;
    let mut buf = [0; 1500];
    while let Ok(Some(entry)) = dir.read_dir(cookie) {
        assert!(entry.next > cookie, "the cookie must move forward");
        cookie = entry.next;
        if entry.name == b"." || entry.name == b".." {
            continue;
        }
        let Ok(inode) = dir.lookup(&entry.name) else {
            continue;
        };
        let meta = inode.metadata();
        match meta.kind {
            Kind::Directory if depth > 0 && seen.insert(meta.inode) => {
                visit(&*inode, depth - 1, seen);
            }
            Kind::File => {
                for at in [0, 11_800, 274_000, 70 << 20, meta.size.saturating_sub(100)] {
                    if at < meta.size {
                        let _ = inode.read_at(at, &mut buf);
                    }
                }
            }
            _ => {}
        }
    }
}

#[test]
fn several_damaged_fields_get_an_answer() {
    for (i, name) in ["ext2-1k.img", "ext2-1k-groups.img"]
        .into_iter()
        .enumerate()
    {
        let clean = image(name);
        let (fields, used) = fields(&clean);
        let blocks = le(&clean, 1024 + 4, 4);
        let inodes = le(&clean, 1024, 4);
        let mut values = vec![
            0,
            1,
            2,
            4,
            12,
            255,
            1024,
            4096,
            blocks,
            blocks - 1,
            inodes,
            inodes + 1,
            1 << 20,
            (1 << 20) + 1024,
            0x7fff_ffff,
            0x8000_0000,
            u32::MAX,
        ];
        values.extend(used.iter().step_by(used.len().div_ceil(16)));
        let seed = SEED + i as u64;
        let mut random = Random(seed);
        let mut mounted = 0;
        for round in 0..ROUNDS {
            let mut data = clean.clone();
            let mut damage = Vec::new();
            for _ in 0..1 + random.below(16) {
                let (at, width) = fields[random.below(fields.len())];
                let value = values[random.below(values.len())];
                data[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
                damage.push((at, width, value));
            }
            // Printed only when the test fails, also by a panic in the driver.
            println!("{name}, seed {seed:#x}, round {round}: {damage:?}");
            let disk = TestDisk::new(Arc::new(data), None);
            disk.fail_from.store(REQUESTS, Ordering::Relaxed);
            if let Ok(fs) = Ext2::mount(disk.clone())
                && let Ok(root) = fs.root()
            {
                mounted += 1;
                visit(&*root, 4, &mut HashSet::new());
            }
            assert!(
                disk.reads() < REQUESTS,
                "{name}, seed {seed:#x}, round {round}: {damage:?}"
            );
        }
        // Or the rounds would test little but the superblock.
        assert!(mounted > ROUNDS / 4, "{name}: only {mounted} mounted");
    }
}
