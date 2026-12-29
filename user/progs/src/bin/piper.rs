//! Pipes and `dup` (kernel/src/fstest/pipe.rs starts it; keep the modes in sync). Every mode exits
//! with 0, or with the number of the first check that failed. Messages go to descriptor 2, as 1
//! is replaced in some modes.
//!
//! basic: one process at both ends. dup: `dup` and what closes an end. fork: a child at the other
//! end, and two that write at once. spawn: what a new program and `exec` find open (they run the
//! modes given, closed and kept). counts FILE: descriptor 0 has the line `wc` makes of FILE.
//!
//! stream: 100 MB from a child. close N: an end closed at every moment of the other side's call.
//! many N: 3 threads write and 3 read at once. end HOW: `exit` (code 5), `fault`, `exec` (code 9,
//! from the mode after) or `kill` (by the kernel) while threads sleep at both ends. shared HOW: the
//! same for a child, whose parent has the other ends, or copies (`exec` runs the mode quit). pair:
//! the kernel kills one of two children in the middle of a stream. refused: a pipe without memory.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicI64, AtomicU32, Ordering};

use ulib::mem::Mapping;
use ulib::{eprintln, sys, thread};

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
        Some(b"stream") => stream(),
        Some(b"close") => close(number(args.next())),
        Some(b"many") => many(number(args.next())),
        Some(b"end") => end(args.next().unwrap_or_default()),
        Some(b"after") => after(),
        Some(b"shared") => shared(args.next().unwrap_or_default()),
        Some(b"quit") => ENDED_BY_EXEC,
        Some(b"pair") => pair(),
        Some(b"refused") => refused(),
        _ => 99,
    }
}

