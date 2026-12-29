//! Signals: the hard cases (kernel/src/fstest/signal.rs starts it; keep the modes in sync). Every
//! mode exits with 0, or with the number of the first check that failed. signaler.rs has the rest.
//!
//! threads ROUNDS TOGETHER: which of several threads takes a signal, while they block and unblock
//! it, sleep, end and are made. edges ROUNDS TOGETHER: what happens between a thread's claim of a
//! signal and its handler; hammer, beside it, makes all wait for the table of processes. nested
//! ROUNDS TOGETHER: handlers inside handlers. stack: where a frame fits and where not. end ROUNDS
//! TOGETHER: signals while a process ends or changes its program. leak ROUNDS SEED: short
//! processes, many of them ended by a signal in the middle. TOGETHER is 1 if all threads and
//! children are on one CPU, where a signal hardly ever comes at a chosen moment.
//!
//! after and after-blocked are programs it changes to.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};

use signal::Frame;
use ulib::mem::{Mapping, Mover};
use ulib::signal::{ALL, CHILD_EXIT, INTERRUPT, KILL, TERMINATE, bit};
use ulib::{eprintln, println, signal as sig, sys, thread};

#[macro_use]
#[path = "../signals.rs"]
mod signals;
use signals::*;

ulib::entry!(main);

/// The signals a handler can be set for.
const SIGNALS: [u64; 3] = [INTERRUPT, TERMINATE, CHILD_EXIT];
const BLOCKABLE: u64 = bit(INTERRUPT) | bit(TERMINATE) | bit(CHILD_EXIT);
const PAGE: u64 = 4096;
const STACK: u64 = 32 << 10;
/// Nothing takes this long but a signal that was lost.
const LOST_MS: u64 = 3000;

fn main() -> i64 {
    let mut args = ulib::args().skip(1);
    let mode = args.next();
    let mut number = || args.next().and_then(ulib::decimal).unwrap_or(0);
    match mode {
        Some(b"threads") => threads(number(), number() != 0),
        Some(b"edges") => edges(number(), number() != 0),
        Some(b"hammer") => hammer(),
        Some(b"nested") => nested(number(), number() != 0),
        Some(b"stack") => stacks(),
        Some(b"end") => ends(number(), number() != 0),
        Some(b"leak") => leak(number(), number()),
        Some(b"after") => AFTER,
        Some(b"after-blocked") => {
            let from = sys::clock_ticks();
            while ms_since(from) < LOST_MS {
                sig::unblock(ALL);
                sys::sleep_ms(1);
            }
            8
        }
        _ => 99,
    }
}

/// For handlers and threads, which cannot return a number: ends the process with `code`.
fn must(code: i64, right: bool) {
    if !right {
        eprintln!("stormer: check {code} failed in a handler or thread");
        sys::exit(code);
    }
}

fn spin(ticks: u64) {
    let from = sys::clock_ticks();
    while sys::clock_ticks() - from < ticks {
        core::hint::spin_loop();
    }
}

/// The same, while others on this CPU go on.
fn gives_way(ticks: u64) {
    let from = sys::clock_ticks();
    while sys::clock_ticks() - from < ticks {
        sys::yield_now();
    }
}

fn us(us: u64) -> u64 {
    us * sys::clock_frequency() / 1_000_000
}

/// Waits until `right`; whether it is in time.
fn becomes(right: impl Fn() -> bool) -> bool {
    let from = sys::clock_ticks();
    while !right() {
        if ms_since(from) > LOST_MS {
            return false;
        }
        sys::yield_now();
    }
    true
}

/// How often a handler has begun, and has come to its end.
static STARTED: AtomicU32 = AtomicU32::new(0);
static FINISHED: AtomicU32 = AtomicU32::new(0);
/// Always 0: a futex that nobody wakes.
static NEVER: AtomicU32 = AtomicU32::new(0);
static STOP: AtomicU32 = AtomicU32::new(0);

extern "C" fn count(_: u64, _: u64) {
    STARTED.fetch_add(1, SeqCst);
    FINISHED.fetch_add(1, SeqCst);
}

// ---- threads

fn threads(rounds: u64, together: bool) -> i64 {
    let parts: [(&str, &dyn Fn() -> i64); 3] = [
        ("leaver", &|| {
            in_child(|| leaver(rounds / if together { 200 } else { 10 }))
        }),
        ("newcomer", &|| in_child(|| newcomer(rounds / 20, together))),
        ("storm", &|| storm(rounds * 5)),
    ];
    each(&parts)
}

/// What a thread does between claiming a signal in a sleeping call and its way out of the kernel
/// takes so little time that nothing else happens in between by chance. So others keep the lock busy
/// that it needs there twice: the caller of [`far`], and [`hammer`] beside it.
fn edges(rounds: u64, together: bool) -> i64 {
    let far = if together { sys::getpid() } else { far() };
    expect!(108, far > 0, true);
    let few = if together { 1 } else { rounds.div_ceil(100) };
    each(&[
        ("twice", &|| crowd(6, || twice(few, far))),
        ("driven", &|| driven(rounds, together, far)),
    ])
}

fn each(parts: &[(&str, &dyn Fn() -> i64)]) -> i64 {
    for (name, part) in parts {
        let from = sys::clock_ticks();
        let end = part();
        println!("stormer: {name}: {end}, {} ms", ms_since(from));
        if end != 0 {
            return end;
        }
    }
    0
}

/// `n` children that run `f` at once; the first end that is not 0.
fn crowd(n: usize, f: impl Fn() -> i64) -> i64 {
    let mut children = [0; 8];
    for child in &mut children[..n] {
        *child = sys::fork();
        if *child == 0 {
            sys::exit(f());
        }
    }
    let ends = children.map(|child| if child == 0 { 0 } else { end_of(child) });
    ends.into_iter().find(|&end| end != 0).unwrap_or(0)
}

static FIRST: AtomicU32 = AtomicU32::new(0);
static RELEASED: AtomicU32 = AtomicU32::new(0);
/// How often a [`dozer`] was about to call, and how often a call was over.
static ABOUT: AtomicU32 = AtomicU32::new(0);
static BACK: AtomicU32 = AtomicU32::new(0);

