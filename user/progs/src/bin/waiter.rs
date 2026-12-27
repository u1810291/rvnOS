//! The `wait` call, for the kernel's tests (kernel/src/fstest.rs). The exit code is 0, or names
//! the failing check.
//!
//! * `waiter status`, `sleep`, `errors`: each checks itself.
//! * `waiter killed`: starts `/bin/spin`, which the kernel kills.
//! * `waiter hang`: waits for `/bin/spin` until the kernel kills this process.
//! * `waiter orphans`: exits with finished and running children it never waits for.
//! * `waiter storm`: starts programs without waiting until refused, then waits for all.
//! * `waiter race`: many children that end while their parent enters `wait`.

#![no_std]
#![no_main]

use ulib::{println, sys};

ulib::entry!(main);

/// Addresses the kernel must refuse to copy to: nothing mapped, and kernel memory.
const UNMAPPED: u64 = ulib::fb::BASE;
const KERNEL: u64 = 0xffff_0000_0040_0000;
/// More children than the process table can hold.
const MOST: usize = 300;

macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            println!("wait check {} failed: got {got:?}, want {want:?}", $code);
            return $code;
        }
    }};
}

fn main() -> i64 {
    match ulib::args().nth(1) {
        Some(b"status") => status(),
        Some(b"sleep") => sleep(),
        Some(b"errors") => errors(),
        Some(b"killed") => killed(),
        Some(b"hang") => hang(),
        Some(b"orphans") => orphans(),
        Some(b"storm") => storm(),
        Some(b"race") => race(),
        _ => 2,
    }
}

/// `args exit CODE MS`: ends with `code` after `ms` milliseconds.
fn start(code: &[u8], ms: &[u8]) -> i64 {
    let mut block = [0u8; 64];
    let mut len = 0;
    for word in [&b"args"[..], b"exit", code, ms] {
        block[len..len + word.len()].copy_from_slice(word);
        len += word.len() + 1;
    }
    sys::spawn("/bin/args", &block[..len])
}

/// Sleeps in `wait` for the child `pid`; its status word.
fn take(pid: i64) -> Result<u32, i64> {
    let (got, status) = sys::wait(pid)?;
    if got as i64 == pid {
        Ok(status)
    } else {
        Err(0)
    }
}

fn status() -> i64 {
    for (at, (code, seen)) in [(&b"0"[..], 0u8), (b"7", 7), (b"255", 255), (b"259", 3)]
        .into_iter()
        .enumerate()
    {
        let status = take(start(code, b"0"));
        expect!(10 + at as i64, status.map(sys::exited), Ok(Some(seen)));
        expect!(20 + at as i64, status, Ok(u32::from(seen) << 8));
    }
    let status = take(sys::spawn("/bin/crash", b""));
    expect!(1, status, Ok(9));
    expect!(2, status.map(sys::killed), Ok(true));
    expect!(3, status.map(sys::exited), Ok(None));
    0
}

fn sleep() -> i64 {
    // The parent is asleep before the child ends.
    let started = sys::clock_ticks();
    let child = start(b"5", b"300");
    expect!(1, take(child), Ok(5 << 8));
    let ms = (sys::clock_ticks() - started) * 1000 / sys::clock_frequency();
    expect!(2, ms >= 300, true);
    // The child has finished before the parent asks.
    let child = start(b"6", b"0");
    sys::sleep_ms(300);
    expect!(3, sys::try_wait(child), Ok(Some((child as u64, 6 << 8))));
    // Several, each reported once.
    let mut children = [(0i64, false); 8];
    for (i, child) in children.iter_mut().enumerate() {
        let code = [b'0' + i as u8];
        child.0 = start(&code, if i % 2 == 0 { b"100" } else { b"0" });
        expect!(4, child.0 > 0, true);
    }
    for _ in 0..children.len() {
        let Ok((pid, status)) = sys::wait(sys::ANY) else {
            return 5;
        };
        let Some(i) = children.iter().position(|c| c.0 == pid as i64 && !c.1) else {
            return 6;
        };
        children[i].1 = true;
        expect!(7, status, (i as u32) << 8);
    }
    expect!(8, sys::wait(sys::ANY), Err(sys::ECHILD));
    // One child in particular, while another ends first.
    let (slow, fast) = (start(b"1", b"300"), start(b"2", b"50"));
    expect!(9, take(slow), Ok(1 << 8));
    expect!(10, take(fast), Ok(2 << 8));
    expect!(11, sys::wait(sys::ANY), Err(sys::ECHILD));
    0
}

