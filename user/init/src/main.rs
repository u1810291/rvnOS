//! First user program. Its first argument, `mode` (a decimal number), selects what it does; the
//! second, `aux`, is a parameter. Without a mode it runs its `SESSION` mode (`/sbin/init`).
//! Exit code 0 = behaved as expected. Faulting modes never exit: the kernel kills them.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use ulib::mem::Mapping;
use ulib::{println, signal, sys, thread};

mod fs;

ulib::entry!(main);

pub const HELLO: u64 = 0;
pub const FAULT_UNMAPPED: u64 = 1;
pub const FAULT_KERNEL_WRITE: u64 = 2;
pub const SYSCALL_KERNEL_POINTER: u64 = 3;
pub const ISOLATION: u64 = 4;
pub const SPIN: u64 = 5;
pub const PRIVILEGED_INSTRUCTION: u64 = 6;
pub const SLEEP: u64 = 7;
/// Boot mode: greet, then, if there is a display and an input device, show each key press
/// on screen until killed.
pub const SESSION: u64 = 8;
/// Fills every vector register with a pattern unique to this process, yields to the other
/// process doing the same, and checks nothing changed (FP/SIMD state is per thread, K9).
pub const FP_STATE: u64 = 9;
/// Asks the kernel to read this process's own memory with an ordinary load (must fault: PAN),
/// and then the kernel address in `aux` (must succeed: proves the probe reads at all).
pub const PAN: u64 = 10;
/// Becomes the compositor: draws a marker pixel and a bar into the mapped framebuffer, flushes,
/// holds the framebuffer for a while, then exits.
pub const FB_HOLD: u64 = 11;
/// While another process is the compositor: `fb_map` and `fill_rect` must be refused (EBUSY).
pub const FB_CONTEND: u64 = 12;
/// Benchmarks that need no peer: null system call, integer, floating-point and memory work,
/// sleep. Prints `BENCH` lines (see crates/benchcore); `kernel` runs this under `bench`.
pub const BENCH_SOLO: u64 = 13;
/// The context-switch benchmark: run as two processes on one CPU, each yielding in a loop.
pub const BENCH_YIELD: u64 = 14;
/// TMR-001: duration of `sleep_ms` for each length of `benchcore::SLEEP_SWEEP_MS`, back to back
/// and with a random pause before each call (every phase of the tick). `aux` packs the samples
/// per case (bits 0-15) and the tick period in microseconds (bits 16-47).
pub const BENCH_SLEEP: u64 = 15;
/// SYS-001 (docs/testing/test-plan.md): calls every defined syscall with hostile arguments and
/// every other number, checking results against the documented set and that no register but x0
/// changes. Prints one summary line and the first failures; exit code 0 = no failure.
pub const SYS_SWEEP: u64 = 16;
/// SCH-001 (docs/testing/test-plan.md): spins re-verifying every register it can hold, with no
/// system call, until killed; exits 1 if any register ever changed under preemption.
pub const REGS_SPIN: u64 = 17;
/// Does nothing and exits 0: the process the process-start benchmark starts and reaps.
pub const BENCH_NOOP: u64 = 18;
/// The survivor of the isolation benchmark: computes `ISOLATION_ROUNDS` integer-hash rounds
/// while the kernel starts and kills faulting processes beside it, then prints one `BENCH
/// isolation` line whose checksum must match the one from the Linux side.
pub const BENCH_SURVIVOR: u64 = 19;
/// The filesystem modes (`kernel/src/fstest.rs`; the disk is a copy of
/// crates/fs/ext2/tests/images/ext2-1k.img). `FS_READ`: contents, offsets, listing and fstat.
pub const FS_READ: u64 = 20;
/// Every refused call; the exit code names the failing check.
pub const FS_ERRORS: u64 = 21;
/// Ends with files open: `aux` says how (0 exit, 1 fault, 2 spin until killed).
pub const FS_LEAVE_OPEN: u64 = 22;
/// Checksums /pattern.bin several times, beside another process doing the same.
pub const FS_CHECKSUM: u64 = 23;
/// Holds a file open while the kernel unbinds the disk: reads must turn into `EIO`.
pub const FS_UNBIND: u64 = 24;
/// Benchmark: two threads of this process yield to each other (`bench` on the command line).
pub const BENCH_YIELD_THREAD: u64 = 25;
/// Benchmark: [`BENCH_YIELD`] beside many sleeping threads, reported under a name of its own.
pub const BENCH_YIELD_CROWDED: u64 = 26;
/// Benchmark: signals to this process itself, and with `aux` 1 to a child on another CPU.
pub const BENCH_SIGNAL: u64 = 27;
/// Benchmark: works for a given time beside processes that do the same on other CPUs, and ends with
/// the number of its operations. `aux` is a `benchcore::scale::argument`.
pub const BENCH_SCALE: u64 = 28;
/// Benchmark: opens and closes a file at the end of a nested path on the root filesystem
/// (scripts/make-bench-root.sh).
pub const BENCH_OPEN: u64 = 29;
/// Times [`BENCH_OPEN`] opens and closes it.
const OPENS: u64 = 500;
/// Colour of the marker pixel at (3, 2) that `FB_HOLD` draws, checked by the kernel self-test.
pub const FB_MARKER: u32 = 0x0012_3456;

/// Session colours (`0x00RRGGBB`), checked by scripts/test-qemu.sh in a screenshot.
const STATUS_BAR: u32 = 0x0030_50a0;
const KEY_COLOURS: [u32; 8] = [
    0x00e0_4040,
    0x0040_c040,
    0x0040_80e0,
    0x00e0_c040,
    0x00c0_40c0,
    0x0040_c0c0,
    0x00f0_f0f0,
    0x0080_8080,
];

/// Each process has its own copy at the same virtual address.
static MARK: AtomicU64 = AtomicU64::new(0);