fn number(arg: Option<&[u8]>) -> u32 {
    arg.and_then(ulib::decimal).unwrap_or(0) as u32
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

/// The most one call here writes: more than the pipe holds.
const MUCH: usize = 20_000;
/// What [`send`] writes and [`receive`] asks for at a time, in turn.
const WRITES: [usize; 6] = [1, 511, 4096, 4097, 9001, MUCH];
const READS: [usize; 6] = [7, 4096, 513, 9001, 1, 3000];

/// Writes the first `length` bytes of the pattern in pieces of `sizes`. Their checksum.
fn send(fd: u64, length: usize, sizes: &[usize]) -> Result<u64, i64> {
    let mut buf = [0u8; MUCH];
    let (mut at, mut hash) = (0, FNV_OFFSET);
    for &size in sizes.iter().cycle() {
        let len = size.min(length - at);
        if len == 0 {
            break;
        }
        fill(&mut buf[..len], at);
        // All of it in one call: `write` on a pipe goes on.
        let n = sys::write_to(fd, &buf[..len]);
        if n != len as i64 {
            return Err(n);
        }
        hash = fnv1a(hash, &buf[..len]);
        at += len;
    }
    Ok(hash)
}

/// Length and checksum of all that comes.
fn receive(fd: u64, sizes: &[usize]) -> Result<(usize, u64), i64> {
    let mut buf = [0u8; 9001];
    let (mut total, mut hash) = (0, FNV_OFFSET);
    for &size in sizes.iter().cycle() {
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
        let got = receive(down_r, &READS);
        let sent = send(up_w, STREAM, &WRITES);
        sys::exit(match (got == Ok(want), sent) {
            (true, Ok(_)) => 0,
            (false, _) => 1,
            (_, Err(_)) => 2,
        });
    }
    expect!(2, child > 0, true);
    expect!(3, (sys::close(down_r), sys::close(up_w)), (0, 0));
    expect!(4, send(down_w, STREAM, &WRITES), Ok(want.1));
    expect!(5, sys::close(down_w), 0);
    expect!(6, receive(up_r, &READS), Ok(want));
    expect!(7, sys::close(up_r), 0);
    expect!(8, sys::wait(child), Ok((child as u64, 0)));
    match whole() {
        0 => unmixed(),
        failed => failed,
    }
}

/// A child's piece waits for room while there is some, but not enough: this process's bytes, which
/// fit, come before all of it.
fn whole() -> i64 {
    let mut buf = [0u8; CAPACITY];
    let Ok((r, w)) = new_pipe() else {
        return 10;
    };
    expect!(11, fill_pipe(w), CAPACITY as i64);
    let child = sys::fork();
    if child == 0 {
        sys::exit((sys::write_to(w, &[b'+'; PIECE]) != PIECE as i64).into());
    }
    expect!(12, child > 0, true);
    // The child has time to sleep, and to put in a part if the kernel lets it. A slower one
    // changes nothing here.
    sys::sleep_ms(20);
    expect!(13, read_full(r, &mut buf[..1000]), 1000);
    sys::sleep_ms(20);
    expect!(14, sys::write_to(w, &[b'!'; 500]), 500);
    expect!(15, sys::close(w), 0);
    let rest = CAPACITY - 1000;
    expect!(16, read_full(r, &mut buf[..rest]), rest as i64);
    expect!(17, is_pattern(&buf[..rest], 1000), true);
    expect!(18, read_full(r, &mut buf), 500 + PIECE as i64);
    expect!(19, buf[..500] == [b'!'; 500], true);
    expect!(20, buf[500..][..PIECE] == [b'+'; PIECE], true);
    expect!(21, sys::wait(child), Ok((child as u64, 0)));
    expect!(22, sys::close(r), 0);
    0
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
        return 30;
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
        expect!(31, *child > 0, true);
    }
    expect!(32, sys::close(w), 0);
    let mut next = [0; WRITERS];
    let mut got = [0u8; PIECE];
    for _ in 0..WRITERS * RECORDS {
        // In two odd parts, so that the pieces do not stay on the ring's pages.
        let (first, second) = got.split_at_mut(1001);
        expect!(33, read_full(r, first), 1001);
        expect!(34, read_full(r, second), PIECE as i64 - 1001);
        let writer = usize::from(got[PIECE - 1] >> 6);
        expect!(35, writer < WRITERS, true);
        if got != record(writer, next[writer]) {
            eprintln!("piper: record {} of writer {writer} is mixed", next[writer]);
            return 36;
        }
        next[writer] += 1;
    }
    expect!(37, next, [RECORDS; WRITERS]);
    expect!(38, sys::read(r, &mut got), 0);
    expect!(39, sys::close(r), 0);
    for child in children {
        expect!(40, sys::wait(child), Ok((child as u64, 0)));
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

/// What `stream` sends.
const LONG: usize = 100_000_000;

/// One child writes, this process reads, and the child says over a second pipe what the checksum
/// must be. No size is a multiple of a page or of the ring.
fn stream() -> i64 {
    let (Ok((r, w)), Ok((sum_r, sum_w))) = (new_pipe(), new_pipe()) else {
        return 1;
    };
    let child = sys::fork();
    if child == 0 {
        sys::close(r);
        sys::close(sum_r);
        let Ok(hash) = send(w, LONG, &[4095, MUCH, 1, 8193, 511, 12_289]) else {
            sys::exit(1);
        };
        sys::exit((sys::write_to(sum_w, &hash.to_le_bytes()) != 8).into());
    }
    expect!(2, child > 0, true);
    expect!(3, (sys::close(w), sys::close(sum_w)), (0, 0));
    let got = receive(r, &[9001, 4095, 8191, 513, 7, 5000]);
    let mut hash = [0; 8];
    expect!(4, read_full(sum_r, &mut hash), 8);
    expect!(5, got, Ok((LONG, u64::from_le_bytes(hash))));
    expect!(6, sys::wait(child), Ok((child as u64, 0)));
    0
}

type Entry = extern "C" fn(u64) -> !;

const STACK: u64 = 64 << 10;
/// Threads one mode has.
const MOST: usize = 8;
static IDS: [AtomicU32; MOST] = [const { AtomicU32::new(0) }; MOST];

/// Starts a thread, which `thread::join(&IDS[i])` waits for. Its stack goes with the process.
fn start(i: usize, entry: Entry, arg: u64) {
    let started =
        Mapping::new(STACK).and_then(|stack| thread::spawn_joinable(entry, &stack, arg, &IDS[i]));
    if let Err(e) = started {
        fail("no thread", e);
    }
}

/// Ends the program from any thread.
fn fail(what: &str, value: i64) -> ! {
    eprintln!("piper: {what}: {value}");
    sys::exit(90)
}

/// Waits awake until `word` is `value`, so that the caller goes on as soon as it is.
fn reach(word: &AtomicU32, value: u32) {
    let mut looks = 0u32;
    while word.load(Ordering::Acquire) != value {
        looks += 1;
        if looks.is_multiple_of(1000) {
            sys::yield_now(); // the other thread may need this CPU
        }
        core::hint::spin_loop();
    }
}

/// Small numbers without a pattern.
struct Random(u32);

impl Random {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % n
    }

    /// Passes from no time to `1 << longest` turns of a loop, short times as often as long ones.
    fn delay(&mut self, longest: u32) {
        let most = 1 << self.below(longest + 1);
        for _ in 0..self.below(most) {
            core::hint::spin_loop();
        }
    }
}

/// The numbers `close` gets in every round.
const R: u64 = 3;
const W: u64 = 4;
/// The round the threads of `close` are to do, the last one the closing thread has done, and what
/// it saw there.
static ROUND: AtomicU32 = AtomicU32::new(0);
static DONE: AtomicU32 = AtomicU32::new(0);
static SEEN: AtomicI64 = AtomicI64::new(0);

/// What a round of `close` closes while the other thread reads or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closed {
    /// The only end to write, with nothing written.
    Writer,
    /// The same after more than the pipe holds.
    WriterAfterData,
    /// The only end to read.
    Reader,
    /// The same after a read.
    ReaderAfterData,
    /// The descriptor the other thread reads from.
    SameReader,
    /// The descriptor the other thread writes to.
    SameWriter,
}