/// The first of a round stays, with its signal blocked, until a second one runs or is given up.
extern "C" fn lingers(_: u64, _: u64) {
    let first = FIRST.load(SeqCst);
    if STARTED.fetch_add(1, SeqCst) == first {
        while STARTED.load(SeqCst) == first + 1 && RELEASED.load(SeqCst) == 0 {
            sys::sleep_ms(1);
        }
    }
    FINISHED.fetch_add(1, SeqCst);
}

extern "C" fn dozer(_: u64) -> ! {
    loop {
        ABOUT.fetch_add(1, SeqCst);
        sys::futex_wait(&NEVER, 0, sys::FOREVER);
        BACK.fetch_add(1, SeqCst);
    }
}

/// The same signal twice, the second at about the time when a thread has claimed the first, before its
/// handler. If it has, the second is for another of the threads that sleep, at once: the first
/// handler does not return, and if the second were with its thread, it would run only when that is
/// let go. The time between the two goes to and fro around the claim.
fn twice(rounds: u64, far: u64) -> i64 {
    const DOZERS: usize = 3;
    let me = sys::getpid();
    sig::handle(INTERRUPT, lingers);
    let stacks: [Option<Mapping>; DOZERS] = core::array::from_fn(|_| Mapping::new(STACK).ok());
    for stack in stacks.iter().flatten() {
        expect!(100, thread::spawn(dozer, stack, 0).is_ok(), true);
    }
    sig::block(ALL);
    let (mut calls, mut step) = (16_u32, 8);
    let mut both = 0;
    for _ in 0..rounds {
        // All have run: a thread that was woken goes before new ones, so the sleep alone would not
        // do. One that takes the signal before its call has no call that ends for it.
        let all = || ABOUT.load(SeqCst) == BACK.load(SeqCst) + DOZERS as u32;
        expect!(107, becomes(all), true);
        sys::sleep_ms(1); // they sleep
        let first = STARTED.load(SeqCst);
        let back = BACK.load(SeqCst);
        FIRST.store(first, SeqCst);
        RELEASED.store(0, SeqCst);
        expect!(101, sig::send(me, INTERRUPT), 0);
        for _ in 0..calls {
            sys::kill(far, 0);
        }
        expect!(102, sig::send(me, INTERRUPT), 0);
        expect!(103, becomes(|| STARTED.load(SeqCst) > first), true);
        // Counted, not timed: a stop of the whole machine is one of them.
        for _ in 0..100 {
            if STARTED.load(SeqCst) > first + 1 {
                break;
            }
            sys::sleep_ms(1);
        }
        if STARTED.load(SeqCst) == first + 1 {
            // Both were sent before the claim, and are one.
            RELEASED.store(1, SeqCst);
            expect!(104, becomes(|| BACK.load(SeqCst) != back), true);
            expect!(105, STARTED.load(SeqCst), first + 1);
            calls += step;
        } else {
            both += 1;
            calls = calls.saturating_sub(step);
        }
        step = (step / 2).max(1);
        expect!(
            106,
            becomes(|| FINISHED.load(SeqCst) == STARTED.load(SeqCst)),
            true
        );
    }
    println!(
        "stormer: a second signal beside the first handler in {both} of {rounds} rounds, after {calls} calls"
    );
    0
}

/// The last of a long line of processes, each the child of the one before: its number, or 0. To
/// ask whether it may be signalled takes the kernel a walk over all of them, with the table of
/// processes locked. They end when the caller does.
fn far() -> u64 {
    const LINE: u64 = 100;
    let (Ok((tells, told)), Ok((ends, held))) = (sys::pipe(), sys::pipe()) else {
        return 0;
    };
    let first = sys::fork();
    if first == 0 {
        sys::close(held.into());
        for left in (0..LINE).rev() {
            match if left == 0 { -1 } else { sys::fork() } {
                0 => {} // it makes the rest
                child if child > 0 => break,
                _ => {
                    number_to(told, sys::getpid());
                    break;
                }
            }
        }
        number_from(ends);
        sys::exit(0);
    }
    if first > 0 { number_from(tells) } else { 0 }
}

/// Keeps the table of processes locked most of the time.
fn hammer() -> i64 {
    let far = far();
    println!("stormer: hammers");
    while sys::kill(far, 0) == 0 {}
    170
}

extern "C" fn not_called(_: u64, _: u64) {
    must(110, false);
}

/// Always asleep, with a stack that has no room for a frame. So a signal it takes for a handler ends
/// the process, in the step that would write the frame.
extern "C" fn no_room(_: u64) -> ! {
    signals_wait_at(16, NEVER.as_ptr() as u64)
}

/// One thread changes the program, and the other, which it drives out, is sent a signal at the same
/// time. Either that has taken it, which ends the process ([`no_room`]), or it waits for the
/// new program, also if the thread had claimed it already: there it is unblocked and does what is
/// the default. The time of the signal goes to and fro around the moment where one becomes the other.
fn driven(rounds: u64, together: bool, far: u64) -> i64 {
    let (mut delay, mut step) = (us(200), us(64));
    let mut was_early = None;
    let mut early = 0;
    for _ in 0..rounds {
        let (Ok((ready, says_ready)), Ok((sent, says_sent))) = (sys::pipe(), sys::pipe()) else {
            return 111;
        };
        let child = sys::fork();
        if child == 0 {
            sig::handle(TERMINATE, not_called);
            let Ok(stack) = Mapping::new(PAGE) else {
                sys::exit(112);
            };
            must(113, thread::spawn(no_room, &stack, 0).is_ok());
            sig::block(ALL);
            // Once it was woken there, it has that stack for good.
            while sys::futex_wake(&NEVER, 1) == 0 {
                sys::yield_now();
            }
            // Where the new program looks. It is tiny: the longer it takes to load, the less is
            // known of the moment the other thread is driven out.
            must(109, sys::dup(sent.into(), 9) == 9);
            number_to(says_ready, 1);
            sys::exec("/bin/unblocks", b"unblocks\0");
            sys::exit(114);
        }
        expect!(115, child > 0, true);
        expect!(116, number_from(ready), 1);
        if together {
            gives_way(delay);
        } else {
            spin(delay);
        }
        expect!(117, sig::send(child as u64, TERMINATE), 0);
        if !together {
            for _ in 0..50 {
                sys::kill(far, 0);
            }
        }
        number_to(says_sent, 1);
        let is_early = match end_of(child) {
            1009 => true,
            1015 => false,
            end => {
                eprintln!("stormer: a signal to a thread that is driven out: {end}");
                return 118;
            }
        };
        for fd in [ready, says_ready, sent, says_sent] {
            sys::close(fd.into());
        }
        early += u64::from(is_early);
        step = match was_early == Some(is_early) {
            true => (step * 5 / 4 + 1).min(us(500)),
            false => (step / 2).max(2),
        };
        was_early = Some(is_early);
        delay = match is_early {
            true => (delay + step).min(us(5000)),
            false => delay.saturating_sub(step),
        };
    }
    println!("stormer: a thread driven out by exec took the signal in {early} of {rounds} rounds");
    expect!(119, together || (early > 0 && early < rounds), true);
    0
}

