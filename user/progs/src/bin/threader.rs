//! Threads, for the kernel's tests (kernel/src/fstest/thread.rs). The exit code is 0, or names the
//! failing check, unless said otherwise.
//!
//! * `threader basic CPUS`: what a thread starts with, and what is its own.
//! * `threader memory`: a mapping of one thread is the stack of another.
//! * `threader first`: the first thread ends, the others go on (exit code 7).
//! * `threader last`: every thread ends with `thread_exit`.
//! * `threader tid`: when the word at `tid_address` is set and cleared.
//! * `threader causes N`: N processes whose threads all end them at once.
//! * `threader end HOW`: `exit` (code 5), `fault` or `kill` (by the kernel) from one thread while
//!   others run, sleep in every call that can, read the disk, map and make threads.
//! * `threader exec WHO`: the same with `exec` by the first thread (`main`), another (`thread`), or
//!   three at once (`race`); the new program, `threader after PID`, ends with 9.
//! * `threader again N`: N execs, each with other threads there.
//! * `threader fork N`: forks while others write the same pages and make threads.
//! * `threader wait N`: several threads in `wait`, for one child and for several.
//! * `threader limits`, `errors`, `storm N`, `framebuffer`, `off`: see there.
//! * `threader hold`: threads until refused, then sleeps until killed.
//! * `threader churn`: makes threads until killed.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use ulib::mem::{Mapping, Mover};
use ulib::{fb, println, sys, thread};

ulib::entry!(main);

/// Threads of a process at most (kernel/src/process.rs, `MAX_THREADS`).
const MOST: usize = 64;
const STACK: u64 = 16 << 10;
/// Long enough for any wait here on one CPU; whoever sleeps this long was not woken.
const LONG_MS: u64 = 60_000;
/// Nothing is mapped here, and this is kernel memory.
const UNMAPPED: u64 = 0x80_4000_0000;
const KERNEL: u64 = 0xffff_0000_0040_0000;

type Entry = extern "C" fn(u64) -> !;
type Words<const N: usize> = [AtomicU64; N];

const fn words<const N: usize>() -> Words<N> {
    [const { AtomicU64::new(0) }; N]
}

/// `tid_address` of each thread.
static TIDS: [AtomicU32; MOST] = [const { AtomicU32::new(0) }; MOST];
/// What each thread found.
static FOUND: Words<MOST> = words();
/// How many threads have come to the starting line, and whether they may go.
static READY: AtomicU64 = AtomicU64::new(0);
static GO: AtomicU64 = AtomicU64::new(0);
static STOP: AtomicU64 = AtomicU64::new(0);
/// The child that `wait` is about, and the process that calls `exec`.
static CHILD: AtomicU64 = AtomicU64::new(0);

macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            println!("thread check {} failed: got {got:?}, want {want:?}", $code);
            return $code;
        }
    }};
}

fn main() -> i64 {
    let mut args = ulib::args().skip(1);
    let mode = args.next();
    let word = args.next().unwrap_or(b"");
    let count = ulib::decimal(word).unwrap_or(0);
    match mode {
        Some(b"basic") => basic(count),
        Some(b"memory") => memory(),
        Some(b"first") => first(),
        Some(b"last") => last(),
        Some(b"tid") => tid(),
        Some(b"causes") => causes(count),
        Some(b"end") => end(word),
        Some(b"exec") => exec(word),
        Some(b"after") => after(count),
        Some(b"again") => again(count),
        Some(b"fork") => fork(count),
        Some(b"wait") => waits(count),
        Some(b"limits") => limits(),
        Some(b"errors") => errors(),
        Some(b"storm") => storm(count),
        Some(b"framebuffer") => framebuffer(),
        Some(b"claim") => claim(),
        Some(b"off") => off(),
        Some(b"hold") => hold(),
        Some(b"churn") => churn(),
        _ => 2,
    }
}

fn get(a: &AtomicU64) -> u64 {
    a.load(Ordering::Acquire)
}

fn set(a: &AtomicU64, value: u64) {
    a.store(value, Ordering::Release);
}

/// Waits until `f` holds, `false` after `LONG_MS / 4`.
fn until(f: impl Fn() -> bool) -> bool {
    let end = sys::clock_ticks() + LONG_MS / 4 * sys::clock_frequency() / 1000;
    while !f() {
        if sys::clock_ticks() > end {
            return false;
        }
        sys::yield_now();
    }
    true
}

/// Room for the stacks of all threads.
struct Stacks(Mapping);

impl Stacks {
    fn new() -> Self {
        match Mapping::new(MOST as u64 * STACK) {
            Ok(m) => Self(m),
            Err(e) => sys::exit(-e),
        }
    }