fn errors() -> i64 {
    let any = sys::ANY as u64;
    for flags in [2, 3, u64::MAX] {
        expect!(1, sys::wait_raw(any, 0, flags), sys::EINVAL);
    }
    for pid in [0, -2, i64::MIN] {
        expect!(2, sys::wait_raw(pid as u64, 0, 0), sys::EINVAL);
    }
    // No children; no such process; itself; a process that is not its child.
    for pid in [sys::ANY, 999_999, sys::getpid() as i64, 1, i64::MAX] {
        expect!(3, sys::wait(pid), Err(sys::ECHILD));
        expect!(4, sys::try_wait(pid), Err(sys::ECHILD));
    }
    let child = start(b"4", b"200");
    expect!(5, sys::try_wait(child), Ok(None));
    expect!(6, sys::try_wait(sys::ANY), Ok(None));
    expect!(7, sys::wait(child + 1000), Err(sys::ECHILD));
    sys::sleep_ms(500);
    // A status address that cannot be written leaves the child waitable.
    let code = errors as fn() -> i64 as usize as u64;
    for bad in [UNMAPPED, KERNEL, u64::MAX, code] {
        expect!(8, sys::wait_raw(child as u64, bad, 0), sys::EFAULT);
    }
    let mut bytes = [0u8; 8];
    let unaligned = bytes[1..].as_mut_ptr() as u64;
    expect!(9, sys::wait_raw(child as u64, unaligned, 1), child);
    // The kernel wrote into `bytes`: the compiler must not assume it is still zero.
    let bytes = core::hint::black_box(bytes);
    expect!(10, bytes[1..5] == (4u32 << 8).to_le_bytes(), true);
    expect!(11, sys::wait(child), Err(sys::ECHILD));
    // Status not wanted.
    let child = start(b"0", b"0");
    expect!(12, sys::wait_raw(any, 0, 0), child);
    expect!(13, sys::wait(sys::ANY), Err(sys::ECHILD));
    0
}

fn killed() -> i64 {
    expect!(1, take(sys::spawn("/bin/spin", b"")), Ok(9));
    0
}

fn hang() -> i64 {
    let _ = take(sys::spawn("/bin/spin", b""));
    1 // the kernel kills this process first
}

fn orphans() -> i64 {
    for _ in 0..3 {
        expect!(1, start(b"0", b"0") > 0, true);
    }
    for _ in 0..2 {
        expect!(2, start(b"0", b"1500") > 0, true);
    }
    sys::sleep_ms(500);
    0
}

fn storm() -> i64 {
    let mut children = 0usize;
    let refused = loop {
        let r = sys::spawn("/bin/code1", b"");
        if r < 0 {
            break r;
        }
        children += 1;
        expect!(1, children <= MOST, true);
    };
    println!("waiter: {children} programs started before errno {refused}");
    // The table stays full meanwhile: the kernel tries its own `spawn`.
    sys::sleep_ms(300);
    expect!(2, refused == sys::EAGAIN || refused == sys::ENOMEM, true);
    expect!(3, children >= 100, true);
    for _ in 0..children {
        expect!(4, sys::wait(sys::ANY).map(|w| w.1), Ok(11 << 8));
    }
    expect!(5, sys::wait(sys::ANY), Err(sys::ECHILD));
    // And it can start programs again.
    expect!(6, take(sys::spawn("/bin/code1", b"")), Ok(11 << 8));
    0
}

fn race() -> i64 {
    for _ in 0..200 {
        let mut children = [0i64; 4];
        for child in &mut children {
            *child = sys::spawn("/bin/code1", b"");
            expect!(1, *child > 0, true);
        }
        // One by pid, the rest as they come.
        expect!(2, take(children[3]), Ok(11 << 8));
        for _ in 0..3 {
            expect!(3, sys::wait(sys::ANY).map(|w| w.1), Ok(11 << 8));
        }
    }
    expect!(4, sys::wait(sys::ANY), Err(sys::ECHILD));
    0
}