static GO: AtomicU32 = AtomicU32::new(0);
static HERE: AtomicU32 = AtomicU32::new(0);
/// How long [`goes`] still computes, in rounds of a loop.
static LAG: AtomicU32 = AtomicU32::new(0);
static IDS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];

extern "C" fn goes(_: u64) -> ! {
    HERE.fetch_add(1, SeqCst);
    while GO.load(SeqCst) == 0 {
        core::hint::spin_loop();
    }
    for i in 0..LAG.load(SeqCst) {
        core::hint::black_box(i);
    }
    thread::exit()
}

extern "C" fn stays(_: u64) -> ! {
    HERE.fetch_add(1, SeqCst);
    while STOP.load(SeqCst) == 0 {
        sys::futex_wait(&STOP, 0, sys::FOREVER);
    }
    thread::exit()
}

/// The thread that is asked first ends as the signal comes. Then the other one, which sleeps, must be
/// woken for it.
fn leaver(rounds: u64) -> i64 {
    let me = sys::getpid();
    sig::handle(INTERRUPT, count);
    let (Ok(first), Ok(second)) = (Mapping::new(STACK), Mapping::new(STACK)) else {
        return 120;
    };
    for round in 0..rounds {
        for word in [&GO, &HERE, &STOP, &STARTED] {
            word.store(0, SeqCst);
        }
        sig::unblock(ALL);
        let made = [
            thread::spawn_joinable(goes, &first, 0, &IDS[0]).is_ok(),
            thread::spawn_joinable(stays, &second, 0, &IDS[1]).is_ok(),
        ];
        expect!(121, made, [true; 2]);
        sig::block(ALL);
        expect!(122, becomes(|| HERE.load(SeqCst) == 2), true);
        // From an end just before the signal is sent to one long after it has come.
        LAG.store((round % 100) as u32 * 50, SeqCst);
        GO.store(1, SeqCst);
        expect!(123, sig::send(me, INTERRUPT), 0);
        expect!(124, becomes(|| STARTED.load(SeqCst) == 1), true);
        STOP.store(1, SeqCst);
        sys::futex_wake(&STOP, 1);
        for id in &IDS[..2] {
            thread::join(id);
        }
        expect!(125, STARTED.load(SeqCst), 1);
    }
    0
}

static SAW: AtomicU32 = AtomicU32::new(0);

/// Makes no call until the handler has run, not even to read the clock: that would let it run.
extern "C" fn looks(_: u64) -> ! {
    SAW.store(STARTED.load(SeqCst), SeqCst);
    HERE.store(1, SeqCst);
    while STARTED.load(SeqCst) == 0 {
        core::hint::spin_loop();
    }
    thread::exit()
}

/// A signal that only a thread which has not begun can take: its handler comes before the first
/// instruction of the thread, not with the next interrupt.
fn newcomer(rounds: u64, together: bool) -> i64 {
    sig::handle(INTERRUPT, count);
    let Ok(stack) = Mapping::new(STACK) else {
        return 130;
    };
    let (mut before, mut took) = (0, 0);
    for _ in 0..rounds {
        STARTED.store(0, SeqCst);
        HERE.store(0, SeqCst);
        let made = thread::spawn_joinable(looks, &stack, 0, &IDS[0]);
        sig::block(ALL);
        let from = sys::clock_ticks();
        expect!(131, sig::send(sys::getpid(), INTERRUPT), 0);
        // On this CPU it has not run at all. On another it may be between its first instructions.
        let not_begun = HERE.load(SeqCst) == 0;
        expect!(132, made.is_ok(), true);
        thread::join(&IDS[0]);
        took += sys::clock_ticks() - from;
        expect!(133, STARTED.load(SeqCst), 1);
        if not_begun {
            before += 1;
            expect!(134, !together || SAW.load(SeqCst) == 1, true);
        }
        sig::unblock(ALL);
    }
    let mean = took * 1_000_000 / sys::clock_frequency().max(1) / rounds.max(1);
    println!(
        "stormer: a signal before a thread began in {before} of {rounds} rounds; that ended {mean} us later"
    );
    // The next interrupt comes after 5 ms on average (100 a second).
    expect!(135, mean < 2000, true);
    expect!(136, before > 0, true);
    0
}

/// Threads of the process in [`storm`], beside the main one.
const SLOTS: usize = 8;
/// The stacks of all of them, one after the other: so a handler knows whose thread it is in.
static STACKS: AtomicU64 = AtomicU64::new(0);
/// What each thread, the main one last, blocks for certain: less than it does, never more.
static SHUT: [AtomicU64; SLOTS + 1] = [const { AtomicU64::new(0) }; SLOTS + 1];
/// How many threads take each signal, at least. Never 0, so that each is taken.
static OPEN: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
/// Handlers run: for each signal, and in each thread.
static HANDLED: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static RAN: [AtomicU32; SLOTS + 1] = [const { AtomicU32::new(0) }; SLOTS + 1];
/// Changed when a thread that blocks everything is to go on.
static STIR: AtomicU32 = AtomicU32::new(0);
static MADE: AtomicU32 = AtomicU32::new(0);
/// Descriptors: where handlers report, and a pipe that nobody writes to.
static REPORTS: AtomicU32 = AtomicU32::new(0);
static QUIET: AtomicU32 = AtomicU32::new(0);

fn index(signal: u64) -> usize {
    SIGNALS.iter().position(|&s| s == signal).unwrap_or(0)
}