    fn top(&self, i: usize) -> u64 {
        self.0.address() + (i as u64 + 1) * STACK
    }

    /// Starts thread `i` with `arg` = `i` and its thread-local value.
    fn try_start(&self, i: usize, entry: Entry) -> i64 {
        let at = TIDS[i].as_ptr() as u64;
        sys::thread_create(entry as usize as u64, self.top(i), i as u64, local(i), at)
    }

    /// The same; ends the program if it is refused.
    fn start(&self, i: usize, entry: Entry) -> u32 {
        let r = self.try_start(i, entry);
        if r <= 0 {
            println!("thread {i} not started: {r}");
            sys::exit(100);
        }
        r as u32
    }
}

fn local(i: usize) -> u64 {
    0x7000_0000_0000_0000 | i as u64
}

/// Whether thread `i` ends in time.
fn join(i: usize) -> bool {
    until(|| TIDS[i].load(Ordering::Acquire) == 0)
}

/// Comes to the starting line and waits for `GO`.
fn line_up() {
    READY.fetch_add(1, Ordering::AcqRel);
    while get(&GO) == 0 {
        sys::yield_now();
    }
}

/// Sends off `n` threads once all have lined up.
fn send_off(n: u64) -> bool {
    let ready = until(|| get(&READY) >= n);
    set(&READY, 0);
    set(&GO, 1);
    ready
}

/// What the entry `thread_regs` records (keep in sync with its offsets).
#[repr(C)]
struct Registers {
    x: [u64; 31],
    sp: u64,
    fpsr: u64,
    fpcr: u64,
    tpidr: u64,
    nzcv: u64,
    q: [u128; 32],
}

const _: () = assert!(core::mem::size_of::<Registers>() == 800);