fn main() -> i64 {
    let mut args = ulib::args().skip(1);
    let mut number = |absent: u64| args.next().map_or(Some(absent), ulib::decimal);
    let (Some(mode), Some(aux)) = (number(SESSION), number(0)) else {
        return 2;
    };
    let pid = sys::getpid();
    match mode {
        HELLO => {
            println!("[pid {pid}] hello from user space (EL0)");
            0
        }
        FAULT_UNMAPPED => {
            // Load from an address that is not mapped for EL0: translation fault.
            // SAFETY (user code): deliberately faulting; the kernel kills this process.
            unsafe { core::arch::asm!("ldr {t}, [{a}]", a = in(reg) aux, t = out(reg) _) };
            1
        }
        FAULT_KERNEL_WRITE => {
            // Store to a kernel address (mapped EL1-only): permission fault.
            // SAFETY (user code): deliberately faulting.
            unsafe { core::arch::asm!("str xzr, [{a}]", a = in(reg) aux) };
            1
        }
        SYSCALL_KERNEL_POINTER => {
            // Ask the kernel to print kernel memory: must be refused with EFAULT.
            let r = sys::write_raw(aux, 16);
            println!("[pid {pid}] write(kernel pointer) = {r}");
            if r == sys::EFAULT { 0 } else { 1 }
        }
        ISOLATION => {
            MARK.store(pid, Ordering::Relaxed);
            for _ in 0..200 {
                sys::yield_now();
                if MARK.load(Ordering::Relaxed) != pid {
                    return 1;
                }
            }
            0
        }
        SPIN => loop {
            core::hint::spin_loop();
        },
        PRIVILEGED_INSTRUCTION => {
            // EL0 may not mask interrupts (SCTLR_EL1.UMA = 0): traps to EL1.
            // SAFETY (user code): deliberately faulting.
            unsafe { core::arch::asm!("msr daifset, #2") };
            1
        }
        SLEEP => {
            for _ in 0..5 {
                sys::sleep_ms(20);
            }
            0
        }
        SESSION => {
            println!("[pid {pid}] hello from user space (EL0)");
            session(pid)
        }
        FP_STATE => fp_state(pid),
        FB_HOLD => {
            let Ok(mut fb) = ulib::fb::Framebuffer::map() else {
                return 1;
            };
            fb.fill_rect(3, 2, 1, 1, FB_MARKER);
            fb.fill_rect(0, fb.height / 2, fb.width, 4, 0x00f0_a030);
            if fb.pixel(3, 2) != Some(FB_MARKER) || fb.flush(0, 0, fb.width, fb.height) != 0 {
                return 1;
            }
            println!(
                "[pid {pid}] compositor: framebuffer {}x{} mapped, drawn and flushed",
                fb.width, fb.height
            );
            sys::sleep_ms(500);
            0
        }
        FB_CONTEND => {
            let map = sys::fb_map(ulib::fb::BASE);
            let fill = sys::fill_rect(0, 0, 1, 1, 0);
            println!("[pid {pid}] contender: fb_map = {map}, fill_rect = {fill}");
            i64::from(map != sys::EBUSY || fill != sys::EBUSY)
        }
        BENCH_SOLO => bench_solo(),
        BENCH_YIELD => bench_yield("yield_switch"),
        BENCH_YIELD_CROWDED => bench_yield("yield_crowded"),
        BENCH_YIELD_THREAD => bench_yield_thread(),
        BENCH_SIGNAL => bench_signal(aux == 1),
        BENCH_SCALE => bench_scale(aux),
        BENCH_OPEN => bench_open(),
        BENCH_SLEEP => bench_sleep(aux),
        BENCH_NOOP => 0,
        BENCH_SURVIVOR => bench_survivor(),
        SYS_SWEEP => sys_sweep(pid),
        REGS_SPIN => regs_spin(pid),
        FS_READ => fs::read(),
        FS_ERRORS => fs::errors(),
        FS_LEAVE_OPEN => fs::leave_open(aux),
        FS_CHECKSUM => fs::checksum(),
        FS_UNBIND => fs::unbind(),
        PAN => {
            let user = sys::pan_probe(core::ptr::addr_of!(MARK) as u64);
            let kernel = sys::pan_probe(aux);
            println!(
                "[pid {pid}] privileged read: user page faulted={user}, kernel address faulted={kernel}"
            );
            i64::from(user != 1 || kernel != 0)
        }
        _ => 2,
    }
}

/// Loads q0..q31 and FPCR with values derived from `pid`, yields through the kernel (which
/// may run the other process, which does the same with other values), and compares.
fn fp_state(pid: u64) -> i64 {
    // Ordinary hard-float arithmetic, first: a new process must start with FPCR = 0 (round to
    // nearest), whatever the process before it on this CPU left behind, so 0.1 + 0.2 != 0.3.
    let x = core::hint::black_box(0.1_f64) + core::hint::black_box(0.2_f64);
    if x == 0.3 || !(x > 0.299 && x < 0.301) {
        println!("[pid {pid}] FPCR did not start at round-to-nearest");
        return 1;
    }
    let mut pattern = [0u128; 32];
    for (i, q) in pattern.iter_mut().enumerate() {
        let b = (pid as u8).wrapping_mul(16).wrapping_add(i as u8);
        *q = u128::from_le_bytes([b; 16]);
    }
    // Rounding mode (FPCR.RMode, bits 23:22) differs between processes too.
    let fpcr_in: u64 = (pid & 3) << 22;
    let mut out = [0u128; 32];
    let mut fpcr_out: u64;
    for _ in 0..200 {
        // SAFETY (user code): plain loads and stores through valid pointers; the SVC yields,
        // preserving all registers (kernel ABI), but the kernel may run another process that
        // overwrites the vector registers unless it saves and restores them.
        unsafe {
            core::arch::asm!(
                "msr fpcr, {fpcr}",
                "ldp q0, q1, [{p}]",
                "ldp q2, q3, [{p}, #32]",
                "ldp q4, q5, [{p}, #64]",
                "ldp q6, q7, [{p}, #96]",
                "ldp q8, q9, [{p}, #128]",
                "ldp q10, q11, [{p}, #160]",
                "ldp q12, q13, [{p}, #192]",
                "ldp q14, q15, [{p}, #224]",
                "ldp q16, q17, [{p}, #256]",
                "ldp q18, q19, [{p}, #288]",
                "ldp q20, q21, [{p}, #320]",
                "ldp q22, q23, [{p}, #352]",
                "ldp q24, q25, [{p}, #384]",
                "ldp q26, q27, [{p}, #416]",
                "ldp q28, q29, [{p}, #448]",
                "ldp q30, q31, [{p}, #480]",
                "mov x8, #2",
                "svc #0",
                "stp q0, q1, [{o}]",
                "stp q2, q3, [{o}, #32]",
                "stp q4, q5, [{o}, #64]",
                "stp q6, q7, [{o}, #96]",
                "stp q8, q9, [{o}, #128]",
                "stp q10, q11, [{o}, #160]",
                "stp q12, q13, [{o}, #192]",
                "stp q14, q15, [{o}, #224]",
                "stp q16, q17, [{o}, #256]",
                "stp q18, q19, [{o}, #288]",
                "stp q20, q21, [{o}, #320]",
                "stp q22, q23, [{o}, #352]",
                "stp q24, q25, [{o}, #384]",
                "stp q26, q27, [{o}, #416]",
                "stp q28, q29, [{o}, #448]",
                "stp q30, q31, [{o}, #480]",
                "mrs {fpcr_out}, fpcr",
                fpcr = in(reg) fpcr_in,
                p = in(reg) pattern.as_ptr(),
                o = in(reg) out.as_mut_ptr(),
                fpcr_out = out(reg) fpcr_out,
                out("x0") _, out("x8") _,
                out("v0") _, out("v1") _, out("v2") _, out("v3") _, out("v4") _, out("v5") _, out("v6") _, out("v7") _, out("v8") _, out("v9") _, out("v10") _, out("v11") _, out("v12") _, out("v13") _, out("v14") _, out("v15") _, out("v16") _, out("v17") _, out("v18") _, out("v19") _, out("v20") _, out("v21") _, out("v22") _, out("v23") _, out("v24") _, out("v25") _, out("v26") _, out("v27") _, out("v28") _, out("v29") _, out("v30") _, out("v31") _,
                options(nostack),
            )
        };
        if out != pattern || fpcr_out != fpcr_in {
            println!("[pid {pid}] FP/SIMD state changed across a yield");
            return 1;
        }
    }
    0
}

