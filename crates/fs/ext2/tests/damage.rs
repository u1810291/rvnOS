//! One test for each check of the on-disk format: a copy of an image with bytes changed must
//! be refused with a typed error.

mod common;

use std::sync::Arc;

use common::*;
use ext2::{Ext2, MountError};
use vfs::{Error, Inode};

const BLOCK: usize = 1024;

/// A writable copy of the 1 KiB image, and where its structures are.
struct Image {
    data: Vec<u8>,
    clean: Arc<Ext2>,
}

impl Image {
    fn new() -> Self {
        Self::of("ext2-1k.img")
    }

    /// An image with 1 KiB blocks.
    fn of(name: &str) -> Self {
        Self {
            data: image(name),
            clean: mount(name),
        }
    }

    fn get32(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.data[at..at + 4].try_into().unwrap())
    }

    fn put16(&mut self, at: usize, value: u16) {
        self.data[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put32(&mut self, at: usize, value: u32) {
        self.data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// Changes a superblock field.
    fn superblock(mut self, offset: usize, value: u32) -> Vec<u8> {
        self.put32(1024 + offset, value);
        self.data
    }

    /// Where the inode of `path` is.
    fn inode(&self, path: &str) -> usize {
        let number = find(&self.clean, path).unwrap().metadata().inode as usize;
        self.inode_number(number)
    }

    fn inode_number(&self, number: usize) -> usize {
        let table = self.get32(2 * BLOCK + 8) as usize;
        // Revision 0 has no field for the size: it is 128.
        let size = if self.get32(1024 + 76) == 0 {
            128
        } else {
            usize::from(u16::from_le_bytes([self.data[1112], self.data[1113]]))
        };
        table * BLOCK + (number - 1) * size
    }

    /// Block pointer `i` of the inode of `path`.
    fn pointer(&self, path: &str, i: usize) -> usize {
        self.inode(path) + 40 + 4 * i
    }

    /// Where the entry `name` of the directory `path` is.
    fn entry(&self, path: &str, name: &str) -> usize {
        let block = self.get32(self.pointer(path, 0)) as usize * BLOCK;
        let mut at = block;
        while at < block + BLOCK {
            let length = usize::from(u16::from_le_bytes([self.data[at + 4], self.data[at + 5]]));
            let name_length = usize::from(self.data[at + 6]);
            if &self.data[at + 8..at + 8 + name_length] == name.as_bytes() {
                return at;
            }
            at += length;
        }
        panic!("no entry {name}");
    }
}

fn geometry(data: Vec<u8>, why: &str) {
    match mount_bytes(data).err() {
        Some(MountError::BadGeometry(got)) => assert_eq!(got, why),
        other => panic!("expected {why}, got {other:?}"),
    }
}

fn open(data: Vec<u8>, path: &str) -> Result<Arc<dyn Inode>, Error> {
    find(&mount_bytes(data).unwrap(), path)
}

fn corrupt(data: Vec<u8>, path: &str) {
    assert_eq!(open(data, path).err(), Some(Error::Corrupt), "{path}");
}

/// The error of reading `path` at `offset`.
fn read(data: Vec<u8>, path: &str, offset: u64) -> Result<usize, Error> {
    read_at(&open(data, path)?, offset, &mut [0; 16])
}

fn listing(data: Vec<u8>, path: &str) -> Result<usize, Error> {
    Ok(list(&open(data, path)?)?.len())
}

#[test]
fn bad_magic() {
    let mut image = Image::new();
    image.put16(1024 + 56, 0xEF54);
    assert_eq!(mount_bytes(image.data).err(), Some(MountError::NotExt2));
}

#[test]
fn unknown_revision() {
    geometry(Image::new().superblock(76, 2), "unknown revision");
}

#[test]
fn incompatible_features_are_named() {
    let data = Image::new().superblock(96, 0x2 | 0x1 | 0x10);
    let error = mount_bytes(data).err().unwrap();
    assert_eq!(error, MountError::Incompatible(0x11));
    assert_eq!(
        error.to_string(),
        "unsupported incompatible features 0x11 compression meta_bg"
    );
}

#[test]
fn block_size_too_large() {
    geometry(
        Image::new().superblock(24, 3),
        "block size is not 1, 2 or 4 KiB",
    );
    geometry(
        Image::new().superblock(24, u32::MAX),
        "block size is not 1, 2 or 4 KiB",
    );
}

#[test]
fn first_data_block_wrong() {
    let why = "first data block does not match the block size";
    geometry(Image::new().superblock(20, 0), why);
    geometry(Image::new().superblock(20, 2), why);
}

#[test]
fn blocks_per_group_out_of_range() {
    geometry(Image::new().superblock(32, 0), "blocks per group");
    geometry(Image::new().superblock(32, 8193), "blocks per group");
}

#[test]
fn inodes_per_group_out_of_range() {
    geometry(Image::new().superblock(40, 0), "inodes per group");
    geometry(Image::new().superblock(40, 8193), "inodes per group");
}

#[test]
fn bad_inode_size() {
    for size in [0, 64, 192, 2048] {
        let mut image = Image::new();
        image.put16(1024 + 88, size);
        geometry(image.data, "inode size");
    }
}

#[test]
fn no_data_blocks() {
    geometry(Image::new().superblock(4, 1), "no data blocks");
}

#[test]
fn more_blocks_than_the_disk_holds() {
    let why = "filesystem is larger than the disk";
    geometry(Image::new().superblock(4, 193), why);
    geometry(Image::new().superblock(4, u32::MAX), why);
}

#[test]
fn descriptor_table_outside_the_filesystem() {
    geometry(
        Image::new().superblock(4, 2),
        "group descriptor table outside the filesystem",
    );
}

#[test]
fn more_inodes_than_the_groups_hold() {
    geometry(
        Image::new().superblock(0, 129),
        "more inodes than the groups hold",
    );
}

#[test]
fn inode_table_outside_the_filesystem() {
    // Block 0, past the end, and starting inside but running past the end.
    for table in [0, 192, u32::MAX, 180] {
        let mut image = Image::new();
        image.put32(2 * BLOCK + 8, table);
        corrupt(image.data, "/");
    }
}

#[test]
fn inode_number_past_the_total() {
    for number in [129, u32::MAX] {
        let mut image = Image::new();
        let at = image.entry("/", "hello.txt");
        image.put32(at, number);
        corrupt(image.data, "/hello.txt");
    }
}

#[test]
fn root_number_past_the_total() {
    corrupt(Image::new().superblock(0, 1), "/");
}

#[test]
fn inode_with_no_mode() {
    let mut image = Image::new();
    let at = image.inode("/hello.txt");
    image.put16(at, 0);
    corrupt(image.data, "/hello.txt");
}

#[test]
fn inode_with_no_links() {
    let mut image = Image::new();
    let at = image.inode("/hello.txt");
    image.put16(at + 26, 0);
    corrupt(image.data, "/hello.txt");
}

#[test]
fn inode_of_no_known_type() {
    let mut image = Image::new();
    let at = image.inode("/hello.txt");
    image.put16(at, 0x3000 | 0o644);
    corrupt(image.data, "/hello.txt");
}

#[test]
fn root_that_is_not_a_directory() {
    let mut image = Image::new();
    let at = image.inode_number(2);
    image.put16(at, 0x8000 | 0o644);
    corrupt(image.data, "/");
}

#[test]
fn direct_pointer_past_the_end() {
    for block in [192, u32::MAX] {
        let mut image = Image::new();
        let at = image.pointer("/hello.txt", 0);
        image.put32(at, block);
        assert_eq!(read(image.data, "/hello.txt", 0), Err(Error::Corrupt));
    }
}

#[test]
fn a_zero_pointer_is_a_hole() {
    for (i, offset) in [(0, 0), (12, 12 * 1024)] {
        let mut image = Image::new();
        let at = image.pointer("/pattern.bin", i);
        image.put32(at, 0);
        let file = open(image.data, "/pattern.bin").unwrap();
        let mut buf = [0xAA; 2000];
        assert_eq!(read_at(&file, offset, &mut buf), Ok(2000));
        let hole = if i == 0 { 1024 } else { 2000 };
        assert!(buf[..hole].iter().all(|&b| b == 0));
    }
}

#[test]
fn indirect_pointer_past_the_end() {
    // The first block of each level of sparse.bin, or one that would use it.
    for (slot, offset) in [(12, 20 << 10), (13, 400 << 10), (14, 70 << 20)] {
        let mut image = Image::new();
        let at = image.pointer("/sparse.bin", slot);
        image.put32(at, 192);
        assert_eq!(read(image.data, "/sparse.bin", offset), Err(Error::Corrupt));
    }
}

#[test]
fn pointer_in_an_indirect_block_past_the_end() {
    let mut image = Image::new();
    let block = image.get32(image.pointer("/pattern.bin", 12)) as usize;
    image.put32(block * BLOCK, 192);
    assert_eq!(
        read(image.data, "/pattern.bin", 12 * 1024),
        Err(Error::Corrupt)
    );
}

#[test]
fn file_larger_than_the_pointers_reach() {
    let mut image = Image::new();
    let at = image.inode("/hello.txt");
    // i_dir_acl: the high half of the size.
    image.put32(at + 108, 5);
    corrupt(image.data, "/hello.txt");
}

#[test]
fn the_high_half_of_a_size_is_used() {
    let mut image = Image::new();
    let at = image.inode("/hello.txt");
    image.put32(at + 108, 1);
    let file = open(image.data, "/hello.txt").unwrap();
    assert_eq!(file.metadata().size, (1 << 32) + HELLO.len() as u64);
    assert_eq!(read_at(&file, 1 << 32, &mut [0; 64]), Ok(HELLO.len()));
}

#[test]
fn directory_size_not_whole_blocks() {
    let mut image = Image::new();
    let at = image.inode("/nested");
    image.put32(at + 4, 1000);
    corrupt(image.data, "/nested");
}

#[test]
fn directory_larger_than_the_filesystem() {
    let mut image = Image::new();
    let at = image.inode("/nested");
    image.put32(at + 4, 193 * 1024);
    corrupt(image.data, "/nested");
}

#[test]
fn hole_in_a_directory() {
    let mut image = Image::new();
    let at = image.pointer("/nested", 0);
    image.put32(at, 0);
    assert_eq!(listing(image.data, "/nested"), Err(Error::Corrupt));
}

/// The listing of `/nested` with the record length, or the name, of its entry `a` changed.
fn with_entry(change: impl FnOnce(&mut Image, usize)) -> Result<usize, Error> {
    let mut image = Image::new();
    let at = image.entry("/nested", "a");
    change(&mut image, at);
    listing(image.data, "/nested")
}

#[test]
fn record_length_zero() {
    assert_eq!(with_entry(|i, at| i.put16(at + 4, 0)), Err(Error::Corrupt));
}

#[test]
fn record_length_not_a_multiple_of_four() {
    assert_eq!(with_entry(|i, at| i.put16(at + 4, 14)), Err(Error::Corrupt));
}

#[test]
fn record_shorter_than_its_name() {
    assert_eq!(
        with_entry(|i, at| i.data[at + 6] = 200),
        Err(Error::Corrupt)
    );
    assert_eq!(with_entry(|i, at| i.put16(at + 4, 4)), Err(Error::Corrupt));
}

#[test]
fn record_past_the_end_of_the_block() {
    assert_eq!(
        with_entry(|i, at| i.put16(at + 4, 1024)),
        Err(Error::Corrupt)
    );
}

#[test]
fn name_of_no_length() {
    assert_eq!(with_entry(|i, at| i.data[at + 6] = 0), Err(Error::Corrupt));
}

#[test]
fn name_with_a_slash_or_a_nul() {
    for byte in [b'/', 0] {
        assert_eq!(
            with_entry(|i, at| i.data[at + 8] = byte),
            Err(Error::Corrupt)
        );
    }
}

#[test]
fn name_longer_than_255_without_file_types() {
    // Only there is the name length 16 bits. `a` ends its block, so the record holds it.
    let mut image = Image {
        data: image("ext2-rev0.img"),
        clean: mount("ext2-rev0.img"),
    };
    let at = image.entry("/nested", "a");
    image.put16(at + 6, 256);
    image.data[at + 8..at + 8 + 256].fill(b'a');
    assert_eq!(listing(image.data, "/nested"), Err(Error::Corrupt));
}

#[test]
fn a_damaged_pointer_in_the_middle_ends_a_read_there() {
    // The first and a later entry of the indirect block, which maps the file from block 12.
    for entry in [0, 5] {
        let mut image = Image::new();
        let block = image.get32(image.pointer("/pattern.bin", 12)) as usize;
        image.put32(block * BLOCK + 4 * entry, 192);
        let file = open(image.data, "/pattern.bin").unwrap();
        let good = (12 + entry) * BLOCK;
        let mut buf = vec![0; 30_000];
        assert_eq!(read_at(&file, 0, &mut buf), Ok(good), "entry {entry}");
        assert!((0..good).all(|i| buf[i] == pattern(i)));
        assert_eq!(read_at(&file, good as u64, &mut buf), Err(Error::Corrupt));
    }
}

#[test]
fn a_directory_that_names_itself_stops_at_the_lookup_limit() {
    let mut image = Image::new();
    let nested = find(&image.clean, "/nested").unwrap().metadata().inode;
    let at = image.entry("/nested", "a");
    image.put32(at, nested as u32);
    let fs = mount_bytes(image.data).unwrap();
    let walk = |path: String| find(&fs, &path).map(|i| i.metadata().inode);
    // `nested` and 127 times `a`: 128 components.
    let deep = format!("/nested{}", "/a".repeat(127));
    assert_eq!(walk(deep.clone()), Ok(nested));
    assert_eq!(walk(format!("{deep}/a")), Err(Error::NameTooLong));
    assert_eq!(walk(format!("{deep}/..")), Ok(nested));
    assert_eq!(
        walk(format!("/nested{}", "/a".repeat(2044))),
        Err(Error::NameTooLong)
    );
}

#[test]
fn owners_have_thirty_two_bits() {
    for name in ["ext2-1k.img", "ext2-rev0.img"] {
        for (user, group) in [
            (0, 65535),
            (65535, 65536),
            (65536, 0xFFFF_FFFE),
            (0xFFFF_FFFE, 0),
            (0xFFFF_FFFF, 0x1234_5678),
        ] {
            let mut image = Image::of(name);
            let at = image.inode("/hello.txt");
            image.put16(at + 2, user as u16);
            image.put16(at + 120, (user >> 16) as u16);
            image.put16(at + 24, group as u16);
            image.put16(at + 122, (group >> 16) as u16);
            let meta = open(image.data, "/hello.txt").unwrap().metadata();
            assert_eq!((meta.user, meta.group), (user, group), "{name}");
        }
    }
}

#[test]
fn another_creator_than_linux_is_refused() {
    for name in ["ext2-1k.img", "ext2-rev0.img"] {
        for os in [1, 2, 3, 4, u32::MAX] {
            let data = Image::of(name).superblock(72, os);
            let error = mount_bytes(data).err();
            assert_eq!(error, Some(MountError::Creator(os)), "{name}");
        }
    }
    assert_eq!(
        MountError::Creator(3).to_string(),
        "made for another system than Linux: creator OS 3"
    );
}
