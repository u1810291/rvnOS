//! The `map` and `unmap` calls, for the kernel's tests (kernel/src/fstest/map.rs). The exit code
//! is 0, or names the failing check.
//!
//! * `mapper basic`: zeroed, usable, apart from each other; the limit and what is past it.
//! * `mapper errors`: every refusal, with nothing changed; `fb_map` near the window.
//! * `mapper partial`: unmapping parts of a mapping.
//! * `mapper faults`: each access to what is not mapped kills, or gives `EFAULT`.
//! * `mapper fork`: the child has a copy of each mapping; both write and unmap.
//! * `mapper exec`: the new program has none.
//! * `mapper churn N`: N rounds of map, partial unmap, fork and unmap.
//! * `mapper hold [sleep]`: 32 MiB mapped and written, then exit (or sleep).
//! * `mapper oom`: run while the kernel takes the memory.
//! * `mapper fb-wait N`: the framebuffer is free as soon as `wait` returns its owner.
//! * `mapper fb-hold [sleep]`: claims the framebuffer, then exits (or sleeps).

#![no_std]
#![no_main]

use core::hint::black_box;

use ulib::fb;
use ulib::mem::Mapping;
use ulib::{println, sys};

ulib::entry!(main);

const PAGE: u64 = 4096;
/// Words per page.
const WORDS: usize = 512;
const MIB: u64 = 1 << 20;
/// The most a process may have mapped, and the size of the window.
const LIMIT: u64 = 32 * MIB;
const WINDOW: u64 = 256 * MIB;
/// Nothing of a program is here.
const NOWHERE: u64 = 0x80_4000_0000;

macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            println!("map check {} failed: got {got:?}, want {want:?}", $code);
            return $code;
        }
    }};
}

macro_rules! mapped {
    ($code:expr, $len:expr) => {
        match Mapping::new($len) {
            Ok(m) => m,
            Err(e) => {
                println!("map check {} failed: errno {e}", $code);
                return $code;
            }
        }
    };
}

fn word(i: usize, seed: u64) -> u64 {
    (i as u64 ^ seed << 40).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1
}

/// Writes one word of every page of `pages` (0 = all of the mapping).
fn fill(m: &Mapping, seed: u64) {
    for i in (0..m.words()).step_by(WORDS) {
        m.set(i + i / WORDS % WORDS, word(i, seed));
    }
}

fn holds(m: &Mapping, seed: u64) -> bool {
    (0..m.words())
        .step_by(WORDS)
        .all(|i| m.get(i + i / WORDS % WORDS) == word(i, seed))
}

fn zero(m: &Mapping) -> bool {
    (0..m.words()).all(|i| m.get(i) == 0)
}

fn main() -> i64 {
    let count = ulib::args().nth(2).and_then(ulib::decimal).unwrap_or(0);
    let sleep = ulib::args().nth(2) == Some(b"sleep");
    match ulib::args().nth(1) {
        Some(b"basic") => basic(),
        Some(b"errors") => errors(),
        Some(b"partial") => partial(),
        Some(b"faults") => faults(),
        Some(b"fork") => forks(),
        Some(b"exec") => exec(),
        Some(b"after") => after(count),
        Some(b"churn") => churn(count),
        Some(b"hold") => hold(sleep),
        Some(b"oom") => oom(),
        Some(b"fb-wait") => fb_wait(count),
        Some(b"fb-hold") => fb_hold(sleep),
        Some(b"fb-exec") => match fb::Framebuffer::map() {
            Ok(_) => 0,
            Err(e) => -e,
        },
        _ => 2,
    }
}

/// Whether the two mappings have an unmapped page between them.
fn apart(a: &Mapping, b: &Mapping) -> bool {
    a.address() + a.bytes() + PAGE <= b.address() || b.address() + b.bytes() + PAGE <= a.address()
}

fn basic() -> i64 {
    let one = mapped!(1, 1);
    expect!(2, (one.bytes(), one.address() % PAGE), (PAGE, 0));
    let three = mapped!(3, 2 * PAGE + 1);
    expect!(4, three.bytes(), 3 * PAGE);
    let big = mapped!(5, 4 * MIB);
    expect!(6, zero(&one) && zero(&three) && zero(&big), true);
    for i in 0..big.words() {
        big.set(i, word(i, 1));
    }
    fill(&one, 2);
    fill(&three, 3);
    expect!(7, (0..big.words()).all(|i| big.get(i) == word(i, 1)), true);
    expect!(8, holds(&one, 2) && holds(&three, 3), true);
    expect!(
        9,
        apart(&one, &three) && apart(&one, &big) && apart(&three, &big),
        true
    );
    // The limit: everything that is left, and not a page more.
    let rest = LIMIT - one.bytes() - three.bytes() - big.bytes();
    let all = mapped!(10, rest);
    fill(&all, 4);
    expect!(11, holds(&all, 4) && holds(&three, 3), true);
    expect!(12, sys::map(1), sys::ENOMEM);
    expect!(13, one.unmap(), 0);
    expect!(14, sys::map(PAGE + 1), sys::ENOMEM);
    let again = mapped!(15, PAGE);
    expect!(16, zero(&again), true);
    expect!(17, all.unmap(), 0);
    expect!(18, three.unmap(), 0);
    expect!(19, big.unmap(), 0);
    expect!(20, again.unmap(), 0);
    let whole = mapped!(21, LIMIT);
    expect!(22, zero(&whole), true);
    // Its pages go with the process.
    0
}

