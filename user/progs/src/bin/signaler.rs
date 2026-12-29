//! Signals (kernel/src/fstest/signal.rs starts it; keep the modes in sync). Every mode exits with 0,
//! or with the number of the first check that failed.
//!
//! basic: every call, refusal and default, masks, handlers in handlers.
//! soon N: how long a signal takes to a child that never enters the kernel. registers N: a child
//! checks all its registers while N signals arrive whose handler overwrites them. frames N SEED: N
//! children return from a handler with a frame the kernel should not trust. sleep N CPUS: N signals to
//! a child in each call that sleeps, at every moment. child N: the signal for ended children. family:
//! what fork, exec, spawn and threads take over, and who may signal whom; kept, kept-end and fresh
//! are the programs it starts.
//!
//! These go on until a signal ends them. hoppers and respawn: always in a fork or a spawn, for signals
//! to a job. For the shell (scripts/test-qemu.sh): asleep [MS], which ends
//! itself after MS if it is given; stubborn, which handles Ctrl-C; family-asleep, with a child and an
//! orphan.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use signal::Frame;
use ulib::mem::{Mapping, Mover};
use ulib::signal::{ALL, CHILD_EXIT, INTERRUPT, KILL, TERMINATE, bit};
use ulib::{eprintln, println, signal as sig, sys, thread};

ulib::entry!(main);

/// Addresses with nothing mapped, and of the kernel.
const UNMAPPED: u64 = ulib::fb::BASE;
const KERNEL: u64 = 0xffff_0000_0040_0000;
/// Where user space ends (crates/kcore/src/mm.rs).
const USER_TOP: u64 = 0x100_0000_0000;
/// All that can be blocked.
const BLOCKABLE: u64 = bit(INTERRUPT) | bit(TERMINATE) | bit(CHILD_EXIT);

macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            eprintln!(
                "signaler: check {} failed: got {got:?}, want {want:?}",
                $code
            );
            return $code;
        }
    }};
}

fn main() -> i64 {
    let mut args = ulib::args().skip(1);
    let mode = args.next();
    let mut number = || args.next().and_then(ulib::decimal).unwrap_or(0);
    match mode {
        Some(b"basic") => basic(),
        Some(b"soon") => soon(number()),
        Some(b"registers") => registers(number() as u32),
        Some(b"frames") => frames(number(), number()),
        Some(b"sleep") => sleeping(number(), number()),
        Some(b"child") => children(number()),
        Some(b"family") => all_of(&[
            family,
            siblings,
            taken_over,
            fork_in_handler,
            kept_over_exec,
            fresh_when_spawned,
            shared_by_threads,
        ]),
        Some(b"kept") => kept(),
        Some(b"kept-end") => {
            sig::unblock(ALL);
            0
        }
        Some(b"fresh") => fresh(),
        Some(b"hoppers") => hoppers(),
        Some(b"respawn") => respawn(),
        Some(b"asleep") => asleep(number()),
        Some(b"stubborn") => stubborn(),
        Some(b"family-asleep") => family_asleep(),
        _ => 99,
    }
}

/// How often each signal was handled.
static HANDLED: [AtomicU32; 32] = [const { AtomicU32::new(0) }; 32];

extern "C" fn count(signal: u64, _: u64) {
    if let Some(n) = HANDLED.get(signal as usize) {
        n.fetch_add(1, Ordering::Relaxed);
    }
}

/// How often `signal` was handled since the last call.
fn handled(signal: u64) -> u32 {
    HANDLED[signal as usize].swap(0, Ordering::Relaxed)
}

/// What handlers have done, a digit for each step.
static STEPS: AtomicU64 = AtomicU64::new(0);

fn step(digit: u64) {
    let steps = STEPS.load(Ordering::Relaxed);
    STEPS.store(steps * 10 + digit, Ordering::Relaxed);
}

/// The code of the child `pid`, or 1000 and the signal that ended it; -1 for another result.
fn end_of(pid: i64) -> i64 {
    match sys::wait(pid) {
        Ok((got, status)) if got as i64 == pid => {
            sys::exited(status).map_or(1000 + sys::ended_by(status) as i64, i64::from)
        }
        _ => -1,
    }
}

/// Runs `f` in a child and gives its end, as [`end_of`].
fn in_child(f: impl FnOnce() -> i64) -> i64 {
    match sys::fork() {
        0 => sys::exit(f()),
        child if child < 0 => child,
        child => end_of(child),
    }
}

/// Runs `parts` until one fails, and gives its number.
fn all_of(parts: &[fn() -> i64]) -> i64 {
    let results = parts.iter().map(|part| part());
    results.into_iter().find(|&code| code != 0).unwrap_or(0)
}

fn basic() -> i64 {
    all_of(&[refusals, defaults, masks, actions, nesting])
}

fn refusals() -> i64 {
    let me = sys::getpid();
    let (handler, restorer) = (count as sig::Handler as usize as u64, sig::restorer());
    expect!(1, sys::kill(me, 0), 0);
    for signal in [1, 3, 8, 10, 14, 16, 18, 64, (1 << 32) + 2, u64::MAX] {
        expect!(2, sys::kill(me, signal), sys::EINVAL);
        for handler in [0, 1, handler] {
            let result = sys::signal_action(signal, handler, restorer);
            expect!(3, result, sys::EINVAL);
        }
    }
    for pid in [0, 1 << 40, u64::MAX] {
        for signal in [0, INTERRUPT, KILL] {
            expect!(4, sys::kill(pid, signal), sys::ESRCH);
        }
    }
    for handler in [0, 1, handler] {
        expect!(5, sys::signal_action(KILL, handler, restorer), sys::EINVAL);
    }
    expect!(6, sys::signal_action(0, 0, 0), sys::EINVAL);
    for bad in [
        2,
        4,
        handler + 1,
        handler + 2,
        USER_TOP,
        KERNEL,
        u64::MAX & !3,
    ] {
        expect!(7, sys::signal_action(INTERRUPT, bad, restorer), sys::EINVAL);
        expect!(8, sys::signal_action(INTERRUPT, handler, bad), sys::EINVAL);
        // Without a handler there is nothing to return from.
        expect!(9, sys::signal_action(INTERRUPT, 0, bad), 0);
    }
    for how in [3, 1 << 32, u64::MAX] {
        expect!(10, sys::signal_mask(how, ALL), sys::EINVAL);
    }
    expect!(11, sig::block(0), 0);
    0
}

fn defaults() -> i64 {
    for (signal, end) in [
        (INTERRUPT, 1002),
        (KILL, 1009),
        (TERMINATE, 1015),
        (CHILD_EXIT, 50),
    ] {
        let to_itself = in_child(|| {
            expect!(51, sig::send(sys::getpid(), signal), 0);
            50
        });
        expect!(20, to_itself, end);
        // A child that sleeps, or has not run yet, and one that never enters the kernel.
        for spins in [false, true] {
            let child = sys::fork();
            if child == 0 {
                if !spins {
                    sys::sleep_ms(if end == 50 { 20 } else { 60_000 });
                    sys::exit(50);
                }
                let mut left = if end == 50 { 1000 } else { u64::MAX };
                while left > 0 {
                    left = core::hint::black_box(left - 1);
                }
                sys::exit(50);
            }
            expect!(21, child > 0, true);
            sys::sleep_ms(1);
            expect!(22, sig::send(child as u64, signal), 0);
            expect!(23, end_of(child), end);
        }
    }
    0
}

fn masks() -> i64 {
    let me = sys::getpid();
    expect!(30, sig::handle(INTERRUPT, count), 0);
    expect!(31, sig::block(ALL), 0);
    expect!(32, sig::block(0), BLOCKABLE);
    for _ in 0..3 {
        expect!(33, sig::send(me, INTERRUPT), 0);
    }
    expect!(34, sig::unblock(bit(TERMINATE) | bit(KILL)), BLOCKABLE);
    expect!(35, handled(INTERRUPT), 0);
    expect!(
        36,
        sig::set_mask(bit(CHILD_EXIT)),
        BLOCKABLE & !bit(TERMINATE)
    );
    // Three times sent, and there by the time the call returned.
    expect!(37, handled(INTERRUPT), 1);
    expect!(38, sig::unblock(ALL), bit(CHILD_EXIT));
    expect!(39, handled(INTERRUPT), 0);
    // One whose default is the end does that once it is not blocked any more; 9 is never blocked.
    let blocked = in_child(|| {
        sig::block(ALL);
        expect!(52, sig::send(sys::getpid(), TERMINATE), 0);
        sig::unblock(bit(INTERRUPT));
        println!("signaler: signal 15 waits");
        sig::unblock(bit(TERMINATE));
        53
    });
    expect!(40, blocked, 1015);
    let killed = in_child(|| {
        sig::block(ALL);
        sig::send(sys::getpid(), KILL);
        54
    });
    expect!(41, killed, 1009);
    expect!(42, sig::default(INTERRUPT) > 1, true);
    0
}

