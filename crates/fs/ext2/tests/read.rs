//! Reads the images through the vfs only and compares every byte.

mod common;

use std::sync::Arc;

use blockdev::ram::RamDisk;
use common::*;
use ext2::{Ext2, MountError};
use vfs::{Error, FileSystem, Inode, Kind, Whence};

/// Reads `length` bytes at `offset` in calls of at most `step`, against `expected(position)`:
/// with a fresh reader for each call, and with one for all.
fn check(file: &Arc<dyn Inode>, offset: u64, length: usize, step: usize, expected: fn(u64) -> u8) {
    let mut reader = file.clone().reader();
    check_by(file, offset, length, step, expected, |at, buf| {
        read_at(file, at, buf)
    });
    check_by(file, offset, length, step, expected, |at, buf| {
        reader.read_at(at, buf)
    });
}

fn check_by(
    file: &Arc<dyn Inode>,
    offset: u64,
    length: usize,
    step: usize,
    expected: fn(u64) -> u8,
    mut read: impl FnMut(u64, &mut [u8]) -> Result<usize, Error>,
) {
    let size = file.metadata().size;
    let want = size.saturating_sub(offset).min(length as u64) as usize;
    let mut got = vec![0xAA; length];
    let mut done = 0;
    while done < length {
        let end = (done + step).min(length);
        let n = read(offset + done as u64, &mut got[done..end]).unwrap();
        if n == 0 {
            break;
        }
        done += n;
    }
    assert_eq!(done, want, "offset {offset}, length {length}, step {step}");
    for (i, &b) in got[..done].iter().enumerate() {
        let at = offset + i as u64;
        assert_eq!(b, expected(at), "byte {at}, offset {offset}, step {step}");
    }
    assert!(
        got[done..].iter().all(|&b| b == 0xAA),
        "wrote past the count"
    );
}

#[test]
fn every_byte_of_the_small_files() {
    for (name, _) in IMAGES {
        let fs = mount(name);
        let hello = find(&fs, "/hello.txt").unwrap();
        check(&hello, 0, 100, 100, |i| HELLO[i as usize]);
        check(&hello, 3, 5, 2, |i| HELLO[i as usize]);
        assert_eq!(hello.metadata().size, HELLO.len() as u64);
        assert_eq!(hello.metadata().kind, Kind::File);
        assert_eq!(hello.metadata().mode, 0o100644);
        assert_eq!(hello.metadata().links, 1);

        let empty = find(&fs, "/empty").unwrap();
        assert_eq!(empty.metadata().size, 0);
        assert_eq!(read_at(&empty, 0, &mut [0; 8]), Ok(0));

        let deep = find(&fs, "/nested/a/b/deep.txt").unwrap();
        check(&deep, 0, 16, 16, |i| b"deep\n"[i as usize]);
    }
}

#[test]
fn the_pattern_file_at_odd_offsets_and_sizes() {
    let expected: fn(u64) -> u8 = |i| pattern(i as usize);
    for (name, block) in IMAGES {
        let fs = mount(name);
        let file = find(&fs, "/pattern.bin").unwrap();
        assert_eq!(file.metadata().size, PATTERN_LEN as u64);
        for step in [1 << 20, 70_000, 4096, 1023, 513, 512, 7] {
            check(&file, 0, PATTERN_LEN + 10, step, expected);
        }
        let edges = [
            0,
            1,
            511,
            512,
            513,
            block - 1,
            block,
            block + 1,
            12 * block - 3,
            12 * block,
            PATTERN_LEN as u64 - 1,
            PATTERN_LEN as u64,
            PATTERN_LEN as u64 + 5000,
            u64::MAX,
        ];
        for offset in edges {
            for length in [0, 1, 3, 512, 1000, 1025, 5000, 66_000] {
                check(&file, offset, length, length.max(1), expected);
            }
        }
    }
}