/// The compositor: owns the mapped framebuffer. Draws a status bar, then answers every key
/// press with a coloured square in the middle of the screen (colour from the key code).
/// Returns only if a device is missing.
fn session(pid: u64) -> i64 {
    if !sys::has_input() {
        return 0;
    }
    let Ok(mut fb) = ulib::fb::Framebuffer::map() else {
        return 0; // no display
    };
    let (w, h) = (fb.width, fb.height);
    fb.fill_rect(0, 0, w, h / 20, STATUS_BAR);
    if fb.flush(0, 0, w, h / 20) < 0 {
        return 1;
    }
    println!("[pid {pid}] display {w}x{h}; waiting for input");
    let side = h / 4;
    let mut events = [sys::InputEvent::default(); 16];
    loop {
        let n = sys::read_input(&mut events);
        if n < 0 {
            return 1;
        }
        for e in events.iter().take(n as usize) {
            if e.kind != sys::EV_KEY {
                continue;
            }
            match e.value {
                1 => {
                    let colour = KEY_COLOURS[usize::from(e.code) % KEY_COLOURS.len()];
                    let (x, y) = (w / 2 - side / 2, h / 2 - side / 2);
                    fb.fill_rect(x, y, side, side, colour);
                    fb.flush(x, y, side, side);
                    println!("[pid {pid}] key {} pressed", e.code);
                }
                0 => println!("[pid {pid}] key {} released", e.code),
                _ => {}
            }
        }
    }
}

/// Runs `f`, returns its nanoseconds (from the virtual counter) and its checksum.
fn timed(f: impl FnOnce() -> u64) -> (u64, u64) {
    let hz = sys::clock_frequency();
    let start = sys::clock_ticks();
    let check = f();
    let end = sys::clock_ticks();
    (benchcore::ticks_to_ns(end.wrapping_sub(start), hz), check)
}

/// A `BENCH` line is built in memory and written with one call, so two processes printing at
/// once cannot interleave inside a line.
struct Line<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> core::fmt::Write for Line<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.len + s.len();
        self.buf
            .get_mut(self.len..end)
            .ok_or(core::fmt::Error)?
            .copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

fn report(name: &str, total_ns: u64, iters: u64, check: u64) {
    let mut line = Line {
        buf: [0; 128],
        len: 0,
    };
    if benchcore::emit(&mut line, name, total_ns, iters, check).is_ok() {
        sys::write(&line.buf[..line.len]);
    }
}

fn bench_solo() -> i64 {
    use benchcore::iters;
    let (ns, _) = timed(|| {
        for _ in 0..iters::SYSCALL {
            core::hint::black_box(sys::getpid());
        }
        0
    });
    report("syscall_null", ns, iters::SYSCALL, 0);
    let (ns, _) = timed(|| {
        for _ in 0..iters::CLOCK {
            core::hint::black_box(sys::clock_ticks());
        }
        0
    });
    report("syscall_clock", ns, iters::CLOCK, 0);
    let (ns, check) = timed(|| benchcore::int_hash(iters::INT_HASH));
    report("compute_int", ns, iters::INT_HASH, check);
    let (ns, check) = timed(|| benchcore::matmul(iters::MATMUL));
    report("compute_fp", ns, iters::MATMUL, check);
    let (ns, check) = timed(|| benchcore::sieve(iters::SIEVE));
    report("compute_mem", ns, iters::SIEVE, check);
    let (ns, _) = timed(|| {
        for _ in 0..iters::SLEEP {
            sys::sleep_ms(benchcore::SLEEP_MS);
        }
        0
    });
    report("sleep_10ms", ns, iters::SLEEP, 0);
    0
}

fn bench_survivor() -> i64 {
    let (ns, check) = timed(|| benchcore::int_hash(benchcore::iters::ISOLATION_ROUNDS));
    report("isolation", ns, 1, check);
    0
}

fn bench_open() -> i64 {
    let (ns, failed) = timed(|| {
        for _ in 0..OPENS {
            let fd = sys::open("/a/b/c/d/leaf");
            if fd < 0 || sys::close(fd as u64) != 0 {
                return 1;
            }
        }
        0
    });
    if failed != 0 {
        return 1;
    }
    report("open_nested", ns, OPENS, 0);
    0
}

/// Both tasks of a pair report; the comparison takes their median.
fn yields(name: &str) {
    let (ns, _) = timed(|| {
        for _ in 0..benchcore::iters::YIELD {
            sys::yield_now();
        }
        0
    });
    report(name, ns, benchcore::iters::YIELD, 0);
}

fn bench_yield(name: &str) -> i64 {
    yields(name);
    0
}

/// The threads of [`bench_yield_thread`] that have started.
static STARTED: AtomicU32 = AtomicU32::new(0);

extern "C" fn yield_thread(_: u64) -> ! {
    STARTED.fetch_add(1, Ordering::Relaxed);
    while STARTED.load(Ordering::Relaxed) < 2 {
        sys::yield_now();
    }
    yields("yield_thread");
    thread::exit()
}

/// Two threads of one process yield to each other: a switch that keeps the address space.
fn bench_yield_thread() -> i64 {
    static IDS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
    for id in &IDS {
        // Never unmapped: the process ends with the threads.
        let started = Mapping::new(64 * 1024)
            .and_then(|stack| thread::spawn_joinable(yield_thread, &stack, 0, id));
        if let Err(errno) = started {
            println!("bench: cannot start a thread: {errno}");
            return 1;
        }
    }
    IDS.iter().for_each(thread::join);
    0
}

/// Signals of each kind that go to a child.
const SIGNALS: u64 = 2000;

extern "C" fn nothing(_: u64, _: u64) {}

/// The pipe [`says_when`] writes to.
static REPLY: AtomicU32 = AtomicU32::new(0);

extern "C" fn says_when(_: u64, _: u64) {
    let now = sys::clock_ticks();
    sys::write_to(REPLY.load(Ordering::Relaxed).into(), &now.to_le_bytes());
}

/// A number from the pipe `fd`.
fn number_from(fd: u32) -> Option<u64> {
    let mut bytes = [0; 8];
    (sys::read(fd.into(), &mut bytes) == 8).then(|| u64::from_le_bytes(bytes))
}

/// The time from just before `kill` to the first thing the handler does, which is to read the clock
/// (one system call), in a child that sleeps in a call, or never makes one.
fn signals_to_a_child(name: &str, asleep: bool) -> Option<()> {
    let (reader, writer) = sys::pipe().ok()?;
    REPLY.store(writer, Ordering::Relaxed);
    let child = sys::fork();
    if child == 0 {
        signal::handle(signal::INTERRUPT, says_when);
        sys::write_to(writer.into(), &[0; 8]);
        let word = AtomicU32::new(0);
        loop {
            if asleep {
                sys::futex_wait(&word, 0, sys::FOREVER);
            } else {
                core::hint::spin_loop();
            }
        }
    }
    let child = u64::try_from(child).ok()?;
    let mut total = 0;
    number_from(reader)?;
    for _ in 0..SIGNALS {
        // The child is out of its handler by then, and asleep if it sleeps.
        let settled = sys::clock_ticks() + sys::clock_frequency() / 10_000;
        while sys::clock_ticks() < settled {}
        let from = sys::clock_ticks();
        sys::kill(child, signal::INTERRUPT);
        total += number_from(reader)?.wrapping_sub(from);
    }
    sys::kill(child, signal::KILL);
    sys::wait(child as i64).ok()?;
    let ns = benchcore::ticks_to_ns(total, sys::clock_frequency());
    report(name, ns, SIGNALS, 0);
    Some(())
}

