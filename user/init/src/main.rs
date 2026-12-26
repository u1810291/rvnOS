//! First user program. `mode` (x0 at entry) selects what it does; `aux` (x1) is a parameter.
//! Exit code 0 = behaved as expected. Faulting modes never exit: the kernel kills them.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU64, Ordering};

use ulib::{println, sys};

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

fn main(mode: u64, aux: u64) -> i64 {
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
        BENCH_YIELD => bench_yield(),
        BENCH_SLEEP => bench_sleep(aux),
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

fn bench_yield() -> i64 {
    let (ns, _) = timed(|| {
        for _ in 0..benchcore::iters::YIELD {
            sys::yield_now();
        }
        0
    });
    // Both processes report; the comparison takes their median.
    report("yield_switch", ns, benchcore::iters::YIELD, 0);
    0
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