impl Closed {
    fn of(round: u32) -> Self {
        match round % 6 {
            0 => Self::Writer,
            1 => Self::WriterAfterData,
            2 => Self::Reader,
            3 => Self::ReaderAfterData,
            4 => Self::SameReader,
            _ => Self::SameWriter,
        }
    }
}

/// The thread that closes.
extern "C" fn closes(rounds: u64) -> ! {
    let mut random = Random(0x2545_f491);
    let mut buf = [0u8; MUCH];
    for round in 1..=rounds as u32 {
        reach(&ROUND, round);
        let closed = Closed::of(round);
        let before = match closed {
            Closed::WriterAfterData => {
                fill(&mut buf, 0);
                sys::write_to(W, &buf)
            }
            Closed::ReaderAfterData => sys::read(R, &mut buf[..3000]),
            _ => 0,
        };
        if round % 64 < 6 {
            sys::sleep_ms(1); // now and then the other one is surely asleep
        } else {
            // Up to much more than a call takes, so that the close falls at every point of it.
            random.delay(12);
        }
        let fd = match closed {
            Closed::Writer | Closed::WriterAfterData | Closed::SameWriter => W,
            Closed::Reader | Closed::ReaderAfterData | Closed::SameReader => R,
        };
        if sys::close(fd) != 0 {
            fail("not closed", fd as i64);
        }
        let seen = match closed {
            Closed::SameReader => sys::write_to(W, b"x"),
            Closed::SameWriter => read_full(R, &mut buf),
            _ => before,
        };
        SEEN.store(seen, Ordering::Relaxed);
        DONE.store(round, Ordering::Release);
    }
    thread::exit()
}