#[test]
fn the_sparse_file_reads_holes_as_zeros() {
    for (name, block) in IMAGES {
        let fs = mount(name);
        let file = find(&fs, "/sparse.bin").unwrap();
        assert_eq!(file.metadata().size, SPARSE_LEN);
        // All of it, against chunks built from the four data ranges.
        let mut got = vec![0; 100_000];
        let mut want = vec![0; got.len()];
        let mut at = 0;
        while at < SPARSE_LEN {
            let n = read_full(&file, at, &mut got).unwrap();
            assert_eq!(n as u64, (SPARSE_LEN - at).min(got.len() as u64));
            want.fill(0);
            for start in SPARSE_AT {
                for p in start.max(at)..(start + 1024).min(at + n as u64) {
                    want[(p - at) as usize] = sparse(p);
                }
            }
            assert!(
                got[..n] == want[..n],
                "{name}: differs in the chunk at {at}"
            );
            at += n as u64;
        }
        // Across the data ranges and the first block of each indirect level.
        let pointers = block / 4;
        let mut edges = vec![
            12 * block,
            (12 + pointers) * block,
            (12 + pointers + pointers * pointers) * block,
        ];
        for start in SPARSE_AT {
            edges.extend([start, start + 1024]);
        }
        for edge in edges {
            for before in [0, 1, 513, 2000] {
                let offset = edge.saturating_sub(before);
                for length in [1, 1023, 4097] {
                    check(&file, offset, length, length, sparse);
                }
            }
        }
    }
}

#[test]
fn directories_list_completely_and_in_cookie_order() {
    for (name, _) in IMAGES {
        let fs = mount(name);
        let typed = name != "ext2-rev0.img";
        let names = |path: &str| {
            let dir = find(&fs, path).unwrap();
            let entries = list(&dir).unwrap();
            assert_eq!(entries[0].name, b".");
            assert_eq!(entries[1].name, b"..");
            assert_eq!(entries[0].inode, dir.metadata().inode);
            // Each cookie gives its entry again, and so does one inside the previous entry.
            let mut cookie = 0;
            for entry in &entries {
                assert_eq!(read_dir(&dir, cookie).unwrap().as_ref(), Some(entry));
                if cookie > 0 {
                    assert_eq!(read_dir(&dir, cookie - 1).unwrap().as_ref(), Some(entry));
                }
                cookie = entry.next;
            }
            assert_eq!(read_dir(&dir, cookie), Ok(None));
            assert_eq!(read_dir(&dir, u64::MAX), Ok(None));
            for entry in &entries {
                let inode = dir.lookup(&entry.name).unwrap();
                assert_eq!(inode.metadata().inode, entry.inode);
                assert_eq!(entry.kind, typed.then_some(inode.metadata().kind));
            }
            let mut names: Vec<String> = entries[2..]
                .iter()
                .map(|e| String::from_utf8(e.name.clone()).unwrap())
                .collect();
            names.sort();
            names
        };
        assert_eq!(
            names("/"),
            [
                "dir",
                "empty",
                "hello.txt",
                "link",
                "lost+found",
                "nested",
                "pattern.bin",
                "sparse.bin"
            ]
        );
        assert_eq!(names("/dir"), long_names());
        assert_eq!(names("/nested/a/b"), ["deep.txt"]);
        for long in long_names() {
            let file = find(&fs, &format!("/dir/{long}")).unwrap();
            assert_eq!(file.metadata().size, 0);
        }
    }
}

#[test]
fn walking_with_dots() {
    for (name, _) in IMAGES {
        let fs = mount(name);
        let id = |path| find(&fs, path).map(|i| i.metadata().inode);
        assert_eq!(id("/"), Ok(2));
        assert_eq!(id("/.."), Ok(2));
        assert_eq!(id("/nested/../hello.txt"), id("/hello.txt"));
        assert_eq!(id("/nested/a/b/../../a/./b"), id("/nested/a/b"));
        assert_eq!(id("/hello.txt/"), Err(Error::NotDirectory));
        assert_eq!(id("/hello.txt/x"), Err(Error::NotDirectory));
        assert_eq!(id("/missing"), Err(Error::NotFound));
        // `walk` never looks `..` up, but it is an ordinary entry.
        let a = find(&fs, "/nested/a").unwrap();
        assert_eq!(
            a.lookup(b"..").unwrap().metadata().inode,
            id("/nested").unwrap()
        );
        assert_eq!(a.lookup(b".").unwrap().metadata(), a.metadata());
    }
}

