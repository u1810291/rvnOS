//! Futexes and what `ulib` builds on them, for the kernel's tests (kernel/src/fstest/futex.rs). The
//! exit code is 0, or names the failing check, unless said otherwise. Nearly every sleep here has
//! no time limit, so a lost wake-up leaves the program asleep; the kernel's row has the limit.
//!
//! * `futexer single`: errors and timeouts, with one thread.
//! * `futexer huge`: time limits no counter reaches, ended by a wake.
//! * `futexer order`: how many are woken, and which.
//! * `futexer apart`: other addresses, and the same one in another process.
//! * `futexer hand-over N`: two threads take turns N times.
//! * `futexer gap N`: a word changes just as a thread goes to sleep at it, N times.
//! * `futexer race N`: wakes that race with time limits and changes of the word, each counted.
//! * `futexer mutex N`, `condvar N`, `join N`, `fork N`: see there.
//! * `futexer end HOW`: `exit` (code 5), `fault`, `exec` (code 9) or `kill` (by the kernel) while
//!   threads sleep in every way there is.
//! * `futexer last`: the last thread that is awake ends; the others sleep until killed.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use ulib::mem::Mapping;
use ulib::sync::{Condvar, Mutex};
use ulib::sys::{self, FOREVER};
use ulib::{println, thread};

ulib::entry!(main);

const STACK: u64 = 16 << 10;
/// Threads one test has at a time.
const MOST: usize = 9;
/// Nothing is mapped here, and this is kernel memory.
const UNMAPPED: u64 = 0x80_4000_0000;
const KERNEL: u64 = 0xffff_0000_0040_0000;

type Entry = extern "C" fn(u64) -> !;

const fn words<const N: usize>() -> [AtomicU32; N] {
    [const { AtomicU32::new(0) }; N]
}

/// The word most tests wait at, and another.
static WORD: AtomicU32 = AtomicU32::new(0);
static OTHER: AtomicU32 = AtomicU32::new(0);
/// The ids of a test's threads, for `join`.
static IDS: [AtomicU32; MOST] = words();
static READY: AtomicU32 = AtomicU32::new(0);
static STOP: AtomicU32 = AtomicU32::new(0);

macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            println!("futex check {} failed: got {got:?}, want {want:?}", $code);
            return $code;
        }
    }};
}

/// Ends the program from any thread.
fn fail(what: &str, value: i64) -> ! {
    println!("futexer: {what}: {value}");
    sys::exit(90)
}

fn main() -> i64 {
    let mut args = ulib::args().skip(1);
    let mode = args.next();
    let word = args.next().unwrap_or(b"");
    let count = ulib::decimal(word).unwrap_or(0) as u32;
    match mode {
        Some(b"single") => match errors() {
            0 => timeouts(),
            code => code,
        },
        Some(b"huge") => huge(),
        Some(b"order") => order(),
        Some(b"apart") => apart(),
        Some(b"hand-over") => hand_over(count),
        Some(b"gap") => gap(count),
        Some(b"race") => race(count),
        Some(b"mutex") => mutex(count),
        Some(b"condvar") => condvar(count),
        Some(b"join") => join(count),
        Some(b"fork") => fork(count),
        Some(b"end") => end(word),
        Some(b"after") => after(),
        Some(b"last") => last(),
        _ => 2,
    }
}

fn get(a: &AtomicU32) -> u32 {
    a.load(Ordering::Acquire)
}

fn set(a: &AtomicU32, value: u32) {
    a.store(value, Ordering::Release);
}

/// Waits until `f` holds, awake: for what no futex tells. `false` after 15 s.
fn until(f: impl Fn() -> bool) -> bool {
    let end = sys::clock_ticks() + 15 * sys::clock_frequency();
    while !f() {
        if sys::clock_ticks() > end {
            return false;
        }
        sys::yield_now();
    }
    true
}

/// Sleeps until `word` is not 0.
fn wait_set(word: &AtomicU32) {
    while get(word) == 0 {
        sys::futex_wait(word, 0, FOREVER);
    }
}

/// The threads of a test, in the places of `IDS`.
struct Team {
    stacks: [Option<Mapping>; MOST],
    count: usize,
}