/// Says which signal was handled, the how manyth of its kind it is, by which thread, and whether
/// that thread blocked it.
extern "C" fn reports(signal: u64, frame: u64) {
    let slot = (frame.wrapping_sub(STACKS.load(SeqCst)) / STACK).min(SLOTS as u64);
    let shut = SHUT[slot as usize].load(SeqCst) & bit(signal) != 0;
    let wrong = shut || sig::block(0) & bit(signal) == 0;
    RAN[slot as usize].fetch_add(1, SeqCst);
    let number = HANDLED[index(signal)].fetch_add(1, SeqCst) + 1;
    let report = signal | u64::from(wrong) << 8 | slot << 16 | u64::from(number) << 32;
    let to = REPORTS.load(SeqCst).into();
    must(140, ulib::write_all(to, &report.to_le_bytes()).is_ok());
}

/// Takes the calling thread off those that take signal `i`, if there is another.
fn may_shut(i: usize) -> bool {
    let less = |n: u32| (n > 1).then(|| n - 1);
    OPEN[i].try_update(SeqCst, SeqCst, less).is_ok()
}

/// Blocks and unblocks at random; what the thread blocks then.
fn changes(slot: usize, mut shut: u64, r: &mut Random) -> u64 {
    let want = r.next() & BLOCKABLE;
    let opens = shut & !want;
    if opens != 0 {
        shut &= !opens;
        SHUT[slot].store(shut, SeqCst);
        sig::unblock(opens);
    }
    for (i, signal) in SIGNALS.into_iter().enumerate() {
        if opens & bit(signal) != 0 {
            OPEN[i].fetch_add(1, SeqCst);
        } else if want & !shut & bit(signal) != 0 && may_shut(i) {
            sig::block(bit(signal));
            shut |= bit(signal);
            SHUT[slot].store(shut, SeqCst);
        }
    }
    must(141, sig::block(0) == shut);
    shut
}

/// Makes a thread in a free slot, if there is one. It blocks what this one does.
fn makes(shut: u64) {
    let free = |id: &AtomicU32| id.compare_exchange(0, u32::MAX, SeqCst, SeqCst).is_ok();
    let Some(slot) = IDS.iter().position(free) else {
        return;
    };
    SHUT[slot].store(shut, SeqCst);
    let top = STACKS.load(SeqCst) + (slot as u64 + 1) * STACK;
    let entry = worker as extern "C" fn(u64) -> ! as usize as u64;
    let id = IDS[slot].as_ptr() as u64;
    let made = sys::thread_create(entry, top, slot as u64 | shut << 8, 0, id);
    must(142, made > 0);
    MADE.fetch_add(1, SeqCst);
    for (i, signal) in SIGNALS.into_iter().enumerate() {
        if shut & bit(signal) == 0 {
            OPEN[i].fetch_add(1, SeqCst);
        }
    }
}

/// Sleeps until a signal comes, however long that takes: nothing else ends the sleep. So one that
/// was lost is never found by chance.
fn sleeps(slot: usize, shut: u64, r: &mut Random) {
    if shut == BLOCKABLE {
        sys::futex_wait(&STIR, STIR.load(SeqCst), sys::FOREVER);
        return;
    }
    let ran = RAN[slot].load(SeqCst);
    let result = match r.below(3) {
        0 => sys::futex_wait(&NEVER, 0, sys::FOREVER),
        1 => sys::sleep_ms(1 << 40),
        _ => sys::read(QUIET.load(SeqCst).into(), &mut [0; 8]),
    };
    must(143, result == sys::EINTR);
    must(144, RAN[slot].load(SeqCst) != ran);
    STIR.fetch_add(1, SeqCst);
    sys::futex_wake(&STIR, 1);
}

extern "C" fn worker(arg: u64) -> ! {
    let (slot, mut shut) = ((arg & 0xff) as usize, arg >> 8);
    let mut r = Random(sys::clock_ticks() << 8 | u64::from(thread::id()) << 1 | 1);
    loop {
        match r.below(8) {
            0..3 => shut = changes(slot, shut, &mut r),
            3 => makes(shut),
            4 => {
                // It goes without blocking what it takes: a signal may have chosen it.
                let open = |&i: &usize| shut & bit(SIGNALS[i]) == 0;
                let given: [bool; 3] = core::array::from_fn(|i| open(&i) && may_shut(i));
                if (0..3).all(|i| !open(&i) || given[i]) {
                    thread::exit();
                }
                for i in (0..3).filter(|&i| given[i]) {
                    OPEN[i].fetch_add(1, SeqCst);
                }
            }
            _ => sleeps(slot, shut, &mut r),
        }
    }
}

/// The process that gets the signals, until it is told how many there were.
fn stormy(reports_to: u32, orders: u32) -> i64 {
    let (Ok(stacks), Ok((quiet, _))) = (Mapping::new(STACK * SLOTS as u64), sys::pipe()) else {
        return 145;
    };
    STACKS.store(stacks.address(), SeqCst);
    REPORTS.store(reports_to, SeqCst);
    QUIET.store(quiet, SeqCst);
    for signal in SIGNALS {
        sig::handle(signal, reports);
    }
    for _ in 0..SLOTS {
        makes(0);
    }
    sig::block(ALL);
    SHUT[SLOTS].store(BLOCKABLE, SeqCst);
    number_to(reports_to, 1);
    let sent = number_from(orders);
    let handled: u32 = HANDLED.iter().map(|n| n.load(SeqCst)).sum();
    expect!(146, u64::from(handled), sent);
    let made = MADE.load(SeqCst);
    println!("stormer: {sent} signals, each handled once; {made} threads made meanwhile");
    // One in eight steps makes one, if there is room.
    expect!(147, u64::from(made) > SLOTS as u64 + sent / 100, true);
    0
}

static BURSTS: AtomicU64 = AtomicU64::new(0);

/// Ends the process if no burst is done for long.
extern "C" fn watches(_: u64) -> ! {
    loop {
        let seen = BURSTS.load(SeqCst);
        sys::futex_wait(&STOP, 0, LOST_MS);
        if STOP.load(SeqCst) != 0 {
            thread::exit();
        }
        if BURSTS.load(SeqCst) == seen {
            eprintln!("stormer: burst {seen}: a signal is not handled, and all sleep on");
            sys::exit(150);
        }
    }
}

