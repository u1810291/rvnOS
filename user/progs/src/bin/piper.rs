//! Pipes and `dup` (kernel/src/fstest/pipe.rs starts it; keep the modes in sync). Every mode exits
//! with 0, or with the number of the first check that failed. Messages go to descriptor 2, as 1
//! is replaced in some modes.
//!
//! basic: one process at both ends. dup: `dup` and what closes an end. fork: a child at the other
//! end, and two that write at once. spawn: what a new program and `exec` find open (they run the
//! modes given, closed and kept). counts FILE: descriptor 0 has the line `wc` makes of FILE.

#![no_std]
#![no_main]

use ulib::mem::Mapping;
use ulib::{eprintln, sys};

ulib::entry!(main);

/// Addresses the kernel must refuse to copy to or from: nothing mapped, and kernel memory.
const UNMAPPED: u64 = ulib::fb::BASE;
const KERNEL: u64 = 0xffff_0000_0040_0000;
/// What a pipe holds (kernel/src/pipe.rs) and the most that enters it whole.
const CAPACITY: usize = 16 << 10;
const PIECE: usize = 4096;

const PIPE_MODE: u32 = 0o010600;
const CONSOLE_MODE: u32 = 0o020600;

macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            eprintln!("piper: check {} failed: got {got:?}, want {want:?}", $code);
            return $code;
        }
    }};
}

fn main() -> i64 {
    let mut args = ulib::args().skip(1);
    match args.next() {
        Some(b"basic") => basic(),
        Some(b"dup") => dup(),
        Some(b"fork") => fork(),
        Some(b"spawn") => spawn(),
        Some(b"given") => given(),
        Some(b"closed") => closed(),
        Some(b"kept") => kept(),
        Some(b"counts") => counts(args.next().unwrap_or_default()),
        _ => 99,
    }
}

/// The byte at `at` of every long stream here.
fn pattern(at: usize) -> u8 {
    (at * 7 + at / 251) as u8
}

fn fill(buf: &mut [u8], from: usize) {
    for (i, b) in buf.iter_mut().enumerate() {
        *b = pattern(from + i);
    }
}

fn is_pattern(bytes: &[u8], from: usize) -> bool {
    bytes
        .iter()
        .enumerate()
        .all(|(i, &b)| b == pattern(from + i))
}