impl Team {
    fn new() -> Self {
        Self {
            stacks: [const { None }; MOST],
            count: 0,
        }
    }

    fn start(&mut self, entry: Entry, arg: u64) {
        let i = self.count;
        let stack = match Mapping::new(STACK) {
            Ok(stack) => stack,
            Err(e) => fail("no stack", e),
        };
        if let Err(e) = thread::spawn_joinable(entry, &stack, arg, &IDS[i]) {
            fail("no thread", e);
        }
        self.stacks[i] = Some(stack);
        self.count += 1;
    }

    fn join(self) {
        for (stack, id) in self.stacks.into_iter().flatten().zip(&IDS) {
            thread::join(id);
            if stack.unmap() != 0 {
                fail("stack not unmapped", 0);
            }
        }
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

    /// From 1 to 8192, small ones as often as large ones.
    fn any_size(&mut self) -> u32 {
        1 << self.below(14)
    }

    /// Passes a little time, up to `n` turns of a loop.
    fn delay(&mut self, n: u32) {
        for _ in 0..self.below(n) {
            core::hint::spin_loop();
        }
    }
}

fn nanoseconds(ticks: u64, count: u32) -> u64 {
    ticks * 1_000_000_000 / sys::clock_frequency() / u64::from(count.max(1))
}

fn errors() -> i64 {
    let at = WORD.as_ptr() as u64;
    set(&WORD, 5);
    for off in 1..4 {
        expect!(1, sys::futex_wait_raw(at + off, 5, FOREVER), sys::EINVAL);
        expect!(2, sys::futex_wake_raw(at + off, 1), sys::EINVAL);
    }
    for expected in [5 | 1 << 32, 1 << 63, u64::MAX] {
        expect!(3, sys::futex_wait_raw(at, expected, FOREVER), sys::EINVAL);
    }
    // Outside user space, on both sides of it.
    for bad in [
        0,
        4,
        KERNEL,
        u64::MAX - 3,
        0x7f_ffff_fffc,
        0x100_0000_0000,
        1 << 63,
    ] {
        expect!(4, sys::futex_wait_raw(bad, 0, FOREVER), sys::EFAULT);
        expect!(5, sys::futex_wake_raw(bad, u64::MAX), sys::EFAULT);
    }
    // Inside it, not mapped: a wake does not look.
    expect!(6, sys::futex_wait_raw(UNMAPPED, 0, FOREVER), sys::EFAULT);
    expect!(7, sys::futex_wake_raw(UNMAPPED, 1), 0);
    let Ok(page) = Mapping::new(1) else { return 8 };
    let last = page.address() + page.bytes() - 4;
    expect!(9, sys::futex_wait_raw(last, 0, 0), sys::ETIMEDOUT);
    expect!(10, sys::futex_wait_raw(last, 1, FOREVER), sys::EAGAIN);
    expect!(11, sys::futex_wait_raw(last + 4, 0, FOREVER), sys::EFAULT);
    expect!(12, page.unmap(), 0);
    expect!(13, sys::futex_wait_raw(last, 0, FOREVER), sys::EFAULT);
    // The program's text can be read, if not written.
    let text = main as fn() -> i64 as usize as u64 & !3;
    expect!(14, sys::futex_wait_raw(text, 0, FOREVER), sys::EAGAIN);
    // Nobody was left in a queue, and nothing was written.
    for at in [at, last, UNMAPPED, text] {
        expect!(15, sys::futex_wake_raw(at, u64::MAX), 0);
    }
    expect!(16, get(&WORD), 5);
    0
}

fn timeouts() -> i64 {
    set(&WORD, 5);
    for ms in [0, 1, FOREVER] {
        expect!(21, sys::futex_wait(&WORD, 6, ms), sys::EAGAIN);
    }
    let frequency = sys::clock_frequency();
    for ms in [0, 1, 2, 3, 7, 20, 100] {
        let start = sys::clock_ticks();
        expect!(22, sys::futex_wait(&WORD, 5, ms), sys::ETIMEDOUT);
        let ticks = sys::clock_ticks() - start;
        expect!(23, (ms, ticks * 1000 >= ms * frequency), (ms, true));
    }
    // With 0 it does not sleep: not even the shortest sleep each time.
    let start = sys::clock_ticks();
    for _ in 0..1000 {
        expect!(24, sys::futex_wait(&WORD, 5, 0), sys::ETIMEDOUT);
    }
    expect!(25, sys::clock_ticks() - start < frequency, true);
    expect!(26, sys::futex_wake(&WORD, 1), 0);
    0
}

/// Wakes one at `WORD`, without changing it, as soon as one waits.
extern "C" fn wakes_one(_: u64) -> ! {
    sys::sleep_ms(10);
    while sys::futex_wake(&WORD, 1) == 0 {
        sys::sleep_ms(1);
    }
    thread::exit()
}

fn huge() -> i64 {
    for ms in [
        FOREVER,
        FOREVER - 1,
        1 << 63,
        FOREVER / 1000,
        FOREVER / sys::clock_frequency() + 1,
    ] {
        let mut team = Team::new();
        team.start(wakes_one, 0);
        expect!(1, (ms, sys::futex_wait(&WORD, 0, ms)), (ms, 0));
        team.join();
    }
    0
}

/// Who came back from its wait, in this order.
static WOKEN: AtomicU32 = AtomicU32::new(0);
static WHO: [AtomicU32; MOST] = words();

fn sleeps_at(word: &AtomicU32, i: u64) -> ! {
    READY.fetch_add(1, Ordering::AcqRel);
    let r = sys::futex_wait(word, 0, FOREVER);
    if r != 0 {
        fail("a wait came back", r);
    }
    set(
        &WHO[WOKEN.fetch_add(1, Ordering::AcqRel) as usize],
        i as u32,
    );
    thread::exit()
}

extern "C" fn sleeps(i: u64) -> ! {
    sleeps_at(&WORD, i)
}

extern "C" fn sleeps_elsewhere(i: u64) -> ! {
    sleeps_at(&OTHER, i)
}

/// Starts a thread that sleeps, and gives it time to.
fn start_asleep(team: &mut Team, entry: Entry) -> bool {
    let i = team.count as u32;
    team.start(entry, i.into());
    let ready = until(|| get(&READY) == i + 1);
    sys::sleep_ms(40);
    ready
}

fn woken(n: u32) -> bool {
    let came = until(|| get(&WOKEN) >= n);
    sys::sleep_ms(20);
    came && get(&WOKEN) == n
}

fn order() -> i64 {
    let mut team = Team::new();
    for _ in 0..6 {
        expect!(1, start_asleep(&mut team, sleeps), true);
    }
    expect!(2, sys::futex_wake(&WORD, 0), 0);
    expect!(3, woken(0), true);
    expect!(4, sys::futex_wake(&WORD, 1), 1);
    expect!(5, (woken(1), get(&WHO[0])), (true, 0));
    expect!(6, sys::futex_wake(&WORD, 2), 2);
    // Two at once may come back in either order.
    expect!(7, (woken(3), get(&WHO[1]) + get(&WHO[2])), (true, 1 + 2));
    expect!(8, sys::futex_wake(&WORD, 1), 1);
    expect!(9, (woken(4), get(&WHO[3])), (true, 3));
    expect!(10, sys::futex_wake(&WORD, FOREVER), 2);
    expect!(11, woken(6), true);
    expect!(12, sys::futex_wake(&WORD, FOREVER), 0);
    team.join();
    0
}

fn exit_code(pid: i64) -> Result<Option<u8>, i64> {
    sys::wait(pid).map(|(_, status)| sys::exited(status))
}

fn apart() -> i64 {
    let mut team = Team::new();
    for entry in [sleeps as Entry, sleeps, sleeps_elsewhere] {
        expect!(1, start_asleep(&mut team, entry), true);
    }
    let child = sys::fork();
    if child == 0 {
        // Nobody waits in the copy, and what the parent does is not for it.
        let nobody = sys::futex_wake(&WORD, FOREVER) + sys::futex_wake(&OTHER, FOREVER);
        let r = sys::futex_wait(&WORD, 0, 300);
        sys::exit(i64::from(nobody != 0 || r != sys::ETIMEDOUT));
    }
    sys::sleep_ms(100);
    expect!(2, sys::futex_wake(&READY, FOREVER), 0);
    expect!(3, sys::futex_wake(&WORD, FOREVER), 2);
    expect!(4, (woken(2), get(&WHO[0]) + get(&WHO[1])), (true, 1));
    expect!(5, sys::futex_wake(&WORD, FOREVER), 0);
    expect!(6, sys::futex_wake(&OTHER, FOREVER), 1);
    expect!(7, (woken(3), get(&WHO[2])), (true, 2));
    team.join();
    expect!(8, exit_code(child), Ok(Some(0)));
    0
}

/// Whose turn it is, on a page of its own; how many turns there are; whether to vary the time.
static TURN: OnePage = OnePage(AtomicU32::new(0));
static TURNS: AtomicU32 = AtomicU32::new(0);
static VARY: AtomicU32 = AtomicU32::new(0);
/// Turns that began with a wake-up.
static SLEPT: AtomicU32 = AtomicU32::new(0);

#[repr(align(4096))]
struct OnePage(AtomicU32);

/// Two of these take turns. With `VARY` each looks at the word for a while before it sleeps and
/// takes a while before it changes it, so that the change meets the other at every point of its wait.
extern "C" fn takes_turns(i: u64) -> ! {
    let word = &TURN.0;
    let turns = get(&TURNS);
    let vary = get(&VARY) != 0;
    let mut random = Random(0x1234_5678 + i as u32);
    let (mut mine, mut slept) = (i as u32, 0);
    while mine < turns {
        let mut looks = if vary { random.any_size() } else { 0 };
        loop {
            let now = get(word);
            if now == mine {
                break;
            }
            if looks > 0 {
                looks -= 1;
                core::hint::spin_loop();
                continue;
            }
            match sys::futex_wait(word, now, FOREVER) {
                0 => slept += 1,
                sys::EAGAIN => {}
                r => fail("wait for a turn", r),
            }
        }
        if vary {
            let n = random.any_size();
            random.delay(n);
        }
        set(word, mine + 1);
        sys::futex_wake(word, 1);
        mine += 2;
    }
    SLEPT.fetch_add(slept, Ordering::AcqRel);
    thread::exit()
}

fn start_turns(turns: u32, vary: bool) -> Team {
    set(&TURN.0, 0);
    set(&TURNS, turns);
    set(&VARY, vary.into());
    set(&SLEPT, 0);
    let mut team = Team::new();
    team.start(takes_turns, 0);
    team.start(takes_turns, 1);
    team
}

fn hand_over(turns: u32) -> i64 {
    let start = sys::clock_ticks();
    start_turns(turns, false).join();
    let ns = nanoseconds(sys::clock_ticks() - start, turns);
    expect!(1, get(&TURN.0), turns);
    println!(
        "futexer: {ns} ns for each of {turns} hand-overs, {} after a sleep",
        get(&SLEPT)
    );
    start_turns(turns, true).join();
    expect!(2, get(&TURN.0), turns);
    println!(
        "futexer: {turns} hand-overs at varied times, {} after a sleep",
        get(&SLEPT)
    );
    0
}

/// Pairs that `gap` runs at once, so that they also meet at the kernel's lock.
const PAIRS: usize = 2;
/// The word a pair's sleeper waits at, and the round it is in, each on a page of its own.
static CHANGES: [OnePage; PAIRS] = [const { OnePage(AtomicU32::new(0)) }; PAIRS];
static ROUNDS: [OnePage; PAIRS] = [const { OnePage(AtomicU32::new(0)) }; PAIRS];

extern "C" fn sleeps_in_gap(i: u64) -> ! {
    let (word, round) = (&CHANGES[i as usize].0, &ROUNDS[i as usize].0);
    let mut random = Random(0x1234_5678 + i as u32);
    for n in 0..get(&TURNS) {
        set(round, n + 1);
        random.delay(16);
        while get(word) == n {
            // One change and one wake: if that is missed, nothing else ends this.
            match sys::futex_wait(word, n, FOREVER) {
                0 | sys::EAGAIN => {}
                r => fail("wait in the gap", r),
            }
        }
    }
    thread::exit()
}

/// Changes the word once in every round, when the other has just begun its call. The wakes before
/// that make it shorter than the other's way: they leave the kernel's lock in this CPU's cache, so
/// that the last one gets it at once, while the word is still in the other's. A kernel that reads
/// the word before the thread is in the queue then has a gap in which this fits.
extern "C" fn changes_in_gap(i: u64) -> ! {
    let (word, round) = (&CHANGES[i as usize].0, &ROUNDS[i as usize].0);
    let mut random = Random(0x8765_4321 - i as u32);
    for n in 0..get(&TURNS) {
        let mut looks = 0u32;
        while get(round) != n + 1 {
            looks += 1;
            if looks.is_multiple_of(1000) {
                sys::yield_now();
            }
            core::hint::spin_loop();
        }
        for _ in 0..random.below(4) {
            sys::futex_wake(&OTHER, 1);
        }
        random.delay(64);
        set(word, n + 1);
        sys::futex_wake(word, 1);
    }
    thread::exit()
}

fn gap(rounds: u32) -> i64 {
    set(&TURNS, rounds);
    let mut team = Team::new();
    for i in 0..PAIRS as u64 {
        team.start(sleeps_in_gap, i);
        team.start(changes_in_gap, i);
    }
    team.join();
    for i in 0..PAIRS {
        expect!(1, (get(&CHANGES[i].0), get(&ROUNDS[i].0)), (rounds, rounds));
    }
    0
}

const WAKERS: u32 = 2;
/// Wakes the kernel counted, waits that returned "woken", and what else waits returned.
static COUNTED: AtomicU32 = AtomicU32::new(0);
static CAME: AtomicU32 = AtomicU32::new(0);
static CHANGED: AtomicU32 = AtomicU32::new(0);
static TIMED_OUT: AtomicU32 = AtomicU32::new(0);

extern "C" fn waits_shortly(i: u64) -> ! {
    let mut random = Random(77 + i as u32);
    while get(&STOP) == 0 {
        let now = get(&WORD);
        random.delay(64);
        // With one CPU the word changes under it only if it lets others run here. A yield may
        // go to another waiter every time; a sleep lets the wakers go on.
        match random.below(32) {
            0 => {
                sys::sleep_ms(1);
            }
            1..=4 => sys::yield_now(),
            _ => {}
        }
        let ms = random.below(3).into();
        let counter = match sys::futex_wait(&WORD, now, ms) {
            0 => &CAME,
            sys::EAGAIN => &CHANGED,
            sys::ETIMEDOUT => &TIMED_OUT,
            r => fail("wait in the race", r),
        };
        counter.fetch_add(1, Ordering::AcqRel);
    }
    thread::exit()
}

extern "C" fn wakes_often(rounds: u64) -> ! {
    let mut random = Random(thread::id() + 1);
    // Longer than asked if a case has not happened yet, up to a cap.
    let end = sys::clock_ticks() + 10 * sys::clock_frequency();
    let mut round = 0;
    while round < rounds || (!every_case() && sys::clock_ticks() < end) {
        if random.below(2) == 0 {
            WORD.fetch_add(1, Ordering::AcqRel);
        }
        let count = random.below(3);
        let n = sys::futex_wake(&WORD, count.into());
        if !(0..=i64::from(count)).contains(&n) {
            fail("more woken than asked for", n);
        }
        COUNTED.fetch_add(n as u32, Ordering::AcqRel);
        // Now and then nobody wakes, and time runs out.
        match round % 64 {
            0 => {
                sys::sleep_ms(2);
            }
            r if r % 8 == 0 => sys::yield_now(),
            _ => random.delay(256),
        }
        round += 1;
    }
    thread::exit()
}

/// A wait has been woken, one has found another value and one has run out of time.
fn every_case() -> bool {
    [&CAME, &CHANGED, &TIMED_OUT].iter().all(|n| get(n) > 0)
}

fn race(rounds: u32) -> i64 {
    let mut team = Team::new();
    for _ in 0..WAKERS {
        team.start(wakes_often, rounds.into());
    }
    for i in 0..4 {
        team.start(waits_shortly, i);
    }
    for id in &IDS[..WAKERS as usize] {
        thread::join(id);
    }
    set(&STOP, 1);
    team.join();
    println!(
        "futexer: {} wakes counted, {} waits woken, {} found another value, {} ran out of time",
        get(&COUNTED),
        get(&CAME),
        get(&CHANGED),
        get(&TIMED_OUT)
    );
    expect!(1, get(&CAME), get(&COUNTED));
    expect!(2, every_case(), true);
    0
}

const LOCKERS: u32 = 8;
static LOCK: Mutex = Mutex::new();
/// Changed only with `LOCK` held, by a load and a store.
static TOTAL: AtomicU64 = AtomicU64::new(0);

extern "C" fn adds(rounds: u64) -> ! {
    let mut random = Random(thread::id() + 1);
    for round in 0..rounds {
        let guard = if round % 8 == 0 {
            LOCK.try_lock().unwrap_or_else(|| LOCK.lock())
        } else {
            LOCK.lock()
        };
        let total = TOTAL.load(Ordering::Relaxed);
        random.delay(16);
        if round % 64 == 0 {
            sys::yield_now(); // with one CPU the others come to wait only so
        }
        TOTAL.store(total + 1, Ordering::Relaxed);
        drop(guard);
    }
    thread::exit()
}

fn mutex(rounds: u32) -> i64 {
    let guard = LOCK.lock();
    expect!(1, LOCK.try_lock().is_none(), true);
    drop(guard);
    expect!(2, LOCK.try_lock().is_some(), true);
    const PAIRS: u32 = 100_000;
    let start = sys::clock_ticks();
    for _ in 0..PAIRS {
        drop(core::hint::black_box(&LOCK).lock());
    }
    let ns = nanoseconds(sys::clock_ticks() - start, PAIRS);
    println!("futexer: {ns} ns to lock and unlock a free mutex");
    let mut team = Team::new();
    for _ in 0..LOCKERS {
        team.start(adds, rounds.into());
    }
    team.join();
    let want = u64::from(LOCKERS) * u64::from(rounds);
    expect!(3, TOTAL.load(Ordering::Relaxed), want);
    expect!(4, LOCK.try_lock().is_some(), true);
    0
}

const SLOTS: u32 = 4;
const MAKERS: u32 = 3;
const TAKERS: u32 = 3;
const ITEMS: usize = 6000;
/// A ring of items, with `LOCK` held for every access: how many were put in and taken out.
static RING: [AtomicU32; SLOTS as usize] = words();
static PUT: AtomicU32 = AtomicU32::new(0);
static TAKEN: AtomicU32 = AtomicU32::new(0);
static ROOM: Condvar = Condvar::new();
static FILLED: Condvar = Condvar::new();
/// How often each item was taken.
static SEEN: [AtomicU32; ITEMS] = words();
/// Items each maker makes.
static EACH: AtomicU32 = AtomicU32::new(0);

fn plain(a: &AtomicU32) -> u32 {
    a.load(Ordering::Relaxed)
}

extern "C" fn makes(i: u64) -> ! {
    let each = get(&EACH);
    for item in i as u32 * each..(i as u32 + 1) * each {
        let mut guard = LOCK.lock();
        while plain(&PUT) - plain(&TAKEN) == SLOTS {
            guard = ROOM.wait(guard);
        }
        let at = plain(&PUT);
        RING[(at % SLOTS) as usize].store(item, Ordering::Relaxed);
        PUT.store(at + 1, Ordering::Relaxed);
        drop(guard);
        FILLED.notify_one();
    }
    thread::exit()
}

extern "C" fn takes(_: u64) -> ! {
    let all = MAKERS * get(&EACH);
    loop {
        let mut guard = LOCK.lock();
        while plain(&PUT) == plain(&TAKEN) && plain(&TAKEN) < all {
            guard = FILLED.wait(guard);
        }
        let at = plain(&TAKEN);
        if at == all {
            break;
        }
        let item = plain(&RING[(at % SLOTS) as usize]);
        TAKEN.store(at + 1, Ordering::Relaxed);
        drop(guard);
        SEEN[item as usize].fetch_add(1, Ordering::Relaxed);
        ROOM.notify_one();
        if at + 1 == all {
            FILLED.notify_all(); // there will be no more
        }
    }
    thread::exit()
}

static GATE: Condvar = Condvar::new();

extern "C" fn waits_at_gate(_: u64) -> ! {
    let mut guard = LOCK.lock();
    READY.fetch_add(1, Ordering::Relaxed);
    while plain(&STOP) == 0 {
        guard = GATE.wait(guard);
    }
    drop(guard);
    thread::exit()
}

fn condvar(items: u32) -> i64 {
    let each = items.min(ITEMS as u32) / MAKERS;
    set(&EACH, each);
    let mut team = Team::new();
    for i in 0..MAKERS {
        team.start(makes, i.into());
    }
    for i in 0..TAKERS {
        team.start(takes, i.into());
    }
    team.join();
    let all = MAKERS * each;
    expect!(1, (get(&PUT), get(&TAKEN)), (all, all));
    let wrong = SEEN.iter().take(all as usize).position(|n| get(n) != 1);
    expect!(2, wrong, None);

    // All at once.
    let mut team = Team::new();
    for _ in 0..5 {
        team.start(waits_at_gate, 0);
    }
    expect!(3, until(|| get(&READY) == 5), true);
    let guard = LOCK.lock();
    STOP.store(1, Ordering::Relaxed);
    drop(guard);
    GATE.notify_all();
    team.join();

    // Nobody notifies.
    for ms in [0, 1, 30] {
        let start = sys::clock_ticks();
        let (guard, late) = GATE.wait_timeout(LOCK.lock(), ms);
        let ticks = sys::clock_ticks() - start;
        expect!(4, late && LOCK.try_lock().is_none(), true);
        expect!(5, ticks * 1000 >= ms * sys::clock_frequency(), true);
        drop(guard);
    }
    0
}

/// What a joined thread leaves, written without any order of its own.
static LEFT: [AtomicU32; 64] = words();

extern "C" fn leaves_words(round: u64) -> ! {
    Random(round as u32 + 1).delay(2000);
    // Its stack is in use to the end.
    let mut on_stack = [0u32; 64];
    for (i, w) in on_stack.iter_mut().enumerate() {
        *w = round as u32 + i as u32;
    }
    for (from, to) in core::hint::black_box(&on_stack).iter().zip(&LEFT) {
        to.store(*from, Ordering::Relaxed);
    }
    thread::exit()
}

fn left_by(round: u32) -> bool {
    let mut left = LEFT.iter().zip(round..);
    left.all(|(w, want)| w.load(Ordering::Relaxed) == want)
}

extern "C" fn joins_too(round: u64) -> ! {
    thread::join(&IDS[0]);
    if !left_by(round as u32) {
        fail("not all visible to the second one that joins", round as i64);
    }
    thread::exit()
}

fn join(rounds: u32) -> i64 {
    for round in 1..=rounds {
        let mut team = Team::new();
        team.start(leaves_words, round.into());
        if round % 4 == 0 {
            team.start(joins_too, round.into());
        }
        Random(round).delay(4000);
        thread::join(&IDS[0]);
        // At once: the thread must be done with its stack.
        let stack = team.stacks[0].take();
        expect!(1, stack.map(Mapping::unmap), Some(0));
        expect!(2, (round, left_by(round)), (round, true));
        thread::join(&IDS[0]); // it has ended: no sleep
        thread::join(&IDS[1]);
        team.join(); // the second one's stack
    }
    0
}

/// On pages of their own, so that they are shared with the child until they are written.
static SHARED: OnePage = OnePage(AtomicU32::new(1));
static ID: OnePage = OnePage(AtomicU32::new(0));

extern "C" fn sleeps_on_shared(_: u64) -> ! {
    READY.fetch_add(1, Ordering::AcqRel);
    while get(&SHARED.0) == 1 {
        let r = sys::futex_wait(&SHARED.0, 1, FOREVER);
        if r != 0 && r != sys::EAGAIN {
            fail("wait on a shared page", r);
        }
    }
    thread::exit()
}

extern "C" fn waits_for_stop(_: u64) -> ! {
    wait_set(&STOP);
    thread::exit()
}

fn fork(rounds: u32) -> i64 {
    // The word changes on a page that the child still has as it was.
    let mut team = Team::new();
    team.start(sleeps_on_shared, 0);
    expect!(1, until(|| get(&READY) == 1), true);
    sys::sleep_ms(30);
    let child = sys::fork();
    if child == 0 {
        let word = &SHARED.0;
        expect!(100, sys::futex_wake(word, FOREVER), 0);
        expect!(101, sys::futex_wait(word, 1, 60), sys::ETIMEDOUT);
        set(word, 7);
        expect!(102, sys::futex_wait(word, 1, FOREVER), sys::EAGAIN);
        expect!(103, sys::futex_wait(word, 7, 1), sys::ETIMEDOUT);
        return 0;
    }
    set(&SHARED.0, 2);
    expect!(2, sys::futex_wake(&SHARED.0, FOREVER), 1);
    team.join();
    expect!(3, exit_code(child), Ok(Some(0)));
    expect!(4, get(&SHARED.0), 2);

    // The kernel clears a thread's id on such a page.
    let Ok(stack) = Mapping::new(STACK) else {
        return 5;
    };
    let id = thread::spawn_joinable(waits_for_stop, &stack, 0, &ID.0).unwrap_or(0);
    let child = sys::fork();
    if child == 0 {
        sys::sleep_ms(60);
        return i64::from(id == 0 || get(&ID.0) != id);
    }
    set(&STOP, 1);
    sys::futex_wake(&STOP, FOREVER);
    thread::join(&ID.0);
    expect!(6, stack.unmap(), 0);
    expect!(7, exit_code(child), Ok(Some(0)));

    // The word's page is shared and copied again and again while two threads take turns on it.
    let turns = 100 * rounds;
    let team = start_turns(turns, true);
    let mut forks = 0;
    while forks < rounds || get(&TURN.0) < turns {
        let child = sys::fork();
        if child == 0 {
            sys::exit(0);
        }
        expect!(8, exit_code(child), Ok(Some(0)));
        forks += 1;
    }
    team.join();
    expect!(9, get(&TURN.0), turns);
    println!("futexer: {turns} turns beside {forks} forks");
    0
}

static NEVER: Condvar = Condvar::new();

extern "C" fn sleeps_in_mutex(_: u64) -> ! {
    let _guard = LOCK.lock();
    fail("got a mutex that is held", 0)
}

extern "C" fn sleeps_in_condvar(_: u64) -> ! {
    static OWN: Mutex = Mutex::new();
    let _guard = NEVER.wait(OWN.lock());
    fail("a condition came true", 0)
}

extern "C" fn sleeps_in_join(_: u64) -> ! {
    thread::join(&IDS[0]);
    fail("joined a thread that sleeps", 0)
}

/// Starts threads that sleep until the program ends, two in each way.
fn all_asleep() -> Team {
    core::mem::forget(LOCK.lock());
    let mut team = Team::new();
    for entry in [
        sleeps as Entry,
        sleeps_elsewhere,
        sleeps_in_mutex,
        sleeps_in_condvar,
        sleeps_in_join,
    ] {
        team.start(entry, 0);
    }
    for entry in [sleeps as Entry, sleeps_in_mutex, sleeps_in_join] {
        team.start(entry, 1);
    }
    sys::sleep_ms(50);
    team
}

fn end(how: &[u8]) -> i64 {
    let _team = all_asleep();
    println!("futexer: asleep");
    match how {
        b"exit" => return 5,
        b"fault" => thread::fault(),
        b"exec" => {
            sys::exec("/bin/futexer", b"futexer\0after\0");
        }
        _ => {
            sys::futex_wait(&STOP, 0, FOREVER);
        }
    }
    3
}

/// The new program: the same addresses, where nobody waits any more.
fn after() -> i64 {
    for word in [&WORD, &OTHER, &IDS[0], &STOP] {
        expect!(1, sys::futex_wake(word, FOREVER), 0);
    }
    expect!(2, sys::futex_wait(&WORD, 0, 5), sys::ETIMEDOUT);
    // It can have threads that wait, as any program.
    let mut team = Team::new();
    team.start(wakes_one, 0);
    expect!(3, sys::futex_wait(&WORD, 0, FOREVER), 0);
    team.join();
    9
}

fn last() -> i64 {
    let _team = all_asleep();
    println!("futexer: asleep");
    thread::exit()
}
