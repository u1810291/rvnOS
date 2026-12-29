//! The filesystem modes. What is on the disk: tools/make-ext2-images.sh.

use ulib::mem::{Mapping, Mover};
use ulib::{println, sys, thread};

const PATTERN_LEN: usize = 100_000;
const SPARSE_LAST: u64 = 70 << 20;
/// Addresses the kernel must refuse to copy to or from: nothing mapped, and kernel memory.
const UNMAPPED: u64 = ulib::fb::BASE;
const KERNEL: u64 = 0xffff_0000_0040_0000;

/// Exits with a code of its own when a check fails, so the kernel's row shows which.
macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            println!("fs check {} failed: got {got:?}, want {want:?}", $code);
            return $code;
        }
    }};
}

fn pattern(i: usize) -> u8 {
    ((i * 7 + i / 251) % 256) as u8
}

fn fnv1a(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn pattern_checksum() -> u64 {
    (0..PATTERN_LEN).fold(FNV_OFFSET, |h, i| fnv1a(h, &[pattern(i)]))
}

/// Reads `fd` to its end in pieces of odd sizes: the length and the checksum.
fn drain(fd: u64) -> Result<(usize, u64), i64> {
    const SIZES: [usize; 8] = [1, 7, 511, 513, 1023, 4095, 4097, 9001];
    let mut buf = [0u8; 9001];
    let (mut total, mut hash) = (0, FNV_OFFSET);
    for &size in SIZES.iter().cycle() {
        let n = sys::read(fd, &mut buf[..size]);
        if n < 0 {
            return Err(n);
        }
        if n == 0 {
            break;
        }
        total += n as usize;
        hash = fnv1a(hash, &buf[..n as usize]);
    }
    Ok((total, hash))
}

fn is_pattern(bytes: &[u8], from: usize) -> bool {
    bytes
        .iter()
        .enumerate()
        .all(|(i, &b)| b == pattern(from + i))
}

pub fn read() -> i64 {
    let fd = sys::open("/pattern.bin");
    expect!(1, fd, 3);
    let fd = fd as u64;
    expect!(2, drain(fd), Ok((PATTERN_LEN, pattern_checksum())));
    let mut buf = [0u8; 1024];
    expect!(3, sys::read(fd, &mut buf), 0);
    let Ok(stat) = sys::fstat(fd) else {
        return 4;
    };
    expect!(5, stat.size, PATTERN_LEN as u64);
    expect!(6, stat.mode & 0xf000, 0x8000);
    expect!(7, stat.links, 1);
    expect!(8, stat.inode != 0, true);
    expect!(9, sys::lseek(fd, 0, sys::SEEK_END), PATTERN_LEN as i64);
    expect!(
        10,
        sys::lseek(fd, -10, sys::SEEK_END),
        PATTERN_LEN as i64 - 10
    );
    expect!(11, sys::read(fd, &mut buf), 10);
    expect!(12, is_pattern(&buf[..10], PATTERN_LEN - 10), true);
    expect!(13, sys::lseek(fd, 12_345, sys::SEEK_SET), 12_345);
    expect!(14, sys::lseek(fd, 5, sys::SEEK_CUR), 12_350);
    // A length far beyond the file is capped, not refused.
    expect!(
        15,
        sys::lseek(fd, -100, sys::SEEK_END),
        PATTERN_LEN as i64 - 100
    );
    expect!(
        16,
        sys::read_raw(fd, buf.as_mut_ptr() as u64, u64::MAX),
        100
    );
    expect!(17, sys::close(fd), 0);

    let fd = sys::open("/sparse.bin");
    expect!(20, fd, 3);
    let fd = fd as u64;
    let size = sys::fstat(fd).map(|s| s.size);
    expect!(21, size, Ok(SPARSE_LAST + 1024));
    expect!(
        22,
        sys::lseek(fd, SPARSE_LAST as i64, sys::SEEK_SET),
        SPARSE_LAST as i64
    );
    expect!(23, sys::read(fd, &mut buf), 1024);
    // The fourth piece of data: behind the triple indirect block.
    let right = buf
        .iter()
        .enumerate()
        .all(|(j, &b)| b == (160 + j % 37) as u8);
    expect!(24, right, true);
    expect!(25, sys::read(fd, &mut buf), 0);
    expect!(26, sys::lseek(fd, 1 << 20, sys::SEEK_SET), 1 << 20);
    expect!(27, sys::read(fd, &mut buf), 1024);
    expect!(28, buf.iter().all(|&b| b == 0), true);
    expect!(29, sys::close(fd), 0);

    list_long_names()
}

/// /dir holds 80 files with long names, plus `.` and `..`.
fn list_long_names() -> i64 {
    let fd = sys::open("/dir");
    expect!(40, fd, 3);
    let fd = fd as u64;
    // Room for a few records at a time, and for the longest (280 bytes).
    let mut buf = [0u8; 600];
    let mut seen = 0u128;
    let (mut dots, mut entries, mut last) = (0, 0, 0);
    loop {
        let Ok(records) = sys::getdents(fd, &mut buf) else {
            return 41;
        };
        let mut any = false;
        for entry in records {
            any = true;
            entries += 1;
            expect!(42, entry.next > last, true);
            last = entry.next;
            expect!(43, entry.inode != 0, true);
            if entry.name == b"." || entry.name == b".." {
                expect!(44, entry.kind, sys::DT_DIR);
                dots += 1;
                continue;
            }
            expect!(45, entry.kind, sys::DT_REG);
            let number = entry
                .name
                .strip_prefix(b"entry-")
                .and_then(|n| n.get(..2))
                .and_then(|n| core::str::from_utf8(n).ok())
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|&n| n < 80);
            let Some(number) = number else {
                return 46;
            };
            expect!(47, entry.name.len(), if number == 79 { 255 } else { 100 });
            expect!(48, seen & (1 << number), 0);
            seen |= 1 << number;
        }
        if !any {
            break;
        }
    }
    expect!(49, (entries, dots, seen), (82, 2, (1u128 << 80) - 1));
    expect!(
        50,
        sys::getdents_raw(fd, buf.as_mut_ptr() as u64, buf.len() as u64),
        0
    );
    expect!(51, sys::lseek(fd, 0, sys::SEEK_SET), 0);
    let first = sys::getdents(fd, &mut buf)
        .ok()
        .and_then(|mut records| records.next())
        .map(|e| e.name == b".");
    expect!(52, first, Some(true));
    // A huge length is capped, and no more than the kernel's chunk is written.
    let mut big = [0u8; 8192];
    let n = sys::getdents_raw(fd, big.as_mut_ptr() as u64, u64::MAX);
    expect!(53, n > 0 && n <= 4096, true);
    expect!(54, sys::close(fd), 0);
    0
}