/// Bursts of up to three signals, no two the same, each burst once all of the last were handled: so
/// none is one with another, and the numbers show each exactly once.
fn storm(bursts: u64) -> i64 {
    let (Ok((reports, report)), Ok((orders, order))) = (sys::pipe(), sys::pipe()) else {
        return 151;
    };
    let child = sys::fork();
    if child == 0 {
        sys::close(reports.into());
        sys::close(order.into());
        sys::exit(stormy(report, orders));
    }
    expect!(152, child > 0, true);
    sys::close(report.into());
    sys::close(orders.into());
    let Ok(stack) = Mapping::new(STACK) else {
        return 153;
    };
    STOP.store(0, SeqCst);
    expect!(
        154,
        thread::spawn_joinable(watches, &stack, 0, &IDS[0]).is_ok(),
        true
    );
    expect!(155, number_from(reports), 1);
    let mut r = Random(sys::clock_ticks() | 1);
    let mut numbers = [0; 3];
    let mut takers = [0u32; SLOTS + 1];
    for _ in 0..bursts {
        let mut left = r.next() & BLOCKABLE;
        let from = r.below(3) as usize;
        for i in (0..3).map(|i| (from + i) % 3) {
            if left & bit(SIGNALS[i]) != 0 {
                numbers[i] += 1;
                expect!(156, sig::send(child as u64, SIGNALS[i]), 0);
            }
        }
        while left != 0 {
            let report = number_from(reports);
            let (signal, wrong) = (report & 0xff, report >> 8 & 0xff);
            expect!(157, (SIGNALS.contains(&signal), wrong), (true, 0));
            expect!(158, left & bit(signal), bit(signal));
            expect!(159, report >> 32, numbers[index(signal)]);
            left &= !bit(signal);
            takers[(report >> 16 & 0xff) as usize] += 1;
        }
        BURSTS.fetch_add(1, SeqCst);
        if r.below(2) == 0 {
            spin(us(r.below(40)));
        }
    }
    number_to(order, numbers.iter().sum());
    expect!(160, end_of(child), 0);
    expect!(161, number_from(reports), 0); // not one more
    STOP.store(1, SeqCst);
    sys::futex_wake(&STOP, 1);
    thread::join(&IDS[0]);
    stack.unmap();
    for fd in [reports, order] {
        sys::close(fd.into());
    }
    // The main thread blocks all of them.
    expect!(162, takers[SLOTS], 0);
    expect!(163, takers.iter().filter(|&&n| n > 0).count() > 4, true);
    0
}

// ---- nested

/// The signals of [`inside`], the first from outside, each sent by the handler of the one before.
static ORDER: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// How many handlers are under way, and the most there were.
static INSIDE: AtomicU32 = AtomicU32::new(0);
static MOST: AtomicU32 = AtomicU32::new(0);
/// The mask of what the next handler interrupts.
static MASK: AtomicU64 = AtomicU64::new(0);
static SEED: AtomicU64 = AtomicU64::new(1);

/// Makes a system call with random values in all other registers after `spins` rounds of a loop, and
/// checks that all are the same afterwards. Its result.
fn holding(number: u64, arguments: [u64; 2], spins: u64) -> i64 {
    let mut r = Random(SEED.fetch_add(0x9e37_79b9_7f4a_7c15, SeqCst) | 1);
    let mut want = any_registers(&mut r);
    want[0] = 1 + spins;
    want[1] = arguments[1];
    want[8] = number;
    want[ARGUMENT] = arguments[0];
    let mut got = [0; WORDS];
    signaler_hold(&want, &mut got);
    for i in (1..WORDS).filter(|&i| i != ARGUMENT && i != ARGUMENT + 1) {
        must(200 + i as i64 / 8, got[i] == want[i]);
    }
    got[0] as i64
}

/// Has every register overwritten before the kernel puts them back.
fn handle_and_trash(signal: u64, handler: sig::Handler) {
    let restorer = signaler_trash as *const () as u64;
    sys::signal_action(signal, handler as usize as u64, restorer);
}

extern "C" fn inside(signal: u64, _: u64) {
    let me = sys::getpid();
    let level = INSIDE.fetch_add(1, SeqCst) as usize + 1;
    let mask = sig::block(0);
    must(220, mask == MASK.swap(mask, SeqCst) | bit(signal));
    must(221, ORDER[level - 1].load(SeqCst) == signal);
    STARTED.fetch_add(1, SeqCst);
    if let Some(next) = ORDER.get(level) {
        must(222, holding(sys::KILL, [me, next.load(SeqCst)], 0) == 0);
    }
    // All that were to run in this one have.
    must(223, STARTED.load(SeqCst) == 3);
    must(224, holding(sys::GETPID, [0, 0], 10) == me as i64);
    must(225, sig::block(0) == mask);
    MASK.store(mask & !bit(signal), SeqCst);
    INSIDE.fetch_sub(1, SeqCst);
}

const DEEPEST: u32 = 40;

/// Unblocks its own signal and is interrupted by it, with another mask each time.
extern "C" fn deeper(signal: u64, _: u64) {
    let depth = STARTED.fetch_add(1, SeqCst) + 1;
    let mask = sig::block(0);
    must(230, mask == MASK.load(SeqCst) | bit(signal));
    if depth == DEEPEST {
        return;
    }
    let other = match depth % 4 {
        0 => 0,
        1 => bit(TERMINATE),
        2 => bit(CHILD_EXIT),
        _ => bit(TERMINATE) | bit(CHILD_EXIT),
    } & !bit(signal);
    MASK.store(other, SeqCst);
    must(231, sig::set_mask(other) == mask);
    let sent = holding(sys::KILL, [sys::getpid(), signal], 0);
    must(232, (sent, STARTED.load(SeqCst)) == (0, DEEPEST));
    must(233, sig::block(0) == other);
}

/// Is interrupted by others at any moment.
extern "C" fn busy(signal: u64, _: u64) {
    let level = INSIDE.fetch_add(1, SeqCst) + 1;
    MOST.fetch_max(level, SeqCst);
    let mask = sig::block(0);
    must(240, mask & bit(signal) != 0);
    let me = holding(sys::GETPID, [0, 0], 5000);
    must(241, me == sys::getpid() as i64);
    must(242, sig::block(0) == mask);
    INSIDE.fetch_sub(1, SeqCst);
    STARTED.fetch_add(1, SeqCst);
}