#[test]
fn symlinks_and_wrong_kinds_are_refused() {
    for (name, _) in IMAGES {
        let fs = mount(name);
        assert_eq!(find(&fs, "/link").err(), Some(Error::Unsupported));
        let link = root(&fs).lookup(b"link").unwrap();
        assert_eq!(link.metadata().kind, Kind::Symlink);
        assert_eq!(read_at(&link, 0, &mut [0; 8]), Err(Error::Unsupported));
        assert_eq!(read_dir(&link, 0), Err(Error::NotDirectory));
        assert_eq!(open_file(link).err(), Some(Error::Unsupported));
        let dir = find(&fs, "/dir").unwrap();
        assert_eq!(read_at(&dir, 0, &mut [0; 8]), Err(Error::IsDirectory));
        let hello = find(&fs, "/hello.txt").unwrap();
        assert_eq!(hello.lookup(b"x").err(), Some(Error::NotDirectory));
        assert_eq!(read_dir(&hello, 0), Err(Error::NotDirectory));
        assert_eq!(dir.lookup(b"").err(), Some(Error::NotFound));
    }
}

#[test]
fn an_open_file_reads_through() {
    let fs = mount("ext2-1k.img");
    let mut file = open_file(find(&fs, "/pattern.bin").unwrap()).unwrap();
    assert_eq!(file.seek(Whence::End, -4), Ok(PATTERN_LEN as u64 - 4));
    let mut buf = [0; 16];
    assert_eq!(file.read(&mut buf), Ok(4));
    assert_eq!(buf[3], pattern(PATTERN_LEN - 1));
    assert_eq!(file.read(&mut buf), Ok(0));
}

#[test]
fn a_sequential_read_joins_blocks_and_keeps_pointer_blocks() {
    let disk = TestDisk::new(Arc::new(image("ext2-1k.img")), None);
    let fs = Ext2::mount(disk.clone(), || true).unwrap();
    let file = find(&fs, "/pattern.bin").unwrap();
    let before = disk.reads();
    let mut buf = vec![0; PATTERN_LEN];
    assert_eq!(read_at(&file, 0, &mut buf), Ok(PATTERN_LEN));
    // 98 blocks: two runs split by the indirect block, its own read, the partial last block,
    // and the request cap.
    let reads = disk.reads() - before;
    assert!(reads <= 6, "{reads} requests");
}

#[test]
fn readers_share_one_mount() {
    let fs = mount("ext2-2k.img");
    let file = find(&fs, "/pattern.bin").unwrap();
    std::thread::scope(|scope| {
        for t in 0..4 {
            let file = &file;
            scope.spawn(move || check(file, t * 1000, 50_000, 333, |i| pattern(i as usize)));
        }
    });
}

#[test]
fn ext4_is_refused_by_its_features() {
    let error = mount_bytes(image("ext4.img")).err().unwrap();
    // extents 0x40, 64bit 0x80, flex_bg 0x200, metadata_csum_seed 0x2000.
    assert_eq!(error, MountError::Incompatible(0x22C0));
    assert_eq!(
        error.to_string(),
        "unsupported incompatible features 0x22c0"
    );
}

#[test]
fn an_empty_or_tiny_disk_is_not_ext2() {
    for sectors in [0, 1, 3, 4, 100] {
        let error = mount_bytes(vec![0; sectors * 512]).err();
        assert_eq!(error, Some(MountError::NotExt2), "{sectors}");
    }
}

