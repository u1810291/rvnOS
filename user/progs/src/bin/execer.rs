//! The `exec` call, for the kernel's tests (kernel/src/fstest/exec.rs). The exit code is 0, or
//! names the failing check.
//!
//! * `execer basic`: a child calls `exec` on `/bin/args` with 64 arguments; same pid, status 0.
//! * `execer files`: an open file keeps its descriptor and offset in the next program.
//! * `execer errors`: every refused call leaves memory, files and framebuffer as they were;
//!   `errors-eagain` and `errors-enomem` do so while the kernel holds ASIDs or memory.
//! * `execer watch`: checks its own memory until killed, while others call `exec`.
//! * `execer fb`: takes the framebuffer and calls `exec` on `/bin/touch`; `execer claim` only
//!   takes it.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU64, Ordering};

use ulib::fb::Framebuffer;
use ulib::{println, sys};

ulib::entry!(main);

/// Addresses the kernel must refuse to copy from: nothing mapped (and not the framebuffer's),
/// and kernel memory.
const UNMAPPED: u64 = 0x80_4000_0000;
const KERNEL: u64 = 0xffff_0000_0040_0000;
/// The pixel colour a mapped framebuffer keeps through refused calls.
const COLOR: u32 = 0x0012_3456;
/// Where `execer` reads before an `exec`, in `/pattern.bin`.
const READ: usize = 100;

macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            println!("exec check {} failed: got {got:?}, want {want:?}", $code);
            return $code;
        }
    }};
}

/// A block of NUL-terminated arguments without an allocator.
struct Block {
    bytes: [u8; 1024],
    len: usize,
}

impl Block {
    fn new(words: &[&[u8]]) -> Self {
        let mut block = Self {
            bytes: [0; 1024],
            len: 0,
        };
        for word in words {
            block.push(word);
        }
        block
    }

    fn push(&mut self, word: &[u8]) {
        self.bytes[self.len..self.len + word.len()].copy_from_slice(word);
        self.len += word.len() + 1;
    }