fn bench_signal(another_cpu: bool) -> i64 {
    let me = sys::getpid();
    signal::handle(signal::INTERRUPT, nothing);
    let (ns, _) = timed(|| {
        for _ in 0..benchcore::iters::YIELD {
            sys::kill(me, signal::INTERRUPT);
        }
        0
    });
    report("signal_self", ns, benchcore::iters::YIELD, 0);
    let to_child = || {
        signals_to_a_child("signal_running", false)?;
        signals_to_a_child("signal_asleep", true)
    };
    i64::from(another_cpu && to_child().is_none())
}

/// Whose turn it is in [`Work::Futex`]: 0 the first thread's, 1 the other's.
static TURN: AtomicU32 = AtomicU32::new(0);

/// Waits for the turn of thread `me` and gives it to the other.
fn take_turn(me: u32) {
    while TURN.load(Ordering::Acquire) != me {
        sys::futex_wait(&TURN, 1 - me, sys::FOREVER);
    }
    TURN.store(1 - me, Ordering::Release);
    sys::futex_wake(&TURN, 1);
}

extern "C" fn turns(_: u64) -> ! {
    loop {
        take_turn(1);
    }
}

/// The operations that ended within the window; negative if this process started too late.
fn bench_scale(argument: u64) -> i64 {
    use benchcore::scale::{self, Work};
    let (work, start) = scale::parts(argument);
    let end = start + scale::WINDOW_MS * sys::clock_frequency() / 1000;
    if work == Work::Futex {
        // Never unmapped: the thread ends with the process.
        let other = Mapping::new(64 * 1024).and_then(|stack| thread::spawn(turns, &stack, 0));
        if other.is_err() {
            return -1;
        }
    }
    if sys::clock_ticks() >= start {
        return -1;
    }
    // Not asleep: the CPU, and the host's under it, is to be awake when the work starts.
    while sys::clock_ticks() < start {
        sys::yield_now();
    }
    let mut done = 0;
    loop {
        match work {
            Work::Compute => (0..scale::BATCH).for_each(|_| {
                benchcore::int_hash(scale::ROUNDS);
            }),
            Work::Getpid => (0..scale::BATCH).for_each(|_| {
                sys::getpid();
            }),
            Work::Yield => (0..scale::BATCH).for_each(|_| sys::yield_now()),
            // Each of its turns is followed by one of the other thread.
            Work::Futex => (0..scale::BATCH / 2).for_each(|_| take_turn(0)),
        }
        if sys::clock_ticks() >= end {
            return done;
        }
        done += scale::BATCH as i64;
    }
}

/// TMR-001. Prints one `BENCH2 sleep_sweep` line per (length, variant) with every sample in
/// microseconds, so the analysis (tools/sleep-analyze.py) sees the whole distribution.
fn bench_sleep(aux: u64) -> i64 {
    use core::fmt::Write as _;
    let samples = ((aux & 0xffff) as usize).clamp(1, benchcore::SLEEP_SWEEP_MAX_SAMPLES);
    let period_us = (aux >> 16) & 0xffff_ffff;
    let hz = sys::clock_frequency();
    let mut rng = benchcore::Rng::new(0x5eed_0001);
    let mut us = [0_u64; benchcore::SLEEP_SWEEP_MAX_SAMPLES];
    for &ms in &benchcore::SLEEP_SWEEP_MS {
        for (variant, name) in [(0, "b2b"), (1, "phase")] {
            for slot in us.iter_mut().take(samples) {
                if variant == 1 {
                    // Pause for a random part of one tick so the call lands at a random phase.
                    let pause = rng.below(period_us) * hz / 1_000_000;
                    let from = sys::clock_ticks();
                    while sys::clock_ticks().wrapping_sub(from) < pause {}
                }
                let start = sys::clock_ticks();
                sys::sleep_ms(ms);
                let end = sys::clock_ticks();
                *slot = benchcore::ticks_to_ns(end.wrapping_sub(start), hz) / 1000;
            }
            let mut line = Line::<1024> {
                buf: [0; 1024],
                len: 0,
            };
            let ok = write!(
                line,
                "BENCH2 sleep_sweep ms={ms} variant={name} n={samples} us="
            )
            .is_ok()
                && us[..samples]
                    .iter()
                    .enumerate()
                    .all(|(i, v)| write!(line, "{}{v}", if i == 0 { "" } else { "," }).is_ok())
                && line.write_str("\n").is_ok();
            if ok {
                sys::write(&line.buf[..line.len]);
            } else {
                println!("BENCH2 error line_overflow ms={ms} variant={name}");
            }
        }
    }
    0
}

/// Result of one raw syscall and whether every register but x0 came back unchanged (the ABI of
/// `ulib`: "all other registers are preserved").
fn raw_call(nr: u64, a0: u64, a1: u64, a2: u64) -> (i64, bool) {
    const P: [u64; 14] = [
        0x1111_1111_1111_1111,
        0x2222_2222_2222_2222,
        0x3333_3333_3333_3333,
        0x4444_4444_4444_4444,
        0x5555_5555_5555_5555,
        0x6666_6666_6666_6666,
        0x7777_7777_7777_7777,
        0x8888_8888_8888_8888,
        0x9999_9999_9999_9999,
        0xaaaa_aaaa_aaaa_aaaa,
        0xbbbb_bbbb_bbbb_bbbb,
        0xcccc_cccc_cccc_cccc,
        0xdddd_dddd_dddd_dddd,
        0xeeee_eeee_eeee_eeee,
    ];
    let ret: u64;
    let (o1, o2, o3, o4, o5, o6, o7, o8): (u64, u64, u64, u64, u64, u64, u64, u64);
    let (o9, o10, o11, o12, o13, o14, o15): (u64, u64, u64, u64, u64, u64, u64);
    // SAFETY (user code): `svc` with the kernel's documented ABI; the registers are checked
    // after the call.
    unsafe {
        core::arch::asm!("svc #0",
            inlateout("x0") a0 => ret,
            inlateout("x1") a1 => o1,
            inlateout("x2") a2 => o2,
            inlateout("x3") P[0] => o3,
            inlateout("x4") P[1] => o4,
            inlateout("x5") P[2] => o5,
            inlateout("x6") P[3] => o6,
            inlateout("x7") P[4] => o7,
            inlateout("x8") nr => o8,
            inlateout("x9") P[5] => o9,
            inlateout("x10") P[6] => o10,
            inlateout("x11") P[7] => o11,
            inlateout("x12") P[8] => o12,
            inlateout("x13") P[9] => o13,
            inlateout("x14") P[10] => o14,
            inlateout("x15") P[11] => o15,
            options(nostack));
    }
    let kept = o1 == a1
        && o2 == a2
        && o8 == nr
        && [o3, o4, o5, o6, o7] == [P[0], P[1], P[2], P[3], P[4]]
        && [o9, o10, o11, o12, o13, o14, o15] == [P[5], P[6], P[7], P[8], P[9], P[10], P[11]];
    (ret as i64, kept)
}