const PAGE: usize = 4096;

/// Whether `len` bytes at address `at` are the pattern's from `from` on.
fn holds_pattern(mover: &Mover, at: u64, len: usize, from: usize) -> bool {
    let mut buf = [0u8; PAGE];
    (0..len).step_by(PAGE).all(|i| {
        let part = &mut buf[..(len - i).min(PAGE)];
        mover.load(at + i as u64, part) == part.len() as i64 && is_pattern(part, from + i)
    })
}

/// Reads larger than the kernel's 4 KiB copy step: the contents, and what a page the kernel may
/// not write leaves. The offset is 200 on return, as before.
fn large_reads(fd: u64) -> i64 {
    const LARGE: u64 = 64 * 1024;
    const STEP: u64 = 4096;
    let Ok(mover) = Mover::new() else {
        return 89;
    };
    let Ok(memory) = Mapping::new(LARGE) else {
        return 90;
    };
    expect!(91, sys::lseek(fd, 200, sys::SEEK_SET), 200);
    expect!(92, sys::read_raw(fd, memory.address(), LARGE), LARGE as i64);
    let right = holds_pattern(&mover, memory.address(), LARGE as usize, 200);
    expect!(93, right, true);
    expect!(94, memory.unmap(), 0);

    // Of four pages only the third is missing: the two before it are delivered, and the next
    // call starts after them.
    let Ok(memory) = Mapping::new(4 * STEP) else {
        return 95;
    };
    let pages = memory.address();
    expect!(95, sys::unmap(pages + 2 * STEP, STEP), 0);
    expect!(96, sys::lseek(fd, 200, sys::SEEK_SET), 200);
    let two = 2 * STEP as i64;
    expect!(97, sys::read_raw(fd, pages, 4 * STEP), two);
    expect!(98, sys::lseek(fd, 0, sys::SEEK_CUR), 200 + two);
    expect!(
        99,
        sys::read_raw(fd, pages + 2 * STEP, 2 * STEP),
        sys::EFAULT
    );
    expect!(100, sys::lseek(fd, 0, sys::SEEK_CUR), 200 + two);
    expect!(101, sys::unmap(pages, 2 * STEP), 0);
    expect!(102, sys::unmap(pages + 3 * STEP, STEP), 0);
    expect!(103, sys::lseek(fd, 200, sys::SEEK_SET), 200);
    largest_reads(fd, &mover)
}