fn errors() -> i64 {
    let m = mapped!(1, 4 * PAGE);
    fill(&m, 1);
    let at = m.address();
    expect!(2, sys::map(0), sys::EINVAL);
    for len in [LIMIT, LIMIT + 1, u64::MAX, u64::MAX - PAGE, 1 << 63] {
        expect!(3, sys::map(len), sys::ENOMEM);
    }
    let stack = 0u64;
    let on_stack = black_box(core::ptr::from_ref(&stack) as u64) & !(PAGE - 1);
    let text = main as fn() -> i64 as usize as u64 & !(PAGE - 1);
    let refused = [
        (at + 1, PAGE),
        (at + 8, PAGE),
        (at, 0),
        (at, u64::MAX),
        (at, u64::MAX - PAGE),
        (at, 5 * PAGE),
        (at - PAGE, 2 * PAGE),
        (at - PAGE, PAGE),
        (at + 4 * PAGE, PAGE),
        (0, PAGE),
        (NOWHERE, PAGE),
        (!(PAGE - 1), PAGE),
        (!(PAGE - 1), u64::MAX),
        (0xffff_ff80_0000_0000, PAGE),
        (text, PAGE),
        (on_stack, PAGE),
    ];
    for (i, (addr, len)) in refused.into_iter().enumerate() {
        if sys::unmap(addr, len) != sys::EINVAL {
            println!("map check 4 failed: unmap {i} ({addr:#x}, {len:#x}) not refused");
            return 4;
        }
    }
    expect!(5, holds(&m, 1) && black_box(stack) == 0, true);
    // The first mapping is at the top of the window, which tells where the window is.
    let (end, base) = (at + m.bytes(), at + m.bytes() - WINDOW);
    let Some((width, height)) = sys::display_info() else {
        expect!(6, sys::fb_map(base), sys::ENODEV);
        return 0;
    };
    expect!(7, width > 0 && height > 0, true);
    for va in [base - PAGE, base, at - 16 * MIB, end - PAGE, end] {
        expect!(8, sys::fb_map(va), sys::EINVAL);
    }
    // Refused claims are given back.
    let Ok(screen) = fb::Framebuffer::map() else {
        return 9;
    };
    expect!(10, sys::unmap(fb::BASE, PAGE), sys::EINVAL);
    expect!(11, screen.pixel(0, 0).is_some(), true);
    expect!(12, holds(&m, 1), true);
    expect!(13, m.unmap(), 0);
    0
}

fn partial() -> i64 {
    let m = mapped!(1, 8 * PAGE);
    let at = m.address();
    let set = |m: &Mapping, page: u64| m.set(page as usize * WORDS, word(page as usize, 1));
    let is = |m: &Mapping, page: u64| m.get(page as usize * WORDS) == word(page as usize, 1);
    (0..8).for_each(|p| set(&m, p));
    expect!(2, sys::unmap(at + 3 * PAGE, PAGE + 1), 0);
    expect!(3, [0, 1, 2, 5, 6, 7].iter().all(|&p| is(&m, p)), true);
    // Over the hole, or into it: nothing changes.
    expect!(4, sys::unmap(at, 8 * PAGE), sys::EINVAL);
    expect!(5, sys::unmap(at + 2 * PAGE, 2 * PAGE), sys::EINVAL);
    expect!(6, sys::unmap(at + 4 * PAGE, 2 * PAGE), sys::EINVAL);
    expect!(7, [0, 1, 2, 5, 6, 7].iter().all(|&p| is(&m, p)), true);
    expect!(8, sys::unmap(at, 1), 0);
    expect!(9, sys::unmap(at + 7 * PAGE, PAGE), 0);
    expect!(10, [1, 2, 5, 6].iter().all(|&p| is(&m, p)), true);
    expect!(11, sys::unmap(at + PAGE, 2 * PAGE), 0);
    expect!(12, sys::unmap(at + 5 * PAGE, 2 * PAGE), 0);
    expect!(13, sys::unmap(at + 5 * PAGE, PAGE), sys::EINVAL);
    // All of the window's limit is there again.
    let whole = mapped!(14, LIMIT);
    expect!(15, whole.unmap(), 0);
    0
}