fn actions() -> i64 {
    let me = sys::getpid();
    let address = count as sig::Handler as usize as i64;
    expect!(60, sig::handle(INTERRUPT, count), 0);
    expect!(61, sig::send(me, INTERRUPT), 0);
    expect!(62, sig::send(me, INTERRUPT), 0);
    expect!(63, handled(INTERRUPT), 2);
    expect!(64, sig::ignore(INTERRUPT), address);
    expect!(65, sig::send(me, INTERRUPT), 0);
    // One that waits is dropped when it becomes ignored, which for 17 is also the default.
    for signal in [INTERRUPT, CHILD_EXIT] {
        sig::handle(signal, count);
        sig::block(bit(signal));
        expect!(66, sig::send(me, signal), 0);
        let dropped = if signal == CHILD_EXIT {
            sig::default(signal)
        } else {
            sig::ignore(signal)
        };
        expect!(67, dropped, address);
        sig::handle(signal, count);
        expect!(68, sig::unblock(ALL), bit(signal));
        expect!(69, handled(signal), 0);
        expect!(70, sig::send(me, signal), 0);
        expect!(71, handled(signal), 1);
        expect!(72, sig::default(signal), address);
    }
    expect!(73, sig::ignore(TERMINATE), 0);
    expect!(74, sig::send(me, TERMINATE), 0);
    expect!(75, sig::default(TERMINATE), 1);
    0
}

/// What the handlers of [`nesting`] block, and the address of the frame they were given.
static BLOCKED: AtomicU64 = AtomicU64::new(0);
static FRAME: AtomicU64 = AtomicU64::new(0);

/// Sends its own signal, which waits, and another, which comes at once.
extern "C" fn outer(signal: u64, frame: u64) {
    step(1);
    if STEPS.load(Ordering::Relaxed) == 1 {
        sig::send(sys::getpid(), signal);
        step(2);
        sig::send(sys::getpid(), TERMINATE);
        FRAME.store(frame, Ordering::Relaxed);
    }
    step(3);
}

extern "C" fn inner(_: u64, _: u64) {
    step(4);
    sig::send(sys::getpid(), CHILD_EXIT);
    step(5);
}

extern "C" fn innermost(_: u64, _: u64) {
    BLOCKED.store(sig::block(0), Ordering::Relaxed);
    step(6);
}

extern "C" fn first_of_three(signal: u64, _: u64) {
    step(signal % 10);
}

fn nesting() -> i64 {
    let me = sys::getpid();
    sig::handle(INTERRUPT, outer);
    sig::handle(TERMINATE, inner);
    sig::handle(CHILD_EXIT, innermost);
    STEPS.store(0, Ordering::Relaxed);
    expect!(80, sig::send(me, INTERRUPT), 0);
    // In the first run of `outer` the others, each inside the one before; then `outer` again.
    expect!(81, STEPS.swap(0, Ordering::Relaxed), 12_465_313);
    expect!(82, BLOCKED.load(Ordering::Relaxed), BLOCKABLE);
    expect!(83, sig::block(0), 0);
    let frame = FRAME.load(Ordering::Relaxed);
    let here = core::ptr::from_ref(&me) as u64;
    expect!(84, (frame % 16, frame < here), (0, true));
    // Three at once: the lowest number is asked for first, so the last one runs first.
    for signal in [INTERRUPT, TERMINATE, CHILD_EXIT] {
        sig::handle(signal, first_of_three);
    }
    sig::block(ALL);
    for signal in [CHILD_EXIT, INTERRUPT, TERMINATE] {
        sig::send(me, signal);
    }
    sig::unblock(ALL);
    expect!(85, STEPS.swap(0, Ordering::Relaxed), 752);
    for signal in [INTERRUPT, TERMINATE, CHILD_EXIT] {
        sig::default(signal);
    }
    0
}

/// Reads one number from the pipe `fd`; 0 at its end.
fn number_from(fd: u32) -> u64 {
    let mut bytes = [0; 8];
    match sys::read(fd.into(), &mut bytes) {
        8 => u64::from_le_bytes(bytes),
        _ => 0,
    }
}

fn number_to(fd: u32, number: u64) {
    sys::write_to(fd.into(), &number.to_le_bytes());
}

fn family() -> i64 {
    let me = sys::getpid();
    let Ok((reader, writer)) = sys::pipe() else {
        return 100;
    };
    // A finished child is there until it is waited for. The pipe ends as the child does.
    let child = sys::fork();
    if child == 0 {
        // Its parent is no descendant.
        for signal in [0, INTERRUPT, KILL] {
            expect!(110, sys::kill(me, signal), sys::EPERM);
        }
        sys::exit(7);
    }
    expect!(101, child > 0, true);
    sys::close(writer.into());
    expect!(102, number_from(reader), 0);
    for signal in [0, TERMINATE, KILL] {
        expect!(103, sys::kill(child as u64, signal), 0);
    }
    expect!(104, end_of(child), 7);
    expect!(105, sys::kill(child as u64, 0), sys::ESRCH);
    sys::close(reader.into());

    // A grandchild may be signalled until its parent has ended; then it is nobody's.
    for orphan in [false, true] {
        let (Ok((reader, writer)), Ok((hold, release))) = (sys::pipe(), sys::pipe()) else {
            return 111;
        };
        let child = sys::fork();
        if child == 0 {
            let grandchild = sys::fork();
            if grandchild == 0 {
                // Until all have closed the other end.
                sys::close(release.into());
                number_from(hold);
                sys::exit(0);
            }
            number_to(writer, grandchild as u64);
            if orphan {
                sys::exit(0);
            }
            sys::exit(i64::from(end_of(grandchild) != 1015));
        }
        let grandchild = number_from(reader);
        if orphan {
            expect!(112, end_of(child), 0);
            expect!(113, sys::kill(grandchild, 0), sys::EPERM);
            expect!(114, sys::kill(grandchild, KILL), sys::EPERM);
        } else {
            expect!(115, sys::kill(grandchild, 0), 0);
            expect!(116, sys::kill(grandchild, TERMINATE), 0);
            expect!(117, end_of(child), 0);
            expect!(118, sys::kill(grandchild, 0), sys::ESRCH);
        }
        for fd in [reader, writer, hold, release] {
            expect!(119, sys::close(fd.into()), 0);
        }
    }
    0
}

/// What a forked child has: handlers and the mask, and nothing that waits.
fn taken_over() -> i64 {
    sig::handle(INTERRUPT, count);
    sig::ignore(TERMINATE);
    sig::block(bit(INTERRUPT));
    sig::send(sys::getpid(), INTERRUPT);
    let child = in_child(|| {
        let me = sys::getpid();
        expect!(120, sig::unblock(ALL), bit(INTERRUPT));
        expect!(121, handled(INTERRUPT), 0);
        sig::send(me, INTERRUPT);
        sig::send(me, TERMINATE);
        expect!(122, handled(INTERRUPT), 1);
        // Its own from here on.
        sig::default(INTERRUPT);
        55
    });
    expect!(123, child, 55);
    expect!(124, sig::unblock(ALL), bit(INTERRUPT));
    expect!(125, handled(INTERRUPT), 1);
    // A new program begins with the defaults.
    let new = sys::spawn("/bin/signaler", b"/bin/signaler\0soon\x001\0");
    expect!(126, new > 0 && sys::kill(new as u64, TERMINATE) == 0, true);
    expect!(127, end_of(new), 1015);
    sig::default(INTERRUPT);
    sig::default(TERMINATE);
    0
}

/// Where the handler of [`soon`] says that it runs.
static REPLY: AtomicU32 = AtomicU32::new(0);

extern "C" fn reply(_: u64, _: u64) {
    number_to(REPLY.load(Ordering::Relaxed), 1);
    // On one CPU the sender would else wait for the end of this process's time slice.
    sys::yield_now();
}

fn spin() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