/// A call holds the end it uses until it returns. So closing the only descriptor of an end while
/// another thread is in a call on it has one of two results, and no third: the call came later
/// and finds no descriptor (`EBADF`), and the other side finds the end closed; or the call came
/// first and goes on as if nothing had been closed, sleep included, the other side finds the end
/// open, and it closes when the call returns.
fn close(rounds: u32) -> i64 {
    const ALL: i64 = MUCH as i64;
    let mut data = [0u8; MUCH];
    let mut buf = [0u8; MUCH];
    fill(&mut data, 0);
    start(0, closes, rounds.into());
    let mut random = Random(0x9e37_79b9);
    let (mut in_call, mut broken) = (0, 0);
    for round in 1..=rounds {
        expect!(1, new_pipe(), Ok((R, W)));
        let closed = Closed::of(round);
        buf.fill(0);
        ROUND.store(round, Ordering::Release);
        random.delay(9); // so that the close sometimes comes first
        let got = match closed {
            Closed::Writer | Closed::WriterAfterData => read_full(R, &mut buf),
            Closed::SameReader => sys::read(R, &mut buf[..9]),
            _ => sys::write_to(W, &data),
        };
        if closed == Closed::WriterAfterData {
            // The end of the data is still to come, perhaps only now.
            expect!(2, sys::read(R, &mut buf[..1]), 0);
        }
        reach(&DONE, round);
        let seen = SEEN.load(Ordering::Relaxed);
        let good = match closed {
            Closed::Writer => got == 0,
            Closed::WriterAfterData => got == ALL && seen == ALL && buf == data,
            // As many whole pieces as there was room for, if any came before the end.
            Closed::Reader => {
                broken += u32::from(got == sys::EPIPE);
                got == sys::EPIPE || matches!(got, 4096 | 8192 | 12_288 | 16_384)
            }
            Closed::ReaderAfterData => {
                (1..=3000).contains(&seen) && matches!(got, 4096 | 8192 | 12_288 | 16_384)
            }
            Closed::SameReader => {
                in_call += u32::from(got == 1);
                matches!((got, seen), (1, 1) | (sys::EBADF, sys::EPIPE))
            }
            Closed::SameWriter => {
                in_call += u32::from(got == ALL);
                matches!((got, seen), (ALL, ALL) | (sys::EBADF, 0))
            }
        };
        if !good {
            eprintln!("piper: round {round}, {closed:?}: got {got}, the other thread {seen}");
            return 3;
        }
        // What is left: the pipe has lost its other end by now, whoever held it.
        let left = match closed {
            Closed::Writer | Closed::WriterAfterData | Closed::SameWriter => {
                expect!(4, sys::read(R, &mut buf), 0);
                R
            }
            Closed::Reader | Closed::ReaderAfterData | Closed::SameReader => {
                expect!(5, sys::write_to(W, b"x"), sys::EPIPE);
                W
            }
        };
        expect!(6, sys::close(left), 0);
    }
    thread::join(&IDS[0]);
    eprintln!(
        "piper: {rounds} closes; {broken} before the first piece, {in_call} of a descriptor in use"
    );
    0
}

/// `many`: this many threads write, and as many read.
const SIDE: usize = 3;
/// The most 32-bit numbers each of them writes.
const NUMBERS: usize = 200_000;
/// A bit for every number that has arrived.
static ARRIVED: [AtomicU32; SIDE * NUMBERS / 32] =
    [const { AtomicU32::new(0) }; SIDE * NUMBERS / 32];
static NUMBERS_EACH: AtomicU32 = AtomicU32::new(0);
static TOTAL: AtomicU32 = AtomicU32::new(0);

/// The descriptors of thread `i` of either side.
fn own_reader(i: usize) -> u64 {
    10 + i as u64
}

fn own_writer(i: usize) -> u64 {
    20 + i as u64
}