/// What the kernel must end the caller for.
#[derive(Debug, Clone, Copy)]
enum Access {
    Load(u64),
    Store(u64),
}

impl Access {
    /// An 8-byte load or store, which need not be aligned.
    fn run(self) {
        // SAFETY (user code): meant to kill the program, or to touch memory of its own that
        // nothing holds a reference to.
        unsafe {
            match self {
                Self::Load(at) => {
                    core::arch::asm!("ldr {v}, [{at}]", v = out(reg) _, at = in(reg) at)
                }
                Self::Store(at) => core::arch::asm!("str {at}, [{at}]", at = in(reg) at),
            }
        }
    }
}

/// Whether a child that makes the access is killed for it.
fn kills(access: Access) -> bool {
    let child = sys::fork();
    if child == 0 {
        access.run();
        sys::exit(0);
    }
    child > 0
        && sys::wait(child).is_ok_and(|(got, status)| got as i64 == child && sys::killed(status))
}

fn faults() -> i64 {
    let fd = sys::open("/pattern.bin");
    expect!(1, fd >= 0, true);
    let fd = fd as u64;
    let m = mapped!(2, 2 * PAGE);
    fill(&m, 1);
    let at = m.address();
    let end = at + 2 * PAGE;
    // Around the mapping.
    for access in [
        Access::Load(at - 8),
        Access::Store(at - 8),
        Access::Load(end),
        Access::Store(end),
    ] {
        expect!(3, (access, kills(access)).1, true);
    }
    // Into the unmapped page from the last one. Each child first shares the page with this
    // process; writing it itself makes it private again.
    for private in [false, true] {
        for access in [Access::Load(end - 4), Access::Store(end - 4)] {
            let child = sys::fork();
            if child == 0 {
                if private {
                    m.set(WORDS, 7);
                }
                access.run();
                sys::exit(0);
            }
            expect!(4, child > 0, true);
            expect!(5, sys::wait(child).map(|w| sys::killed(w.1)), Ok(true));
        }
    }
    expect!(6, sys::fstat_raw(fd, end - 8), sys::EFAULT);
    expect!(7, sys::fstat_raw(fd, end), sys::EFAULT);
    // Unmapped: the same from then on, and in a child forked before and after.
    expect!(8, sys::unmap(at + PAGE, PAGE), 0);
    for access in [
        Access::Load(at + PAGE),
        Access::Store(at + PAGE),
        Access::Load(at + PAGE - 4),
        Access::Store(at + PAGE - 4),
    ] {
        expect!(9, (access, kills(access)).1, true);
    }
    expect!(10, sys::fstat_raw(fd, at + PAGE), sys::EFAULT);
    expect!(11, sys::fstat_raw(fd, at + PAGE - 8), sys::EFAULT);
    expect!(12, m.get(0), word(0, 1));
    // This process's own end: a touched, then unmapped, page.
    expect!(13, sys::unmap(at, PAGE), 0);
    println!("mapper: touching the unmapped page");
    black_box(m.get(0));
    14
}

fn forks() -> i64 {
    for round in 0..4 {
        let a = mapped!(1, 2 * MIB);
        let b = mapped!(2, 64 * PAGE);
        fill(&a, round);
        fill(&b, round + 100);
        let child = sys::fork();
        if child == 0 {
            expect!(11, holds(&a, round) && holds(&b, round + 100), true);
            fill(&a, 200);
            sys::sleep_ms(20);
            expect!(12, holds(&a, 200) && holds(&b, round + 100), true);
            // The parent's ranges are the child's too, and new ones keep clear of them.
            let own = mapped!(13, 16 * PAGE);
            expect!(14, apart(&own, &a) && apart(&own, &b) && zero(&own), true);
            fill(&own, 3);
            expect!(15, a.unmap(), 0);
            expect!(16, holds(&own, 3) && holds(&b, round + 100), true);
            expect!(17, sys::unmap(b.address(), 32 * PAGE), 0);
            sys::exit(0);
        }
        expect!(3, child > 0, true);
        fill(&b, 300);
        let code = sys::wait(child).map(|w| sys::exited(w.1));
        expect!(4, code, Ok(Some(0)));
        expect!(5, holds(&a, round) && holds(&b, 300), true);
        // Unmapped by the parent while a child still has its copy.
        let child = sys::fork();
        if child == 0 {
            sys::sleep_ms(30);
            expect!(18, holds(&a, round) && holds(&b, 300), true);
            sys::exit(0);
        }
        expect!(6, a.unmap(), 0);
        expect!(7, b.unmap(), 0);
        let new = mapped!(8, 2 * MIB);
        expect!(9, zero(&new), true);
        fill(&new, 4);
        expect!(10, sys::wait(child).map(|w| sys::exited(w.1)), Ok(Some(0)));
        expect!(19, new.unmap(), 0);
    }
    0
}