/// `rounds` signals to a child that spins in the program. Without an interrupt for it, the next
/// one of the timer would come 5 ms later on average (100 a second), if at all.
fn soon(rounds: u64) -> i64 {
    let Ok((reader, writer)) = sys::pipe() else {
        return 1;
    };
    REPLY.store(writer, Ordering::Relaxed);
    let child = sys::fork();
    if child == 0 {
        sig::handle(INTERRUPT, reply);
        number_to(writer, 1);
        spin();
    }
    expect!(2, child > 0, true);
    expect!(3, number_from(reader), 1);
    let (mut sum, mut longest) = (0, 0);
    for _ in 0..rounds {
        let from = sys::clock_ticks();
        expect!(4, sig::send(child as u64, INTERRUPT), 0);
        expect!(5, number_from(reader), 1);
        let took = sys::clock_ticks() - from;
        sum += took;
        longest = longest.max(took);
    }
    expect!(6, sig::send(child as u64, KILL), 0);
    expect!(7, end_of(child), 1009);
    let us = |ticks: u64| ticks * 1_000_000 / sys::clock_frequency().max(1);
    let mean = us(sum / rounds.max(1));
    println!(
        "signaler: from kill to the handler and back: mean {mean} us, longest {} us",
        us(longest)
    );
    expect!(8, mean < 2000, true);
    0
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 16) % n
    }
}

// Registers as `signaler_hold` reads and writes them: x0 to x30, NZCV, FPSR, FPCR, the first
// argument of the call, a word not used, q0 to q31.
const NZCV: usize = 31;
const FPSR: usize = 32;
const FPCR: usize = 33;
const ARGUMENT: usize = 34;
const WORDS: usize = 100;

