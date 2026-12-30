//! Starts other programs with the `spawn` call, for the kernel's tests (kernel/src/fstest.rs).
//! What is on the disk: scripts/make-root-image.sh.
//!
//! * `spawner one`: starts `args exit 7`, waits for it and exits with 0 if it ended so.
//! * `spawner errors`: every refused call; the exit code names the failing check.
//! * `spawner eagain`: run while the kernel holds every other ASID.
//! * `spawner enomem`: run while the kernel holds most of the memory.

#![no_std]
#![no_main]

use ulib::{println, sys};

ulib::entry!(main);

/// Addresses the kernel must refuse to copy from: nothing mapped, and kernel memory.
const UNMAPPED: u64 = ulib::fb::BASE;
const KERNEL: u64 = 0xffff_0000_0040_0000;

/// Exits with a code of its own when a check fails, so the kernel's row shows which.
macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            println!("spawn check {} failed: got {got:?}, want {want:?}", $code);
            return $code;
        }
    }};
}

fn main() -> i64 {
    match ulib::args().nth(1) {
        Some(b"one") => one(),
        Some(b"errors") => errors(),
        Some(b"eagain") => {
            expect!(1, sys::spawn("/bin/args", b""), sys::EAGAIN);
            0
        }
        Some(b"enomem") => {
            expect!(1, sys::spawn("/bin/big", b""), sys::ENOMEM);
            0
        }
        _ => 2,
    }
}

fn one() -> i64 {
    // The child stays long enough for the kernel to see its name.
    let child = sys::spawn("/bin/args", b"/bin/args\0exit\x007\x00500\0");
    expect!(1, child > 0, true);
    expect!(2, sys::wait(child), Ok((child as u64, 7 << 8)));
    0
}

fn errors() -> i64 {
    let none = b"";
    expect!(1, sys::spawn("/nothing", none), sys::ENOENT);
    expect!(2, sys::spawn("", none), sys::ENOENT);
    expect!(3, sys::spawn("/hello.txt/x", none), sys::ENOTDIR);
    expect!(4, sys::spawn("/dir", none), sys::EISDIR);
    expect!(5, sys::spawn("bin/args", none), sys::EINVAL);
    expect!(6, sys::spawn("/bin/args\0", none), sys::EINVAL);
    expect!(7, sys::spawn("/link", none), sys::EOPNOTSUPP);
    let path = "/bin/args";
    let (at, len) = (path.as_ptr() as u64, path.len() as u64);
    let long = [b'/'; 4097];
    expect!(
        8,
        sys::spawn_raw(long.as_ptr() as u64, 4097, 0, 0),
        sys::ENAMETOOLONG
    );
    for bad in [UNMAPPED, KERNEL, u64::MAX] {
        expect!(9, sys::spawn_raw(bad, len, 0, 0), sys::EFAULT);
        expect!(10, sys::spawn_raw(at, len, bad, 2), sys::EFAULT);
    }
    // Arguments: too many, too long, not NUL-terminated.
    expect!(11, sys::spawn(path, &[0; 65]), sys::E2BIG);
    expect!(12, sys::spawn(path, b"args\0unterminated"), sys::EINVAL);
    for too_long in [16 * 1024 + 1, u64::MAX] {
        expect!(13, sys::spawn_raw(at, len, UNMAPPED, too_long), sys::E2BIG);
    }
    // Without an x bit, not even for user 0.
    expect!(24, sys::spawn("/hello.txt", none), sys::EACCES);
    // Not loadable programs.
    for (code, bad) in [
        (20, "/bin/notelf"),
        (21, "/bin/truncated"),
        (22, "/bin/wx"),
        (23, "/bin/huge"),
        (25, "/empty"),
    ] {
        expect!(code, sys::spawn(bad, none), sys::ENOEXEC);
    }
    0
}