/// `text` with `value` in decimal and a NUL after it; returns the length used.
fn argument(text: &mut [u8; 64], head: &[u8], value: u64) -> usize {
    let mut at = head.len();
    text[..at].copy_from_slice(head);
    let mut digits = [0u8; 20];
    let mut n = 0;
    let mut rest = value;
    loop {
        digits[n] = b'0' + (rest % 10) as u8;
        n += 1;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    while n > 0 {
        n -= 1;
        text[at] = digits[n];
        at += 1;
    }
    text[at] = 0;
    at + 1
}

fn exec() -> i64 {
    let m = mapped!(1, LIMIT);
    fill(&m, 1);
    let mut text = [0u8; 64];
    let len = argument(&mut text, b"/bin/mapper\0after\0", m.address());
    let error = sys::exec("/bin/mapper", &text[..len]);
    println!("mapper: exec returned {error}");
    2
}

/// The program `exec` started; `old` is where the one before had its mapping.
fn after(old: u64) -> i64 {
    expect!(3, sys::unmap(old, PAGE), sys::EINVAL);
    expect!(4, kills(Access::Load(old)), true);
    let m = mapped!(5, LIMIT);
    expect!(6, zero(&m), true);
    0
}

fn churn(count: u64) -> i64 {
    let kept = mapped!(1, 8 * PAGE);
    fill(&kept, 1);
    for round in 0..count {
        let pages = 1 + round % 37;
        let m = mapped!(2, pages * PAGE);
        fill(&m, round);
        expect!(3, holds(&m, round), true);
        // From the middle, then the two ends.
        let (at, hole) = (m.address(), pages / 3);
        expect!(4, sys::unmap(at + hole * PAGE, PAGE), 0);
        if round % 16 == 0 {
            let child = sys::fork();
            if child == 0 {
                kept.set(0, 5);
                sys::exit(0);
            }
            expect!(5, sys::wait(child).map(|w| sys::exited(w.1)), Ok(Some(0)));
        }
        if hole > 0 {
            expect!(6, sys::unmap(at, hole * PAGE), 0);
        }
        if hole + 1 < pages {
            let rest = (pages - hole - 1) * PAGE;
            expect!(7, sys::unmap(at + (hole + 1) * PAGE, rest), 0);
        }
    }
    expect!(8, holds(&kept, 1), true);
    0
}

fn hold(sleep: bool) -> i64 {
    let m = mapped!(1, LIMIT);
    fill(&m, 1);
    println!("mapper: holding");
    if sleep {
        sys::sleep_ms(60_000);
    }
    0
}

fn oom() -> i64 {
    let kept = mapped!(1, 64 * PAGE);
    fill(&kept, 1);
    println!("mapper: ready");
    sys::sleep_ms(500);
    // Part of it fits: that part is taken out again.
    expect!(2, sys::map(16 * MIB), sys::ENOMEM);
    expect!(3, holds(&kept, 1), true);
    expect!(4, sys::map(16 * MIB), sys::ENOMEM);
    expect!(5, holds(&kept, 1), true);
    0
}

/// Claims the framebuffer and ends; by a fault if asked.
fn claimant(fault: bool) -> i64 {
    let child = sys::fork();
    if child == 0 {
        let Ok(mut screen) = fb::Framebuffer::map() else {
            sys::exit(9);
        };
        screen.fill_rect(0, 0, 1, 1, 0x0012_3456);
        // A table and a page more to free, so that ending takes longer.
        let m = Mapping::new(4 * MIB);
        black_box(&m);
        if fault {
            Access::Load(NOWHERE).run();
        }
        sys::exit(0);
    }
    child
}

/// Each owner of the framebuffer is followed at once by another.
fn fb_wait(count: u64) -> i64 {
    for round in 0..count {
        let fault = round % 2 == 1;
        let child = claimant(fault);
        expect!(1, child > 0, true);
        let status = sys::wait(child).map(|w| (sys::exited(w.1), sys::killed(w.1)));
        let want = if fault {
            Ok((None, true))
        } else {
            Ok((Some(0), false))
        };
        expect!(2, status, want);
    }
    // And the next program of the same process, after `exec`.
    let Ok(screen) = fb::Framebuffer::map() else {
        return 3;
    };
    black_box(screen.pixel(0, 0));
    let error = sys::exec("/bin/mapper", b"/bin/mapper\0fb-exec\0");
    println!("mapper: exec returned {error}");
    4
}

fn fb_hold(sleep: bool) -> i64 {
    let Ok(mut screen) = fb::Framebuffer::map() else {
        return 1;
    };
    screen.fill_rect(0, 0, 1, 1, 0x0012_3456);
    println!("mapper: holding the framebuffer");
    if sleep {
        sys::sleep_ms(60_000);
    }
    0
}
