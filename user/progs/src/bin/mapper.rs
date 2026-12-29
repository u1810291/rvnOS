//! The `map` and `unmap` calls, for the kernel's tests (kernel/src/fstest/map.rs). The exit code
//! is 0, or names the failing check.
//!
//! * `mapper basic`: zeroed, usable by the kernel and from EL0, apart from each other; the limit and
//!   what is past it.
//! * `mapper errors`: every refusal, with nothing changed; `fb_map` near the window.
//! * `mapper partial`: unmapping parts of a mapping.
//! * `mapper faults`: each access to what is not mapped kills, or gives `EFAULT`.
//! * `mapper fork`: the child has a copy of each mapping; both write, also from EL0, and unmap.
//! * `mapper exec`: the new program has none.
//! * `mapper churn N`: N rounds of map, partial unmap, fork and unmap.
//! * `mapper hold [sleep]`: 32 MiB mapped and written, then exit (or sleep).
//! * `mapper oom`: run while the kernel takes the memory.
//! * `mapper fb-wait N`: the framebuffer is free as soon as `wait` returns its owner.
//! * `mapper fb-hold [sleep]`: claims the framebuffer, then exits (or sleeps).
//!
//! Most accesses to a mapping are the kernel's, in a system call ([`Mover`]). Those from EL0 are
//! made by threads that have the mapping as their stack; `basic`, `fork` and `faults` leave them out
//! if the next argument is `single` (the kernel runs with `threads=1`).

#![no_std]
#![no_main]

use core::hint::black_box;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use ulib::mem::{Mapping, Mover};
use ulib::{fb, println, sys, thread};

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

/// Ends the program: a mapping that should be there cannot be read or written.
fn no_access(at: u64, error: i64) -> ! {
    println!("mapper: no access to {at:#x}: {error}");
    sys::exit(90)
}

fn new_mover() -> Mover {
    Mover::new().unwrap_or_else(|e| {
        println!("mapper: no pipe: {e}");
        sys::exit(91)
    })
}

fn put(mover: &Mover, at: u64, value: u64) {
    let r = mover.store_word(at, value);
    if r < 0 {
        no_access(at, r);
    }
}

fn get(mover: &Mover, at: u64) -> u64 {
    mover.load_word(at).unwrap_or_else(|e| no_access(at, e))
}

/// For each page the number of its first word, and the address of one of its words: the first of
/// the first page, the second of the second, and so on.
fn one_per_page(m: &Mapping) -> impl Iterator<Item = (usize, u64)> {
    let base = m.address();
    (0..m.words())
        .step_by(WORDS)
        .map(move |i| (i, base + 8 * (i + i / WORDS % WORDS) as u64))
}

/// Writes one word of every page.
fn fill(mover: &Mover, m: &Mapping, seed: u64) {
    one_per_page(m).for_each(|(i, at)| put(mover, at, word(i, seed)));
}

fn holds(mover: &Mover, m: &Mapping, seed: u64) -> bool {
    one_per_page(m).all(|(i, at)| get(mover, at) == word(i, seed))
}

/// Bytes read or written in one go.
const BLOCK: usize = Mover::STEP;

/// Whether word `i` of `len` bytes at `from` is `want(i)`, for all of them.
#[inline(never)] // one buffer on the stack at a time
fn all_words(mover: &Mover, from: u64, len: u64, want: impl Fn(usize) -> u64) -> bool {
    let mut buf = [0u8; BLOCK];
    (0..len as usize).step_by(BLOCK).all(|done| {
        let part = &mut buf[..BLOCK.min(len as usize - done)];
        let at = from + done as u64;
        let r = mover.load(at, part);
        if r < 0 {
            no_access(at, r);
        }
        part.as_chunks::<8>()
            .0
            .iter()
            .zip(done / 8..)
            .all(|(bytes, i)| *bytes == want(i).to_le_bytes())
    })
}

fn zero(mover: &Mover, m: &Mapping) -> bool {
    all_words(mover, m.address(), m.bytes(), |_| 0)
}

/// Writes every word.
#[inline(never)] // as above
fn fill_all(mover: &Mover, m: &Mapping, seed: u64) {
    let mut buf = [0u8; BLOCK];
    for done in (0..m.bytes() as usize).step_by(BLOCK) {
        let part = &mut buf[..BLOCK.min(m.bytes() as usize - done)];
        for (bytes, i) in part.as_chunks_mut::<8>().0.iter_mut().zip(done / 8..) {
            bytes.copy_from_slice(&word(i, seed).to_le_bytes());
        }
        let at = m.address() + done as u64;
        let r = mover.store(at, part);
        if r < 0 {
            no_access(at, r);
        }
    }
}