// signaler_hold(want, got): sets every register EL0 has, except SP and TPIDR_EL0, to its value in
// `want`, counts x0 down to 0, which changes no other register and no flag, makes the system call x8
// with the argument from `want` in x0, and stores what all registers hold then in `got`. The stack
// pointer stays below all that is kept, as the frames of signals come below it.
//
// signaler_trash: what handlers return to. Overwrites every register and returns from the signal.
core::arch::global_asm!(
    r#"
.section .text.signaler_hold, "ax"
.global signaler_hold
signaler_hold:
    sub     sp, sp, #1024
    str     x1, [sp, #800]
    add     x9, sp, #816
    stp     x19, x20, [x9, #0]
    stp     x21, x22, [x9, #16]
    stp     x23, x24, [x9, #32]
    stp     x25, x26, [x9, #48]
    stp     x27, x28, [x9, #64]
    stp     x29, x30, [x9, #80]
    stp     d8, d9, [x9, #96]
    stp     d10, d11, [x9, #112]
    stp     d12, d13, [x9, #128]
    stp     d14, d15, [x9, #144]
    mrs     x10, fpcr
    str     x10, [x9, #160]
    mov     x2, #0
1:  ldr     x3, [x0, x2]
    str     x3, [sp, x2]
    add     x2, x2, #8
    cmp     x2, #800
    b.ne    1b
    add     x9, sp, #288
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    ldr     q\n, [x9], #16
.endr
    ldr     x9, [sp, #256]
    msr     fpsr, x9
    ldr     x9, [sp, #264]
    msr     fpcr, x9
    ldr     x9, [sp, #248]
    msr     nzcv, x9
    ldp     x2, x3, [sp, #16]
    ldp     x4, x5, [sp, #32]
    ldp     x6, x7, [sp, #48]
    ldp     x8, x9, [sp, #64]
    ldp     x10, x11, [sp, #80]
    ldp     x12, x13, [sp, #96]
    ldp     x14, x15, [sp, #112]
    ldp     x16, x17, [sp, #128]
    ldp     x18, x19, [sp, #144]
    ldp     x20, x21, [sp, #160]
    ldp     x22, x23, [sp, #176]
    ldp     x24, x25, [sp, #192]
    ldp     x26, x27, [sp, #208]
    ldp     x28, x29, [sp, #224]
    ldr     x30, [sp, #240]
    ldp     x0, x1, [sp, #0]
2:  sub     x0, x0, #1
    cbnz    x0, 2b
    ldr     x0, [sp, #272]
    svc     #0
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
    mrs     x9, nzcv
    str     x9, [sp, #248]
    mrs     x9, fpsr
    str     x9, [sp, #256]
    mrs     x9, fpcr
    str     x9, [sp, #264]
    add     x9, sp, #288
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    str     q\n, [x9], #16
.endr
    ldr     x0, [sp, #800]
    mov     x2, #0
3:  ldr     x3, [sp, x2]
    str     x3, [x0, x2]
    add     x2, x2, #8
    cmp     x2, #800
    b.ne    3b
    add     x9, sp, #816
    ldr     x10, [x9, #160]
    msr     fpcr, x10
    ldp     d8, d9, [x9, #96]
    ldp     d10, d11, [x9, #112]
    ldp     d12, d13, [x9, #128]
    ldp     d14, d15, [x9, #144]
    ldp     x19, x20, [x9, #0]
    ldp     x21, x22, [x9, #16]
    ldp     x23, x24, [x9, #32]
    ldp     x25, x26, [x9, #48]
    ldp     x27, x28, [x9, #64]
    ldp     x29, x30, [x9, #80]
    add     sp, sp, #1024
    ret

.global signaler_trash
signaler_trash:
    movz    x9, #0x0f00, lsl #16    // FPCR: DN, FZ, RMode
    msr     fpcr, x9
    movz    x9, #0x9f
    msr     fpsr, x9
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    movi    v\n\().16b, #0xe5
.endr
    mov     x9, #0
    msr     nzcv, x9
.irp n,0,1,2,3,4,5,6,7,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30
    movz    x\n, #0xdead
.endr
    mov     x8, #33                 // signal_return
    svc     #0
"#
);

unsafe extern "C" {
    /// Keeps what the calling convention says it keeps.
    safe fn signaler_hold(want: &[u64; WORDS], got: &mut [u64; WORDS]);
    /// Only its address is used.
    fn signaler_trash();
}

/// A word that is never changed, for calls that sleep.
static STILL: AtomicU32 = AtomicU32::new(5);

/// Holds values in all registers until `signals` have been handled; says so in the pipe `ready`
/// once it has handlers.
fn hold(signals: u32, ready: u32) -> i64 {
    let restorer = signaler_trash as *const () as u64;
    for signal in [INTERRUPT, TERMINATE] {
        let handler = count as sig::Handler as usize as u64;
        expect!(20, sys::signal_action(signal, handler, restorer), 0);
    }
    number_to(ready, 1);
    let me = sys::getpid();
    let mut r = Random(0x9e37_79b9_7f4a_7c15 ^ me);
    let mut got = [0; WORDS];
    // Signals during the call that sleeps, or as it ends, then those during the count: half of all
    // each. Not mixed: on one CPU the sender runs whenever this process sleeps, and would hardly
    // ever find it counting.
    let (mut running, mut in_call) = (0, 0);
    while running.min(in_call) < signals / 2 {
        let mut want: [u64; WORDS] = core::array::from_fn(|_| r.next());
        want[NZCV] &= 0xf << 28;
        want[FPSR] &= 0x0800_009f; // QC and the cumulative exceptions
        want[FPCR] &= 0x03c0_0000; // DN, FZ and RMode
        let sleeps = in_call < signals / 2;
        let result = if sleeps {
            want[0] = 1;
            want[8] = sys::FUTEX_WAIT;
            want[ARGUMENT] = STILL.as_ptr() as u64;
            want[1] = 5;
            want[2] = 1;
            0 // looked at below
        } else {
            want[0] = 1 + r.below(100_000);
            want[8] = sys::GETPID;
            me
        };
        signaler_hold(&want, &mut got);
        let taken = handled(INTERRUPT) + handled(TERMINATE);
        // The time may be over just before the signal comes.
        let interrupted = taken > 0 && got[0] == sys::EINTR as u64;
        want[0] = match sleeps {
            true if interrupted => got[0],
            true => sys::ETIMEDOUT as u64,
            false => result,
        };
        want[ARGUMENT] = got[ARGUMENT];
        want[ARGUMENT + 1] = got[ARGUMENT + 1];
        for (i, (got, want)) in got.iter().zip(&want).enumerate() {
            if got != want {
                eprintln!(
                    "signaler: after {} signals, asleep {sleeps}: word {i} is {got:#x}, not {want:#x}",
                    running + in_call
                );
                return 21;
            }
        }
        *(if sleeps { &mut in_call } else { &mut running }) += taken;
    }
    println!("signaler: registers kept over {running} signals while it ran and {in_call} in calls");
    0
}

fn registers(signals: u32) -> i64 {
    let Ok((reader, writer)) = sys::pipe() else {
        return 1;
    };
    let child = sys::fork();
    if child == 0 {
        sys::exit(hold(signals, writer));
    }
    expect!(1, child > 0, true);
    expect!(4, number_from(reader), 1);
    let mut r = Random(child as u64);
    loop {
        for signal in [INTERRUPT, TERMINATE] {
            expect!(2, sig::send(child as u64, signal), 0);
            // At any distance from the last one.
            for _ in 0..r.below(20_000) {
                core::hint::spin_loop();
            }
        }
        match sys::try_wait(child) {
            Ok(None) => {
                sys::sleep_ms(1);
            }
            Ok(Some((_, status))) => {
                expect!(3, status, 0);
                return 0;
            }
            Err(errno) => return errno,
        }
    }
}

/// What a child of [`frames`] does to the frame of its first signal.
static HOW: AtomicU64 = AtomicU64::new(0);
static SEED: AtomicU64 = AtomicU64::new(0);
/// A page of zeros with none before or after it.
static PAGE: AtomicU64 = AtomicU64::new(0);
/// The mask word of the frame of kind [`HARMLESS`].
static MASK: AtomicU64 = AtomicU64::new(0);

// Kinds of wrong frames. 3 is a frame that is read from a bad stack pointer.
/// Any word gets any value.
const ANYTHING: u64 = 0;
/// Only words that change no general register get any value: the child goes on.
const HARMLESS: u64 = 1;
/// The next signal comes with a bad stack pointer.
const SIGNAL: u64 = 2;
/// No signal at all.
const UNASKED: u64 = 4;
const KINDS: u64 = 5;

/// Words of the frame (`crates/signal`, `Frame`).
const FRAME_WORDS: u64 = Frame::SIZE as u64 / 8;
const SP: u64 = 31;
const PC: u64 = 32;
const FLAGS: u64 = 33;
const MASK_WORD: u64 = 34;
/// After the mask FPSR, FPCR, a word not used, and the vector registers.
const REST: u64 = 35;

/// Stack pointers below or at which there is no room for a frame, or no frame.
fn bad_stack(r: &mut Random) -> u64 {
    let page = PAGE.load(Ordering::Relaxed);
    let text = bad_stack as *const () as u64;
    match r.below(11) {
        0 => 0,
        1 => r.below(Frame::SIZE as u64),
        2 => u64::MAX - r.below(32),
        3 => KERNEL + r.below(1 << 20),
        4 => UNMAPPED + r.below(1 << 20),
        5 => USER_TOP + r.below(Frame::SIZE as u64),
        // Its first or its last part is mapped, or all of it but the first or last bytes.
        6 => page + r.below(Frame::SIZE as u64),
        7 => page + 4097 + r.below(Frame::SIZE as u64 - 1),
        8 => page - 1 - r.below(Frame::SIZE as u64),
        9 => text, // not writable, and no frame
        _ => r.next(),
    }
}

/// A value for a word that holds `now`.
fn bad_value(r: &mut Random, now: u64) -> u64 {
    match r.below(6) {
        0 => now ^ 1 << r.below(64),
        1 => now.wrapping_add(r.below(64)).wrapping_sub(32),
        2 => KERNEL + r.below(1 << 24),
        3 => PAGE.load(Ordering::Relaxed) + r.below(5000),
        4 => r.below(1 << 10),
        _ => r.next(),
    }
}

/// Changes the frame of the first signal. The second one ends the child: 3.
extern "C" fn hostile(_: u64, frame: u64) {
    let how = HOW.swap(KINDS, Ordering::Relaxed);
    if how == KINDS {
        sys::exit(3);
    }
    let mut r = Random(SEED.load(Ordering::Relaxed));
    let Ok(mover) = Mover::new() else {
        sys::exit(90);
    };
    let set = |word: u64, value: u64| {
        if mover.store_word(frame + 8 * word, value) != 8 {
            sys::exit(91);
        }
    };
    match how {
        ANYTHING => {
            for _ in 0..1 + r.below(12) {
                // Half of them in what matters most.
                let word = match r.below(2) {
                    0 => 29 + r.below(6),
                    _ => r.below(FRAME_WORDS),
                };
                let now = mover.load_word(frame + 8 * word).unwrap_or(0);
                set(word, bad_value(&mut r, now));
            }
        }
        HARMLESS => {
            for word in [FLAGS, MASK_WORD, REST, REST + 1, REST + 2] {
                let value = match r.below(4) {
                    0 => u64::MAX,
                    1 => 0x3c5, // EL1h, all interrupts masked (Arm ARM, SPSR_EL1)
                    _ => r.next(),
                };
                // FPCR bits other than DN, FZ and RMode change what the program computes, or trap.
                let value = if word == REST + 1 {
                    value & 0x03c0_0000
                } else {
                    value
                };
                set(word, value);
                if word == MASK_WORD {
                    MASK.store(value, Ordering::Relaxed);
                }
            }
        }
        // To the `svc` of the restorer, for kill(this, INTERRUPT) with nothing blocked.
        SIGNAL => {
            let sp = match r.below(4) {
                // Its own stack, not aligned: the kernel aligns the frame, and all is well.
                0 => frame + Frame::SIZE as u64 - r.below(16),
                _ => bad_stack(&mut r),
            };
            set(0, sys::getpid());
            set(1, INTERRUPT);
            set(8, sys::KILL);
            set(SP, sp);
            set(PC, sig::restorer() + 4);
            set(MASK_WORD, 0);
        }
        _ => {
            set(SP, bad_stack(&mut r));
            set(PC, sig::restorer());
        }
    }
}

/// What a child of [`frames`] is; its exit code is 0 if it goes on as if nothing had happened.
fn victim(how: u64, seed: u64) -> i64 {
    HOW.store(how, Ordering::Relaxed);
    SEED.store(seed, Ordering::Relaxed);
    let Ok(page) = Mapping::new(4096) else {
        return 92;
    };
    PAGE.store(page.address(), Ordering::Relaxed);
    if how == UNASKED {
        sys::syscall(sys::SIGNAL_RETURN, 0, 0, 0);
        return 93;
    }
    sig::handle(INTERRUPT, hostile);
    sig::send(sys::getpid(), INTERRUPT);
    if how == HARMLESS && sig::block(0) != MASK.load(Ordering::Relaxed) & BLOCKABLE {
        return 94;
    }
    0
}

/// Ends of children.
#[derive(Default)]
struct Ends {
    went_on: u64,
    faulted: u64,
    other: u64,
    too_long: u64,
}

/// A child that runs wild has this long.
const VICTIM_MS: u64 = 30;

fn frames(rounds: u64, seed: u64) -> i64 {
    let mut r = Random(seed | 1);
    let mut ends = Ends::default();
    let limit = VICTIM_MS * sys::clock_frequency() / 1000;
    for round in 0..rounds {
        let (how, seed) = (round % KINDS, r.next() | 1);
        let child = sys::fork();
        if child == 0 {
            sys::exit(victim(how, seed));
        }
        expect!(1, child > 0, true);
        let from = sys::clock_ticks();
        let mut killed = false;
        let status = loop {
            match sys::try_wait(child) {
                Ok(Some((_, status))) => break status,
                Ok(None) => {}
                Err(errno) => return errno,
            }
            if !killed && sys::clock_ticks() - from > limit {
                expect!(2, sig::send(child as u64, KILL), 0);
                killed = true;
            }
            sys::yield_now();
        };
        let good = match (how, sys::exited(status), sys::ended_by(status)) {
            // Preempted for so long, on a busy host.
            _ if killed => how == ANYTHING || how == UNASKED,
            (ANYTHING | UNASKED, ..) => true,
            (HARMLESS, code, _) => code == Some(0),
            (SIGNAL, code, by) => code == Some(3) || by == 9,
            (_, code, by) => code.is_none() && by == 9,
        };
        if !good {
            eprintln!(
                "signaler: round {round}, kind {how}, seed {seed:#x}: status {status:#x}, killed {killed}"
            );
            return 3;
        }
        *match (killed, sys::exited(status)) {
            (true, _) => &mut ends.too_long,
            (_, Some(0 | 3)) => &mut ends.went_on,
            (_, None) => &mut ends.faulted,
            _ => &mut ends.other,
        } += 1;
    }
    println!(
        "signaler: {rounds} hostile frames: {} children went on, {} faulted, {} ended otherwise, {} were killed after {VICTIM_MS} ms",
        ends.went_on, ends.faulted, ends.other, ends.too_long
    );
    0
}

/// No call here may take longer: a sleep that stays.
const LIMIT_MS: u64 = 2000;
/// The time of a sleep that nothing ends early.
const NAP_MS: u64 = 2;
/// How far before and after the call a signal is sent.
const SWEEP_US: u64 = 100;
/// A piece of a `write` to a pipe, and what a pipe holds (kernel/src/pipe.rs).
const PIECE: usize = 4096;
const CAPACITY: usize = 4 * PIECE;
const THREAD_STACK: u64 = 64 << 10;

fn ms_since(from: u64) -> u64 {
    (sys::clock_ticks() - from) * 1000 / sys::clock_frequency().max(1)
}

/// Lets `share` of `of` parts of the sweep go by without giving the CPU away.
fn pause(share: u64, of: u64) {
    let ticks = SWEEP_US * sys::clock_frequency() / 1_000_000;
    let until = sys::clock_ticks() + ticks * share / of.max(1);
    while sys::clock_ticks() < until {
        core::hint::spin_loop();
    }
}

/// The pauses of round `round`: of the one that makes the call, then of the one that sends the
/// signal. From a signal long before the call to one long after it.
fn sweep(round: u64, rounds: u64) -> (u64, u64) {
    let middle = rounds / 2;
    (middle.saturating_sub(round), round.saturating_sub(middle))
}

/// Waits until `word` holds `value`; whether it does in time. Not by a call that sleeps for long:
/// those are what is tested.
fn becomes(word: &AtomicU32, value: u32) -> bool {
    let from = sys::clock_ticks();
    while word.load(Ordering::Acquire) != value {
        if ms_since(from) > LIMIT_MS {
            return false;
        }
        sys::yield_now();
    }
    true
}

/// The calls that sleep, each in a process of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Call {
    Wait,
    SleepMs,
    FutexForEver,
    FutexLimited,
    PipeRead,
    PipeWrite,
}

const CALLS: [Call; 6] = [
    Call::Wait,
    Call::SleepMs,
    Call::FutexForEver,
    Call::FutexLimited,
    Call::PipeRead,
    Call::PipeWrite,
];

/// What the call waits for: a child, a word, the ends of a pipe.
static AWAITED: AtomicU64 = AtomicU64::new(0);
static WORD: AtomicU32 = AtomicU32::new(0);
static READER: AtomicU32 = AtomicU32::new(0);
static WRITER: AtomicU32 = AtomicU32::new(0);

impl Call {
    fn make(self) -> i64 {
        let fd = |end: &AtomicU32| end.load(Ordering::Relaxed).into();
        match self {
            Self::Wait => match sys::wait(AWAITED.load(Ordering::Relaxed) as i64) {
                Ok((pid, _)) => pid as i64,
                Err(errno) => errno,
            },
            Self::SleepMs => sys::sleep_ms(NAP_MS),
            Self::FutexForEver => sys::futex_wait(&WORD, 5, sys::FOREVER),
            Self::FutexLimited => sys::futex_wait(&WORD, 5, 2 * LIMIT_MS),
            Self::PipeRead => sys::read(fd(&READER), &mut [0]),
            Self::PipeWrite => sys::write_to(fd(&WRITER), &[7]),
        }
    }

    /// What it gives if it is not interrupted: the handler has seen to it, or the time is over.
    fn result(self) -> i64 {
        match self {
            Self::Wait => AWAITED.load(Ordering::Relaxed) as i64,
            Self::SleepMs => 0,
            Self::FutexForEver | Self::FutexLimited => sys::EAGAIN,
            Self::PipeRead | Self::PipeWrite => 1,
        }
    }

    /// Makes the next call sleep.
    fn prepare(self, round: u64, ready: u32) -> i64 {
        match self {
            Self::Wait => {
                let child = sys::fork();
                if child == 0 {
                    // The parent's parent waits for the end of this pipe.
                    sys::close(ready.into());
                    sys::sleep_ms(60_000);
                    sys::exit(0);
                }
                expect!(150, child > 0, true);
                AWAITED.store(child as u64, Ordering::Relaxed);
            }
            Self::FutexForEver | Self::FutexLimited => WORD.store(5, Ordering::Relaxed),
            Self::PipeWrite if round == 0 => {
                let full = sys::write_to(WRITER.load(Ordering::Relaxed).into(), &[0; CAPACITY]);
                expect!(151, full, CAPACITY as i64);
            }
            _ => {}
        }
        0
    }
}

/// Brings about what every call here waits for. So one that begins after it does not sleep.
extern "C" fn fulfil(signal: u64, _: u64) {
    count(signal, 0);
    WORD.store(6, Ordering::Relaxed);
    sys::futex_wake(&WORD, 1);
    let child = AWAITED.load(Ordering::Relaxed);
    if child != 0 {
        sys::kill(child, KILL);
    }
}

extern "C" fn fill(signal: u64, _: u64) {
    count(signal, 0);
    sys::write_to(WRITER.load(Ordering::Relaxed).into(), &[7]);
}

extern "C" fn drain(signal: u64, _: u64) {
    count(signal, 0);
    sys::read(READER.load(Ordering::Relaxed).into(), &mut [0]);
}

/// The child that makes `call` once a round, and says so before in the pipe `ready`.
fn sleeper(call: Call, rounds: u64, ready: u32) -> i64 {
    let Ok((reader, writer)) = sys::pipe() else {
        return 140;
    };
    READER.store(reader, Ordering::Relaxed);
    WRITER.store(writer, Ordering::Relaxed);
    let handler = match call {
        Call::PipeRead => fill,
        Call::PipeWrite => drain,
        _ => fulfil,
    };
    sig::handle(INTERRUPT, handler);
    let mut interrupted = 0;
    for round in 0..rounds {
        let failed = call.prepare(round, ready);
        if failed != 0 {
            return failed;
        }
        number_to(ready, 1);
        if round % 8 == 7 {
            // On one CPU the signal else never comes before the call.
            sys::yield_now();
        }
        pause(sweep(round, rounds).0, rounds / 2);
        let from = sys::clock_ticks();
        let result = call.make();
        let took = ms_since(from);
        // One that comes after the end of a short sleep.
        expect!(141, becomes(&HANDLED[INTERRUPT as usize], 1), true);
        expect!(142, handled(INTERRUPT), 1);
        expect!(143, took < LIMIT_MS, true);
        if result == sys::EINTR {
            interrupted += 1;
            // The handler ran after the call was over. Now there is a result.
            expect!(144, call.make(), call.result());
        } else {
            expect!(145, result, call.result());
            expect!(146, call != Call::SleepMs || took >= NAP_MS, true);
        }
    }
    println!("signaler: {call:?}: {interrupted} of {rounds} signals interrupted the call");
    expect!(147, interrupted > 0, true);
    0
}

/// Runs `child` in a process, which writes a number to the pipe it is given before each round, and
/// `round` after each of those. The end of the child, or a number of its own.
fn with_child(
    rounds: u64,
    child: impl FnOnce(u32) -> i64,
    mut round: impl FnMut(u64, u64) -> i64,
) -> i64 {
    let Ok((reader, writer)) = sys::pipe() else {
        return 200;
    };
    let pid = sys::fork();
    if pid == 0 {
        sys::close(reader.into());
        handled(INTERRUPT);
        sys::exit(child(writer));
    }
    expect!(201, pid > 0, true);
    sys::close(writer.into());
    for i in 0..rounds {
        if number_from(reader) != 1 {
            break; // it has failed and says why
        }
        let failed = round(pid as u64, i);
        if failed != 0 {
            sys::kill(pid as u64, KILL);
            end_of(pid);
            return failed;
        }
    }
    let end = end_of(pid);
    sys::close(reader.into());
    end
}

fn sleeping(rounds: u64, cpus: u64) -> i64 {
    for call in CALLS {
        let end = with_child(
            rounds,
            |ready| sleeper(call, rounds, ready),
            |child, round| {
                pause(sweep(round, rounds).1, rounds / 2);
                expect!(202, sig::send(child, INTERRUPT), 0);
                0
            },
        );
        if end != 0 {
            eprintln!("signaler: {call:?}: {end}");
            return end;
        }
    }
    for part in [long_write, data_first, chosen_first] {
        let failed = part(rounds);
        if failed != 0 {
            return failed;
        }
    }
    match all_of(&[read_input, not_interrupted, others_sleep_on]) {
        0 => one_call_each(cpus),
        failed => failed,
    }
}

/// What a long `write` sends, whole pieces, with no two the same.
const LONG: usize = 16 * PIECE;
static PATTERN: [u8; LONG] = {
    let mut bytes = [0; LONG];
    let mut i = 0;
    while i < LONG {
        bytes[i] = (i % 251 + i / PIECE) as u8;
        i += 1;
    }
    bytes
};

/// A signal while a long write is under way, after any part of it was read.
fn long_write(rounds: u64) -> i64 {
    let Ok((reader, writer)) = sys::pipe() else {
        return 210;
    };
    let child = |ready| {
        sig::handle(INTERRUPT, count);
        let mut short = 0;
        for _ in 0..rounds {
            number_to(ready, 1);
            let mut taken = 0;
            let mut done = 0;
            while done < LONG {
                let from = sys::clock_ticks();
                let n = sys::write_to(writer.into(), &PATTERN[done..]);
                expect!(160, ms_since(from) < LIMIT_MS, true);
                taken += handled(INTERRUPT);
                if n == sys::EINTR {
                    // The first piece had no room.
                    expect!(161, taken, 1);
                    continue;
                }
                expect!(162, (n > 0, n % PIECE as i64), (true, 0));
                done += n as usize;
                if done < LONG {
                    expect!(163, taken, 1);
                    short += 1;
                }
            }
            if taken == 0 {
                expect!(164, becomes(&HANDLED[INTERRUPT as usize], 1), true);
                taken = handled(INTERRUPT);
            }
            expect!(165, taken, 1);
        }
        println!("signaler: {short} of {rounds} signals ended a write of {LONG} bytes early");
        expect!(166, short > 0, true);
        0
    };
    let end = with_child(rounds, child, |child, round| {
        let before = LONG * round as usize / rounds as usize;
        let mut buf = [0; PIECE];
        let mut done = 0;
        let mut sent = false;
        while done < LONG {
            if !sent && done >= before {
                pause(round % 8, 8);
                expect!(211, sig::send(child, INTERRUPT), 0);
                sent = true;
            }
            let want = if sent { LONG - done } else { before - done }.min(PIECE);
            let n = sys::read(reader.into(), &mut buf[..want]);
            expect!(212, n > 0, true);
            let n = n as usize;
            expect!(213, buf[..n] == PATTERN[done..done + n], true);
            done += n;
        }
        0
    });
    sys::close(reader.into());
    sys::close(writer.into());
    expect!(214, end, 0);
    0
}

/// A byte, then the signal: the call finds the byte whenever it looks.
fn data_first(rounds: u64) -> i64 {
    let Ok((reader, writer)) = sys::pipe() else {
        return 220;
    };
    let child = |ready| {
        sig::handle(INTERRUPT, count);
        for round in 0..rounds {
            number_to(ready, 1);
            pause(sweep(round, rounds).0, rounds / 2);
            expect!(170, sys::read(reader.into(), &mut [0]), 1);
            expect!(171, becomes(&HANDLED[INTERRUPT as usize], 1), true);
            handled(INTERRUPT);
        }
        0
    };
    let end = with_child(rounds, child, |child, round| {
        pause(sweep(round, rounds).1, rounds / 2);
        expect!(221, sys::write_to(writer.into(), &[7]), 1);
        expect!(222, sig::send(child, INTERRUPT), 0);
        0
    });
    sys::close(reader.into());
    sys::close(writer.into());
    expect!(223, end, 0);
    0
}

/// Ids of the threads made here, 0 once they have ended.
static IDS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static ROUND: AtomicU32 = AtomicU32::new(0);
static STOP: AtomicU32 = AtomicU32::new(0);

/// `None` if the kernel gives this program no second thread.
fn with_thread(which: usize, entry: extern "C" fn(u64) -> !, arg: u64) -> Option<Mapping> {
    let stack = Mapping::new(THREAD_STACK).ok()?;
    match thread::spawn_joinable(entry, &stack, arg, &IDS[which]) {
        Ok(_) => Some(stack),
        Err(_) => {
            println!("signaler: no second thread, so nothing with threads");
            None
        }
    }
}

/// Wakes the main thread at the futex each round, then sends it the signal.
extern "C" fn waker(rounds: u64) -> ! {
    for round in 0..rounds {
        if !becomes(&ROUND, round as u32 + 1) {
            break;
        }
        pause(sweep(round, rounds).1, rounds / 2);
        while sys::futex_wake(&WORD, 1) == 0 {
            sys::yield_now();
        }
        sig::send(sys::getpid(), INTERRUPT);
    }
    thread::exit()
}

/// A thread that a waker has chosen says so, although a signal came before it could look.
fn chosen_first(rounds: u64) -> i64 {
    WORD.store(5, Ordering::Relaxed);
    ROUND.store(0, Ordering::Relaxed);
    // The other thread must not take it.
    sig::block(bit(INTERRUPT));
    sig::handle(INTERRUPT, count);
    handled(INTERRUPT);
    let Some(stack) = with_thread(0, waker, rounds) else {
        sig::unblock(ALL);
        return 0;
    };
    sig::unblock(ALL);
    for round in 0..rounds {
        ROUND.store(round as u32 + 1, Ordering::Release);
        expect!(230, sys::futex_wait(&WORD, 5, sys::FOREVER), 0);
        expect!(231, becomes(&HANDLED[INTERRUPT as usize], 1), true);
        handled(INTERRUPT);
    }
    thread::join(&IDS[0]);
    stack.unmap();
    sig::default(INTERRUPT);
    0
}

/// Results of the threads of [`others_sleep_on`], and how long each slept.
static SLEPT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const LONG_NAP_MS: u64 = 40;

extern "C" fn napper(which: u64) -> ! {
    let from = sys::clock_ticks();
    let result = sys::sleep_ms(LONG_NAP_MS);
    SLEPT[which as usize].store(result as u64, Ordering::Relaxed);
    SLEPT[which as usize + 2].store(ms_since(from), Ordering::Relaxed);
    thread::exit()
}

/// One signal ends the sleep of one thread; the other sleeps for all of its time.
fn others_sleep_on() -> i64 {
    sig::handle(INTERRUPT, count);
    for _ in 0..5 {
        handled(INTERRUPT);
        sig::unblock(ALL);
        let Some(first) = with_thread(0, napper, 0) else {
            return 0;
        };
        let Some(second) = with_thread(1, napper, 1) else {
            return 240;
        };
        sig::block(ALL);
        sys::sleep_ms(LONG_NAP_MS / 4);
        expect!(241, sig::send(sys::getpid(), INTERRUPT), 0);
        for id in &IDS {
            thread::join(id);
        }
        first.unmap();
        second.unmap();
        let slept: [u64; 4] = core::array::from_fn(|i| SLEPT[i].load(Ordering::Relaxed));
        expect!(242, handled(INTERRUPT), 1);
        let ends = (slept[0] as i64, slept[1] as i64);
        let other = match ends {
            (sys::EINTR, 0) => slept[3],
            (0, sys::EINTR) => slept[2],
            // Neither had begun to sleep, or both were done, on a busy host.
            (0, 0) => LONG_NAP_MS,
            _ => {
                eprintln!("signaler: two threads slept, one signal: {ends:?}");
                return 243;
            }
        };
        expect!(244, other >= LONG_NAP_MS, true);
    }
    sig::unblock(ALL);
    sig::default(INTERRUPT);
    0
}

/// Calls the threads of [`one_call_each`] have made, how many gave `EINTR`, and how many of these
/// although another thread ran the handler.
static MADE: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static INTERRUPTED: AtomicU32 = AtomicU32::new(0);
static FOR_NOTHING: AtomicU32 = AtomicU32::new(0);

extern "C" fn count_and_note(signal: u64, frame: u64) {
    note(signal, frame);
    count(signal, frame);
}

extern "C" fn asker(which: u64) -> ! {
    while STOP.load(Ordering::Acquire) == 0 {
        if sys::futex_wait(&STILL, 5, 0) == sys::EINTR {
            INTERRUPTED.fetch_add(1, Ordering::Relaxed);
            if TAKER.load(Ordering::Acquire) != thread::id() {
                FOR_NOTHING.fetch_add(1, Ordering::Relaxed);
            }
        }
        let made = MADE[which as usize].fetch_add(1, Ordering::Release);
        if made % 64 == 0 {
            sys::yield_now(); // on one CPU the others are next
        }
    }
    thread::exit()
}

/// Two threads ask all the time; a signal ends a call only of the one that runs the handler.
fn one_call_each(cpus: u64) -> i64 {
    STOP.store(0, Ordering::Relaxed);
    sig::handle(INTERRUPT, count_and_note);
    handled(INTERRUPT);
    let Some(first) = with_thread(0, asker, 0) else {
        return 0;
    };
    let Some(second) = with_thread(1, asker, 1) else {
        return 260;
    };
    sig::block(ALL);
    let mut ended = 0;
    for _ in 0..1000 {
        let before = INTERRUPTED.load(Ordering::Relaxed);
        TAKER.store(0, Ordering::Relaxed);
        expect!(261, sig::send(sys::getpid(), INTERRUPT), 0);
        expect!(262, becomes(&HANDLED[INTERRUPT as usize], 1), true);
        handled(INTERRUPT);
        // The calls that were under way are over.
        for made in &MADE {
            let now = made.load(Ordering::Acquire);
            while made.load(Ordering::Acquire).wrapping_sub(now) < 2 {
                sys::yield_now();
            }
        }
        let calls = INTERRUPTED.load(Ordering::Relaxed) - before;
        expect!(263, calls <= 1, true);
        expect!(265, FOR_NOTHING.load(Ordering::Relaxed), 0);
        ended += calls;
    }
    STOP.store(1, Ordering::Release);
    for id in &IDS {
        thread::join(id);
    }
    first.unmap();
    second.unmap();
    sig::unblock(ALL);
    sig::default(INTERRUPT);
    println!("signaler: two threads, 1000 signals: {ended} ended one call each");
    // On one CPU a thread has given the CPU away when the signal is sent, and takes it as it goes on.
    expect!(264, ended > 0 || cpus == 1, true);
    0
}

/// Runs `child` in a process and sends it `signals` every millisecond until it ends.
fn showered(signals: &[u64], child: impl FnOnce(u32) -> i64) -> i64 {
    let mut end = None;
    let result = with_child(1, child, |pid, _| {
        let from = sys::clock_ticks();
        while end.is_none() {
            expect!(250, ms_since(from) < 5 * LIMIT_MS, true);
            for &signal in signals {
                expect!(251, sig::send(pid, signal), 0);
            }
            sys::sleep_ms(1);
            match sys::try_wait(pid as i64) {
                Ok(found) => end = found.map(|(_, status)| status),
                Err(errno) => return errno,
            }
        }
        0
    });
    // The child is waited for already, unless it never came to its round.
    end.map_or(result, i64::from)
}

fn read_input() -> i64 {
    if !sys::has_input() {
        println!("signaler: no input device, so no read_input");
        return 0;
    }
    let end = showered(&[INTERRUPT], |ready| {
        sig::handle(INTERRUPT, count);
        number_to(ready, 1);
        let mut events = [sys::InputEvent::default(); 4];
        let mut interrupted = 0;
        for _ in 0..50 {
            let result = sys::read_input(&mut events);
            interrupted += i64::from(result == sys::EINTR);
            // Another wake-up gives 0, and somebody may press a key.
            expect!(180, result == sys::EINTR || result >= 0, true);
        }
        println!("signaler: {interrupted} of 50 calls of read_input were interrupted");
        expect!(181, interrupted > 25, true);
        0
    });
    expect!(252, end, 0);
    0
}

/// Neither an ignored signal nor a blocked one ends a call.
fn not_interrupted() -> i64 {
    let end = showered(&[INTERRUPT, TERMINATE], |ready| {
        sig::ignore(INTERRUPT);
        sig::handle(TERMINATE, count);
        sig::block(bit(TERMINATE));
        let Ok((reader, writer)) = sys::pipe() else {
            return 190;
        };
        number_to(ready, 1);
        for round in 0..3 {
            let from = sys::clock_ticks();
            expect!(191, sys::sleep_ms(10), 0);
            expect!(192, ms_since(from) >= 10, true);
            expect!(193, sys::futex_wait(&STILL, 5, 10), sys::ETIMEDOUT);
            expect!(194, ms_since(from) >= 20, true);
            let child = sys::fork();
            if child == 0 {
                sys::sleep_ms(10);
                sys::write_to(writer.into(), &[round]);
                sys::sleep_ms(10);
                sys::exit(7);
            }
            let mut byte = [9];
            expect!(195, sys::read(reader.into(), &mut byte), 1);
            expect!(196, byte, [round]);
            expect!(197, sys::wait(child), Ok((child as u64, 7 << 8)));
        }
        expect!(198, handled(TERMINATE), 0);
        sig::unblock(ALL);
        expect!(199, handled(TERMINATE) > 0, true);
        expect!(189, handled(INTERRUPT), 0);
        0
    });
    expect!(253, end, 0);
    0
}

/// How many children [`reap`] has found, the codes they exited with, and what must not happen: one
/// code twice, and a signal with no child to be found.
static REAPED: AtomicU32 = AtomicU32::new(0);
static CODES: AtomicU32 = AtomicU32::new(0);
static TWICE: AtomicU32 = AtomicU32::new(0);
static IN_VAIN: AtomicU32 = AtomicU32::new(0);
const CROWD: u32 = 32;

extern "C" fn reap(_: u64, _: u64) {
    let mut found = 0;
    while let Ok(Some((_, status))) = sys::try_wait(sys::ANY) {
        let code = 1 << (status >> 8 & 31);
        if CODES.fetch_or(code, Ordering::Relaxed) & code != 0 {
            TWICE.fetch_add(1, Ordering::Relaxed);
        }
        found += 1;
    }
    if found == 0 {
        IN_VAIN.fetch_add(1, Ordering::Relaxed);
    }
    REAPED.fetch_add(found, Ordering::Release);
}

/// Waits until `n` children were found; whether they were in time. A signal between the look at
/// the word and the sleep is not missed: the kernel looks at the word again. A thread that does
/// not sleep, but makes calls all the time, takes the signal soonest.
fn reaped(n: u32, asleep: bool) -> bool {
    let from = sys::clock_ticks();
    loop {
        let now = REAPED.load(Ordering::Acquire);
        if now == n || ms_since(from) >= LIMIT_MS {
            return now == n;
        }
        if asleep {
            sys::futex_wait(&REAPED, now, LIMIT_MS);
        } else {
            sys::getpid();
        }
    }
}

/// [`CROWD`] children that end at once, or a millisecond after each other.
fn crowd(at_once: bool) -> i64 {
    let Ok((hold, release)) = sys::pipe() else {
        return 300;
    };
    for counter in [&REAPED, &CODES, &TWICE] {
        counter.store(0, Ordering::Relaxed);
    }
    for i in 0..CROWD {
        let child = sys::fork();
        if child == 0 {
            // Until the parent, the last to have it, has closed the other end.
            sys::close(release.into());
            number_from(hold);
            if !at_once {
                sys::sleep_ms(i.into());
            }
            sys::exit(i.into());
        }
        expect!(301, child > 0, true);
    }
    sys::close(hold.into());
    sys::close(release.into());
    let all = reaped(CROWD, true);
    expect!(302, REAPED.load(Ordering::Relaxed), CROWD);
    expect!(303, all, true);
    expect!(304, CODES.load(Ordering::Relaxed), u32::MAX);
    expect!(305, TWICE.load(Ordering::Relaxed), 0);
    expect!(306, sys::try_wait(sys::ANY), Err(sys::ECHILD));
    0
}

/// A child that exits with `code` after `ms` milliseconds.
fn ends_after(ms: u64, code: i64) -> i64 {
    let child = sys::fork();
    if child == 0 {
        sys::sleep_ms(ms);
        sys::exit(code);
    }
    child
}

fn children(rounds: u64) -> i64 {
    // Not handled it interrupts nothing, and the children stay.
    for ignored in [false, true] {
        if ignored {
            sig::ignore(CHILD_EXIT);
        }
        let (soon, late) = (ends_after(2, 3), ends_after(15, 4));
        expect!(310, sys::wait(late), Ok((late as u64, 4 << 8)));
        expect!(311, sys::wait(soon), Ok((soon as u64, 3 << 8)));
        expect!(312, sys::wait(sys::ANY), Err(sys::ECHILD));
    }
    // Handled it ends a wait for another child.
    expect!(313, sig::handle(CHILD_EXIT, count), 1);
    let mut interrupted = 0;
    for _ in 0..5 {
        let (soon, late) = (ends_after(5, 3), ends_after(20, 4));
        let mut found = sys::wait(late);
        if found == Err(sys::EINTR) {
            expect!(314, handled(CHILD_EXIT), 1);
            interrupted += 1;
            found = sys::wait(late);
        }
        expect!(315, found, Ok((late as u64, 4 << 8)));
        expect!(316, handled(CHILD_EXIT) > 0, true);
        expect!(317, sys::wait(soon), Ok((soon as u64, 3 << 8)));
    }
    expect!(318, interrupted > 0, true);
    // The child itself comes before `EINTR`, whenever it ends, and the handler has run as well.
    for round in 0..rounds {
        let child = sys::fork();
        if child == 0 {
            pause(round, rounds);
            sys::exit(5);
        }
        expect!(319, sys::wait(child), Ok((child as u64, 5 << 8)));
        expect!(320, handled(CHILD_EXIT), 1);
    }
    // The status is there when the handler runs.
    sig::handle(CHILD_EXIT, reap);
    IN_VAIN.store(0, Ordering::Relaxed);
    for round in 0..rounds {
        let child = sys::fork();
        if child == 0 {
            pause(round, rounds);
            sys::exit(0);
        }
        let found = reaped(round as u32 + 1, round % 2 == 0);
        expect!(321, IN_VAIN.load(Ordering::Relaxed), 0);
        expect!(322, found, true);
    }
    for at_once in [true, false, true] {
        let failed = crowd(at_once);
        if failed != 0 {
            return failed;
        }
    }
    0
}

/// Two children of one parent are strangers to each other.
fn siblings() -> i64 {
    let first = ends_after(60_000, 0);
    let second = in_child(|| {
        for signal in [0, INTERRUPT, KILL, CHILD_EXIT] {
            expect!(61, sys::kill(first as u64, signal), sys::EPERM);
        }
        60
    });
    expect!(400, second, 60);
    expect!(401, sys::kill(first as u64, KILL), 0);
    expect!(402, end_of(first), 1009);
    0
}

static FORKED: AtomicU64 = AtomicU64::new(0);

extern "C" fn forks(_: u64, _: u64) {
    FORKED.store(sys::fork() as u64, Ordering::Relaxed);
}

/// A child made inside a handler returns from it like its parent.
fn fork_in_handler() -> i64 {
    let mask = bit(CHILD_EXIT);
    sig::set_mask(mask);
    sig::handle(INTERRUPT, forks);
    expect!(410, sig::send(sys::getpid(), INTERRUPT), 0);
    let child = FORKED.load(Ordering::Relaxed) as i64;
    let after = sig::block(0);
    if child == 0 {
        // It has the handler, too.
        sig::handle(INTERRUPT, count);
        handled(INTERRUPT);
        sig::send(sys::getpid(), INTERRUPT);
        sys::exit(if (after, handled(INTERRUPT)) == (mask, 1) {
            56
        } else {
            62
        });
    }
    expect!(411, child > 0, true);
    expect!(412, after, mask);
    expect!(413, end_of(child), 56);
    sig::default(INTERRUPT);
    sig::unblock(ALL);
    0
}

/// Before an `exec`: a handler, an ignored signal, two blocked and one of these waiting.
fn before_exec(args: &'static [u8]) -> i64 {
    in_child(|| {
        sig::handle(INTERRUPT, count);
        sig::handle(CHILD_EXIT, count);
        sig::ignore(TERMINATE);
        sig::set_mask(bit(INTERRUPT) | bit(CHILD_EXIT));
        sig::send(sys::getpid(), INTERRUPT);
        sys::exec("/bin/signaler", args);
        63
    })
}

fn kept_over_exec() -> i64 {
    expect!(420, before_exec(b"/bin/signaler\0kept\0"), 57);
    // Without a handler the one that waits does what is the default.
    expect!(421, before_exec(b"/bin/signaler\0kept-end\0"), 1002);
    0
}

fn kept() -> i64 {
    expect!(64, sig::block(0), bit(INTERRUPT) | bit(CHILD_EXIT));
    expect!(65, sig::handle(INTERRUPT, count), 0);
    expect!(66, sig::default(CHILD_EXIT), 0);
    expect!(67, sig::default(TERMINATE), 1);
    expect!(68, handled(INTERRUPT), 0);
    sig::unblock(ALL);
    expect!(69, handled(INTERRUPT), 1);
    57
}

fn fresh_when_spawned() -> i64 {
    sig::handle(INTERRUPT, count);
    sig::ignore(TERMINATE);
    sig::block(ALL);
    sig::send(sys::getpid(), INTERRUPT);
    let new = sys::spawn("/bin/signaler", b"/bin/signaler\0fresh\0");
    expect!(430, new > 0, true);
    expect!(431, end_of(new), 59);
    sig::unblock(ALL);
    expect!(432, handled(INTERRUPT), 1);
    sig::default(INTERRUPT);
    sig::default(TERMINATE);
    0
}

fn fresh() -> i64 {
    expect!(70, sig::block(0), 0);
    for signal in [INTERRUPT, TERMINATE, CHILD_EXIT] {
        expect!(71, sig::handle(signal, count), 0);
        expect!(72, handled(signal), 0);
    }
    59
}

/// The thread that ran [`note`] last.
static TAKER: AtomicU32 = AtomicU32::new(0);

extern "C" fn note(_: u64, _: u64) {
    TAKER.store(thread::id(), Ordering::Release);
}

/// Says what it blocks, sets a handler, and sleeps until it is told to stop.
extern "C" fn sharer(_: u64) -> ! {
    BLOCKED.store(sig::block(0), Ordering::Relaxed);
    sig::handle(INTERRUPT, note);
    ROUND.store(1, Ordering::Release);
    while STOP.load(Ordering::Acquire) == 0 {
        sys::futex_wait(&STOP, 0, sys::FOREVER);
    }
    thread::exit()
}

fn shared_by_threads() -> i64 {
    let me = sys::getpid();
    ROUND.store(0, Ordering::Relaxed);
    STOP.store(0, Ordering::Relaxed);
    sig::set_mask(bit(TERMINATE));
    let Some(stack) = with_thread(0, sharer, 0) else {
        sig::unblock(ALL);
        return 0;
    };
    let other = IDS[0].load(Ordering::Relaxed);
    expect!(440, becomes(&ROUND, 1), true);
    expect!(441, BLOCKED.load(Ordering::Relaxed), bit(TERMINATE));
    // The handler is there for all, and so is a signal, for the one that does not block it.
    let handler = note as sig::Handler as usize as i64;
    expect!(442, sig::handle(TERMINATE, note), 0);
    expect!(443, sig::handle(INTERRUPT, note), handler);
    sig::block(bit(INTERRUPT));
    expect!(444, sig::send(me, INTERRUPT), 0);
    expect!(445, becomes(&TAKER, other), true);
    // Both block this one, until the main thread does not.
    expect!(446, sig::send(me, TERMINATE), 0);
    expect!(447, TAKER.load(Ordering::Relaxed), other);
    sig::unblock(bit(TERMINATE));
    expect!(448, TAKER.load(Ordering::Relaxed), thread::id());
    STOP.store(1, Ordering::Release);
    sys::futex_wake(&STOP, 1);
    thread::join(&IDS[0]);
    stack.unmap();
    for signal in [INTERRUPT, TERMINATE] {
        sig::default(signal);
    }
    sig::unblock(ALL);
    0
}

/// Goes on in a child of its own again and again, so that nearly always a `fork` is under way, and
/// the process has no parent soon.
fn hop() -> ! {
    loop {
        match sys::fork() {
            0 => {}
            child if child < 0 => _ = sys::sleep_ms(1),
            _ => sys::exit(0),
        }
    }
}

/// Two children that hop, and one that sleeps and has a child that hops.
fn hoppers() -> ! {
    for _ in 0..2 {
        if sys::fork() == 0 {
            hop();
        }
    }
    if sys::fork() == 0 && sys::fork() == 0 {
        hop();
    }
    sleep_on()
}

/// As [`hop`], by `spawn` of this program.
fn respawn() -> ! {
    while sys::spawn("/bin/signaler", b"/bin/signaler\0respawn\0") < 0 {
        sys::sleep_ms(1);
    }
    sys::exit(0)
}

fn sleep_on() -> ! {
    loop {
        sys::sleep_ms(60_000);
    }
}

fn asleep(ms: u64) -> i64 {
    println!("signaler: asleep");
    if ms == 0 {
        sleep_on();
    }
    sys::sleep_ms(ms);
    0
}

fn stubborn() -> ! {
    extern "C" fn refuse(signal: u64, _: u64) {
        println!("signaler: signal {signal} does not end me");
    }
    sig::handle(INTERRUPT, refuse);
    println!("signaler: stubborn");
    sleep_on()
}

fn family_asleep() -> i64 {
    if sys::fork() == 0 {
        sleep_on();
    }
    let parent = sys::fork();
    if parent == 0 {
        if sys::fork() == 0 {
            sleep_on();
        }
        sys::exit(0);
    }
    expect!(440, end_of(parent), 0);
    println!("signaler: a child and an orphan");
    sleep_on()
}