fn nested(rounds: u64, together: bool) -> i64 {
    let me = sys::getpid();
    for signal in SIGNALS {
        handle_and_trash(signal, inside);
    }
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        for (word, i) in ORDER.iter().zip(order) {
            word.store(SIGNALS[i], SeqCst);
        }
        for _ in 0..5 {
            STARTED.store(0, SeqCst);
            expect!(250, holding(sys::KILL, [me, ORDER[0].load(SeqCst)], 100), 0);
            expect!(251, STARTED.load(SeqCst), 3);
            expect!(252, sig::block(0), 0);
        }
    }
    let Ok(stack) = Mapping::new(256 << 10) else {
        return 253;
    };
    for signal in SIGNALS {
        handle_and_trash(signal, deeper);
        MASK.store(0, SeqCst);
        STARTED.store(0, SeqCst);
        let top = stack.address() + stack.bytes();
        expect!(254, signals_call_at(top, sys::KILL, me, signal), 0);
        expect!(255, STARTED.load(SeqCst), DEEPEST);
        expect!(257, sig::block(0), 0);
        sig::default(signal);
    }
    interrupted_handlers(rounds, together)
}

/// Another process sends all three all the time. On one CPU they come together, when a time slice
/// ends, and seldom while a handler runs.
fn interrupted_handlers(rounds: u64, together: bool) -> i64 {
    let Ok((ready, says_ready)) = sys::pipe() else {
        return 260;
    };
    let child = sys::fork();
    if child == 0 {
        STARTED.store(0, SeqCst);
        for signal in SIGNALS {
            handle_and_trash(signal, busy);
        }
        number_to(says_ready, 1);
        let most = if together { 1 } else { 3 };
        while u64::from(STARTED.load(SeqCst)) < rounds || MOST.load(SeqCst) < most {
            must(261, holding(sys::GETPID, [0, 0], 5000) > 0);
            must(262, sig::block(0) == 0);
        }
        println!(
            "stormer: {} handlers, up to {} inside each other",
            STARTED.load(SeqCst),
            MOST.load(SeqCst)
        );
        sys::exit(0);
    }
    expect!(263, child > 0, true);
    expect!(264, number_from(ready), 1);
    let mut r = Random(child as u64);
    loop {
        for signal in SIGNALS {
            expect!(265, sig::send(child as u64, signal), 0);
            spin(us(r.below(20)));
        }
        match sys::try_wait(child) {
            Ok(None) => {
                sys::sleep_ms(1);
            }
            Ok(Some((_, status))) => {
                expect!(266, status, 0);
                return 0;
            }
            Err(errno) => return errno,
        }
    }
}

// ---- stack

const FRAME: u64 = Frame::SIZE as u64;
/// Words of the frame (`crates/signal`, `Frame`): the stack pointer and the mask.
const SP: u64 = 31;
const MASK_WORD: u64 = 34;

/// `pages` pages with none before or after them: the address of the first.
fn island(pages: u64) -> Result<u64, i64> {
    let all = Mapping::new((pages + 2) * PAGE)?;
    let first = all.address() + PAGE;
    match (
        sys::unmap(all.address(), PAGE),
        sys::unmap(first + pages * PAGE, PAGE),
    ) {
        (0, 0) => Ok(first),
        _ => Err(sys::EINVAL),
    }
}

/// A signal while the stack pointer is `sp`. Whether its frame was where it belongs, with that
/// stack pointer and the mask in it, and the program went on after it.
fn fits(sp: u64) -> bool {
    let at = (sp - FRAME) & !15;
    SEEN.store(0, SeqCst);
    let sent = signals_call_at(sp, sys::KILL, sys::getpid(), INTERRUPT);
    let mask = sig::block(0);
    let Ok(mover) = Mover::new() else {
        return false;
    };
    let words = [SP, MASK_WORD].map(|word| mover.load_word(at + 8 * word));
    let right = (sent, SEEN.load(SeqCst), words) == (0, at, [Ok(sp), Ok(mask)]);
    if !right {
        let seen = SEEN.load(SeqCst);
        eprintln!("stormer: sp {sp:#x}: {sent}, frame at {seen:#x}, {words:x?}");
    }
    right
}

/// The same where the frame does not fit: how the process ends.
fn too_far(sp: u64) -> i64 {
    in_child(|| {
        signals_call_at(sp, sys::KILL, sys::getpid(), INTERRUPT);
        7
    })
}

fn stacks() -> i64 {
    let handler = signals_stackless as *const () as u64;
    expect!(
        300,
        sys::signal_action(INTERRUPT, handler, sig::restorer()),
        0
    );
    sig::block(bit(TERMINATE));
    let (Ok(page), Ok(pages)) = (island(1), island(3)) else {
        return 301;
    };
    // It just fits, also if it is moved down to a multiple of 16.
    for offset in [FRAME, FRAME + 1, FRAME + 8, FRAME + 15, PAGE - 1, PAGE] {
        expect!(302, (offset, fits(page + offset)), (offset, true));
    }
    // Over the start or the end of what is mapped, with a part of the frame or none of it.
    for offset in [0, 1, 16, FRAME - 16, FRAME - 1] {
        expect!(303, (offset, too_far(page + offset)), (offset, 1009));
    }
    for beyond in [1, 16, FRAME / 2, FRAME, FRAME + 15] {
        let sp = page + PAGE + beyond.next_multiple_of(16);
        expect!(304, (beyond, too_far(sp)), (beyond, 1009));
    }
    // Over the boundaries of pages that nothing was written to.
    for sp in [pages + PAGE + 16, pages + 2 * PAGE + FRAME / 2 + 3] {
        expect!(305, fits(sp), true);
    }
    // Code, read-only for the program.
    let code = stacks as *const () as u64;
    expect!(306, too_far((code + 2 * FRAME) & !15), 1009);
    expect!(307, too_far(0), 1009);
    expect!(308, too_far(u64::MAX), 1009);
    shared(pages)
}

const PATTERN: u64 = 0x0101_0101_0101_0101;

/// Whether the three pages at `pages` hold the pattern everywhere but in the frame of `but`.
fn unchanged(mover: &Mover, pages: u64, but: Option<u64>) -> bool {
    let frame = but.map_or(0..0, |sp| (sp - FRAME) & !15..((sp - FRAME) & !15) + FRAME);
    (pages..pages + 3 * PAGE).step_by(8).all(|at| {
        frame.contains(&at) || mover.load_word(at) == Ok(PATTERN.wrapping_mul(at & 0xff | 1))
    })
}