type Entry = extern "C" fn(u64) -> !;

/// Runs `entry(arg)` on `stack` until it ends.
fn run_on(stack: &Mapping, entry: Entry, arg: u64) -> Result<(), i64> {
    static ID: AtomicU32 = AtomicU32::new(0);
    thread::spawn_joinable(entry, stack, arg, &ID)?;
    thread::join(&ID);
    Ok(())
}

/// Words a thread has on its stack: some on every page of two or three.
type Own = [AtomicU64; WORDS + WORDS / 2];

const fn own_words() -> Own {
    [const { AtomicU64::new(0) }; WORDS + WORDS / 2]
}

/// Loads and stores of the caller itself, not of the kernel for it.
fn own_fill(own: &Own, seed: u64) {
    for (i, w) in own.iter().enumerate() {
        w.store(word(i, seed), Ordering::Relaxed);
    }
    black_box(own);
}

fn own_holds(own: &Own, seed: u64) -> bool {
    let mut words = black_box(own).iter().enumerate();
    words.all(|(i, w)| w.load(Ordering::Relaxed) == word(i, seed))
}

/// What a thread leaves behind: where its words are, or whether all went well.
static LEFT: AtomicU64 = AtomicU64::new(0);

/// Writes and reads its stack, and leaves its words there.
extern "C" fn uses_stack(seed: u64) -> ! {
    let own = const { own_words() };
    own_fill(&own, seed);
    if own_holds(&own, seed) {
        LEFT.store(own.as_ptr() as u64, Ordering::Release);
    }
    thread::exit()
}