/// Writes its numbers, from one to 5000 at a time.
extern "C" fn writes_numbers(i: u64) -> ! {
    let mut random = Random(77 + i as u32);
    let mut buf = [0u8; MUCH];
    let each = NUMBERS_EACH.load(Ordering::Relaxed);
    let (mut next, end) = (i as u32 * each, (i as u32 + 1) * each);
    while next < end {
        let count = (1 + random.below(MUCH as u32 / 4)).min(end - next);
        let part = &mut buf[..4 * count as usize];
        for (word, number) in part.chunks_exact_mut(4).zip(next..) {
            word.copy_from_slice(&number.to_le_bytes());
        }
        let n = sys::write_to(own_writer(i as usize), part);
        if n != part.len() as i64 {
            fail("many: write", n);
        }
        next += count;
    }
    sys::close(own_writer(i as usize));
    thread::exit()
}

/// Reads whole numbers, as only such are ever written, until the last writer has closed.
extern "C" fn reads_numbers(i: u64) -> ! {
    let mut random = Random(99 + i as u32);
    let mut buf = [0u8; MUCH];
    loop {
        let len = 4 * (1 + random.below(MUCH as u32 / 4)) as usize;
        let n = sys::read(own_reader(i as usize), &mut buf[..len]);
        if n == 0 {
            break;
        }
        if n < 0 || n % 4 != 0 {
            fail("many: read", n);
        }
        for word in buf[..n as usize].chunks_exact(4) {
            let number = word.iter().rev().fold(0, |n, &b| n << 8 | u32::from(b));
            let bit = 1 << (number % 32);
            let Some(bits) = ARRIVED.get(number as usize / 32) else {
                fail("many: made up", number.into());
            };
            if bits.fetch_or(bit, Ordering::Relaxed) & bit != 0 {
                fail("many: twice", number.into());
            }
        }
        TOTAL.fetch_add(n as u32 / 4, Ordering::Relaxed);
    }
    sys::close(own_reader(i as usize));
    thread::exit()
}

/// Every number arrives, and once. Each side closes its descriptors one by one.
fn many(each: u32) -> i64 {
    let each = each.min(NUMBERS as u32);
    NUMBERS_EACH.store(each, Ordering::Relaxed);
    expect!(1, new_pipe(), Ok((R, W)));
    for i in 0..SIDE {
        expect!(2, sys::dup(R, own_reader(i)), own_reader(i) as i64);
        expect!(3, sys::dup(W, own_writer(i)), own_writer(i) as i64);
    }
    expect!(4, (sys::close(R), sys::close(W)), (0, 0));
    for i in 0..SIDE {
        start(i, reads_numbers, i as u64);
        start(SIDE + i, writes_numbers, i as u64);
    }
    for id in &IDS[..2 * SIDE] {
        thread::join(id);
    }
    // None twice, and this many.
    expect!(5, TOTAL.load(Ordering::Relaxed), SIDE as u32 * each);
    0
}

const ENDED_BY_EXIT: i64 = 5;
const ENDED_BY_EXEC: i64 = 9;

/// Both only come back when their process is alive and the pipe has changed.
extern "C" fn reads_forever(fd: u64) -> ! {
    fail("a read came back", sys::read(fd, &mut [0; 64]))
}

extern "C" fn writes_forever(fd: u64) -> ! {
    fail("a write came back", sys::write_to(fd, &[b'!'; PIECE]))
}

/// Ends the calling process, or waits for the kernel to; `exec` runs `piper NEXT`.
fn finish(how: &[u8], next: &[u8]) -> i64 {
    match how {
        b"exit" => return ENDED_BY_EXIT,
        b"fault" => {
            if let Ok(page) = Mapping::new(1) {
                sys::unmap(page.address(), page.bytes());
                page.get(0);
            }
        }
        b"exec" => {
            sys::exec("/bin/piper", next);
        }
        _ => loop {
            sys::sleep_ms(1000);
        },
    }
    3
}

/// Fills an empty pipe.
fn fill_pipe(w: u64) -> i64 {
    let mut data = [0u8; CAPACITY];
    fill(&mut data, 0);
    sys::write_to(w, &data)
}

/// Whether the pipe holds what [`fill_pipe`] wrote, which this reads.
fn still_full(r: u64) -> bool {
    let mut buf = [0u8; CAPACITY];
    read_full(r, &mut buf) == CAPACITY as i64 && is_pattern(&buf, 0)
}

