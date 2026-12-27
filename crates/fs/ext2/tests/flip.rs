//! Changes the metadata of the 1 KiB image one byte at a time. Whatever the damage, mounting
//! and reading must answer: no panic, and no more disk requests than a fixed bound, so that a
//! walk that does not end fails here and not by time.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use common::*;
use ext2::Ext2;
use vfs::{FileSystem, Inode, Kind};

const BLOCK: usize = 1024;
/// Far above what the whole image takes (under 1000).
const REQUESTS: u32 = 10_000;
/// Every byte of the structures that steer the whole filesystem is changed; of the rest of
/// the metadata every `STRIDE`th, to keep the test short.
const STRIDE: usize = 61;

/// Lists the directories to a fixed depth and reads a few ranges of each file.
fn visit(dir: &dyn Inode, depth: u32) {
    let mut cookie = 0;
    let mut buf = [0; 1500];
    while let Ok(Some(entry)) = dir.read_dir(cookie) {
        cookie = entry.next;
        if entry.name == b"." || entry.name == b".." {
            continue;
        }
        let Ok(inode) = dir.lookup(&entry.name) else {
            continue;
        };
        match inode.metadata().kind {
            Kind::Directory if depth > 0 => visit(&*inode, depth - 1),
            Kind::File => {
                let size = inode.metadata().size;
                for at in [0, 11_800, 274_000, 70 << 20, size.saturating_sub(100)] {
                    if at < size {
                        let _ = inode.read_at(at, &mut buf);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The disk requests of one mount and visit.
fn run(data: &Arc<Vec<u8>>, changed: Option<(usize, u8)>) -> u32 {
    let disk = TestDisk::new(data.clone(), changed);
    // Cuts an endless loop short; the assertion below then fails.
    disk.fail_from.store(REQUESTS, Ordering::Relaxed);
    if let Ok(fs) = Ext2::mount(disk.clone())
        && let Ok(root) = fs.root()
    {
        visit(&*root, 4);
    }
    disk.reads()
}

fn le32(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

/// The offsets to change.
fn metadata(data: &[u8]) -> Vec<usize> {
    // Superblock fields up to the feature words, and the one group descriptor.
    let mut dense: Vec<usize> = (1024..1024 + 104)
        .chain(2 * BLOCK..2 * BLOCK + 32)
        .collect();
    let mut sparse: Vec<usize> = (1024 + 104..2048).collect();
    let table = le32(data, 2 * BLOCK + 8) as usize * BLOCK;
    let inode_size = 256;
    for number in 1..=128 {
        let at = table + (number - 1) * inode_size;
        let mode = u16::from_le_bytes([data[at], data[at + 1]]);
        if mode == 0 {
            continue;
        }
        sparse.extend(at..at + 128);
        let kind = mode & 0xF000;
        let size = le32(data, at + 4) as usize;
        // The root, and one file of each shape, have every used field changed.
        if number == 2 || (kind == 0x8000 && size > 12 * BLOCK) {
            dense.extend((at..at + 8).chain(at + 26..at + 28));
            dense.extend((at + 40..at + 100).chain(at + 108..at + 112));
        }
        let pointer = |i: usize| le32(data, at + 40 + 4 * i) as usize;
        if kind == 0x4000 {
            for i in 0..size / BLOCK {
                assert!(i < 12, "directories here need direct blocks only");
                let block = pointer(i) * BLOCK;
                if number == 2 {
                    // Root: the headers and names at the start of the block.
                    dense.extend(block..block + 200);
                }
                sparse.extend(block..block + BLOCK);
            }
        }
        if kind == 0x8000 {
            // The indirect blocks, down to the last level.
            let mut blocks: Vec<(usize, u32)> = (1..=3)
                .map(|depth| (pointer(11 + depth as usize), depth))
                .filter(|&(block, _)| block != 0)
                .collect();
            while let Some((block, depth)) = blocks.pop() {
                for i in 0..BLOCK / 4 {
                    let child = le32(data, block * BLOCK + 4 * i) as usize;
                    if child != 0 {
                        dense.extend(block * BLOCK + 4 * i..block * BLOCK + 4 * i + 2);
                        if depth > 1 {
                            blocks.push((child, depth - 1));
                        }
                    }
                }
                sparse.extend(block * BLOCK..(block + 1) * BLOCK);
            }
        }
    }
    dense.extend(sparse.into_iter().step_by(STRIDE));
    dense.sort_unstable();
    dense.dedup();
    dense
}

#[test]
fn every_changed_byte_gets_an_answer() {
    let data = Arc::new(image("ext2-1k.img"));
    let clean = run(&data, None);
    assert!(clean < REQUESTS / 4, "{clean} requests undamaged");
    let offsets = metadata(&data);
    let mut most = 0;
    for &at in &offsets {
        for mask in [0xFF, 0x01] {
            let reads = run(&data, Some((at, data[at] ^ mask)));
            assert!(reads < REQUESTS, "byte {at} ^ {mask:#x}: {reads} requests");
            most = most.max(reads);
        }
    }
    println!("{} offsets, clean {clean}, most {most}", offsets.len());
}