fn main() -> i64 {
    let count = ulib::args().nth(2).and_then(ulib::decimal).unwrap_or(0);
    let sleep = ulib::args().nth(2) == Some(b"sleep");
    let threads = ulib::args().nth(2) != Some(b"single");
    match ulib::args().nth(1) {
        Some(b"basic") => basic(threads),
        Some(b"errors") => errors(),
        Some(b"partial") => partial(),
        Some(b"faults") => faults(threads),
        Some(b"fork") => forks(threads),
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

fn basic(threads: bool) -> i64 {
    let mover = new_mover();
    let one = mapped!(1, 1);
    expect!(2, (one.bytes(), one.address() % PAGE), (PAGE, 0));
    let three = mapped!(3, 2 * PAGE + 1);
    expect!(4, three.bytes(), 3 * PAGE);
    let big = mapped!(5, 4 * MIB);
    expect!(
        6,
        [&one, &three, &big].iter().all(|m| zero(&mover, m)),
        true
    );
    // From EL0: a thread stores to the fresh pages and loads again, and the kernel finds the same.
    if threads {
        expect!(24, run_on(&three, uses_stack, 5), Ok(()));
        let own = LEFT.load(Ordering::Acquire);
        let size = size_of::<Own>() as u64;
        expect!(25, own >= three.address(), true);
        expect!(26, own + size <= three.address() + three.bytes(), true);
        expect!(27, all_words(&mover, own, size, |i| word(i, 5)), true);
    }
    fill_all(&mover, &big, 1);
    fill(&mover, &one, 2);
    fill(&mover, &three, 3);
    let right = all_words(&mover, big.address(), big.bytes(), |i| word(i, 1));
    expect!(7, right, true);
    expect!(8, holds(&mover, &one, 2) && holds(&mover, &three, 3), true);
    expect!(
        9,
        apart(&one, &three) && apart(&one, &big) && apart(&three, &big),
        true
    );
    // The limit: everything that is left, and not a page more.
    let rest = LIMIT - one.bytes() - three.bytes() - big.bytes();
    let all = mapped!(10, rest);
    fill(&mover, &all, 4);
    expect!(11, holds(&mover, &all, 4) && holds(&mover, &three, 3), true);
    expect!(12, sys::map(1), sys::ENOMEM);
    expect!(13, one.unmap(), 0);
    expect!(14, sys::map(PAGE + 1), sys::ENOMEM);
    let again = mapped!(15, PAGE);
    expect!(16, zero(&mover, &again), true);
    expect!(17, all.unmap(), 0);
    expect!(18, three.unmap(), 0);
    expect!(19, big.unmap(), 0);
    expect!(20, again.unmap(), 0);
    let whole = mapped!(21, LIMIT);
    expect!(22, zero(&mover, &whole), true);
    // Its pages go with the process.
    0
}

fn errors() -> i64 {
    let mover = new_mover();
    let m = mapped!(1, 4 * PAGE);
    fill(&mover, &m, 1);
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
    expect!(5, holds(&mover, &m, 1) && black_box(stack) == 0, true);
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
    expect!(12, holds(&mover, &m, 1), true);
    expect!(13, m.unmap(), 0);
    0
}

fn partial() -> i64 {
    let mover = new_mover();
    let m = mapped!(1, 8 * PAGE);
    let at = m.address();
    let is = |page: u64| get(&mover, at + page * PAGE) == word(page as usize, 1);
    (0..8).for_each(|page| put(&mover, at + page * PAGE, word(page as usize, 1)));
    expect!(2, sys::unmap(at + 3 * PAGE, PAGE + 1), 0);
    expect!(3, [0, 1, 2, 5, 6, 7].iter().all(|&p| is(p)), true);
    // Over the hole, or into it: nothing changes.
    expect!(4, sys::unmap(at, 8 * PAGE), sys::EINVAL);
    expect!(5, sys::unmap(at + 2 * PAGE, 2 * PAGE), sys::EINVAL);
    expect!(6, sys::unmap(at + 4 * PAGE, 2 * PAGE), sys::EINVAL);
    expect!(7, [0, 1, 2, 5, 6, 7].iter().all(|&p| is(p)), true);
    expect!(8, sys::unmap(at, 1), 0);
    expect!(9, sys::unmap(at + 7 * PAGE, PAGE), 0);
    expect!(10, [1, 2, 5, 6].iter().all(|&p| is(p)), true);
    expect!(11, sys::unmap(at + PAGE, 2 * PAGE), 0);
    expect!(12, sys::unmap(at + 5 * PAGE, 2 * PAGE), 0);
    expect!(13, sys::unmap(at + 5 * PAGE, PAGE), sys::EINVAL);
    // All of the window's limit is there again.
    let whole = mapped!(14, LIMIT);
    expect!(15, whole.unmap(), 0);
    0
}

/// What the kernel must end the caller for. All are accesses from EL0.
#[derive(Debug, Clone, Copy)]
enum Access {
    /// A store right below this address, by a thread whose stack ends there.
    Below(u64),
    /// A thread has its stack on the page at this address, uses it, and loads from it once more
    /// after another thread has unmapped it.
    Load(u64),
    /// The same with a store.
    Store(u64),
    /// 8 bytes from this address on, the last of them on the next page.
    LoadAcross(u64),
    StoreAcross(u64),
}

/// Whether the thread of [`Access::Load`] has begun, and whether its stack is gone.
static BEGUN: AtomicU32 = AtomicU32::new(0);
static UNMAPPED: AtomicU32 = AtomicU32::new(0);

/// The code of a program that lives on where it should have been killed.
const ALIVE: i64 = 98;

extern "C" fn stores_first(_: u64) -> ! {
    black_box(&AtomicU64::new(1));
    sys::exit(ALIVE)
}

extern "C" fn loses_stack(store: u64) -> ! {
    let own = AtomicU64::new(1);
    black_box(&own);
    BEGUN.store(1, Ordering::Release);
    // No system call: the next use of the stack is the one below.
    while UNMAPPED.load(Ordering::Acquire) == 0 {
        core::hint::spin_loop();
    }
    if store != 0 {
        own.store(2, Ordering::Relaxed);
    } else {
        black_box(own.load(Ordering::Relaxed));
    }
    black_box(&own);
    sys::exit(ALIVE)
}

impl Access {
    fn run(self) -> ! {
        let start = |entry: Entry, top: u64, arg: u64| {
            if sys::thread_create(entry as usize as u64, top, arg, 0, 0) <= 0 {
                sys::exit(97);
            }
        };
        match self {
            Self::Below(top) => start(stores_first, top, 0),
            Self::Load(page) | Self::Store(page) => {
                let store = matches!(self, Self::Store(_));
                start(loses_stack, page + PAGE, store.into());
                while BEGUN.load(Ordering::Acquire) == 0 {
                    sys::yield_now();
                }
                if sys::unmap(page, PAGE) != 0 {
                    sys::exit(96);
                }
                UNMAPPED.store(1, Ordering::Release);
            }
            // SAFETY (user code): meant to kill the program. Compiled code makes no unaligned
            // access (the target has strict alignment), so only this has one that crosses pages.
            Self::LoadAcross(at) => unsafe {
                core::arch::asm!("ldr {v}, [{at}]", v = out(reg) _, at = in(reg) at);
                sys::exit(ALIVE)
            },
            // SAFETY (user code): as above. Should it not kill, nothing holds a reference to
            // the memory.
            Self::StoreAcross(at) => unsafe {
                core::arch::asm!("str {at}, [{at}]", at = in(reg) at);
                sys::exit(ALIVE)
            },
        }
        // The thread ends the process long before this.
        sys::sleep_ms(10_000);
        sys::exit(95)
    }
}

/// Whether a child that makes the access is killed for it.
fn kills(access: Access) -> bool {
    let child = sys::fork();
    if child == 0 {
        access.run();
    }
    child > 0
        && sys::wait(child).is_ok_and(|(got, status)| got as i64 == child && sys::killed(status))
}

fn faults(threads: bool) -> i64 {
    let mover = new_mover();
    let fd = sys::open("/pattern.bin");
    expect!(1, fd >= 0, true);
    let fd = fd as u64;
    let m = mapped!(2, 2 * PAGE);
    fill(&mover, &m, 1);
    let at = m.address();
    let end = at + 2 * PAGE;
    // Below and above the mapping, where nothing ever was, and pages of it that go while in use.
    let of_threads = [
        Access::Below(at),
        Access::Below(end + PAGE),
        Access::Load(at),
        Access::Store(at),
        Access::Load(at + PAGE),
        Access::Store(at + PAGE),
    ];
    for access in of_threads.into_iter().filter(|_| threads) {
        expect!(3, (access, kills(access)).1, true);
    }
    // Into the unmapped page from the last one. Each child first shares the page with this
    // process; writing it itself makes it private again.
    for private in [false, true] {
        for access in [Access::LoadAcross(end - 4), Access::StoreAcross(end - 4)] {
            let child = sys::fork();
            if child == 0 {
                if private {
                    put(&new_mover(), at + PAGE, 7);
                }
                access.run();
            }
            expect!(4, child > 0, true);
            expect!(5, sys::wait(child).map(|w| sys::killed(w.1)), Ok(true));
        }
    }
    expect!(6, sys::fstat_raw(fd, end - 8), sys::EFAULT);
    expect!(7, sys::fstat_raw(fd, end), sys::EFAULT);
    // Unmapped here: the same in children forked after that.
    expect!(8, sys::unmap(at + PAGE, PAGE), 0);
    for access in [
        Access::LoadAcross(at + PAGE - 4),
        Access::StoreAcross(at + PAGE - 4),
        Access::Below(at + 2 * PAGE),
    ] {
        if threads || !matches!(access, Access::Below(_)) {
            expect!(9, (access, kills(access)).1, true);
        }
    }
    expect!(10, sys::fstat_raw(fd, at + PAGE), sys::EFAULT);
    expect!(11, sys::fstat_raw(fd, at + PAGE - 8), sys::EFAULT);
    expect!(12, get(&mover, at), word(0, 1));
    // This process's own end: a touched, then unmapped, page.
    expect!(13, sys::unmap(at, PAGE), 0);
    println!("mapper: touching the unmapped page");
    Access::LoadAcross(at - 4).run()
}

/// One side of [`forks_on_stack`]: the two write the same addresses, one after the other, and
/// each finds only its own there.
fn one_side(own: &Own, seed: u64, first: bool, turns: [(u32, u32); 2]) -> bool {
    let [(first_done, tell_second), (second_done, tell_first)] = turns;
    let done = |fd: u32| sys::read(fd.into(), &mut [0]) == 1;
    let tell = |fd: u32| sys::write_to(fd.into(), b"x") == 1;
    let came = first || done(first_done);
    let as_before = own_holds(own, 6);
    own_fill(own, seed);
    let told = if first {
        tell(tell_second) && done(second_done)
    } else {
        tell(tell_first)
    };
    came && as_before && told && own_holds(own, seed)
}

/// Forks while its stack, and the words on it, are on a mapping, so that both processes write
/// the shared pages from EL0. The child writes first if asked.
extern "C" fn forks_on_stack(child_first: u64) -> ! {
    let child_first = child_first != 0;
    let own = const { own_words() };
    own_fill(&own, 6);
    let (Ok(a), Ok(b)) = (sys::pipe(), sys::pipe()) else {
        thread::exit()
    };
    let child = sys::fork();
    if child == 0 {
        sys::exit(i64::from(!one_side(&own, 7, child_first, [a, b])));
    }
    let right = child > 0 && one_side(&own, 8, !child_first, [a, b]);
    let code = sys::wait(child).map(|w| sys::exited(w.1));
    for fd in [a.0, a.1, b.0, b.1] {
        sys::close(fd.into());
    }
    if right && code == Ok(Some(0)) {
        LEFT.store(1, Ordering::Release);
    }
    thread::exit()
}

fn forks(threads: bool) -> i64 {
    let mover = new_mover();
    for child_first in if threads { 0..2 } else { 0..0 } {
        let stack = mapped!(20, 4 * PAGE);
        LEFT.store(0, Ordering::Relaxed);
        expect!(21, run_on(&stack, forks_on_stack, child_first), Ok(()));
        expect!(
            22,
            (child_first, LEFT.load(Ordering::Acquire)),
            (child_first, 1)
        );
        expect!(23, stack.unmap(), 0);
    }
    for round in 0..4 {
        let a = mapped!(1, 2 * MIB);
        let b = mapped!(2, 64 * PAGE);
        fill(&mover, &a, round);
        fill(&mover, &b, round + 100);
        let child = sys::fork();
        if child == 0 {
            let mover = new_mover();
            expect!(
                11,
                holds(&mover, &a, round) && holds(&mover, &b, round + 100),
                true
            );
            fill(&mover, &a, 200);
            sys::sleep_ms(20);
            expect!(
                12,
                holds(&mover, &a, 200) && holds(&mover, &b, round + 100),
                true
            );
            // The parent's ranges are the child's too, and new ones keep clear of them.
            let own = mapped!(13, 16 * PAGE);
            expect!(
                14,
                apart(&own, &a) && apart(&own, &b) && zero(&mover, &own),
                true
            );
            fill(&mover, &own, 3);
            expect!(15, a.unmap(), 0);
            expect!(
                16,
                holds(&mover, &own, 3) && holds(&mover, &b, round + 100),
                true
            );
            expect!(17, sys::unmap(b.address(), 32 * PAGE), 0);
            sys::exit(0);
        }
        expect!(3, child > 0, true);
        fill(&mover, &b, 300);
        let code = sys::wait(child).map(|w| sys::exited(w.1));
        expect!(4, code, Ok(Some(0)));
        expect!(5, holds(&mover, &a, round) && holds(&mover, &b, 300), true);
        // Unmapped by the parent while a child still has its copy.
        let child = sys::fork();
        if child == 0 {
            let mover = new_mover();
            sys::sleep_ms(30);
            expect!(18, holds(&mover, &a, round) && holds(&mover, &b, 300), true);
            sys::exit(0);
        }
        expect!(6, a.unmap(), 0);
        expect!(7, b.unmap(), 0);
        let new = mapped!(8, 2 * MIB);
        expect!(9, zero(&mover, &new), true);
        fill(&mover, &new, 4);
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
    let mover = new_mover();
    let m = mapped!(1, LIMIT);
    fill(&mover, &m, 1);
    let mut text = [0u8; 64];
    let len = argument(&mut text, b"/bin/mapper\0after\0", m.address());
    let error = sys::exec("/bin/mapper", &text[..len]);
    println!("mapper: exec returned {error}");
    2
}

/// The program `exec` started; `old` is where the one before had its mapping.
fn after(old: u64) -> i64 {
    let mover = new_mover();
    expect!(3, sys::unmap(old, PAGE), sys::EINVAL);
    expect!(4, kills(Access::LoadAcross(old - 4)), true);
    let m = mapped!(5, LIMIT);
    expect!(6, zero(&mover, &m), true);
    0
}

fn churn(count: u64) -> i64 {
    let mover = new_mover();
    let kept = mapped!(1, 8 * PAGE);
    fill(&mover, &kept, 1);
    for round in 0..count {
        let pages = 1 + round % 37;
        let m = mapped!(2, pages * PAGE);
        fill(&mover, &m, round);
        expect!(3, holds(&mover, &m, round), true);
        // From the middle, then the two ends.
        let (at, hole) = (m.address(), pages / 3);
        expect!(4, sys::unmap(at + hole * PAGE, PAGE), 0);
        if round % 16 == 0 {
            let child = sys::fork();
            if child == 0 {
                put(&new_mover(), kept.address(), 5);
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
    expect!(8, holds(&mover, &kept, 1), true);
    0
}

fn hold(sleep: bool) -> i64 {
    let mover = new_mover();
    let m = mapped!(1, LIMIT);
    fill(&mover, &m, 1);
    println!("mapper: holding");
    if sleep {
        sys::sleep_ms(60_000);
    }
    0
}

fn oom() -> i64 {
    let mover = new_mover();
    let kept = mapped!(1, 64 * PAGE);
    fill(&mover, &kept, 1);
    println!("mapper: ready");
    sys::sleep_ms(500);
    // Part of it fits: that part is taken out again.
    expect!(2, sys::map(16 * MIB), sys::ENOMEM);
    expect!(3, holds(&mover, &kept, 1), true);
    expect!(4, sys::map(16 * MIB), sys::ENOMEM);
    expect!(5, holds(&mover, &kept, 1), true);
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
            thread::fault();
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