/// One process with all ends, and two threads asleep at each side.
fn end(how: &[u8]) -> i64 {
    expect!(1, new_pipe(), Ok((3, 4)));
    expect!(2, new_pipe(), Ok((5, 6)));
    expect!(3, fill_pipe(6), CAPACITY as i64);
    for i in 0..2 {
        start(i, reads_forever, 3);
        start(2 + i, writes_forever, 6);
    }
    sys::sleep_ms(50);
    eprintln!("piper: asleep");
    finish(how, b"piper\0after\0")
}

/// The new program in place of `end`: it has the pipes, and nobody else is at them.
fn after() -> i64 {
    let mut buf = [0u8; 64];
    expect!(1, sys::write_to(4, b"alone"), 5);
    expect!(2, sys::read(3, &mut buf), 5);
    expect!(3, still_full(5), true);
    expect!(4, sys::close(6), 0);
    expect!(5, sys::read(5, &mut buf), 0);
    ENDED_BY_EXEC
}

/// Asleep in the parent of `shared` before its child is, on the pipe both have both ends of.
extern "C" fn survives_reading(fd: u64) -> ! {
    let mut buf = [0u8; 64];
    let n = sys::read(fd, &mut buf);
    if n != 5 || &buf[..5] != b"alive" {
        fail("the surviving reader got", n);
    }
    thread::exit()
}

extern "C" fn survives_writing(fd: u64) -> ! {
    let n = sys::write_to(fd, &[b'+'; PIECE]);
    if n != PIECE as i64 {
        fail("the surviving writer got", n);
    }
    thread::exit()
}

/// Asleep in the parent until the child, which has the only other end, is gone.
extern "C" fn reads_to_the_end(fd: u64) -> ! {
    let n = sys::read(fd, &mut [0; 64]);
    if n != 0 {
        fail("no end of the data but", n);
    }
    thread::exit()
}

extern "C" fn writes_to_the_end(fd: u64) -> ! {
    let n = sys::write_to(fd, &[0; MUCH]);
    if n != CAPACITY as i64 {
        fail("a broken write gave", n);
    }
    let n = sys::write_to(fd, b"x");
    if n != sys::EPIPE {
        fail("no EPIPE but", n);
    }
    thread::exit()
}

/// A child ends while its threads sleep at pipes it shares with this process.
fn shared(how: &[u8]) -> i64 {
    // The child has the only end to read of `empty` and of `down`, and the only one to write of
    // `full` and of `up`. Of the other two both have both.
    let mut pipes = [(0, 0); 7];
    for pipe in &mut pipes {
        let Ok(new) = new_pipe() else { return 1 };
        *pipe = new;
    }
    let [empty, full, up, down, both_empty, both_full, ready] = pipes;
    expect!(2, fill_pipe(full.1), CAPACITY as i64);
    expect!(3, fill_pipe(both_full.1), CAPACITY as i64);
    // First in line at the pipes the child will sleep at too.
    start(0, survives_reading, both_empty.0);
    start(1, survives_writing, both_full.1);
    sys::sleep_ms(20);

    let child = sys::fork();
    if child == 0 {
        for fd in [empty.1, full.0, up.0, down.1, ready.0] {
            sys::close(fd);
        }
        start(4, reads_forever, empty.0);
        start(5, writes_forever, full.1);
        start(6, reads_forever, both_empty.0);
        start(7, writes_forever, both_full.1);
        sys::sleep_ms(50);
        sys::write_to(ready.1, b"r");
        if how != b"kill" {
            sys::sleep_ms(20); // until the parent's threads sleep as well
        }
        sys::exit(finish(how, b"piper\0quit\0"));
    }
    expect!(4, child > 0, true);
    for fd in [empty.0, full.1, up.1, down.0, ready.1] {
        expect!(5, sys::close(fd), 0);
    }
    start(2, reads_to_the_end, up.0);
    start(3, writes_to_the_end, down.1);
    expect!(6, sys::read(ready.0, &mut [0; 1]), 1);
    sys::sleep_ms(10);
    eprintln!("piper: asleep");
    let Ok((_, status)) = sys::wait(child) else {
        return 7;
    };
    let right = match how {
        b"exit" => sys::exited(status) == Some(ENDED_BY_EXIT as u8),
        b"exec" => sys::exited(status) == Some(ENDED_BY_EXEC as u8),
        _ => sys::killed(status),
    };
    expect!(8, (right, status), (true, status));
    thread::join(&IDS[2]);
    thread::join(&IDS[3]);

    let mut buf = [0u8; PIECE];
    expect!(9, sys::write_to(empty.1, b"x"), sys::EPIPE);
    expect!(10, still_full(full.0), true);
    expect!(11, sys::read(full.0, &mut buf), 0);
    // These go on, without anything from the child's threads.
    expect!(12, sys::write_to(both_empty.1, b"alive"), 5);
    thread::join(&IDS[0]);
    expect!(13, still_full(both_full.0), true);
    expect!(14, read_full(both_full.0, &mut buf), PIECE as i64);
    expect!(15, buf == [b'+'; PIECE], true);
    thread::join(&IDS[1]);
    expect!(16, sys::close(both_full.1), 0);
    expect!(17, sys::read(both_full.0, &mut buf), 0);
    0
}