#[test]
fn a_failing_disk_is_an_io_error() {
    let data = Arc::new(image("ext2-1k.img"));
    let disk = TestDisk::new(data.clone(), None);
    disk.fail_from
        .store(0, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(
        Ext2::mount(disk, || true).err(),
        Some(MountError::Io(blockdev::Error::TimedOut))
    );
    let disk = TestDisk::new(data, None);
    let fs = Ext2::mount(disk.clone(), || true).unwrap();
    let file = find(&fs, "/pattern.bin").unwrap();
    disk.fail_from
        .store(disk.reads(), std::sync::atomic::Ordering::Relaxed);
    assert_eq!(read_at(&file, 0, &mut [0; 8]), Err(Error::Io));
    assert_eq!(fs.root().err(), Some(Error::Io));
}

#[test]
fn files_beyond_the_first_block_group() {
    let data = image("ext2-1k-groups.img");
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let (first, per_group, inodes_per_group) = (word(1024 + 20), word(1024 + 32), word(1024 + 40));
    let inode_size = u16::from_le_bytes([data[1024 + 88], data[1024 + 89]]);
    assert_eq!(inode_size, 128);
    assert!((word(1024 + 4) - first).div_ceil(per_group) > 1);
    let fs = mount("ext2-1k-groups.img");
    for path in ["/hello.txt", "/pattern.bin", "/nested/a/b/deep.txt"] {
        let number = find(&fs, path).unwrap().metadata().inode as u32;
        let group = (number - 1) / inodes_per_group;
        assert!(group > 0, "{path}: inode {number} is in the first group");
        // The descriptor table is in the block after the superblock's.
        let table = word(2 * 1024 + group as usize * 32 + 8);
        let index = (number - 1) % inodes_per_group;
        let block = word(table as usize * 1024 + index as usize * 128 + 40);
        assert!(
            (block - first) / per_group > 0,
            "{path}: block {block} is in the first group"
        );
    }
    // Their content is compared by the tests above, which run on this image too.
}

fn pattern_file(disk: &Arc<TestDisk>) -> Arc<dyn Inode> {
    find(&Ext2::mount(disk.clone(), || true).unwrap(), "/pattern.bin").unwrap()
}

#[test]
fn an_error_after_some_bytes_returns_those_bytes() {
    use std::sync::atomic::Ordering::Relaxed;
    let data = Arc::new(image("ext2-1k.img"));
    // At offset 0 the requests are: the indirect block (looking ahead), the 12 direct
    // blocks, the blocks after the indirect one.
    for (offset, fails_from, got) in [(0, 2, 12 * 1024), (1, 2, 1023)] {
        let disk = TestDisk::new(data.clone(), None);
        let file = pattern_file(&disk);
        disk.fail_from.store(disk.reads() + fails_from, Relaxed);
        let mut buf = vec![0; 20_000];
        let n = read_at(&file, offset, &mut buf).unwrap();
        assert_eq!(n, got, "offset {offset}");
        assert!((0..n).all(|i| buf[i] == pattern(offset as usize + i)));
        assert_eq!(read_at(&file, offset + n as u64, &mut buf), Err(Error::Io));
    }
}

#[test]
fn a_failed_look_ahead_loses_nothing() {
    use std::sync::atomic::Ordering::Relaxed;
    let disk = TestDisk::new(Arc::new(image("ext2-1k.img")), None);
    let file = pattern_file(&disk);
    // Only the look ahead into the indirect block fails; the next step reads it again.
    disk.fail_only.store(disk.reads(), Relaxed);
    let mut buf = vec![0; 20_000];
    assert_eq!(read_at(&file, 0, &mut buf), Ok(20_000));
    assert!((0..buf.len()).all(|i| buf[i] == pattern(i)));
}

#[test]
fn a_path_walk_reads_each_group_descriptor_once() {
    let disk = TestDisk::new(Arc::new(image("ext2-1k-groups.img")), None);
    let (fs, requests) = disk.count(|| Ext2::mount(disk.clone(), || true).unwrap());
    assert_eq!(requests, 1);
    let path = "/nested/a/b/deep.txt";
    // The root and four names: an inode each, and a directory block for each name. The first
    // time also the descriptors of the two groups they are in.
    for want in [9 + 2, 9] {
        let (found, requests) = disk.count(|| find(&fs, path).map(|_| ()));
        assert_eq!((found, requests), (Ok(()), want));
    }
}

#[test]
fn a_bad_group_descriptor_is_not_remembered() {
    use std::sync::atomic::Ordering::Relaxed;
    // The high byte of the first group's inode table, in the block after the superblock's.
    let damage = Some((2 * 1024 + 8 + 3, 0xFF));
    let disk = TestDisk::new(Arc::new(image("ext2-1k.img")), damage);
    let fs = Ext2::mount(disk.clone(), || true).unwrap();
    let root = || disk.count(|| fs.root().map(|_| ()));
    for _ in 0..2 {
        assert_eq!(root(), (Err(Error::Corrupt), 1));
    }
    disk.change(None);
    disk.fail_only.store(disk.reads(), Relaxed);
    assert_eq!(root(), (Err(Error::Io), 1));
    // Now it is read, and then known.
    assert_eq!(root(), (Ok(()), 2));
    assert_eq!(root(), (Ok(()), 1));
}

#[test]
fn a_kept_reader_has_no_data_once_the_disk_fails() {
    use std::sync::atomic::Ordering::Relaxed;
    for path in ["/hello.txt", "/pattern.bin"] {
        let disk = TestDisk::new(Arc::new(image("ext2-1k.img")), None);
        let fs = Ext2::mount(disk.clone(), || true).unwrap();
        let mut file = open_file(find(&fs, path).unwrap()).unwrap();
        // Of the longer file, this leaves the reader its indirect block.
        assert!(file.read(&mut [0; 20_000]).unwrap() > 0);
        file.seek(Whence::Start, 0).unwrap();
        for _ in 0..2 {
            assert!(file.peek(&mut [0; 64]).unwrap() > 0);
        }
        disk.fail_from.store(disk.reads(), Relaxed);
        for _ in 0..2 {
            assert_eq!(file.peek(&mut [0; 64]), Err(Error::Io), "{path}");
        }
    }
    let disk = TestDisk::new(Arc::new(image("ext2-1k.img")), None);
    let fs = Ext2::mount(disk.clone(), || true).unwrap();
    let mut dir = find(&fs, "/nested").unwrap().reader();
    for _ in 0..2 {
        let (found, result) = entries(&mut *dir, 0, usize::MAX);
        assert_eq!((found.len(), result), (3, Ok(())));
    }
    disk.fail_from.store(disk.reads(), Relaxed);
    for _ in 0..2 {
        assert_eq!(
            entries(&mut *dir, 0, usize::MAX),
            (Vec::new(), Err(Error::Io))
        );
    }
}

thread_local! {
    /// How often [`limited`] still says yes on this thread.
    static ALLOWED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn limited() -> bool {
    ALLOWED.with(|left| left.get().checked_sub(1).map(|n| left.set(n)).is_some())
}

/// The bytes of /pattern.bin after the first, read from an offset inside a block.
fn pattern_tail(fs: &Ext2) -> Result<Vec<u8>, Error> {
    let file = fs.root()?.lookup(b"pattern.bin")?;
    let mut bytes = vec![0; PATTERN_LEN - 1];
    let mut reader = file.reader();
    let mut done = 0;
    while done < bytes.len() {
        done += reader.read_at(1 + done as u64, &mut bytes[done..])?;
    }
    Ok(bytes)
}

#[test]
fn a_refused_buffer_or_object_is_no_memory_and_changes_nothing() {
    let disk = Arc::new(RamDisk::from_bytes(image("ext2-1k.img")));
    ALLOWED.set(0);
    assert_eq!(
        Ext2::mount(disk.clone(), limited).err(),
        Some(MountError::NoMemory)
    );
    ALLOWED.set(1);
    let fs = Ext2::mount(disk, limited).unwrap();
    // Each place that asks is in turn the first refused, until none is.
    let mut places = 0;
    loop {
        ALLOWED.set(places);
        match pattern_tail(&fs) {
            Ok(_) => break,
            Err(e) => assert_eq!(e, Error::NoMemory, "after {places}"),
        }
        ALLOWED.set(u32::MAX);
        let bytes = pattern_tail(&fs).unwrap();
        assert!((0..bytes.len()).all(|i| bytes[i] == pattern(1 + i)));
        places += 1;
    }
    // The root, the file, pointer blocks and data blocks.
    assert!(places >= 4, "{places}");
}