/// Reads of as much as one call gives: up to the end of a smaller file, and from the middle of a
/// large one the same bytes as in small steps. The offset of `fd` is 200 before and after.
fn largest_reads(fd: u64, mover: &Mover) -> i64 {
    const MOST: u64 = 256 * 1024;
    const STEP: u64 = 4096;
    let (Ok(whole), Ok(steps)) = (Mapping::new(MOST + STEP), Mapping::new(MOST)) else {
        return 104;
    };
    let left = PATTERN_LEN as i64 - 200;
    expect!(105, sys::read_raw(fd, whole.address(), MOST), left);
    expect!(106, sys::read_raw(fd, whole.address(), MOST), 0);
    let right = holds_pattern(mover, whole.address(), left as usize, 200);
    expect!(107, right, true);
    expect!(108, sys::lseek(fd, 200, sys::SEEK_SET), 200);

    let large = sys::open("/bin/large");
    expect!(109, large > 0, true);
    let large = large as u64;
    // Not at a block, so the parts of blocks at both ends are read as well.
    let from = (1 << 20) + 100;
    expect!(110, sys::lseek(large, from, sys::SEEK_SET), from);
    expect!(
        111,
        sys::read_raw(large, whole.address(), MOST + STEP),
        MOST as i64
    );
    expect!(112, sys::lseek(large, from, sys::SEEK_SET), from);
    for at in (0..MOST).step_by(STEP as usize) {
        expect!(
            113,
            sys::read_raw(large, steps.address() + at, STEP),
            STEP as i64
        );
    }
    let mut buf = [[0u8; PAGE]; 2];
    let same = (0..MOST).step_by(PAGE).all(|at| {
        let [a, b] = &mut buf;
        mover.load(whole.address() + at, a) == STEP as i64
            && mover.load(steps.address() + at, b) == STEP as i64
            && a == b
    });
    expect!(114, same, true);
    expect!(115, sys::close(large), 0);
    expect!(116, whole.unmap() | steps.unmap(), 0);
    0
}