core::arch::global_asm!(
    r#"
.section .text.thread_regs, "ax"
.global thread_regs
thread_regs:
    sub     sp, sp, #800
    stp     x0, x1, [sp, #0]
    stp     x2, x3, [sp, #16]
    stp     x4, x5, [sp, #32]
    stp     x6, x7, [sp, #48]
    stp     x8, x9, [sp, #64]
    stp     x10, x11, [sp, #80]
    stp     x12, x13, [sp, #96]
    stp     x14, x15, [sp, #112]
    stp     x16, x17, [sp, #128]
    stp     x18, x19, [sp, #144]
    stp     x20, x21, [sp, #160]
    stp     x22, x23, [sp, #176]
    stp     x24, x25, [sp, #192]
    stp     x26, x27, [sp, #208]
    stp     x28, x29, [sp, #224]
    str     x30, [sp, #240]
    add     x9, sp, #800
    str     x9, [sp, #248]
    mrs     x9, fpsr
    mrs     x10, fpcr
    stp     x9, x10, [sp, #256]
    mrs     x9, tpidr_el0
    mrs     x10, nzcv
    stp     x9, x10, [sp, #272]
    add     x9, sp, #288
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    str     q\n, [x9, #(16*\n)]
.endr
    mov     x1, sp
    bl      registers_main

// fp_hold(value, rounds): fills q0..q31 and TPIDR_EL0 with value, yields `rounds` times and
// returns the bits that ever differed.
.global fp_hold
fp_hold:
    stp     d8, d9, [sp, #-64]!
    stp     d10, d11, [sp, #16]
    stp     d12, d13, [sp, #32]
    stp     d14, d15, [sp, #48]
    mov     x9, x0
    mov     x11, #0
    msr     tpidr_el0, x9
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    dup     v\n\().2d, x9
.endr
1:  mov     x8, #2                  // yield
    svc     #0
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    mov     x12, v\n\().d[0]
    eor     x12, x12, x9
    orr     x11, x11, x12
    mov     x12, v\n\().d[1]
    eor     x12, x12, x9
    orr     x11, x11, x12
.endr
    mrs     x12, tpidr_el0
    eor     x12, x12, x9
    orr     x11, x11, x12
    subs    x1, x1, #1
    b.ne    1b
    mov     x0, x11
    ldp     d10, d11, [sp, #16]
    ldp     d12, d13, [sp, #32]
    ldp     d14, d15, [sp, #48]
    ldp     d8, d9, [sp], #64
    ret
"#
);

unsafe extern "C" {
    safe fn thread_regs(arg: u64) -> !;
    safe fn fp_hold(value: u64, rounds: u64) -> u64;
}

/// Where each thread's stack starts, for `registers_main`.
static TOPS: Words<MOST> = words();

#[unsafe(no_mangle)]
extern "C" fn registers_main(arg: u64, at: &Registers) -> ! {
    let i = arg as usize % MOST;
    let checks = [
        (1, arg < MOST as u64 && at.x[0] == arg),
        (2, at.x[1..].iter().all(|&x| x == 0)),
        (3, at.sp == get(&TOPS[i])),
        (4, at.q.iter().all(|&q| q == 0)),
        (5, at.fpsr == 0 && at.fpcr == 0 && at.nzcv == 0),
        (6, at.tpidr == local(i)),
        // Written before the thread ran.
        (7, TIDS[i].load(Ordering::Acquire) == thread::id()),
    ];
    let bad = checks.iter().find(|c| !c.1).map_or(0, |c| c.0);
    line_up();
    let differs = fp_hold(0x0101_0101_0101_0101 * (arg + 1), 200) != 0;
    set(&FOUND[i], if differs { 8 } else { bad });
    thread::exit()
}

/// Whose turn it is, and how many turns there are.
static TURN: AtomicU64 = AtomicU64::new(0);
static TURNS: AtomicU64 = AtomicU64::new(0);

/// Two of these take turns without a system call.
extern "C" fn take_turns(i: u64) -> ! {
    let turns = get(&TURNS);
    let mut mine = i % 2;
    while mine < turns {
        while get(&TURN) != mine {
            core::hint::spin_loop();
        }
        set(&TURN, mine + 1);
        mine += 2;
    }
    thread::exit()
}

fn basic(cpus: u64) -> i64 {
    const N: usize = 8;
    let stacks = Stacks::new();
    let mut ids = [thread::id(); N + 1];
    for i in 0..N {
        set(&TOPS[i], stacks.top(i));
        ids[i] = stacks.start(i, thread_regs);
    }
    expect!(1, send_off(N as u64), true);
    for i in 0..N {
        expect!(2, join(i), true);
        expect!(3, (i, get(&FOUND[i])), (i, 0));
        expect!(4, ids[i] != 0 && !ids[i + 1..].contains(&ids[i]), true);
    }
    // Two threads started one after the other are on two CPUs, if there are: then a turn takes
    // no longer than a cache line needs. On one CPU it takes a time slice.
    let turns = if cpus > 1 { 2000 } else { 8 };
    set(&TURNS, turns);
    let start = sys::clock_ticks();
    stacks.start(0, take_turns);
    stacks.start(1, take_turns);
    expect!(5, join(0) && join(1), true);
    expect!(6, get(&TURN), turns);
    let ms = (sys::clock_ticks() - start) * 1000 / sys::clock_frequency();
    // By time slices of 20 ms, 2000 turns would take 40 s.
    expect!(7, ms < 5000, true);
    // The wrapper of ulib.
    let Ok(stack) = Mapping::new(STACK) else {
        return 8;
    };
    set(&READY, 0);
    expect!(9, thread::spawn(report_arg, &stack, 77).is_ok(), true);
    expect!(10, until(|| get(&READY) == 77), true);
    0
}

extern "C" fn report_arg(arg: u64) -> ! {
    set(&READY, arg);
    thread::exit()
}

/// Maps a stack, leaves its address and ends.
extern "C" fn mapper(_: u64) -> ! {
    if let Ok(m) = Mapping::new(STACK) {
        set(&FOUND[0], m.address());
    }
    thread::exit()
}

/// Writes all it can reach of its stack, by the kernel and by itself.
extern "C" fn on_foreign_stack(_: u64) -> ! {
    let mut bytes = [0u8; 4096];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = i as u8;
    }
    let bytes = core::hint::black_box(bytes);
    let right = bytes.iter().enumerate().all(|(i, &b)| b == i as u8);
    set(&FOUND[1], 1 + u64::from(right));
    thread::exit()
}

fn memory() -> i64 {
    let stacks = Stacks::new();
    for round in 0..50 {
        set(&FOUND[0], 0);
        set(&FOUND[1], 0);
        stacks.start(0, mapper);
        expect!(1, join(0), true);
        let base = get(&FOUND[0]);
        expect!(2, base != 0, true);
        let at = TIDS[1].as_ptr() as u64;
        let entry = on_foreign_stack as Entry as usize as u64;
        expect!(
            3,
            sys::thread_create(entry, base + STACK, 0, 0, at) > 0,
            true
        );
        expect!(4, join(1), true);
        expect!(5, (round, get(&FOUND[1])), (round, 2));
        expect!(6, sys::unmap(base, STACK), 0);
        expect!(7, sys::unmap(base, STACK), sys::EINVAL);
    }
    0
}

extern "C" fn outlives(_: u64) -> ! {
    sys::sleep_ms(100);
    let Ok(stack) = Mapping::new(STACK) else {
        sys::exit(1)
    };
    // The process still makes threads.
    if thread::spawn(report_arg, &stack, 5).is_err() || !until(|| get(&READY) == 5) {
        sys::exit(2);
    }
    println!("threader: the first thread is gone");
    sys::exit(7)
}

fn first() -> i64 {
    Stacks::new().start(0, outlives);
    thread::exit()
}

extern "C" fn ends_soon(i: u64) -> ! {
    sys::sleep_ms(10 * i);
    println!("threader: thread {i} ends");
    thread::exit()
}

fn last() -> i64 {
    let stacks = Stacks::new();
    for i in 0..4 {
        stacks.start(i, ends_soon);
    }
    thread::exit()
}

/// Says who it is, and goes when told.
extern "C" fn stays(i: u64) -> ! {
    set(&FOUND[i as usize], thread::id().into());
    while get(&STOP) == 0 {
        sys::sleep_ms(2);
    }
    thread::exit()
}

fn tid() -> i64 {
    let stacks = Stacks::new();
    for _ in 0..50 {
        set(&STOP, 0);
        set(&FOUND[0], 0);
        let id = stacks.start(0, stays);
        expect!(1, TIDS[0].load(Ordering::Acquire), id);
        expect!(2, until(|| get(&FOUND[0]) != 0), true);
        expect!(3, get(&FOUND[0]), u64::from(id));
        expect!(4, TIDS[0].load(Ordering::Acquire), id);
        set(&STOP, 1);
        expect!(5, join(0), true);
    }
    // Not wanted.
    set(&FOUND[1], 0);
    let entry = stays as Entry as usize as u64;
    expect!(
        6,
        sys::thread_create(entry, stacks.top(1), 1, 0, 0) > 0,
        true
    );
    expect!(7, until(|| get(&FOUND[1]) != 0), true);
    // Unmapped by the time the thread ends: nothing happens.
    let Ok(page) = Mapping::new(1) else { return 8 };
    let at = page.address();
    set(&STOP, 0);
    expect!(
        9,
        sys::thread_create(entry, stacks.top(2), 2, 0, at) > 0,
        true
    );
    let word = Mover::new().and_then(|mover| mover.load_word(at));
    expect!(10, word.is_ok_and(|w| w != 0), true);
    expect!(11, page.unmap(), 0);
    set(&STOP, 1);
    sys::sleep_ms(50);
    0
}

extern "C" fn ends_process(i: u64) -> ! {
    line_up();
    match i {
        7 => thread::fault(),
        _ => sys::exit(10 + i as i64),
    }
}

/// Runs `child` in a forked process and returns its status word; that it is reported once is
/// checked too.
fn in_child(child: impl FnOnce() -> i64) -> Result<u32, i64> {
    let pid = sys::fork();
    if pid == 0 {
        sys::exit(child());
    }
    let (_, status) = sys::wait(pid)?;
    match sys::wait(pid) {
        Err(sys::ECHILD) => Ok(status),
        _ => Err(0),
    }
}

fn causes(rounds: u64) -> i64 {
    let mut seen = [0u32; 9];
    for _ in 0..rounds {
        let status = in_child(|| {
            let stacks = Stacks::new();
            for i in 0..8 {
                stacks.start(i, ends_process);
            }
            send_off(8);
            sys::sleep_ms(LONG_MS);
            98
        });
        let which = match status {
            Ok(9) => 7,
            Ok(s) if sys::exited(s).is_some_and(|c| (10..17).contains(&c)) => {
                (s >> 8) as usize - 10
            }
            other => {
                println!("thread check 1 failed: {other:?}");
                return 1;
            }
        };
        seen[which] += 1;
    }
    println!("threader: first causes, by thread {seen:?}");
    0
}

// Threads that are busy with each kind of thing a thread can be stopped in.

extern "C" fn spins(_: u64) -> ! {
    READY.fetch_add(1, Ordering::AcqRel);
    loop {
        core::hint::spin_loop();
    }
}

extern "C" fn waits_long(_: u64) -> ! {
    READY.fetch_add(1, Ordering::AcqRel);
    let r = sys::wait(get(&CHILD) as i64);
    println!("threader: wait came back: {r:?}");
    sys::exit(97)
}

extern "C" fn sleeps_long(_: u64) -> ! {
    READY.fetch_add(1, Ordering::AcqRel);
    sys::sleep_ms(LONG_MS);
    println!("threader: sleep came back");
    sys::exit(96)
}

extern "C" fn reads(_: u64) -> ! {
    let fd = sys::open("/pattern.bin");
    if fd < 0 {
        sys::exit(95);
    }
    READY.fetch_add(1, Ordering::AcqRel);
    let mut buf = [0u8; 8192];
    loop {
        // Both threads of this kind use one offset now and then.
        sys::lseek(0, 0, sys::SEEK_SET);
        if sys::read(fd as u64, &mut buf) <= 0 {
            sys::lseek(fd as u64, 0, sys::SEEK_SET);
        }
    }
}

extern "C" fn maps(_: u64) -> ! {
    READY.fetch_add(1, Ordering::AcqRel);
    loop {
        if let Ok(m) = Mapping::new(64 << 10) {
            // The kernel writes to it, without a descriptor for `exec` to pass on.
            sys::fstat_raw(0, m.address());
            m.unmap();
        }
    }
}

/// Sleeps until someone uses the keyboard.
extern "C" fn reads_input(_: u64) -> ! {
    READY.fetch_add(1, Ordering::AcqRel);
    let mut events = [sys::InputEvent::default(); 1];
    while sys::read_input(&mut events) >= 0 {}
    // No input device.
    sys::sleep_ms(LONG_MS);
    sys::exit(91)
}

extern "C" fn ends(_: u64) -> ! {
    thread::exit()
}

/// Makes threads and waits for them until told to stop, in the places after `i`.
fn make_and_join(i: usize) {
    let Ok(stack) = Mapping::new(STACK) else {
        return;
    };
    let at = TIDS[i + 1].as_ptr() as u64;
    let entry = ends as Entry as usize as u64;
    while get(&STOP) == 0 {
        if sys::thread_create(entry, stack.address() + STACK, 0, 0, at) > 0 {
            join(i + 1);
        }
    }
    stack.unmap();
}

extern "C" fn creates(i: u64) -> ! {
    READY.fetch_add(1, Ordering::AcqRel);
    make_and_join(i as usize);
    thread::exit()
}

/// Starts the busy threads. The child some wait for is left to the kernel to kill.
fn start_busy(stacks: &Stacks) -> bool {
    let child = sys::fork();
    if child == 0 {
        sys::sleep_ms(10 * LONG_MS);
        sys::exit(4);
    }
    set(&CHILD, child as u64);
    let kinds: [Entry; 12] = [
        spins,
        spins,
        waits_long,
        waits_long,
        sleeps_long,
        sleeps_long,
        reads,
        reads,
        maps,
        maps,
        reads_input,
        creates,
    ];
    for (i, &kind) in kinds.iter().enumerate() {
        stacks.start(i, kind);
    }
    let ready = until(|| get(&READY) >= kinds.len() as u64);
    // From ready to asleep.
    sys::sleep_ms(20);
    child > 0 && ready
}

extern "C" fn ends_by_exit(_: u64) -> ! {
    sys::exit(5)
}

extern "C" fn ends_by_fault(_: u64) -> ! {
    thread::fault()
}

fn end(how: &[u8]) -> i64 {
    let stacks = Stacks::new();
    expect!(1, start_busy(&stacks), true);
    println!("threader: busy");
    match how {
        b"exit" => stacks.start(20, ends_by_exit),
        b"fault" => stacks.start(20, ends_by_fault),
        _ => 0,
    };
    sys::sleep_ms(LONG_MS);
    3
}

/// Execs `threader after PID`. It comes back only if another thread was first, and then not here.
fn exec_after() -> ! {
    let mut args = *b"threader\0after\0\0\0\0\0\0\0\0\0\0\0";
    let mut pid = sys::getpid();
    let mut at = args.len() - 1; // the last NUL
    // Leading zeros are fine for `decimal`.
    while at > 15 {
        at -= 1;
        args[at] = b'0' + (pid % 10) as u8;
        pid /= 10;
    }
    let r = sys::exec("/bin/threader", &args);
    println!("threader: exec came back: {r}");
    sys::exit(94)
}

extern "C" fn execs(_: u64) -> ! {
    line_up();
    exec_after()
}

fn exec(who: &[u8]) -> i64 {
    let stacks = Stacks::new();
    expect!(1, start_busy(&stacks), true);
    set(&READY, 0);
    let racers = match who {
        b"main" => exec_after(),
        b"thread" => 1,
        _ => 3,
    };
    for i in 0..racers {
        stacks.start(20 + i, execs);
    }
    expect!(2, send_off(racers as u64), true);
    sys::sleep_ms(LONG_MS);
    3
}

/// The new program: the same process, with one thread, and nothing of the old one.
fn after(pid: u64) -> i64 {
    expect!(1, sys::getpid(), pid);
    expect!(2, get(&READY) + get(&GO) + get(&CHILD), 0);
    expect!(3, thread::id() != 0, true);
    // All but one place is free, at once: `exec` has waited for the others.
    let stacks = Stacks::new();
    let mut made = 0;
    let refused = loop {
        let r = stacks.try_start(made, stays);
        if r < 0 {
            break r;
        }
        made += 1;
    };
    expect!(4, (made, refused), (MOST - 1, sys::EAGAIN));
    // The child is still its own, and no other thread has it.
    expect!(5, sys::try_wait(sys::ANY), Ok(None));
    9
}

extern "C" fn goes_again(left: u64) -> ! {
    exec_again(left)
}

fn exec_again(left: u64) -> ! {
    let mut args = *b"threader\0again\0\0\0\0\0\0";
    let mut n = left;
    for at in (15..args.len() - 1).rev() {
        args[at] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    sys::exec("/bin/threader", &args);
    sys::exit(93)
}

fn again(left: u64) -> i64 {
    if left == 0 {
        return 0;
    }
    let stacks = Stacks::new();
    // Not all have begun when the call comes.
    for (i, kind) in [spins as Entry, sleeps_long, reads, maps, creates]
        .into_iter()
        .enumerate()
    {
        stacks.start(i, kind);
    }
    if left.is_multiple_of(2) {
        exec_again(left - 1);
    }
    let entry = goes_again as Entry as usize as u64;
    sys::thread_create(entry, stacks.top(20), left - 1, 0, 0);
    sys::sleep_ms(LONG_MS);
    3
}

const PAGES: usize = 8;
const PER_PAGE: usize = 512;
/// Pages the writers use: writer `w` has words `2 w` and `2 w + 1` of each.
#[repr(align(4096))]
struct Pages(Words<{ PAGES * PER_PAGE }>);
static SHARED: Pages = Pages(words());

fn pair(w: usize, page: usize) -> (&'static AtomicU64, &'static AtomicU64) {
    let at = page * PER_PAGE + 2 * w;
    (&SHARED.0[at], &SHARED.0[at + 1])
}

/// Counts up both words of its pairs, the first one first.
extern "C" fn writes(w: u64) -> ! {
    let mut n = 0;
    READY.fetch_add(1, Ordering::AcqRel);
    while get(&STOP) == 0 {
        n += 1;
        for page in 0..PAGES {
            let (a, b) = pair(w as usize, page);
            // What this thread stored last must still be there.
            if get(a) != n - 1 || get(b) != n - 1 {
                println!("threader: writer {w} lost a write");
                sys::exit(92);
            }
            set(a, n);
            set(b, n);
        }
    }
    set(&FOUND[w as usize], n);
    thread::exit()
}

fn sum() -> u64 {
    SHARED.0.iter().map(get).fold(0, u64::wrapping_add)
}

fn forked(round: u64) -> i64 {
    // Nothing is written here any more, and each pair is as its writer had it at one moment.
    let before = sum();
    sys::sleep_ms(1);
    expect!(1, sum(), before);
    for w in 0..2 {
        for page in 0..PAGES {
            let (a, b) = pair(w, page);
            expect!(2, get(a) - get(b) <= 1, true);
        }
    }
    // One thread, that can make as many as any process.
    set(&STOP, 0);
    let stacks = Stacks::new();
    let most = if round == 0 { MOST - 1 } else { 1 };
    for i in 0..most {
        stacks.start(i, stays);
    }
    if round == 0 {
        expect!(3, stacks.try_start(most, stays), sys::EAGAIN);
    }
    set(&STOP, 1);
    0
}

fn fork(rounds: u64) -> i64 {
    let stacks = Stacks::new();
    stacks.start(0, writes);
    stacks.start(1, writes);
    stacks.start(2, creates);
    expect!(1, until(|| get(&READY) == 3), true);
    for round in 0..rounds {
        expect!(2, in_child(|| forked(round)), Ok(0));
    }
    set(&STOP, 1);
    expect!(3, join(0) && join(1) && join(2), true);
    for w in 0..2 {
        for page in 0..PAGES {
            let (a, b) = pair(w, page);
            expect!(4, (get(a), get(b)), (get(&FOUND[w]), get(&FOUND[w])));
        }
    }
    0
}

const WAITERS: usize = 4;
const CHILDREN: usize = 8;
/// Pids of the children, and how often each was reported.
static PIDS: Words<CHILDREN> = words();
static REPORTS: Words<CHILDREN> = words();

fn start_child(i: usize, ms: u64) -> i64 {
    let pid = sys::fork();
    if pid == 0 {
        sys::sleep_ms(ms);
        sys::exit(i as i64);
    }
    set(&PIDS[i], pid as u64);
    set(&REPORTS[i], 0);
    pid
}

/// Counts a child as reported; `false` for a pid or a status that is not right.
fn count(pid: u64, status: u32) -> bool {
    let Some(i) = PIDS.iter().position(|p| get(p) == pid) else {
        return false;
    };
    REPORTS[i].fetch_add(1, Ordering::AcqRel);
    status == (i as u32) << 8
}

/// Waits for `CHILD` (or any, or its own), until there is none. Leaves 1 plus what was wrong.
fn wait_for(i: u64, pid: i64) -> ! {
    line_up();
    let bad = loop {
        match sys::wait(pid) {
            Ok((pid, status)) if count(pid, status) => {}
            Err(sys::ECHILD) => break 0,
            _ => break 1,
        }
    };
    set(&FOUND[i as usize], 1 + bad);
    thread::exit()
}

extern "C" fn waits_for_one(i: u64) -> ! {
    wait_for(i, get(&CHILD) as i64)
}

extern "C" fn waits_for_any(i: u64) -> ! {
    wait_for(i, sys::ANY)
}

extern "C" fn waits_for_own(i: u64) -> ! {
    wait_for(i, get(&PIDS[i as usize]) as i64)
}

/// Its status address is bad: it finds the child and cannot take it.
extern "C" fn waits_badly(i: u64) -> ! {
    line_up();
    let bad = loop {
        match sys::wait_raw(get(&CHILD), UNMAPPED, 0) {
            sys::EFAULT => sys::yield_now(),
            sys::ECHILD => break 0,
            _ => break 1,
        }
    };
    set(&FOUND[i as usize], 1 + bad);
    thread::exit()
}

fn wait_round(stacks: &Stacks, children: usize, ms: u64, kinds: [Entry; WAITERS]) -> i64 {
    set(&GO, 0);
    set(&READY, 0);
    for i in 0..children {
        expect!(1, start_child(i, ms) > 0, true);
    }
    set(&CHILD, get(&PIDS[0]));
    for (i, &kind) in kinds.iter().enumerate() {
        set(&FOUND[i], 0);
        stacks.start(i, kind);
    }
    expect!(2, send_off(WAITERS as u64), true);
    for (i, found) in FOUND.iter().enumerate().take(WAITERS) {
        expect!(3, join(i), true);
        expect!(4, (i, get(found)), (i, 1));
    }
    for (i, reports) in REPORTS.iter().enumerate().take(children) {
        expect!(5, (i, get(reports)), (i, 1));
    }
    expect!(6, sys::try_wait(sys::ANY), Err(sys::ECHILD));
    0
}

fn waits(rounds: u64) -> i64 {
    let stacks = Stacks::new();
    for round in 0..rounds {
        // Asleep before the child ends, and not.
        let ms = [5, 0, 1][round as usize % 3];
        for (code, children, kinds) in [
            (10, 1, [waits_for_one as Entry; WAITERS]),
            (20, WAITERS, [waits_for_own; WAITERS]),
            (30, CHILDREN, [waits_for_any; WAITERS]),
            (
                40,
                1,
                [waits_badly, waits_badly, waits_for_one, waits_for_any],
            ),
        ] {
            let r = wait_round(&stacks, children, ms, kinds);
            if r != 0 {
                println!("threader: wait round {round}, kind {code}");
                return code + r;
            }
        }
    }
    0
}

fn limits() -> i64 {
    let stacks = Stacks::new();
    for round in 0..3 {
        set(&STOP, 0);
        for (i, found) in FOUND.iter().enumerate().take(MOST - 1) {
            set(found, 0);
            // A thread clears its word shortly before its place is free.
            let started = until(|| stacks.try_start(i, stays) > 0);
            expect!(1, (round, i, started), (round, i, true));
        }
        for _ in 0..20 {
            expect!(2, stacks.try_start(MOST - 1, stays), sys::EAGAIN);
        }
        // Refused: there is no thread for this word.
        expect!(3, TIDS[MOST - 1].load(Ordering::Acquire), 0);
        for (i, found) in FOUND.iter().enumerate().take(MOST - 1) {
            expect!(4, (i, until(|| get(found) != 0)), (i, true));
        }
        set(&STOP, 1);
        for i in 0..MOST - 1 {
            expect!(5, join(i), true);
        }
    }
    0
}

fn errors() -> i64 {
    let stacks = Stacks::new();
    let entry = stays as Entry as usize as u64;
    let top = stacks.top(0);
    let word = TIDS[0].as_ptr() as u64;
    TIDS[0].store(1234, Ordering::Release);
    set(&STOP, 1);
    for bad in [0, 1, KERNEL, u64::MAX, 0x7f_ffff_ffff, 0x100_0000_0000] {
        expect!(1, sys::thread_create(bad, top, 0, 0, word), sys::EINVAL);
    }
    for bad in [
        0,
        16,
        KERNEL,
        u64::MAX - 15,
        0x80_0000_0000,
        0x100_0000_0010,
    ] {
        expect!(2, sys::thread_create(entry, bad, 0, 0, word), sys::EINVAL);
    }
    for off in 1..16 {
        expect!(
            3,
            sys::thread_create(entry, top - off, 0, 0, word),
            sys::EINVAL
        );
    }
    for off in 1..4 {
        expect!(
            4,
            sys::thread_create(entry, top, 0, 0, word + off),
            sys::EINVAL
        );
    }
    // Unmapped, kernel memory, outside, and the program's text, which it cannot write.
    for bad in [UNMAPPED, KERNEL, u64::MAX - 3, 4, entry & !3] {
        expect!(5, sys::thread_create(entry, top, 0, 0, bad), sys::EFAULT);
    }
    expect!(6, TIDS[0].load(Ordering::Acquire), 1234);
    // None of them took a place.
    for i in 0..MOST - 1 {
        set(&STOP, 0);
        expect!(7, stacks.try_start(i, stays) > 0, true);
    }
    // A thread whose first instruction, or first use of its stack, faults: the process ends.
    let killed = |entry: u64, stack: u64| {
        in_child(|| {
            sys::thread_create(entry, stack, 0, 0, 0);
            sys::sleep_ms(LONG_MS);
            1
        })
    };
    expect!(8, killed(UNMAPPED, top), Ok(9));
    expect!(9, killed(entry | 2, top), Ok(9));
    expect!(10, killed(entry, UNMAPPED), Ok(9));
    expect!(11, killed(word, top), Ok(9));
    0
}

extern "C" fn storms(i: u64) -> ! {
    // Two places each.
    make_and_join(2 * i as usize);
    thread::exit()
}

fn storm(rounds: u64) -> i64 {
    for round in 0..rounds {
        let status = in_child(|| {
            let stacks = Stacks::new();
            for i in 0..4 {
                let r = sys::thread_create(
                    storms as Entry as usize as u64,
                    stacks.top(i),
                    i as u64,
                    0,
                    0,
                );
                expect!(1, r > 0, true);
            }
            sys::sleep_ms(round % 8);
            3
        });
        expect!(2, status, Ok(3 << 8));
    }
    0
}

/// Claims the framebuffer; the one that gets it draws until the program is replaced.
extern "C" fn claims(i: u64) -> ! {
    line_up();
    match fb::Framebuffer::map() {
        Ok(mut fb) => {
            set(&FOUND[i as usize], 1);
            loop {
                fb.fill_rect(0, 0, 16, 16, 0x0011_2233);
                fb.flush(0, 0, 16, 16);
            }
        }
        Err(e) => set(&FOUND[i as usize], if e == sys::EBUSY { 2 } else { 3 }),
    }
    // Any thread of the process may show what another has drawn.
    while get(&STOP) == 0 {
        sys::fb_flush(0, 0, 16, 16);
    }
    thread::exit()
}

fn framebuffer() -> i64 {
    let stacks = Stacks::new();
    for i in 0..4 {
        stacks.start(i, claims);
    }
    expect!(1, send_off(4), true);
    let found = || FOUND.iter().take(4).map(get);
    expect!(2, until(|| found().all(|f| f != 0)), true);
    expect!(3, found().filter(|&f| f == 1).count(), 1);
    expect!(4, found().filter(|&f| f == 2).count(), 3);
    expect!(5, sys::fb_flush(0, 0, 16, 16), 0);
    sys::sleep_ms(20);
    sys::exec("/bin/threader", b"threader\0claim\0");
    6
}

/// The new program: the display is free at once.
fn claim() -> i64 {
    match fb::Framebuffer::map() {
        Ok(_) => 0,
        Err(e) => -e,
    }
}

/// With `threads=1`.
fn off() -> i64 {
    let stacks = Stacks::new();
    for _ in 0..10 {
        expect!(1, stacks.try_start(0, stays), sys::EAGAIN);
    }
    expect!(2, TIDS[0].load(Ordering::Acquire), 0);
    expect!(3, thread::id() != 0, true);
    expect!(4, in_child(|| thread::exit()), Ok(0));
    0
}

fn hold() -> i64 {
    let stacks = Stacks::new();
    let mut made = 0;
    while made < MOST && stacks.try_start(made, sleeps_long) > 0 {
        made += 1;
    }
    println!("threader: {made} threads");
    sys::sleep_ms(LONG_MS);
    1
}

fn churn() -> i64 {
    let stacks = Stacks::new();
    println!("threader: churn");
    for i in 0..4 {
        stacks.start(10 + i, churns);
    }
    make_and_join(0);
    1
}

extern "C" fn churns(i: u64) -> ! {
    make_and_join(2 * i as usize);
    thread::exit()
}