/// A child writes to another until the kernel kills one of them. The other must notice and end.
fn pair() -> i64 {
    let Ok((r, w)) = new_pipe() else { return 1 };
    let writer = sys::fork();
    if writer == 0 {
        sys::close(r);
        let mut data = [0u8; MUCH];
        fill(&mut data, 0);
        loop {
            match sys::write_to(w, &data) {
                n if n == MUCH as i64 => {}
                // Some pieces were in before the reader died.
                n if n == sys::EPIPE || n > 0 && n % PIECE as i64 == 0 => break,
                n => fail("pair: write", n),
            }
        }
        expect!(2, sys::write_to(w, b"x"), sys::EPIPE);
        sys::exit(0);
    }
    let reader = sys::fork();
    if reader == 0 {
        sys::close(w);
        let mut buf = [0u8; 5001];
        let mut at = 0;
        loop {
            match sys::read(r, &mut buf) {
                0 => sys::exit(0),
                n if n > 0 => {
                    for &b in &buf[..n as usize] {
                        if b != pattern(at) {
                            fail("pair: wrong byte at", at as i64);
                        }
                        at = (at + 1) % MUCH;
                    }
                }
                n => fail("pair: read", n),
            }
        }
    }
    expect!(3, writer > 0 && reader > 0, true);
    expect!(4, (sys::close(r), sys::close(w)), (0, 0));
    eprintln!("piper: streaming");
    let (Ok((_, a)), Ok((_, b))) = (sys::wait(writer), sys::wait(reader)) else {
        return 5;
    };
    let one = sys::killed(a) && b == 0 || sys::killed(b) && a == 0;
    expect!(6, (one, a, b), (true, a, b));
    0
}

/// The kernel takes all memory after the first line, and gives it back after the second.
fn refused() -> i64 {
    // The first line's own needs are met now.
    eprintln!("piper: ready");
    loop {
        match new_pipe() {
            Ok(ends) => expect!(1, (ends, sys::close(3), sys::close(4)), ((3, 4), 0, 0)),
            Err(e) => {
                expect!(2, e, sys::ENOMEM);
                break;
            }
        }
        sys::sleep_ms(1);
    }
    for fd in 3..64 {
        expect!(3, mode(fd), Err(sys::EBADF));
    }
    eprintln!("piper: refused");
    loop {
        match new_pipe() {
            Ok(ends) => {
                expect!(4, ends, (3, 4));
                return 0;
            }
            Err(e) => expect!(5, e, sys::ENOMEM),
        }
        sys::sleep_ms(1);
    }
}