pub fn errors() -> i64 {
    let fd = sys::open("/pattern.bin");
    expect!(1, fd, 3);
    let fd = fd as u64;
    let mut buf = [0u8; 100];
    let at = buf.as_mut_ptr() as u64;

    // Descriptors that are not open, and numbers that would be open if the kernel cut them to
    // 32 bits. 0 to 2 are the console (user/progs/src/bin/piper.rs).
    for bad in [4, 63, 64, 1 << 32, (1 << 32) + 3, u64::MAX] {
        expect!(2, sys::read(bad, &mut buf), sys::EBADF);
        expect!(3, sys::read_raw(bad, at, 0), sys::EBADF);
        expect!(4, sys::close(bad), sys::EBADF);
        expect!(5, sys::lseek(bad, 0, sys::SEEK_SET), sys::EBADF);
        expect!(6, sys::fstat_raw(bad, at), sys::EBADF);
        expect!(7, sys::getdents_raw(bad, at, 100), sys::EBADF);
        expect!(9, sys::write_to(bad, b"x"), sys::EBADF);
    }
    expect!(8, sys::read_raw(fd, at, 0), 0);

    // Paths.
    expect!(10, sys::open_raw(UNMAPPED, 4, 0), sys::EFAULT);
    expect!(11, sys::open_raw(KERNEL, 4, 0), sys::EFAULT);
    expect!(12, sys::open_raw(u64::MAX, 4, 0), sys::EFAULT);
    expect!(13, sys::open("/nothing"), sys::ENOENT);
    expect!(14, sys::open("/nothing/x"), sys::ENOENT);
    expect!(15, sys::open(""), sys::ENOENT);
    expect!(16, sys::open("/hello.txt/x"), sys::ENOTDIR);
    expect!(17, sys::open("/hello.txt/"), sys::ENOTDIR);
    expect!(18, sys::open("/link"), sys::EOPNOTSUPP);
    expect!(19, sys::open("hello.txt"), sys::EINVAL);
    expect!(20, sys::open("/hello.txt\0"), sys::EINVAL);
    let name = "/hello.txt";
    for flags in [1, 2, 0o100, u64::MAX] {
        expect!(
            21,
            sys::open_raw(name.as_ptr() as u64, name.len() as u64, flags),
            sys::EROFS
        );
    }
    let mut long = [b'a'; 4097];
    long[0] = b'/';
    expect!(
        22,
        sys::open_raw(long.as_ptr() as u64, 257, 0),
        sys::ENAMETOOLONG
    );
    expect!(23, sys::open_raw(long.as_ptr() as u64, 256, 0), sys::ENOENT);
    expect!(
        24,
        sys::open_raw(long.as_ptr() as u64, 4097, 0),
        sys::ENAMETOOLONG
    );
    // Refused by length alone, before the bad pointer is looked at.
    expect!(25, sys::open_raw(UNMAPPED, u64::MAX, 0), sys::ENAMETOOLONG);
    long.fill(b'/');
    let root = sys::open_raw(long.as_ptr() as u64, 4096, 0);
    expect!(26, root, 4);
    let root = root as u64;

    // A failed read moves nothing.
    expect!(30, sys::read(fd, &mut buf), 100);
    let read_only = name.as_ptr() as u64;
    for bad in [UNMAPPED, KERNEL, u64::MAX, read_only] {
        expect!(31, sys::read_raw(fd, bad, 100), sys::EFAULT);
        expect!(32, sys::lseek(fd, 0, sys::SEEK_CUR), 100);
    }
    expect!(33, sys::read(fd, &mut buf), 100);
    expect!(34, is_pattern(&buf, 100), true);
    let large = large_reads(fd);
    if large != 0 {
        return large;
    }
    for bad in [UNMAPPED, KERNEL, u64::MAX] {
        expect!(35, sys::fstat_raw(fd, bad), sys::EFAULT);
        expect!(36, sys::getdents_raw(root, bad, 600), sys::EFAULT);
    }
    let first = sys::getdents(root, &mut buf)
        .ok()
        .and_then(|mut records| records.next())
        .map(|e| e.name == b".");
    expect!(37, first, Some(true));
    // Not even one record fits: nothing moves.
    expect!(38, sys::lseek(root, 0, sys::SEEK_SET), 0);
    expect!(39, sys::getdents_raw(root, at, 8), sys::EINVAL);
    expect!(40, sys::getdents_raw(root, at, 0), sys::EINVAL);
    let first = sys::getdents(root, &mut buf)
        .ok()
        .and_then(|mut records| records.next())
        .map(|e| e.name == b".");
    expect!(41, first, Some(true));

    // Offsets and kinds.
    expect!(50, sys::lseek(fd, -1, sys::SEEK_SET), sys::EINVAL);
    expect!(51, sys::lseek(fd, i64::MIN, sys::SEEK_CUR), sys::EINVAL);
    expect!(52, sys::lseek(fd, 0, 3), sys::EINVAL);
    expect!(53, sys::lseek(fd, 0, sys::SEEK_CUR), 200);
    expect!(54, sys::lseek(root, 0, sys::SEEK_CUR), sys::EINVAL);
    expect!(55, sys::read(root, &mut buf), sys::EISDIR);
    expect!(56, sys::getdents_raw(fd, at, 100), sys::ENOTDIR);

    // A closed descriptor is bad.
    expect!(60, sys::close(root), 0);
    expect!(61, sys::close(root), sys::EBADF);
    expect!(62, sys::read(root, &mut buf), sys::EBADF);

    // The table fills, and the lowest free number is given out again.
    let mut highest = fd;
    loop {
        let next = sys::open("/hello.txt");
        if next < 0 {
            expect!(70, next, sys::EMFILE);
            break;
        }
        expect!(71, next as u64, highest + 1);
        highest = next as u64;
    }
    expect!(72, highest, 63);
    expect!(73, sys::close(10), 0);
    expect!(74, sys::open("/hello.txt"), 10);
    expect!(75, sys::open("/hello.txt"), sys::EMFILE);
    for n in 3..=highest {
        expect!(76, sys::close(n), 0);
    }
    expect!(77, sys::open("/hello.txt"), 3);
    0
}

pub fn leave_open(aux: u64) -> i64 {
    expect!(1, sys::open("/pattern.bin"), 3);
    expect!(2, sys::open("/hello.txt"), 4);
    expect!(3, sys::open("/dir"), 5);
    let mut buf = [0u8; 64];
    expect!(4, sys::read(3, &mut buf), 64);
    match aux {
        0 => 0,
        1 => thread::fault(),
        _ => {
            println!("fs: waiting to be killed");
            loop {
                core::hint::spin_loop();
            }
        }
    }
}

pub fn checksum() -> i64 {
    let want = pattern_checksum();
    for _ in 0..4 {
        let fd = sys::open("/pattern.bin");
        expect!(1, fd, 3);
        expect!(2, drain(fd as u64), Ok((PATTERN_LEN, want)));
        expect!(3, sys::close(fd as u64), 0);
    }
    0
}

pub fn unbind() -> i64 {
    let fd = sys::open("/pattern.bin");
    expect!(1, fd, 3);
    let fd = fd as u64;
    let mut buf = [0u8; 64];
    expect!(2, sys::read(fd, &mut buf), 64);
    println!("fs: file open, waiting for the disk to go");
    for _ in 0..500 {
        expect!(3, sys::lseek(fd, 0, sys::SEEK_SET), 0);
        let n = sys::read(fd, &mut buf);
        if n == sys::EIO {
            expect!(4, sys::open("/hello.txt"), sys::EIO);
            expect!(5, sys::close(fd), 0);
            return 0;
        }
        expect!(6, n, 64);
        sys::sleep_ms(10);
    }
    7
}