/// A frame on two pages that parent and child share until one of them writes: the other one's do not
/// change.
fn shared(pages: u64) -> i64 {
    let Ok(mover) = Mover::new() else {
        return 310;
    };
    for at in (pages..pages + 3 * PAGE).step_by(8) {
        mover.store_word(at, PATTERN.wrapping_mul(at & 0xff | 1));
    }
    let sp = (pages + PAGE + FRAME / 2) & !15;
    let in_the_child = in_child(|| {
        expect!(311, fits(sp), true);
        // The bytes of a pipe are for one process.
        let Ok(mover) = Mover::new() else {
            return 312;
        };
        expect!(313, unchanged(&mover, pages, Some(sp)), true);
        0
    });
    expect!(314, in_the_child, 0);
    expect!(315, unchanged(&mover, pages, None), true);
    let Ok((go, says_go)) = sys::pipe() else {
        return 316;
    };
    let child = sys::fork();
    if child == 0 {
        let right =
            number_from(go) == 1 && Mover::new().is_ok_and(|mover| unchanged(&mover, pages, None));
        sys::exit(if right { 0 } else { 61 });
    }
    expect!(318, fits(sp), true);
    number_to(says_go, 1);
    expect!(319, end_of(child), 0);
    expect!(320, unchanged(&mover, pages, Some(sp)), true);
    0
}

// ---- end

/// The exit code of the new program, and of a child that exits.
const AFTER: i64 = 7;

#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    Exit,
    ThreadExit,
    Fault,
    Exec,
    /// The new program unblocks the signal, once it has come.
    ExecBlocked,
    /// Signal 9 a little before or after the other.
    Kill,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Reaction {
    Default,
    Ignored,
    Handled,
}

/// How each may end: by what it does, and by the signal, if that may be.
const ENDS: [(End, Reaction, i64, i64); 13] = [
    (End::Exit, Reaction::Default, AFTER, 1002),
    (End::Exit, Reaction::Handled, AFTER, AFTER),
    (End::ThreadExit, Reaction::Default, 0, 1002),
    (End::ThreadExit, Reaction::Handled, 0, 0),
    (End::Fault, Reaction::Default, 1009, 1002),
    (End::Fault, Reaction::Handled, 1009, 1009),
    (End::Exec, Reaction::Default, AFTER, 1002),
    // The new program has no handler.
    (End::Exec, Reaction::Handled, AFTER, 1002),
    (End::Exec, Reaction::Ignored, AFTER, AFTER),
    (End::ExecBlocked, Reaction::Handled, 1002, 1002),
    (End::ExecBlocked, Reaction::Default, 1002, 1002),
    (End::Kill, Reaction::Default, 1009, 1002),
    (End::Kill, Reaction::Handled, 1009, 1009),
];

/// What the parent's handler has found: how many children, the end of the last, and how often none.
static FOUND: AtomicU32 = AtomicU32::new(0);
static LAST_END: AtomicU64 = AtomicU64::new(0);
static IN_VAIN: AtomicU32 = AtomicU32::new(0);

extern "C" fn finds(_: u64, _: u64) {
    let mut found = 0;
    while let Ok(Some((_, status))) = sys::try_wait(sys::ANY) {
        let end = sys::exited(status).map_or(1000 + sys::ended_by(status), u64::from);
        LAST_END.store(end, SeqCst);
        found += 1;
    }
    if found == 0 {
        IN_VAIN.fetch_add(1, SeqCst);
    }
    FOUND.fetch_add(found, SeqCst);
}

extern "C" fn sleeps_until_go(_: u64) -> ! {
    while GO.load(SeqCst) == 0 {
        sys::futex_wait(&GO, 0, sys::FOREVER);
    }
    thread::exit()
}

/// The child: with two more threads if there may be, and `crew`.
fn ending(how: End, reaction: Reaction, crew: bool, (ready, go): (u32, u32)) -> i64 {
    match reaction {
        Reaction::Default => 0,
        Reaction::Ignored => sig::ignore(INTERRUPT),
        Reaction::Handled => sig::handle(INTERRUPT, count),
    };
    if how == End::ExecBlocked {
        sig::block(ALL);
    }
    let stacks = [(); 2].map(|()| Mapping::new(STACK).ok().filter(|_| crew));
    for stack in stacks.iter().flatten() {
        let _ = thread::spawn(sleeps_until_go, stack, 0); // refused with `threads=1`
    }
    number_to(ready, 1);
    // So it does not begin before the parent knows, however long that takes to wake.
    number_from(go);
    match how {
        End::Exit => {}
        End::ThreadExit => {
            GO.store(1, SeqCst);
            sys::futex_wake(&GO, u64::MAX);
            thread::exit()
        }
        End::Fault => thread::fault(),
        End::Exec => {
            sys::exec("/bin/stormer", b"stormer\0after\0");
            return 90;
        }
        End::ExecBlocked => {
            sys::exec("/bin/stormer", b"stormer\0after-blocked\0");
            return 91;
        }
        End::Kill => loop {
            sys::sleep_ms(1);
        },
    }
    AFTER
}

/// Signals 2, and 9 for [`End::Kill`], to a child that ends, `delay` ticks after it was told to, or
/// just before for the first eighth of all; `None` for none. The end that the handler for ended children found, and the ticks it took.
fn one_end(
    how: End,
    reaction: Reaction,
    crew: bool,
    delay: Option<u64>,
    share: (u64, u64),
) -> Result<(i64, u64), i64> {
    FOUND.store(0, SeqCst);
    let (ready, says_ready) = sys::pipe()?;
    let (go, says_go) = sys::pipe()?;
    let child = sys::fork();
    if child == 0 {
        sys::exit(ending(how, reaction, crew, (says_ready, go)));
    }
    if child < 0 || number_from(ready) != 1 {
        return Err(400);
    }
    let pid = child as u64;
    let before = delay.is_some() && how != End::Kill && share.0 < share.1 / 8;
    if before && sig::send(pid, INTERRUPT) != 0 {
        return Err(404);
    }
    let from = sys::clock_ticks();
    number_to(says_go, 1);
    if how == End::Kill {
        let (part, middle) = (share.0.abs_diff(share.1 / 2), share.1 / 2);
        let gap = us(20) * part / middle.max(1);
        let signals = if share.0 < middle {
            [INTERRUPT, KILL]
        } else {
            [KILL, INTERRUPT]
        };
        sig::send(pid, signals[0]);
        gives_way(gap);
        sig::send(pid, signals[1]);
    } else if let Some(delay) = delay.filter(|_| !before) {
        gives_way(delay);
        // The handler may have found it already.
        if !matches!(sig::send(pid, INTERRUPT), 0 | sys::ESRCH) {
            return Err(401);
        }
    }
    let waits = sys::clock_ticks();
    while FOUND.load(SeqCst) == 0 {
        if ms_since(waits) > LOST_MS + 1000 {
            return Err(402);
        }
        sys::futex_wait(&FOUND, 0, LOST_MS);
    }
    let took = sys::clock_ticks() - from;
    for fd in [ready, says_ready, go, says_go] {
        sys::close(fd.into());
    }
    // Once, and nothing is left of it.
    let once = FOUND.load(SeqCst) == 1 && IN_VAIN.load(SeqCst) == 0;
    if !once || sys::try_wait(sys::ANY) != Err(sys::ECHILD) {
        return Err(403);
    }
    Ok((LAST_END.load(SeqCst) as i64, took))
}