    fn push_decimal(&mut self, mut n: u64) {
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        loop {
            at -= 1;
            digits[at] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        self.push(&digits[at..]);
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

fn main() -> i64 {
    match ulib::args().nth(1) {
        Some(b"basic") => basic(),
        Some(b"basic-child") => basic_child(),
        Some(b"files") => files(),
        Some(b"files-child") => files_child(),
        Some(b"errors") => errors(refusals),
        Some(b"errors-eagain") => errors(eagain),
        Some(b"errors-enomem") => errors(enomem),
        Some(b"watch") => watch(),
        Some(b"fb") => fb(),
        Some(b"claim") => i64::from(Framebuffer::map().is_err()),
        _ => 2,
    }
}

fn basic() -> i64 {
    let child = sys::spawn("/bin/execer", b"execer\0basic-child\0");
    expect!(1, child > 0, true);
    // The child has ended, under its new name, before it is waited for: the kernel looks.
    sys::sleep_ms(1000);
    expect!(2, sys::wait(child), Ok((child as u64, 0)));
    expect!(3, sys::wait(sys::ANY), Err(sys::ECHILD));
    0
}

/// `args full`'s 64 arguments (user/progs/src/bin/args.rs).
fn basic_child() -> i64 {
    let mut args = Block::new(&[
        b"/bin/args",
        b"full",
        b"",
        b" two  spaces and one at each end ",
    ]);
    for i in 4..64u64 {
        let mut word = *b"arg-00";
        let len = if i < 10 {
            word[4] = b'0' + i as u8;
            5
        } else {
            word[4] = b'0' + (i / 10) as u8;
            word[5] = b'0' + (i % 10) as u8;
            6
        };
        args.push(&word[..len]);
    }
    let error = sys::exec("/bin/args", args.bytes());
    println!("execer: exec returned {error}");
    1
}

/// Byte `i` of `/pattern.bin` (tools/ext2-common.sh).
fn pattern(i: usize) -> u8 {
    (i * 7 + i / 251) as u8
}

/// Reads the next `READ` bytes of `fd` and compares them with the file's from `from` on.
fn reads(fd: u64, from: usize) -> bool {
    let mut buf = [0u8; READ];
    sys::read(fd, &mut buf) == READ as i64
        && buf.iter().enumerate().all(|(i, &b)| b == pattern(from + i))
}

fn files() -> i64 {
    let fd = sys::open("/pattern.bin");
    expect!(1, fd >= 0, true);
    expect!(2, reads(fd as u64, 0), true);
    let mut args = Block::new(&[b"execer", b"files-child"]);
    args.push_decimal(fd as u64);
    args.push_decimal(sys::getpid());
    let error = sys::exec("/bin/execer", args.bytes());
    println!("execer: exec returned {error}");
    3
}

fn files_child() -> i64 {
    let mut args = ulib::args().skip(2);
    let (Some(fd), Some(pid)) = (
        args.next().and_then(ulib::decimal),
        args.next().and_then(ulib::decimal),
    ) else {
        return 10;
    };
    expect!(11, sys::getpid(), pid);
    expect!(12, sys::lseek(fd, 0, sys::SEEK_CUR), READ as i64);
    expect!(13, reads(fd, READ), true);
    // The table itself stayed: the next descriptor is another one.
    let second = sys::open("/pattern.bin");
    expect!(14, second >= 0 && second as u64 != fd, true);
    expect!(15, sys::close(fd), 0);
    expect!(16, sys::close(second as u64), 0);
    0
}

static MEMORY: [AtomicU64; 4096] = [const { AtomicU64::new(0) }; 4096];

fn word(i: usize, seed: u64) -> u64 {
    (i as u64 ^ seed).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// What a refused `exec` must leave alone.
struct Kept {
    stack: [u64; 512],
    fd: u64,
    fb: Option<Framebuffer>,
}

impl Kept {
    fn new() -> Result<Self, i64> {
        for (i, w) in MEMORY.iter().enumerate() {
            w.store(word(i, 1), Ordering::Relaxed);
        }
        let mut stack = [0; 512];
        for (i, w) in stack.iter_mut().enumerate() {
            *w = word(i, 2);
        }
        let fd = sys::open("/pattern.bin");
        if fd < 0 || !reads(fd as u64, 0) {
            return Err(40);
        }
        let fb = match Framebuffer::map() {
            Ok(mut fb) => {
                fb.fill_rect(0, 0, 1, 1, COLOR);
                Some(fb)
            }
            Err(sys::ENODEV) => None,
            Err(_) => return Err(41),
        };
        Ok(Self {
            stack: core::hint::black_box(stack),
            fd: fd as u64,
            fb,
        })
    }

    fn intact(&self) -> bool {
        let fd = self.fd;
        MEMORY
            .iter()
            .enumerate()
            .all(|(i, w)| w.load(Ordering::Relaxed) == word(i, 1))
            && core::hint::black_box(&self.stack)
                .iter()
                .enumerate()
                .all(|(i, &w)| w == word(i, 2))
            && sys::lseek(fd, 0, sys::SEEK_CUR) == READ as i64
            && reads(fd, READ)
            && sys::lseek(fd, READ as i64, sys::SEEK_SET) == READ as i64
            && self
                .fb
                .as_ref()
                .is_none_or(|fb| fb.pixel(0, 0) == Some(COLOR) && fb.flush(0, 0, 1, 1) == 0)
    }
}

/// A refused call: the errno, then everything still in place.
macro_rules! refused {
    ($kept:expr, $code:expr, $call:expr, $errno:expr) => {{
        expect!($code, $call, $errno);
        expect!($code + 100, $kept.intact(), true);
    }};
}

fn errors(checks: fn(&Kept) -> i64) -> i64 {
    let kept = match Kept::new() {
        Ok(kept) => kept,
        Err(code) => return code,
    };
    expect!(42, kept.intact(), true);
    checks(&kept)
}

fn refusals(kept: &Kept) -> i64 {
    let none = b"";
    refused!(kept, 1, sys::exec("/nothing", none), sys::ENOENT);
    refused!(kept, 2, sys::exec("", none), sys::ENOENT);
    refused!(kept, 3, sys::exec("/hello.txt/x", none), sys::ENOTDIR);
    refused!(kept, 4, sys::exec("/dir", none), sys::EISDIR);
    refused!(kept, 5, sys::exec("bin/args", none), sys::EINVAL);
    refused!(kept, 6, sys::exec("/bin/args\0", none), sys::EINVAL);
    refused!(kept, 7, sys::exec("/link", none), sys::EOPNOTSUPP);
    let path = "/bin/args";
    let (at, len) = (path.as_ptr() as u64, path.len() as u64);
    let long = [b'/'; 4097];
    refused!(
        kept,
        8,
        sys::exec_raw(long.as_ptr() as u64, 4097, 0, 0),
        sys::ENAMETOOLONG
    );
    for bad in [UNMAPPED, KERNEL, u64::MAX] {
        refused!(kept, 9, sys::exec_raw(bad, len, 0, 0), sys::EFAULT);
        refused!(kept, 10, sys::exec_raw(at, len, bad, 2), sys::EFAULT);
    }
    refused!(kept, 11, sys::exec(path, &[0; 65]), sys::E2BIG);
    refused!(
        kept,
        12,
        sys::exec(path, b"args\0unterminated"),
        sys::EINVAL
    );
    for too_long in [16 * 1024 + 1, u64::MAX] {
        refused!(
            kept,
            13,
            sys::exec_raw(at, len, UNMAPPED, too_long),
            sys::E2BIG
        );
    }
    // Without an x bit, not even for user 0.
    refused!(kept, 24, sys::exec("/hello.txt", none), sys::EACCES);
    for (code, bad) in [
        (20, "/bin/notelf"),
        (21, "/bin/truncated"),
        (22, "/bin/wx"),
        (23, "/bin/huge"),
        (25, "/empty"),
    ] {
        refused!(kept, code, sys::exec(bad, none), sys::ENOEXEC);
    }
    0
}

fn eagain(kept: &Kept) -> i64 {
    refused!(kept, 1, sys::exec("/bin/args", b""), sys::EAGAIN);
    0
}

fn enomem(kept: &Kept) -> i64 {
    refused!(kept, 1, sys::exec("/bin/big", b""), sys::ENOMEM);
    0
}

fn watch() -> i64 {
    let seed = sys::getpid();
    for (i, w) in MEMORY.iter().enumerate() {
        w.store(word(i, seed), Ordering::Relaxed);
    }
    let mut stack = [0u64; 512];
    for (i, w) in stack.iter_mut().enumerate() {
        *w = word(i, !seed);
    }
    let stack = core::hint::black_box(stack);
    let tenth = sys::clock_frequency() / 10;
    let started = sys::clock_ticks();
    let mut next = started;
    // The kernel kills this long before the end.
    while sys::clock_ticks() - started < 1000 * tenth {
        let memory = MEMORY
            .iter()
            .enumerate()
            .all(|(i, w)| w.load(Ordering::Relaxed) == word(i, seed));
        let kept = core::hint::black_box(&stack)
            .iter()
            .enumerate()
            .all(|(i, &w)| w == word(i, !seed));
        if !memory || !kept {
            println!("execer: memory changed (bss {memory}, stack {kept})");
            return 9;
        }
        if sys::clock_ticks() >= next {
            next += tenth;
            sys::write(b".");
        }
        sys::yield_now();
    }
    8
}

fn fb() -> i64 {
    // Nothing is written here: the kernel takes the first output to be the new program's.
    let Ok(mut fb) = Framebuffer::map() else {
        return 1;
    };
    fb.fill_rect(0, 0, 1, 1, COLOR);
    expect!(2, fb.flush(0, 0, 1, 1), 0);
    let error = sys::exec("/bin/touch", b"");
    println!("execer: exec returned {error}");
    3
}