static DOTS: [u8; 4096] = [b'.'; 4096];

struct Sweep {
    calls: u64,
    failures: u64,
    pid: u64,
}

impl Sweep {
    /// Calls and records a failure (printing the first few) unless `ok(result)` holds.
    fn call(&mut self, nr: u64, a: [u64; 3], ok: impl Fn(i64) -> bool) {
        let (r, kept) = raw_call(nr, a[0], a[1], a[2]);
        self.calls += 1;
        if !kept || !ok(r) {
            self.failures += 1;
            if self.failures <= 8 {
                println!(
                    "[pid {}] sys-sweep FAIL: nr {nr:#x} args {:#x} {:#x} {:#x} -> {r} ({})",
                    self.pid,
                    a[0],
                    a[1],
                    a[2],
                    if kept {
                        "unexpected result"
                    } else {
                        "a register changed"
                    }
                );
            }
        }
    }
}

fn sys_sweep(pid: u64) -> i64 {
    use sys::{EBUSY, EFAULT, EINVAL, EIO, ENODEV, ENOSYS};
    let here = 0u64;
    let sp = core::hint::black_box(core::ptr::from_ref(&here)) as u64;
    // The stack is 16 pages ending at a 64 KiB boundary (kernel/src/process.rs: STACK_TOP,
    // STACK_PAGES; keep in sync); above and below it nothing is mapped.
    let stack_top = (sp | 0xffff) + 1;
    let stack_base = stack_top - 16 * 4096;
    let dots = DOTS.as_ptr() as u64;
    let kernel = 0xffff_0000_0040_0000_u64;
    let args = [
        0,
        1,
        0xffff_ffff,
        1 << 31,
        1 << 32,
        1 << 63,
        u64::MAX,
        dots,
        dots + 1,
        stack_top,
        kernel,
    ];
    let mut s = Sweep {
        calls: 0,
        failures: 0,
        pid,
    };

    // Unknown numbers: always ENOSYS, whatever the arguments. The low range with a reduced
    // argument set, the special numbers (powers of two and their predecessors, the probe
    // number that must stay refused, the top of the range) with all of them.
    let small = [0, 1, u64::MAX, dots];
    for nr in 36..=255u64 {
        for &a0 in &small {
            for &a1 in &small {
                for &a2 in &small {
                    s.call(nr, [a0, a1, a2], |r| r == ENOSYS);
                }
            }
        }
    }
    let mut special = [0u64; 140];
    let mut n = 0;
    for bit in 0..64u32 {
        for v in [1u64 << bit, (1u64 << bit).wrapping_sub(1)] {
            if v > 255 && !special[..n].contains(&v) && n < special.len() {
                special[n] = v;
                n += 1;
            }
        }
    }
    for v in [0x100, 0x101, 0x1ff, 0x200, u64::MAX - 1, u64::MAX] {
        if !special[..n].contains(&v) && n < special.len() {
            special[n] = v;
            n += 1;
        }
    }
    for &nr in &special[..n] {
        for &a0 in &args {
            for &a1 in &args {
                for &a2 in &args {
                    s.call(nr, [a0, a1, a2], |r| r == ENOSYS);
                }
            }
        }
    }

    // Files: this process has only the console open, as 0 and 1 of the arguments, so every other
    // descriptor is bad, and no argument here is an absolute path, so nothing opens whether or
    // not a filesystem is mounted. No address here can be written. pipe then leaves no descriptor
    // behind, and dup only replaces the console by itself.
    for &a0 in &args {
        for &a1 in &args {
            for &a2 in &args {
                s.call(sys::OPEN, [a0, a1, a2], |r| {
                    matches!(
                        r,
                        sys::EROFS | sys::ENOENT | sys::ENAMETOOLONG | EFAULT | EINVAL
                    )
                });
                for (nr, console) in [
                    (sys::READ, 0),
                    (sys::LSEEK, sys::ESPIPE),
                    (sys::FSTAT, EFAULT),
                    (sys::GETDENTS, sys::ENOTDIR),
                ] {
                    let want = if a0 <= 1 { console } else { sys::EBADF };
                    s.call(nr, [a0, a1, a2], |r| r == want);
                }
                if a0 > 1 {
                    s.call(sys::CLOSE, [a0, a1, a2], |r| r == sys::EBADF);
                }
                s.call(sys::PIPE, [a0, a1, a2], |r| r == EFAULT);
                // No address here can be written, and none holds a record of IDs.
                s.call(sys::GET_IDS, [a0, a1, a2], |r| r == EFAULT);
                s.call(sys::SET_IDS, [a0, a1, a2], |r| matches!(r, EFAULT | EINVAL));
                let want = match (a0, a1) {
                    (0 | 1, 0 | 1) => a1 as i64,
                    _ => sys::EBADF,
                };
                s.call(sys::DUP, [a0, a1, a2], |r| r == want);
            }
        }
    }
    // The calls that change this process's descriptors, in a child. 1 is closed last, as the
    // failures are printed there.
    let child = sys::fork();
    if child == 0 {
        let mut ok = true;
        let mut fds = [0u32; 2];
        let mut check = |nr, a0, a1, want| {
            let (r, kept) = raw_call(nr, a0, a1, u64::MAX);
            ok &= kept && r == want;
        };
        check(sys::PIPE, fds.as_mut_ptr() as u64, 0, 0);
        check(sys::DUP, 3, 63, 63);
        check(sys::DUP, 4, 0, 0);
        for fd in [63, 4, 3, 0, 2, 1] {
            check(sys::CLOSE, fd, 0, 0);
            check(sys::CLOSE, fd, 0, sys::EBADF);
        }
        sys::exit(i64::from(!ok || fds != [3, 4]));
    }
    s.calls += 1;
    let end = sys::wait(child);
    if end != Ok((child as u64, 0)) {
        s.failures += 1;
        println!("[pid {pid}] sys-sweep FAIL: pipe, dup and close in a child -> {end:?}");
    }

    // spawn and exec: no argument here is an absolute path, so nothing starts or replaces this
    // program. Their fourth is one of raw_call's patterns, a length far too large, so also try real ones.
    for &a0 in &args {
        for &a1 in &args {
            for &a2 in &args {
                let ok = |r| {
                    matches!(
                        r,
                        sys::ENOENT | sys::ENAMETOOLONG | EFAULT | EINVAL | sys::E2BIG
                    )
                };
                for nr in [sys::SPAWN, sys::EXEC] {
                    s.call(nr, [a0, a1, a2], ok);
                    for a3 in [0, 1, dots, u64::MAX] {
                        s.calls += 1;
                        let r = sys::syscall4(nr, a0, a1, a2, a3);
                        if !ok(r) {
                            s.failures += 1;
                            println!(
                                "[pid {pid}] sys-sweep FAIL: nr {nr} ({a0:#x}, {a1:#x}, {a2:#x}, {a3:#x}) -> {r}"
                            );
                        }
                    }
                }
            }
        }
    }

    // fork takes no arguments, so it succeeds whatever the registers hold: parent and child
    // both find them kept. The child is waited for before this process goes on.
    for &a in &args {
        let (r, kept) = raw_call(sys::FORK, a, a, a);
        if r == 0 {
            sys::exit(i64::from(!kept));
        }
        s.calls += 1;
        let child = sys::wait(r);
        let clean = child.is_ok_and(|(p, status)| p as i64 == r && sys::exited(status) == Some(0));
        if r <= 0 || !kept || !clean {
            s.failures += 1;
            println!("[pid {pid}] sys-sweep FAIL: fork -> {r}, kept {kept}, wait {child:?}");
        }
    }

    // thread_create. raw_call puts patterns in x3 and x4, and the one in x4 is no aligned address.
    // A call with everything right would start a thread that runs data: every one here has
    // something wrong. thread_exit ends its process, so a child calls it.
    for &a0 in &args {
        for &a1 in &args {
            for &a2 in &args {
                s.call(sys::THREAD_CREATE, [a0, a1, a2], |r| r == EINVAL);
                s.call(sys::GETTID, [a0, a1, a2], |r| {
                    r == i64::from(ulib::thread::id())
                });
            }
        }
    }
    for &at in &args {
        for &other in &args {
            for (entry, stack, tid, want) in [
                (at, other | 8, 0, EINVAL),
                (kernel, at, other & !3, EINVAL),
                (at, kernel, other & !3, EINVAL),
                (dots, stack_top, at | 2, EINVAL),
                (dots, stack_top, kernel, EFAULT),
                (dots, stack_top, 1 << 63, EFAULT),
                (dots, stack_top, stack_top, EFAULT),
            ] {
                let r = sys::thread_create(entry, stack, at, other, tid);
                s.calls += 1;
                // With `threads=1` nothing gets as far as the address.
                if r != want && !(want == EFAULT && r == sys::EAGAIN) {
                    s.failures += 1;
                    println!(
                        "[pid {pid}] sys-sweep FAIL: thread_create ({entry:#x}, {stack:#x}, {at:#x}, {other:#x}, {tid:#x}) -> {r}"
                    );
                }
            }
        }
    }
    for &a in &args {
        let child = sys::fork();
        if child == 0 {
            raw_call(sys::THREAD_EXIT, a, a, a);
            sys::exit(1); // it came back
        }
        s.calls += 1;
        let end = sys::wait(child);
        if end != Ok((child as u64, 0)) {
            s.failures += 1;
            println!("[pid {pid}] sys-sweep FAIL: thread_exit({a:#x}) -> {end:?}");
        }
    }

    // Futexes. The only address here with a word that can be read is in DOTS, and no expected value
    // is what that holds, so nothing sleeps, whatever the time limit. Nobody waits to be woken.
    let dotted = dots.next_multiple_of(4);
    let value = u64::from(u32::from_le_bytes([b'.'; 4]));
    let addresses = || args.iter().chain([&dotted]);
    for &a0 in addresses() {
        let user = (0x80_0000_0000..0x100_0000_0000).contains(&a0);
        for &a1 in &args {
            for &a2 in &args {
                let want = if !a0.is_multiple_of(4) || a1 > u64::from(u32::MAX) {
                    EINVAL
                } else if (dots..dots + 4096).contains(&a0) {
                    sys::EAGAIN
                } else {
                    EFAULT
                };
                s.call(sys::FUTEX_WAIT, [a0, a1, a2], |r| r == want);
                let want = match a0.is_multiple_of(4) {
                    false => EINVAL,
                    true if user => 0,
                    true => EFAULT,
                };
                s.call(sys::FUTEX_WAKE, [a0, a1, a2], |r| r == want);
            }
        }
    }
    for ms in [0, 1, 2] {
        s.call(sys::FUTEX_WAIT, [dotted, value, ms], |r| {
            r == sys::ETIMEDOUT
        });
    }

    // Signals. No argument here is a signal's number, and no pid here is a descendant of this
    // process. Handlers are set, but nothing is sent. signal_return has no arguments: what it finds
    // on the stack is the test of `signal-frame` (progs/src/bin/signaler.rs).
    let code = |a: u64| (0x80_0000_0000..0x100_0000_0000).contains(&a) && a.is_multiple_of(4);
    for &a0 in &args {
        for &a1 in &args {
            for &a2 in &args {
                s.call(sys::KILL, [a0, a1, a2], |r| match a1 {
                    0 if a0 == pid => r == 0,
                    0 => matches!(r, sys::ESRCH | sys::EPERM),
                    _ => r == EINVAL,
                });
                s.call(sys::SIGNAL_ACTION, [a0, a1, a2], |r| r == EINVAL);
                s.call(sys::SIGNAL_MASK, [a0, a1, a2], |r| match a0 {
                    0 | 1 => r >= 0 && r & !0x1_4002 == 0,
                    _ => r == EINVAL,
                });
            }
        }
        for &a1 in args.iter().chain([&dotted, &(dotted + 4)]) {
            for signal in [2, 9, 15, 17] {
                let good = signal != 9 && (a0 <= 1 || code(a0) && code(a1));
                s.call(sys::SIGNAL_ACTION, [signal, a0, a1], |r| {
                    if good { r >= 0 } else { r == EINVAL }
                });
            }
        }
    }
    for signal in [2, 15, 17] {
        s.call(sys::SIGNAL_ACTION, [signal, 0, 0], |r| r >= 0);
    }
    s.call(sys::SIGNAL_MASK, [2, 0, 0], |r| r >= 0);

    // unmap: this process has mapped nothing, so no range is its own.
    for &a0 in &args {
        for &a1 in &args {
            for &a2 in &args {
                s.call(sys::UNMAP, [a0, a1, a2], |r| r == EINVAL);
            }
        }
    }
    // map: only a length from 1 to the limit of 32 MiB maps, and that is given back.
    for &len in &args {
        let (r, kept) = raw_call(sys::MAP, len, len, len);
        let right = match len {
            0 => r == EINVAL,
            1..=0x200_0000 => r > 0 && sys::unmap(r as u64, len) == 0,
            _ => r == sys::ENOMEM,
        };
        s.calls += 1;
        if !kept || !right {
            s.failures += 1;
            println!("[pid {pid}] sys-sweep FAIL: map {len:#x} -> {r}, kept {kept}");
        }
    }

    // wait: by now this process has no children, so no pid is one of them.
    for &a0 in &args {
        for &a1 in &args {
            for &a2 in &args {
                s.call(sys::WAIT, [a0, a1, a2], |r| {
                    matches!(r, sys::ECHILD | EINVAL)
                });
            }
        }
    }

    // Side-effect free syscalls: any arguments.
    let my_pid = pid as i64;
    for &a0 in &args {
        for &a1 in &args {
            for &a2 in &args {
                s.call(sys::YIELD, [a0, a1, a2], |r| r == 0);
                s.call(sys::GETPID, [a0, a1, a2], |r| r == my_pid);
                s.call(sys::DISPLAY_INFO, [a0, a1, a2], |r| r == ENODEV || r >= 0);
            }
        }
    }
    // clock: 0 = counter, 1 = frequency, anything else EINVAL.
    let freq = sys::clock_frequency() as i64;
    for &a0 in &args {
        for &a1 in &args {
            s.call(sys::CLOCK, [a0, a1, a1], |r| match a0 {
                0 => r > 0,
                1 => r == freq,
                _ => r == EINVAL,
            });
        }
    }
    for ms in [0, 1, 2] {
        s.call(sys::SLEEP_MS, [ms, u64::MAX, 7], |r| r == 0);
    }
    // read_input with max = 0 is the presence check, whatever the pointer.
    for &a0 in &args {
        s.call(sys::READ_INPUT, [a0, 0, 0], |r| r >= 0 || r == ENODEV);
    }

    // write(fd, buf, len): a count, EFAULT for a bad range, EBADF for a bad descriptor.
    // A valid buffer is DOTS (4096 bytes); the kernel clamps `len` to 4096.
    let w = sys::WRITE;
    for fd in [0u64, 1, 2] {
        for (buf, len, want) in [
            (dots, 0, 0),
            (dots, 1, 1),
            (dots + 1, 1, 1),
            (dots, 16, 16),
            (0, 0, 0),
            (u64::MAX, 0, 0),
            (0, 1, EFAULT),
            (1, 1, EFAULT),
            (u64::MAX, 1, EFAULT),
            (u64::MAX - 3, 16, EFAULT),
            (kernel, 1, EFAULT),
            (stack_top - 8, 16, EFAULT),
            (stack_base - 8, 16, EFAULT),
            (1 << 63, 4096, EFAULT),
            (0, u64::MAX, EFAULT),
        ] {
            s.call(w, [fd, buf, len], |r| r == want);
        }
    }
    s.call(w, [1, dots, 4096], |r| r == 4096);
    s.call(w, [1, dots, u64::MAX], |r| r == 4096); // clamped, not an error
    for fd in [3u64, 63, 255, 1 << 32, 1 << 63, u64::MAX] {
        s.call(w, [fd, dots, 1], |r| r == sys::EBADF);
    }

    // Display: arbitrary rectangles must be refused or clipped, never crash the kernel.
    let xy = [
        0,
        (1 << 32) | 1,
        0xffff_ffff,
        u64::MAX,
        0x7fff_ffff_7fff_ffff,
        1 << 63,
    ];
    let size = [
        0,
        (1 << 32) | 1,
        u64::MAX,
        0xffff_ffff,
        1 << 32,
        0x7fff_ffff_7fff_ffff,
    ];
    let color = [0, 0x00ff_ffff, u64::MAX];
    for &p in &xy {
        for &q in &size {
            for &c in &color {
                s.call(sys::FILL_RECT, [p, q, c], |r| {
                    matches!(r, 0 | EBUSY | ENODEV | EIO)
                });
            }
            s.call(sys::FB_FLUSH, [p, q, 0], |r| r == EBUSY); // not the compositor yet
        }
    }
    // fb_map at addresses outside user space or misaligned must not map.
    for va in [
        0u64,
        1,
        0xfff,
        1 << 32,
        u64::MAX,
        kernel,
        stack_top + 0x1000,
    ] {
        s.call(sys::FB_MAP, [va, 0, 0], |r| {
            matches!(r, EINVAL | ENODEV | EBUSY)
        });
    }
    // Become the compositor, then flush hostile rectangles.
    let mapped = raw_call(sys::FB_MAP, ulib::fb::BASE, 0, 0).0;
    s.calls += 1;
    if !(mapped > 0 || mapped == ENODEV) {
        s.failures += 1;
        println!("[pid {pid}] sys-sweep FAIL: fb_map at the documented address -> {mapped}");
    }
    if mapped > 0 {
        for &p in &xy {
            for &q in &size {
                s.call(sys::FB_FLUSH, [p, q, 0], |r| r == 0 || r == EIO);
                s.call(sys::FILL_RECT, [p, q, 1], |r| r == EBUSY);
            }
        }
        // A second fb_map from the owner is refused, not a second mapping.
        s.call(sys::FB_MAP, [ulib::fb::BASE, 0, 0], |r| r == EBUSY);
    }
    // Still the same process after all of it.
    s.call(sys::GETPID, [0, 0, 0], |r| r == my_pid);
    println!(
        "[pid {pid}] sys-sweep: {} calls, {} failures",
        s.calls, s.failures
    );
    i64::from(s.failures != 0)
}