fn fnv1a(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn new_pipe() -> Result<(u64, u64), i64> {
    sys::pipe().map(|(r, w)| (r.into(), w.into()))
}

fn mode(fd: u64) -> Result<u32, i64> {
    sys::fstat(fd).map(|s| s.mode)
}

/// Reads until `buf` is full or the data ends; how much.
fn read_full(fd: u64, buf: &mut [u8]) -> i64 {
    let mut done = 0;
    while done < buf.len() {
        match sys::read(fd, &mut buf[done..]) {
            0 => break,
            n if n < 0 => return n,
            n => done += n as usize,
        }
    }
    done as i64
}

fn basic() -> i64 {
    let mut buf = [0u8; CAPACITY];
    let mut data = [0u8; CAPACITY];
    expect!(1, new_pipe(), Ok((3, 4)));
    let (r, w) = (3, 4);
    expect!(2, sys::write_to(w, b"abc"), 3);
    expect!(3, sys::write_to(w, b"def"), 3);
    expect!(4, sys::read(r, &mut buf[..2]), 2);
    expect!(5, &buf[..2], b"ab");
    // What is there, not what was asked for.
    expect!(6, sys::read(r, &mut buf), 4);
    expect!(7, &buf[..4], b"cdef");

    // No bytes: nothing happens, whatever the address. An empty pipe does not make it sleep.
    expect!(8, sys::read_raw(r, UNMAPPED, 0), 0);
    expect!(9, sys::write_to_raw(w, UNMAPPED, 0), 0);

    // Round and round the ring in odd steps, and once from every kind of place full to the brim.
    let mut at = 0;
    for step in 0..200 {
        let len = [1, 4095, 4096, 4097, 5000, 12_289, CAPACITY][step % 7];
        fill(&mut data[..len], at);
        expect!(10, sys::write_to(w, &data[..len]), len as i64);
        let first = len / 3;
        expect!(11, sys::read(r, &mut buf[..first]), first as i64);
        expect!(12, is_pattern(&buf[..first], at), true);
        expect!(13, sys::read(r, &mut buf), (len - first) as i64);
        expect!(14, is_pattern(&buf[..len - first], at + first), true);
        at += len;
    }

    let failed = wrong_calls(r, w);
    if failed != 0 {
        return failed;
    }
    let failed = bad_addresses(r, w);
    if failed != 0 {
        return failed;
    }

    // The end of the data comes after all of it, and again.
    expect!(60, sys::write_to(w, b"end"), 3);
    expect!(61, sys::close(w), 0);
    expect!(62, sys::read(r, &mut buf), 3);
    expect!(63, sys::read(r, &mut buf), 0);
    expect!(64, sys::read(r, &mut buf), 0);
    expect!(65, sys::close(r), 0);
    // Nobody to read it.
    expect!(66, new_pipe(), Ok((3, 4)));
    expect!(67, sys::write_to(w, b"lost"), 4);
    expect!(68, sys::close(r), 0);
    expect!(69, sys::write_to(w, b"x"), sys::EPIPE);
    expect!(70, sys::write_to(w, &data), sys::EPIPE);
    expect!(71, sys::write_to(w, b""), 0);
    expect!(72, sys::close(w), 0);

    // 61 numbers are free: 30 pipes, and one number that is no pipe and stays free.
    for i in 0..30 {
        expect!(80, new_pipe(), Ok((3 + 2 * i, 4 + 2 * i)));
    }
    expect!(81, new_pipe(), Err(sys::EMFILE));
    expect!(82, sys::open("/hello.txt"), 63);
    expect!(83, new_pipe(), Err(sys::EMFILE));
    for fd in 3..=63 {
        expect!(84, sys::close(fd), 0);
    }
    expect!(85, new_pipe(), Ok((3, 4)));
    0
}

/// Calls a pipe's end does not allow, on an empty pipe.
fn wrong_calls(r: u64, w: u64) -> i64 {
    let mut buf = [0u8; 64];
    let at = buf.as_mut_ptr() as u64;
    for len in [0, 1] {
        expect!(20, sys::read_raw(w, at, len), sys::EBADF);
        expect!(21, sys::write_to_raw(r, at, len), sys::EBADF);
        expect!(22, sys::write_to_raw(50, at, len), sys::EBADF);
    }
    for (fd, want) in [(r, PIPE_MODE), (w, PIPE_MODE), (0, CONSOLE_MODE)] {
        for whence in [sys::SEEK_SET, sys::SEEK_CUR, sys::SEEK_END, 9] {
            expect!(23, sys::lseek(fd, 0, whence), sys::ESPIPE);
        }
        expect!(24, sys::getdents_raw(fd, at, 64), sys::ENOTDIR);
        let stat = sys::fstat(fd).map(|s| (s.inode, s.size, s.mode));
        expect!(25, stat, Ok((0, 0, want)));
        expect!(26, sys::fstat_raw(fd, UNMAPPED), sys::EFAULT);
    }
    // The console has nothing to read.
    expect!(27, sys::read(0, &mut buf), 0);
    // A file is only read.
    expect!(28, sys::open("/hello.txt"), 5);
    expect!(29, sys::write_to(5, b"x"), sys::EBADF);
    expect!(30, sys::close(5), 0);
    0
}

/// Addresses that cannot be read or written, on an empty pipe: no byte is lost or made up.
fn bad_addresses(r: u64, w: u64) -> i64 {
    let mut buf = [0u8; 2 * PIECE];
    let mut data = [0u8; 2 * PIECE];
    fill(&mut data, 0);
    let read_only = "read-only".as_ptr() as u64;
    expect!(40, sys::write_to(w, &data[..100]), 100);
    for bad in [UNMAPPED, KERNEL, u64::MAX, read_only] {
        expect!(41, sys::read_raw(r, bad, 100), sys::EFAULT);
        expect!(42, sys::pipe_raw(bad), sys::EFAULT);
    }
    for bad in [UNMAPPED, KERNEL, u64::MAX] {
        expect!(43, sys::write_to_raw(w, bad, 100), sys::EFAULT);
    }
    expect!(44, sys::read(r, &mut buf), 100);
    expect!(45, is_pattern(&buf[..100], 0), true);

    // One page with none after it: a call that begins in it and goes on past it does one piece.
    let Ok(page) = Mapping::new(PIECE as u64) else {
        return 46;
    };
    expect!(47, sys::write_to(w, &data), 2 * PIECE as i64);
    expect!(
        48,
        sys::read_raw(r, page.address(), 2 * PIECE as u64),
        PIECE as i64
    );
    expect!(49, sys::read(r, &mut buf), PIECE as i64);
    expect!(50, is_pattern(&buf[..PIECE], PIECE), true);
    expect!(
        51,
        sys::write_to_raw(w, page.address(), 2 * PIECE as u64),
        PIECE as i64
    );
    expect!(52, sys::read(r, &mut buf), PIECE as i64);
    expect!(53, is_pattern(&buf[..PIECE], 0), true);
    // Room for one of the two numbers only.
    expect!(
        54,
        sys::pipe_raw(page.address() + PIECE as u64 - 4),
        sys::EFAULT
    );
    expect!(55, page.unmap(), 0);
    // The refused pipes have left no descriptor.
    expect!(56, new_pipe(), Ok((5, 6)));
    expect!(57, (sys::close(5), sys::close(6)), (0, 0));
    0
}

fn dup() -> i64 {
    let mut buf = [0u8; 64];
    // A free number, past the end of the table. The pipe ends when the last copy is closed.
    expect!(1, new_pipe(), Ok((3, 4)));
    expect!(2, sys::dup(4, 10), 10);
    expect!(3, sys::dup(10, 63), 63);
    expect!(4, (sys::close(4), sys::close(63)), (0, 0));
    expect!(5, sys::write_to(10, b"copy"), 4);
    expect!(6, sys::close(10), 0);
    expect!(7, sys::read(3, &mut buf), 4);
    expect!(8, sys::read(3, &mut buf), 0);
    expect!(9, sys::close(3), 0);
    // The same for the end to read.
    expect!(10, new_pipe(), Ok((3, 4)));
    expect!(11, sys::dup(3, 20), 20);
    expect!(12, sys::close(3), 0);
    expect!(13, sys::write_to(4, b"copy"), 4);
    expect!(14, sys::read(20, &mut buf), 4);
    expect!(15, sys::close(20), 0);
    expect!(16, sys::write_to(4, b"copy"), sys::EPIPE);
    expect!(17, sys::close(4), 0);

    // Onto an open number, which is closed: here the only end to write of the second pipe.
    expect!(20, new_pipe(), Ok((3, 4)));
    expect!(21, new_pipe(), Ok((5, 6)));
    expect!(22, sys::write_to(6, b"second"), 6);
    expect!(23, sys::dup(4, 6), 6);
    expect!(24, sys::read(5, &mut buf), 6);
    expect!(25, sys::read(5, &mut buf), 0);
    expect!(26, sys::write_to(6, b"first"), 5);
    expect!(27, sys::read(3, &mut buf), 5);
    expect!(28, &buf[..5], b"first");

    // The same number: nothing changes.
    expect!(30, sys::dup(4, 4), 4);
    expect!(31, sys::write_to(4, b"same"), 4);
    expect!(32, sys::read(3, &mut buf), 4);

    // Bad numbers, also ones that would be good if the kernel cut them to 32 bits.
    for (old, new) in [
        (50, 7),
        (50, 50),
        (64, 7),
        (64, 64),
        (u64::MAX, 7),
        ((1 << 32) + 4, 7),
        (4, 64),
        (4, 1 << 32),
        (4, (1 << 32) + 7),
        (4, u64::MAX),
    ] {
        expect!(40, sys::dup(old, new), sys::EBADF);
    }
    expect!(41, mode(7), Err(sys::EBADF));
    expect!(42, mode(4), Ok(PIPE_MODE));
    for fd in 3..=6 {
        expect!(43, sys::close(fd), 0);
    }

    // A file's copy shares its offset.
    expect!(50, sys::open("/pattern.bin"), 3);
    expect!(51, sys::dup(3, 30), 30);
    expect!(52, sys::read(3, &mut buf[..5]), 5);
    expect!(53, sys::lseek(30, 0, sys::SEEK_CUR), 5);
    expect!(54, sys::close(3), 0);
    expect!(55, sys::read(30, &mut buf[..5]), 5);
    expect!(56, sys::close(30), 0);

    // 0 to 2 are numbers like the others.
    expect!(60, sys::close(0), 0);
    expect!(61, sys::close(0), sys::EBADF);
    expect!(62, sys::read(0, &mut buf), sys::EBADF);
    expect!(63, sys::open("/hello.txt"), 0);
    expect!(64, sys::read(0, &mut buf), 17);
    expect!(65, sys::dup(2, 0), 0);
    expect!(66, sys::read(0, &mut buf), 0);
    expect!(67, sys::write_to(0, b"piper: the console is 0\n"), 24);
    0
}

/// What goes each way between parent and child.
const STREAM: usize = 1 << 20;

/// Writes the stream in pieces of many sizes, up to more than the pipe holds.
fn send(fd: u64) -> Result<(), i64> {
    const SIZES: [usize; 6] = [1, 511, 4096, 4097, 9001, 20_000];
    let mut buf = [0u8; 20_000];
    let mut at = 0;
    for &size in SIZES.iter().cycle() {
        let len = size.min(STREAM - at);
        if len == 0 {
            break;
        }
        fill(&mut buf[..len], at);
        // All of it in one call: `write` on a pipe goes on.
        let n = sys::write_to(fd, &buf[..len]);
        if n != len as i64 {
            return Err(n);
        }
        at += len;
    }
    Ok(())
}

/// Length and checksum of all that comes.
fn receive(fd: u64) -> Result<(usize, u64), i64> {
    const SIZES: [usize; 6] = [7, 4096, 513, 9001, 1, 3000];
    let mut buf = [0u8; 9001];
    let (mut total, mut hash) = (0, FNV_OFFSET);
    for &size in SIZES.iter().cycle() {
        match sys::read(fd, &mut buf[..size]) {
            0 => break,
            n if n < 0 => return Err(n),
            n => {
                total += n as usize;
                hash = fnv1a(hash, &buf[..n as usize]);
            }
        }
    }
    Ok((total, hash))
}

fn stream_checksum() -> (usize, u64) {
    let hash = (0..STREAM).fold(FNV_OFFSET, |h, at| fnv1a(h, &[pattern(at)]));
    (STREAM, hash)
}

fn fork() -> i64 {
    let want = stream_checksum();
    let (Ok((down_r, down_w)), Ok((up_r, up_w))) = (new_pipe(), new_pipe()) else {
        return 1;
    };
    let child = sys::fork();
    if child == 0 {
        // Its copies of the ends it does not use, or the data would never end.
        sys::close(down_w);
        sys::close(up_r);
        let got = receive(down_r);
        let sent = send(up_w);
        sys::exit(match (got == Ok(want), sent) {
            (true, Ok(())) => 0,
            (false, _) => 1,
            (_, Err(_)) => 2,
        });
    }
    expect!(2, child > 0, true);
    expect!(3, (sys::close(down_r), sys::close(up_w)), (0, 0));
    expect!(4, send(down_w), Ok(()));
    expect!(5, sys::close(down_w), 0);
    expect!(6, receive(up_r), Ok(want));
    expect!(7, sys::close(up_r), 0);
    expect!(8, sys::wait(child), Ok((child as u64, 0)));
    unmixed()
}

const WRITERS: usize = 2;
/// Pieces each of them writes.
const RECORDS: usize = 300;

/// A piece whose every byte says who wrote it and which of theirs it is.
fn record(writer: usize, number: usize) -> [u8; PIECE] {
    let mut record = [(writer << 6 | number % 64) as u8; PIECE];
    record[..2].copy_from_slice(&(number as u16).to_le_bytes());
    record
}

/// Two children write pieces of 4096 bytes at once; none is mixed with another, and each writer's
/// come in order.
fn unmixed() -> i64 {
    let Ok((r, w)) = new_pipe() else {
        return 20;
    };
    let mut children = [0; WRITERS];
    for (writer, child) in children.iter_mut().enumerate() {
        *child = sys::fork();
        if *child == 0 {
            sys::close(r);
            for number in 0..RECORDS {
                if sys::write_to(w, &record(writer, number)) != PIECE as i64 {
                    sys::exit(1);
                }
            }
            sys::exit(0);
        }
        expect!(21, *child > 0, true);
    }
    expect!(22, sys::close(w), 0);
    let mut next = [0; WRITERS];
    let mut got = [0u8; PIECE];
    for _ in 0..WRITERS * RECORDS {
        // In two odd parts, so that the pieces do not stay on the ring's pages.
        let (first, second) = got.split_at_mut(1001);
        expect!(23, read_full(r, first), 1001);
        expect!(24, read_full(r, second), PIECE as i64 - 1001);
        let writer = usize::from(got[PIECE - 1] >> 6);
        expect!(25, writer < WRITERS, true);
        if got != record(writer, next[writer]) {
            eprintln!("piper: record {} of writer {writer} is mixed", next[writer]);
            return 26;
        }
        next[writer] += 1;
    }
    expect!(27, next, [RECORDS; WRITERS]);
    expect!(28, sys::read(r, &mut got), 0);
    expect!(29, sys::close(r), 0);
    for child in children {
        expect!(30, sys::wait(child), Ok((child as u64, 0)));
    }
    0
}

/// Runs `start` with the end to read of one pipe as 0 and the end to write of another as 1, says
/// something to what it started and waits for the answer and the end.
fn talk(start: impl FnOnce() -> i64) -> i64 {
    let mut buf = [0u8; 64];
    expect!(1, new_pipe(), Ok((3, 4)));
    expect!(2, new_pipe(), Ok((5, 6)));
    expect!(3, (sys::dup(0, 10), sys::dup(1, 11)), (10, 11));
    expect!(4, (sys::dup(3, 0), sys::dup(6, 1)), (0, 1));
    let child = start();
    expect!(5, (sys::dup(10, 0), sys::dup(11, 1)), (0, 1));
    expect!(6, child > 0, true);
    expect!(7, (sys::close(3), sys::close(6)), (0, 0));
    expect!(8, sys::write_to(4, b"question"), 8);
    expect!(9, sys::close(4), 0);
    expect!(10, read_full(5, &mut buf), 6);
    expect!(11, &buf[..6], b"answer");
    expect!(12, sys::wait(child), Ok((child as u64, 0)));
    for fd in [5, 10, 11] {
        expect!(13, sys::close(fd), 0);
    }
    0
}

fn spawn() -> i64 {
    let failed = talk(|| sys::spawn("/bin/piper", b"piper\0given\0"));
    if failed != 0 {
        return failed;
    }
    // `exec` in a child, as this program must go on.
    let failed = talk(|| {
        let child = sys::fork();
        if child == 0 {
            sys::exec("/bin/piper", b"piper\0kept\0");
            sys::exit(90);
        }
        child
    });
    if failed != 0 {
        return 20 + failed;
    }
    // A closed one stays closed.
    expect!(40, sys::close(0), 0);
    let child = sys::spawn("/bin/piper", b"piper\0closed\0");
    expect!(41, child > 0, true);
    expect!(42, sys::wait(child), Ok((child as u64, 0)));
    0
}

/// The other side of [`talk`].
fn answer() -> i64 {
    let mut buf = [0u8; 64];
    expect!(50, read_full(0, &mut buf), 8);
    expect!(51, &buf[..8], b"question");
    expect!(52, sys::write(b"answer"), 6);
    0
}

/// Started with pipes as 0 and 1: they are here, and nothing else of the parent's is.
fn given() -> i64 {
    let modes = [mode(0), mode(1), mode(2)];
    expect!(60, modes, [Ok(PIPE_MODE), Ok(PIPE_MODE), Ok(CONSOLE_MODE)]);
    for fd in 3..64 {
        expect!(61, mode(fd), Err(sys::EBADF));
    }
    answer()
}

/// The same after `exec`: all that was open still is.
fn kept() -> i64 {
    for fd in [0, 1, 3, 4, 5, 6] {
        expect!(70, mode(fd), Ok(PIPE_MODE));
    }
    for fd in [2, 10, 11] {
        expect!(71, mode(fd), Ok(CONSOLE_MODE));
    }
    expect!(72, mode(7), Err(sys::EBADF));
    // Its own copy of the end that must close for the question to end.
    expect!(73, sys::close(4), 0);
    answer()
}

/// Started by a parent without 0.
fn closed() -> i64 {
    let modes = [mode(0), mode(1), mode(2)];
    expect!(
        80,
        modes,
        [Err(sys::EBADF), Ok(CONSOLE_MODE), Ok(CONSOLE_MODE)]
    );
    expect!(81, sys::open("/hello.txt"), 0);
    0
}

/// Counts the file itself, in another way than `wc`, and compares.
fn counts(name: &[u8]) -> i64 {
    let fd = sys::open_raw(name.as_ptr() as u64, name.len() as u64, 0);
    expect!(1, fd >= 0, true);
    let (mut lines, mut words, mut bytes) = (0, 0, 0);
    let mut buf = [0u8; 1000];
    let mut last = b' ';
    loop {
        let n = sys::read(fd as u64, &mut buf);
        expect!(2, n >= 0, true);
        if n == 0 {
            break;
        }
        for &b in &buf[..n as usize] {
            if b == b'\n' {
                lines += 1;
            }
            // A word begins.
            if b" \t\n\x0b\x0c\r".contains(&last) && !b" \t\n\x0b\x0c\r".contains(&b) {
                words += 1;
            }
            last = b;
        }
        bytes += n as u64;
    }
    let got = read_full(0, &mut buf);
    expect!(3, got > 0 && buf[got as usize - 1] == b'\n', true);
    let mut numbers = buf[..got as usize - 1]
        .split(|&b| b == b' ')
        .map(ulib::decimal);
    expect!(4, numbers.next(), Some(Some(lines)));
    expect!(5, numbers.next(), Some(Some(words)));
    expect!(6, numbers.next(), Some(Some(bytes)));
    expect!(7, numbers.next(), None);
    0
}