fn ends(rounds: u64, together: bool) -> i64 {
    sig::handle(CHILD_EXIT, finds);
    for (how, reaction, by_itself, by_signal) in ENDS {
        // How long it takes without a signal.
        let mut whole = us(20);
        if !matches!(how, End::Kill | End::ExecBlocked) {
            for crew in [false, true, false, true] {
                match one_end(how, reaction, crew, None, (0, 1)) {
                    Ok((end, took)) if end == by_itself => whole = whole.max(took),
                    other => {
                        eprintln!("stormer: {how:?}, {reaction:?}, no signal: {other:?}");
                        return 410;
                    }
                }
            }
        } else if how == End::ExecBlocked {
            whole = us(1000);
        }
        let mut seen = [0; 2];
        let mut round = 0;
        let mut longer = 0;
        while round < rounds {
            let delay = whole * 5 / 4 * round / rounds;
            let crew = round % 2 == 1;
            match one_end(how, reaction, crew, Some(delay), (round, rounds)) {
                Ok((end, _)) if end == by_signal => seen[1] += 1,
                Ok((end, _)) if end == by_itself => seen[0] += 1,
                other => {
                    eprintln!(
                        "stormer: {how:?}, {reaction:?}, crew {crew}, signal after {delay} of {whole} ticks: {other:?}"
                    );
                    return 411;
                }
            }
            round += 1;
            // Without a signal it was quicker than now: the machine is busier. Once more, for longer.
            if round == rounds && by_itself != by_signal && seen[0] == 0 && longer < 5 {
                (round, whole, longer) = (0, whole * 2, longer + 1);
            }
        }
        // From before the end to after it.
        if by_itself != by_signal {
            println!("stormer: {how:?}, {reaction:?}: ended by itself, by the signal: {seen:?}");
            let few = together || rounds < 20;
            expect!(412, few || (seen[0] > 0 && seen[1] > 0), true);
        }
    }
    sig::default(CHILD_EXIT);
    0
}

// ---- leak

/// Reads the pipe to its end, whatever signals come.
fn drains(fd: u32) {
    let mut bytes = [0; 512];
    while !matches!(sys::read(fd.into(), &mut bytes), 0 | sys::EBADF) {}
}

extern "C" fn reads_on(fd: u64) -> ! {
    drains(fd as u32);
    thread::exit()
}

/// A child of [`leak`]: works for a moment in a way that leaves something behind if its end is not
/// clean.
fn litters(kind: u64, r: &mut Random) -> i64 {
    for signal in SIGNALS {
        match r.below(3) {
            0 => sig::handle(signal, count),
            1 => sig::ignore(signal),
            _ => 0,
        };
    }
    sig::block(r.next() & BLOCKABLE);
    let Ok((reader, writer)) = sys::pipe() else {
        return 500;
    };
    match kind {
        // A stream from a child.
        0 | 1 => {
            if sys::fork() == 0 {
                sys::close(reader.into());
                let bytes = [7; 4096];
                for _ in 0..16 {
                    let _ = ulib::write_all(writer.into(), &bytes);
                }
                sys::exit(0);
            }
            sys::close(writer.into());
            drains(reader);
        }
        // Threads in calls that sleep, and one that ends.
        2 | 3 => {
            let stacks: [_; 4] = core::array::from_fn(|_| Mapping::new(STACK));
            for (i, stack) in stacks.iter().flatten().enumerate() {
                let entry = [reads_on, dozer, sleeps_until_go, dozer][i];
                let _ = thread::spawn(entry, stack, reader.into());
            }
            GO.store(1, SeqCst);
            sys::futex_wake(&GO, 1);
            sys::sleep_ms(1);
            if kind == 3 {
                sys::exec("/bin/stormer", b"stormer\0after\0");
            }
        }
        // Signals of its own, the last with no room for its frame, unless that is blocked.
        4 => {
            sig::handle(TERMINATE, count);
            sig::send(sys::getpid(), TERMINATE);
            signals_call_at(16, sys::KILL, sys::getpid(), INTERRUPT);
        }
        // A program that ends with what it was sent.
        _ => {
            sys::exec("/bin/stormer", b"stormer\0after\0");
        }
    }
    AFTER
}

fn leak(rounds: u64, seed: u64) -> i64 {
    let mut r = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut ends = [0; 2];
    for round in 0..rounds {
        let kind = r.below(6);
        r.next();
        let child = sys::fork();
        if child == 0 {
            sys::exit(litters(kind, &mut r));
        }
        expect!(510, child > 0, true);
        for _ in 0..r.below(4) {
            spin(us(r.below(200)));
            let signal = [INTERRUPT, TERMINATE, CHILD_EXIT, KILL][r.below(4) as usize];
            expect!(511, sig::send(child as u64, signal), 0);
        }
        match end_of(child) {
            AFTER => ends[0] += 1,
            1002 | 1009 | 1015 => ends[1] += 1,
            end => {
                eprintln!("stormer: round {round}, kind {kind}: {end}");
                return 514;
            }
        }
    }
    println!(
        "stormer: {} ended by themselves, {} by a signal",
        ends[0], ends[1]
    );
    expect!(513, ends[0] > 0 && ends[1] > 0, true);
    0
}