/// One block of the SCH-001 check: loads x0-x18, x20-x23, q0-q28, NZCV and FPCR from the
/// patterns, then re-verifies all of them `iterations` times with no system call, and returns a
/// bit set: 1 = a general register changed, 2 = a vector register, 4 = the flags, 8 = FPCR.
/// Whatever interrupts this block (the timer tick, a preemption by another process) must give
/// every register back. x24-x28 are the checker's own (accumulator, scratch, counter, pattern
/// bases); x19 is reserved by LLVM, and x29, x30 and sp cannot be asm operands.
fn spin_block(gpr: &[u64; 32], vec: &[u128; 32], iterations: u64) -> u64 {
    let result: u64;
    // SAFETY (user code): loads and compares through two valid pattern arrays; only the
    // registers named below are written.
    unsafe {
        core::arch::asm!(
                "ldr x25, [x28, #240]",
                "msr nzcv, x25",
                "ldr x25, [x28, #248]",
                "msr fpcr, x25",
                "ldr x0, [x28, #0]",
                "ldr x1, [x28, #8]",
                "ldr x2, [x28, #16]",
                "ldr x3, [x28, #24]",
                "ldr x4, [x28, #32]",
                "ldr x5, [x28, #40]",
                "ldr x6, [x28, #48]",
                "ldr x7, [x28, #56]",
                "ldr x8, [x28, #64]",
                "ldr x9, [x28, #72]",
                "ldr x10, [x28, #80]",
                "ldr x11, [x28, #88]",
                "ldr x12, [x28, #96]",
                "ldr x13, [x28, #104]",
                "ldr x14, [x28, #112]",
                "ldr x15, [x28, #120]",
                "ldr x16, [x28, #128]",
                "ldr x17, [x28, #136]",
                "ldr x18, [x28, #144]",
                "ldr x20, [x28, #160]",
                "ldr x21, [x28, #168]",
                "ldr x22, [x28, #176]",
                "ldr x23, [x28, #184]",
                "ldp q0, q1, [x27, #0]",
                "ldp q2, q3, [x27, #32]",
                "ldp q4, q5, [x27, #64]",
                "ldp q6, q7, [x27, #96]",
                "ldp q8, q9, [x27, #128]",
                "ldp q10, q11, [x27, #160]",
                "ldp q12, q13, [x27, #192]",
                "ldp q14, q15, [x27, #224]",
                "ldp q16, q17, [x27, #256]",
                "ldp q18, q19, [x27, #288]",
                "ldp q20, q21, [x27, #320]",
                "ldp q22, q23, [x27, #352]",
                "ldp q24, q25, [x27, #384]",
                "ldp q26, q27, [x27, #416]",
                "ldr q28, [x27, #448]",
                "mov x24, xzr",
                "movi v30.2d, #0",
                "2:",
                "ldr x25, [x28, #0]",
                "eor x25, x25, x0",
                "orr x24, x24, x25",
                "ldr x25, [x28, #8]",
                "eor x25, x25, x1",
                "orr x24, x24, x25",
                "ldr x25, [x28, #16]",
                "eor x25, x25, x2",
                "orr x24, x24, x25",
                "ldr x25, [x28, #24]",
                "eor x25, x25, x3",
                "orr x24, x24, x25",
                "ldr x25, [x28, #32]",
                "eor x25, x25, x4",
                "orr x24, x24, x25",
                "ldr x25, [x28, #40]",
                "eor x25, x25, x5",
                "orr x24, x24, x25",
                "ldr x25, [x28, #48]",
                "eor x25, x25, x6",
                "orr x24, x24, x25",
                "ldr x25, [x28, #56]",
                "eor x25, x25, x7",
                "orr x24, x24, x25",
                "ldr x25, [x28, #64]",
                "eor x25, x25, x8",
                "orr x24, x24, x25",
                "ldr x25, [x28, #72]",
                "eor x25, x25, x9",
                "orr x24, x24, x25",
                "ldr x25, [x28, #80]",
                "eor x25, x25, x10",
                "orr x24, x24, x25",
                "ldr x25, [x28, #88]",
                "eor x25, x25, x11",
                "orr x24, x24, x25",
                "ldr x25, [x28, #96]",
                "eor x25, x25, x12",
                "orr x24, x24, x25",
                "ldr x25, [x28, #104]",
                "eor x25, x25, x13",
                "orr x24, x24, x25",
                "ldr x25, [x28, #112]",
                "eor x25, x25, x14",
                "orr x24, x24, x25",
                "ldr x25, [x28, #120]",
                "eor x25, x25, x15",
                "orr x24, x24, x25",
                "ldr x25, [x28, #128]",
                "eor x25, x25, x16",
                "orr x24, x24, x25",
                "ldr x25, [x28, #136]",
                "eor x25, x25, x17",
                "orr x24, x24, x25",
                "ldr x25, [x28, #144]",
                "eor x25, x25, x18",
                "orr x24, x24, x25",
                "ldr x25, [x28, #160]",
                "eor x25, x25, x20",
                "orr x24, x24, x25",
                "ldr x25, [x28, #168]",
                "eor x25, x25, x21",
                "orr x24, x24, x25",
                "ldr x25, [x28, #176]",
                "eor x25, x25, x22",
                "orr x24, x24, x25",
                "ldr x25, [x28, #184]",
                "eor x25, x25, x23",
                "orr x24, x24, x25",
                "ldr q31, [x27, #0]",
                "eor v29.16b, v0.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #16]",
                "eor v29.16b, v1.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #32]",
                "eor v29.16b, v2.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #48]",
                "eor v29.16b, v3.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #64]",
                "eor v29.16b, v4.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #80]",
                "eor v29.16b, v5.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #96]",
                "eor v29.16b, v6.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #112]",
                "eor v29.16b, v7.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #128]",
                "eor v29.16b, v8.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #144]",
                "eor v29.16b, v9.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #160]",
                "eor v29.16b, v10.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #176]",
                "eor v29.16b, v11.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #192]",
                "eor v29.16b, v12.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #208]",
                "eor v29.16b, v13.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #224]",
                "eor v29.16b, v14.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #240]",
                "eor v29.16b, v15.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #256]",
                "eor v29.16b, v16.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #272]",
                "eor v29.16b, v17.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #288]",
                "eor v29.16b, v18.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #304]",
                "eor v29.16b, v19.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #320]",
                "eor v29.16b, v20.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #336]",
                "eor v29.16b, v21.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #352]",
                "eor v29.16b, v22.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #368]",
                "eor v29.16b, v23.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #384]",
                "eor v29.16b, v24.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #400]",
                "eor v29.16b, v25.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #416]",
                "eor v29.16b, v26.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #432]",
                "eor v29.16b, v27.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "ldr q31, [x27, #448]",
                "eor v29.16b, v28.16b, v31.16b",
                "orr v30.16b, v30.16b, v29.16b",
                "sub x26, x26, #1",
                "cbnz x26, 2b",
                "mrs x25, nzcv",
                "and x25, x25, #0xf0000000",
                "ldr x1, [x28, #240]",
                "eor x25, x25, x1",
                "mrs x2, fpcr",
                "ldr x3, [x28, #248]",
                "eor x2, x2, x3",
                "mov x4, v30.d[0]",
                "mov x5, v30.d[1]",
                "orr x4, x4, x5",
                "cmp x24, #0",
                "cset x0, ne",
                "cmp x4, #0",
                "cset x1, ne",
                "orr x0, x0, x1, lsl #1",
                "cmp x25, #0",
                "cset x1, ne",
                "orr x0, x0, x1, lsl #2",
                "cmp x2, #0",
                "cset x1, ne",
                "orr x0, x0, x1, lsl #3",
                "msr fpcr, xzr",
                in("x28") gpr.as_ptr(),
                in("x27") vec.as_ptr(),
                inout("x26") iterations => _,
                lateout("x0") result,
                out("x1") _,
                out("x2") _,
                out("x3") _,
                out("x4") _,
                out("x5") _,
                out("x6") _,
                out("x7") _,
                out("x8") _,
                out("x9") _,
                out("x10") _,
                out("x11") _,
                out("x12") _,
                out("x13") _,
                out("x14") _,
                out("x15") _,
                out("x16") _,
                out("x17") _,
                out("x18") _,
                out("x20") _,
                out("x21") _,
                out("x22") _,
                out("x23") _,
                out("x24") _,
                out("x25") _,
                out("v0") _, out("v1") _, out("v2") _, out("v3") _, out("v4") _, out("v5") _, out("v6") _, out("v7") _, out("v8") _, out("v9") _, out("v10") _, out("v11") _, out("v12") _, out("v13") _, out("v14") _, out("v15") _, out("v16") _, out("v17") _, out("v18") _, out("v19") _, out("v20") _, out("v21") _, out("v22") _, out("v23") _, out("v24") _, out("v25") _, out("v26") _, out("v27") _, out("v28") _, out("v29") _, out("v30") _, out("v31") _,
                options(nostack),
        );
    }
    result
}

/// SCH-001: spins in `spin_block` until killed, exiting with 1 (and saying which class of
/// register changed) if a block ever reports a difference. The patterns depend on the process
/// id, so a register leaking from another process cannot match.
fn regs_spin(pid: u64) -> i64 {
    let mut gpr = [0u64; 32];
    let mut vec = [0u128; 32];
    for (i, g) in gpr.iter_mut().take(24).enumerate() {
        *g = pid.wrapping_mul(0x0101_0101_0101_0101)
            ^ ((i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    }
    for (j, v) in vec.iter_mut().take(29).enumerate() {
        let lo = pid.wrapping_mul(0x0123_4567_89ab_cdef)
            ^ (j as u64 + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let hi = lo.rotate_left(17) ^ 0x94d0_49bb_1331_11eb;
        *v = u128::from(hi) << 64 | u128::from(lo);
    }
    gpr[30] = (pid & 0xf) << 28; // NZCV
    gpr[31] = (pid & 3) << 22; // FPCR.RMode
    loop {
        let bad = spin_block(&gpr, &vec, 20_000);
        if bad != 0 {
            println!(
                "[pid {pid}] regs-spin: registers changed under preemption, classes {bad:#06b} (1 gpr, 2 vector, 4 nzcv, 8 fpcr)"
            );
            return 1;
        }
    }
}
