//! The `fork` call, for the kernel's tests (kernel/src/fstest/fork.rs). The exit code is 0, or
//! names the failing check.
//!
//! * `forker basic`: results, statuses, and every register of the child equal the parent's.
//! * `forker isolation`: parent, child and grandchildren write every page; each sees its own.
//! * `forker kernel-writes`: the kernel writes into shared pages; only the caller's copy changes.
//! * `forker files`: open files and their offsets are shared, the descriptor tables are not.
//! * `forker exec N`: N rounds of fork, `exec` of `/bin/code1` in the child, wait.
//! * `forker churn N`: N forks where child and parent both write a few pages.
//! * `forker framebuffer`: the child has no mapping and no claim; the parent keeps both.
//! * `forker oom-fork`, `forker oom-write`: run while the kernel takes all the memory.
//! * `forker storm`: forks without waiting until refused, then waits for all.
//! * `forker tlb N`: parent and child on the same pages right after N forks.
//! * `forker cross [lse]`: stores across a page boundary and atomics, on shared pages.
//! * `forker kill N`: N children that sleep a long time, each killed by the kernel.
//! * `forker heap N|strict`: N rounds of `spawn` and `exec` of large files.

#![no_std]
#![no_main]

use core::hint::black_box;
use core::sync::atomic::{AtomicU64, Ordering};

use ulib::fb::Framebuffer;
use ulib::{println, sys};

ulib::entry!(main);

/// The pixel colour the parent's framebuffer keeps.
const COLOR: u32 = 0x0065_4321;
/// Words per page.
const PAGE: usize = 512;
/// More children than the process table can hold.
const MOST: usize = 300;

macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            println!("fork check {} failed: got {got:?}, want {want:?}", $code);
            return $code;
        }
    }};
}

/// Whole pages of their own, so that nothing else writes to them.
#[repr(C, align(4096))]
struct Pages<const N: usize>([AtomicU64; N]);

impl<const N: usize> Pages<N> {
    const fn new() -> Self {
        Self([const { AtomicU64::new(0) }; N])
    }

    fn fill(&self, seed: u64) {
        for (i, w) in self.0.iter().enumerate() {
            w.store(word(i, seed), Ordering::Relaxed);
        }
    }

    fn holds(&self, seed: u64) -> bool {
        self.0
            .iter()
            .enumerate()
            .all(|(i, w)| w.load(Ordering::Relaxed) == word(i, seed))
    }

    fn set(&self, value: u64) {
        for w in &self.0 {
            w.store(value, Ordering::Relaxed);
        }
    }

    fn all(&self, value: u64) -> bool {
        self.0.iter().all(|w| w.load(Ordering::Relaxed) == value)
    }

    fn address(&self) -> u64 {
        self.0.as_ptr() as u64
    }
}

fn word(i: usize, seed: u64) -> u64 {
    (i as u64 ^ seed << 40).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// 1 MiB of bss.
static BIG: Pages<{ 256 * PAGE }> = Pages::new();
/// A writable word per page of a few pages with a nonzero initial value (.data).
static DATA: [AtomicU64; 2 * PAGE] = [const { AtomicU64::new(1) }; 2 * PAGE];

fn main() -> i64 {
    let count = ulib::args().nth(2).and_then(ulib::decimal).unwrap_or(0);
    match ulib::args().nth(1) {
        Some(b"basic") => basic(),
        Some(b"isolation") => isolation(),
        Some(b"kernel-writes") => kernel_writes(),
        Some(b"files") => files(),
        Some(b"exec") => exec_rounds(count),
        Some(b"churn") => churn(count),
        Some(b"framebuffer") => framebuffer(),
        Some(b"oom-fork") => oom_fork(),
        Some(b"oom-write") => oom_write(),
        Some(b"storm") => storm(),
        Some(b"tlb") => tlb(count),
        Some(b"cross") => cross(ulib::args().nth(2) == Some(b"lse")),
        Some(b"kill") => killed_children(count),
        Some(b"heap") => heap(count, ulib::args().nth(2) == Some(b"strict")),
        _ => 2,
    }
}

/// Waits for the child `pid`: its exit code, or -1 if it was killed, -2 for another child.
fn end_of(pid: i64) -> i64 {
    match sys::wait(pid) {
        Ok((got, status)) if got as i64 == pid => sys::exited(status).map_or(-1, i64::from),
        _ => -2,
    }
}

// What `forker_registers` leaves: x0..x30, SP, NZCV, FPCR, FPSR, TPIDR_EL0, q0..q31, then SP
// as it was before the call.
const SP: usize = 31;
const NZCV: usize = 32;
const FPCR: usize = 33;
const FPSR: usize = 34;
const TPIDR: usize = 35;
const Q: usize = 36;
const SP_BEFORE: usize = 100;
const WORDS: usize = 101;

// Sets every register EL0 has to a value of its own, calls fork (x8 = 20) and stores what both
// processes find afterwards. The stores go to the stack, a page shared by then, so the child
// takes a copy-on-write fault with every register in use. The callee-saved registers, FPCR and
// TPIDR_EL0 are put back.
core::arch::global_asm!(
    r#"
.section .text.forker_registers, "ax"
.global forker_registers
forker_registers:
    sub     sp, sp, #1024
    str     x0, [sp, #800]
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
    mrs     x11, tpidr_el0
    stp     x10, x11, [x9, #160]
    mov     x10, sp
    str     x10, [sp, #992]
    mov     x9, #0x00c00000         // FPCR.RMode: toward zero
    msr     fpcr, x9
    mov     x9, #0x1f               // FPSR: cumulative exception flags
    msr     fpsr, x9
    movz    x9, #0x5555, lsl #48
    movk    x9, #0x1234
    msr     tpidr_el0, x9
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    movi    v\n\().16b, #(0x40 + \n)
.endr
    movz    x9, #0xa000, lsl #16    // N and C
    msr     nzcv, x9
.irp n,0,1,2,3,4,5,6,7,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30
    movz    x\n, #0x1111, lsl #48
    movk    x\n, #\n
.endr
    mov     x8, #20                 // fork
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
    mov     x9, sp
    str     x9, [sp, #248]
    mrs     x9, nzcv
    str     x9, [sp, #256]
    mrs     x9, fpcr
    str     x9, [sp, #264]
    mrs     x9, fpsr
    str     x9, [sp, #272]
    mrs     x9, tpidr_el0
    str     x9, [sp, #280]
    add     x9, sp, #288
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    str     q\n, [x9], #16
.endr
    ldr     x0, [sp, #800]
    mov     x1, #0
1:  ldr     x2, [sp, x1]
    str     x2, [x0, x1]
    add     x1, x1, #8
    cmp     x1, #800
    b.ne    1b
    ldr     x2, [sp, #992]
    str     x2, [x0, #800]
    add     x9, sp, #816
    ldp     x10, x11, [x9, #160]
    msr     fpcr, x10
    msr     tpidr_el0, x11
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
"#
);

unsafe extern "C" {
    fn forker_registers(out: *mut [u64; WORDS]);
}

/// The first register that is not what the parent set, if any (x0 aside).
fn wrong_register(got: &[u64; WORDS]) -> Option<usize> {
    let want = |i: usize| match i {
        8 => 20,
        0..31 => 0x1111 << 48 | i as u64,
        SP => got[SP_BEFORE],
        NZCV => 0xa000_0000,
        FPCR => 0x00c0_0000,
        FPSR => 0x1f,
        TPIDR => 0x5555 << 48 | 0x1234,
        _ => (0x40 + (i - Q) as u64 / 2) * 0x0101_0101_0101_0101,
    };
    (1..SP_BEFORE).find(|&i| got[i] != want(i))
}

fn basic() -> i64 {
    let me = sys::getpid();
    let mut got = [0u64; WORDS];
    // SAFETY (user code): the routine writes `WORDS` words at `got` and keeps what the calling
    // convention says it keeps.
    unsafe { forker_registers(&mut got) };
    let result = got[0] as i64;
    if result == 0 {
        expect!(1, sys::getpid() != me, true);
        expect!(2, wrong_register(&got), None);
        println!("forker: child");
        return 7;
    }
    expect!(3, result > 0, true);
    expect!(4, wrong_register(&got), None);
    expect!(5, sys::getpid(), me);
    println!("forker: parent");
    expect!(6, end_of(result), 7);
    expect!(7, sys::wait(sys::ANY), Err(sys::ECHILD));
    // The plain call, and a child that is killed.
    let child = sys::fork();
    if child == 0 {
        // The text of the program: not writable, shared or not.
        let text = main as fn() -> i64 as usize as u64;
        expect!(8, sys::fstat_raw(0, text), sys::EBADF);
        let fd = sys::open("/pattern.bin") as u64;
        expect!(9, sys::fstat_raw(fd, text), sys::EFAULT);
        return 0;
    }
    expect!(10, end_of(child), 0);
    0
}

fn write_data(seed: u64) {
    for i in (0..DATA.len()).step_by(PAGE) {
        DATA[i].store(word(i, seed), Ordering::Relaxed);
    }
}

fn data_holds(seed: u64) -> bool {
    (0..DATA.len())
        .step_by(PAGE)
        .all(|i| DATA[i].load(Ordering::Relaxed) == word(i, seed))
}

/// Writes every page: .data, 1 MiB of bss and the stack array.
fn write_all(stack: &mut [u64; 1024], seed: u64) {
    write_data(seed);
    BIG.fill(seed);
    for (i, w) in stack.iter_mut().enumerate() {
        *w = word(i, !seed);
    }
    black_box(stack);
}

fn holds_all(stack: &[u64; 1024], seed: u64) -> bool {
    data_holds(seed)
        && BIG.holds(seed)
        && black_box(stack)
            .iter()
            .enumerate()
            .all(|(i, &w)| w == word(i, !seed))
}

fn isolation() -> i64 {
    let mut stack = [0u64; 1024];
    let mut seed = 1;
    write_all(&mut stack, seed);
    for round in 0..6 {
        // In odd rounds the child writes first, in even ones the parent.
        let child_first = round % 2 == 1;
        let (theirs, mine) = (seed + 1, seed + 2);
        let child = sys::fork();
        if child == 0 {
            if !child_first {
                sys::sleep_ms(50);
            }
            expect!(11, holds_all(&stack, seed), true);
            write_all(&mut stack, theirs);
            sys::sleep_ms(30);
            expect!(12, holds_all(&stack, theirs), true);
            sys::exit(0);
        }
        expect!(13, child > 0, true);
        if child_first {
            sys::sleep_ms(50);
        }
        expect!(14, holds_all(&stack, seed), true);
        write_all(&mut stack, mine);
        sys::sleep_ms(30);
        expect!(15, holds_all(&stack, mine), true);
        expect!(16, end_of(child), 0);
        expect!(17, holds_all(&stack, mine), true);
        seed = mine;
    }
    level(1, seed, &mut stack)
}

/// A child that writes and forks again, three deep. `seed` is what memory holds now.
fn level(depth: u64, seed: u64, stack: &mut [u64; 1024]) -> i64 {
    let (theirs, mine) = (100 * depth, 100 * depth + 1);
    let child = sys::fork();
    if child == 0 {
        expect!(21, holds_all(stack, seed), true);
        write_all(stack, theirs);
        if depth < 3 {
            let code = level(depth + 1, theirs, stack);
            if code != 0 {
                sys::exit(code);
            }
        }
        // What the grandchildren and the parent wrote meanwhile is not seen.
        expect!(
            22,
            holds_all(
                stack,
                if depth < 3 {
                    100 * (depth + 1) + 1
                } else {
                    theirs
                }
            ),
            true
        );
        sys::exit(0);
    }
    expect!(23, child > 0, true);
    write_all(stack, mine);
    expect!(24, end_of(child), 0);
    expect!(25, holds_all(stack, mine), true);
    0
}

/// Filled with this before the kernel writes into any of it.
const BEFORE: u64 = 0xaaaa_aaaa_aaaa_aaaa;
/// Where in `BUFFER` the file is read to, and how much: five pages touched.
const AT: u64 = 100;
const LENGTH: usize = 4 * 4096;
static BUFFER: Pages<{ 5 * PAGE }> = Pages::new();
static STAT: Pages<PAGE> = Pages::new();
static DIRECTORY: Pages<PAGE> = Pages::new();
static STATUS: Pages<PAGE> = Pages::new();
/// Not writable by intent.
static CONSTANT: [u64; 4] = [0x1234_5678; 4];

fn byte(pages: &[AtomicU64], at: usize) -> u8 {
    (pages[at / 8].load(Ordering::Relaxed) >> (8 * (at % 8))) as u8
}

/// Byte `i` of `/pattern.bin` (tools/ext2-common.sh).
fn pattern(i: usize) -> u8 {
    (i * 7 + i / 251) as u8
}

fn untouched() -> bool {
    BUFFER.all(BEFORE) && STAT.all(BEFORE) && DIRECTORY.all(BEFORE) && STATUS.all(BEFORE)
}

/// The kernel writes into each of the four: a file, its `fstat`, a directory and a status word.
fn kernel_fills() -> i64 {
    let fd = sys::open("/pattern.bin");
    expect!(31, fd >= 0, true);
    let fd = fd as u64;
    expect!(
        32,
        sys::read_raw(fd, BUFFER.address() + AT, LENGTH as u64),
        LENGTH as i64
    );
    let wrong = (0..LENGTH).find(|&i| byte(&BUFFER.0, AT as usize + i) != pattern(i));
    expect!(33, wrong, None);
    expect!(34, byte(&BUFFER.0, AT as usize - 1), 0xaa);
    expect!(35, byte(&BUFFER.0, AT as usize + LENGTH), 0xaa);
    expect!(36, sys::fstat_raw(fd, STAT.address()), 0);
    expect!(37, STAT.0[1].load(Ordering::Relaxed), 100_000);
    let root = sys::open("/");
    expect!(38, root >= 0, true);
    expect!(
        39,
        sys::getdents_raw(root as u64, DIRECTORY.address(), 4096) > 0,
        true
    );
    expect!(40, DIRECTORY.all(BEFORE), false);
    let child = sys::fork();
    if child == 0 {
        sys::exit(5);
    }
    expect!(41, sys::wait_raw(child as u64, STATUS.address(), 0), child);
    expect!(
        42,
        STATUS.0[0].load(Ordering::Relaxed),
        BEFORE & !0xffff_ffff | 5 << 8
    );
    // A page that is read-only by intent stays so, shared or private.
    expect!(
        43,
        sys::read_raw(fd, CONSTANT.as_ptr() as u64, 16),
        sys::EFAULT
    );
    expect!(
        44,
        sys::fstat_raw(fd, CONSTANT.as_ptr() as u64),
        sys::EFAULT
    );
    expect!(45, black_box(&CONSTANT), &[0x1234_5678; 4]);
    expect!(46, sys::close(fd), 0);
    expect!(47, sys::close(root as u64), 0);
    0
}

fn kernel_writes() -> i64 {
    for round in 0..2 {
        // Once the child's calls, once the parent's, meet the shared pages.
        let child_calls = round == 0;
        BUFFER.set(BEFORE);
        STAT.set(BEFORE);
        DIRECTORY.set(BEFORE);
        STATUS.set(BEFORE);
        let child = sys::fork();
        if child == 0 {
            if child_calls {
                sys::exit(kernel_fills());
            }
            sys::sleep_ms(300);
            expect!(1, untouched(), true);
            sys::exit(0);
        }
        expect!(2, child > 0, true);
        if !child_calls {
            let code = kernel_fills();
            if code != 0 {
                return code;
            }
        }
        expect!(3, end_of(child), 0);
        if child_calls {
            expect!(4, untouched(), true);
        }
    }
    0
}

const READ: usize = 100;

/// Reads the next `READ` bytes of `fd` and compares them with the file's from `from` on.
fn reads(fd: u64, from: usize) -> bool {
    let mut buf = [0u8; READ];
    sys::read(fd, &mut buf) == READ as i64
        && buf.iter().enumerate().all(|(i, &b)| b == pattern(from + i))
}

fn files() -> i64 {
    let fd = sys::open("/pattern.bin");
    let other = sys::open("/pattern.bin");
    expect!(1, fd >= 0 && other >= 0, true);
    let (fd, other) = (fd as u64, other as u64);
    expect!(2, reads(fd, 0), true);
    let child = sys::fork();
    if child == 0 {
        expect!(11, sys::lseek(fd, 0, sys::SEEK_CUR), READ as i64);
        expect!(12, reads(fd, READ), true);
        expect!(13, sys::close(fd), 0);
        expect!(14, sys::close(fd), sys::EBADF);
        // Not seen by the parent.
        expect!(15, sys::open("/hello.txt"), fd as i64);
        expect!(16, sys::open("/hello.txt") >= 0, true);
        // The rest closes as the child ends.
        sys::exit(0);
    }
    expect!(3, end_of(child), 0);
    // The offset moved with the child's read; the descriptors are all as they were.
    expect!(4, sys::lseek(fd, 0, sys::SEEK_CUR), 2 * READ as i64);
    expect!(5, reads(fd, 2 * READ), true);
    expect!(6, reads(other, 0), true);
    // And the next free number is the one after them.
    expect!(7, sys::open("/hello.txt"), other as i64 + 1);
    expect!(8, sys::close(fd), 0);
    0
}

fn exec_rounds(count: u64) -> i64 {
    for _ in 0..count {
        let child = sys::fork();
        if child == 0 {
            let error = sys::exec("/bin/code1", b"");
            println!("forker: exec returned {error}");
            sys::exit(99);
        }
        expect!(1, child > 0, true);
        expect!(2, end_of(child), 11);
    }
    0
}

static FEW: Pages<{ 4 * PAGE }> = Pages::new();

fn churn(count: u64) -> i64 {
    FEW.fill(0);
    for round in 0..count {
        let (theirs, mine) = (2 * round + 1, 2 * round + 2);
        let child = sys::fork();
        if child == 0 {
            expect!(11, FEW.holds(2 * round), true);
            FEW.fill(theirs);
            expect!(12, FEW.holds(theirs), true);
            sys::exit(0);
        }
        expect!(1, child > 0, true);
        FEW.fill(mine);
        expect!(2, end_of(child), 0);
        expect!(3, FEW.holds(mine), true);
    }
    0
}

fn framebuffer() -> i64 {
    let Ok(mut fb) = Framebuffer::map() else {
        return 1;
    };
    fb.fill_rect(0, 0, 1, 1, COLOR);
    let child = sys::fork();
    if child == 0 {
        expect!(2, sys::fb_flush(0, 0, 1, 1), sys::EBUSY);
        // The mapping was not inherited: this load kills the child.
        black_box(fb.pixel(0, 0));
        sys::exit(3);
    }
    expect!(4, end_of(child), -1);
    expect!(5, fb.pixel(0, 0), Some(COLOR));
    expect!(6, fb.flush(0, 0, 1, 1), 0);
    println!("forker: the framebuffer is still this process's");
    sys::sleep_ms(1000);
    0
}

fn oom_fork() -> i64 {
    let fd = sys::open("/pattern.bin");
    expect!(1, fd >= 0, true);
    BIG.fill(1);
    STAT.set(BEFORE);
    write_data(1);
    println!("forker: ready");
    sys::sleep_ms(500);
    expect!(2, sys::fork(), sys::ENOMEM);
    // Pages the failed fork left read-only are written again, by the kernel and by the program,
    // with no memory to copy them into.
    expect!(3, sys::fstat_raw(fd as u64, STAT.address()), 0);
    expect!(4, BIG.holds(1) && data_holds(1), true);
    BIG.fill(2);
    write_data(2);
    expect!(5, BIG.holds(2) && data_holds(2), true);
    println!("forker: intact");
    0
}

fn oom_write() -> i64 {
    let fd = sys::open("/pattern.bin");
    expect!(1, fd >= 0, true);
    BIG.fill(1);
    STAT.set(BEFORE);
    let child = sys::fork();
    if child == 0 {
        // Waits until the parent is dead, then looks.
        sys::sleep_ms(2000);
        expect!(11, BIG.holds(1) && STAT.all(BEFORE), true);
        println!("forker: the child is intact");
        sys::sleep_ms(2000);
        sys::exit(0);
    }
    expect!(2, child > 0, true);
    // The child is asleep by now.
    sys::sleep_ms(300);
    println!("ready");
    sys::sleep_ms(500);
    // The memory is gone: a copy the kernel would need is refused, one the program would need
    // ends it.
    expect!(3, sys::fstat_raw(fd as u64, STAT.address()), sys::EFAULT);
    expect!(4, STAT.all(BEFORE), true);
    println!("efault");
    BIG.0[0].store(2, Ordering::Relaxed);
    println!("forker: wrote with no memory left");
    5
}

fn storm() -> i64 {
    let mut children = 0usize;
    let refused = loop {
        let r = sys::fork();
        if r == 0 {
            sys::sleep_ms(500);
            sys::exit(7);
        }
        if r < 0 {
            break r;
        }
        children += 1;
        expect!(1, children <= MOST, true);
    };
    println!("forker: {children} children before errno {refused}");
    // The table stays full meanwhile: the kernel tries its own `spawn`.
    sys::sleep_ms(500);
    expect!(2, refused == sys::EAGAIN || refused == sys::ENOMEM, true);
    expect!(3, children >= 100, true);
    for _ in 0..children {
        expect!(4, sys::wait(sys::ANY).map(|w| w.1), Ok(7 << 8));
    }
    expect!(5, sys::wait(sys::ANY), Err(sys::ECHILD));
    // And it can fork again.
    let child = sys::fork();
    if child == 0 {
        sys::exit(7);
    }
    expect!(6, end_of(child), 7);
    0
}

static SHARED: [AtomicU64; 4 * PAGE] = [const { AtomicU64::new(0) }; 4 * PAGE];

/// One word in each of the pages.
fn hammer_set(value: u64) {
    for i in (0..SHARED.len()).step_by(PAGE) {
        SHARED[i].store(value, Ordering::Relaxed);
    }
}

fn hammer_holds(value: u64) -> bool {
    (0..SHARED.len())
        .step_by(PAGE)
        .all(|i| SHARED[i].load(Ordering::Relaxed) == value)
}

fn tlb(rounds: u64) -> i64 {
    for round in 0..rounds {
        let (stamp, mine, theirs) = (3 * round + 1, 3 * round + 2, 3 * round + 3);
        // Writable translations in the TLB at the moment of the call.
        hammer_set(stamp);
        let child = sys::fork();
        if child == 0 {
            for i in 0..50 {
                expect!(11, hammer_holds(stamp), true);
                if i % 10 == 9 {
                    sys::yield_now();
                }
            }
            for _ in 0..50 {
                hammer_set(theirs);
                expect!(12, hammer_holds(theirs), true);
            }
            sys::exit(0);
        }
        expect!(1, child > 0, true);
        for i in 0..100 {
            hammer_set(mine);
            expect!(2, hammer_holds(mine), true);
            if i % 20 == 19 {
                sys::yield_now();
            }
        }
        expect!(3, end_of(child), 0);
        expect!(4, hammer_holds(mine), true);
    }
    0
}

/// Two pages that meet at a boundary.
static CROSS: Pages<{ 2 * PAGE }> = Pages::new();
const BOUNDARY: usize = 4096;
/// What a store puts down, byte by byte.
const STORED: [u8; 16] = [
    0x10, 0x21, 0x32, 0x43, 0x54, 0x65, 0x76, 0x87, 0x98, 0xa9, 0xba, 0xcb, 0xdc, 0xed, 0xfe, 0x0f,
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Store {
    /// `STR x`: 8 bytes.
    Str,
    /// `STP x, x`: 16 bytes.
    Stp,
    /// `STR q`: 16 bytes.
    StrQ,
}

impl Store {
    fn len(self) -> usize {
        match self {
            Self::Str => 8,
            _ => 16,
        }
    }

    /// Stores the first bytes of [`STORED`] at `at`, which need not be aligned: EL0 runs with
    /// alignment checking off (SCTLR_EL1.A).
    ///
    /// # Safety
    /// `at..at + len` is memory of this program that nothing holds a reference to, or is meant
    /// to kill it.
    unsafe fn at(self, at: u64) {
        let low = u64::from_le_bytes(core::array::from_fn(|i| STORED[i]));
        let high = u64::from_le_bytes(core::array::from_fn(|i| STORED[8 + i]));
        // SAFETY (user code): the caller's; the q register is declared as changed.
        unsafe {
            match self {
                Self::Str => core::arch::asm!("str {}, [{}]", in(reg) low, in(reg) at),
                Self::Stp => {
                    core::arch::asm!("stp {}, {}, [{}]", in(reg) low, in(reg) high, in(reg) at)
                }
                Self::StrQ => core::arch::asm!(
                    "fmov d0, {}",
                    "mov v0.d[1], {}",
                    "str q0, [{}]",
                    in(reg) low,
                    in(reg) high,
                    in(reg) at,
                    out("v0") _,
                ),
            }
        }
    }
}

/// Byte `i` of the two pages when `stored` of `len` bytes starting at `from` are written.
fn expected(i: usize, from: usize, len: usize) -> u8 {
    if (from..from + len).contains(&i) {
        STORED[i - from]
    } else {
        0x5a
    }
}

/// The child's side: makes one page private or neither, stores across the boundary, looks.
fn cross_child(state: usize, store: Store, from: usize) -> i64 {
    let base = CROSS.address();
    // Far from the store: (1) only the first page private, (2) only the second.
    if state == 1 {
        CROSS.0[0].store(0x5a5a_5a5a_5a5a_5a5a, Ordering::Relaxed);
    } else if state == 2 {
        CROSS.0[2 * PAGE - 1].store(0x5a5a_5a5a_5a5a_5a5a, Ordering::Relaxed);
    }
    // SAFETY (user code): the store lies inside `CROSS`, whose words are atomics.
    unsafe { store.at(base + from as u64) };
    let wrong = (0..2 * BOUNDARY).find(|&i| byte(&CROSS.0, i) != expected(i, from, store.len()));
    expect!(51, wrong, None);
    0
}

fn cross(lse: bool) -> i64 {
    for state in 0..3 {
        for store in [Store::Str, Store::Stp, Store::StrQ] {
            // `inside` bytes of the store lie in the second page.
            for inside in 1..store.len() {
                CROSS.set(0x5a5a_5a5a_5a5a_5a5a);
                let from = BOUNDARY + inside - store.len();
                let child = sys::fork();
                if child == 0 {
                    sys::exit(cross_child(state, store, from));
                }
                expect!(1, child > 0, true);
                let code = end_of(child);
                if code != 0 {
                    println!("forker: cross state {state} {store:?} {inside} bytes inside: {code}");
                    return 3;
                }
                expect!(4, CROSS.all(0x5a5a_5a5a_5a5a_5a5a), true);
            }
        }
    }
    let code = atomics(lse);
    if code != 0 {
        return code;
    }
    // Across the top of the stack into nothing: the second page is not the kernel's to give,
    // so the writer dies and does not fault for ever.
    for store in [Store::Str, Store::Stp, Store::StrQ] {
        let child = sys::fork();
        if child == 0 {
            let here = 0u64;
            let top = (black_box(&here) as *const u64 as u64 | 0xffff) + 1;
            // SAFETY (user code): meant to kill this process.
            unsafe { store.at(top - 3) };
            sys::exit(9);
        }
        expect!(5, child > 0, true);
        expect!(6, end_of(child), -1);
    }
    0
}

/// An exclusive-access loop and, with `lse`, an atomic add, each as the first write to a shared
/// page. A store-exclusive that fails without ever faulting would loop for ever.
fn atomics(lse: bool) -> i64 {
    let word = &CROSS.0[7];
    let at = word.as_ptr() as u64;
    for atomic in 0..1 + usize::from(lse) {
        word.store(40, Ordering::Relaxed);
        let child = sys::fork();
        if child == 0 {
            if atomic == 0 {
                // SAFETY (user code): adds 2 to `word`, an atomic, with an exclusive pair.
                unsafe {
                    core::arch::asm!(
                        "2: ldxr {v}, [{at}]",
                        "add {v}, {v}, #2",
                        "stxr {failed:w}, {v}, [{at}]",
                        "cbnz {failed:w}, 2b",
                        at = in(reg) at,
                        v = out(reg) _,
                        failed = out(reg) _,
                    )
                };
            } else {
                // SAFETY (user code): adds 2 to `word` with FEAT_LSE's LDADD, which the
                // caller was told the CPU has.
                unsafe {
                    core::arch::asm!(
                        ".arch_extension lse",
                        "ldadd {add}, {old}, [{at}]",
                        at = in(reg) at,
                        add = in(reg) 2u64,
                        old = out(reg) _,
                    )
                };
            }
            expect!(61, word.load(Ordering::Relaxed), 42);
            sys::exit(0);
        }
        expect!(7, child > 0, true);
        expect!(8, end_of(child), 0);
        expect!(9, word.load(Ordering::Relaxed), 40);
    }
    0
}

/// Children that would sleep for a minute: whoever runs this kills each of them.
fn killed_children(count: u64) -> i64 {
    let fd = sys::open("/pattern.bin");
    expect!(1, fd >= 0, true);
    for _ in 0..count {
        let child = sys::fork();
        if child == 0 {
            sys::sleep_ms(60_000);
            sys::exit(3);
        }
        expect!(2, child > 0, true);
        expect!(3, end_of(child), -1);
    }
    0
}

/// The files of `heap`, and what starting each may answer. The first is a program, which exits
/// with 33 once its relocations are applied. It is the one that needs the longest run of free
/// heap (3 MiB), and what is allocated while a large file is held can cut that run.
const LARGE: [(&str, i64); 3] = [
    ("/bin/heap-relocs", 0),
    ("/bin/heap-half", sys::ENOEXEC),
    ("/bin/heap-4m", sys::ENOMEM),
];
const RELOCATED: i64 = 33;

/// Whether `error` may refuse the file `path`, which alone gives `alone`. While another does
/// the same, any of them may find no memory, and then nothing else is in order.
fn refusal(error: i64, alone: i64, strict: bool) -> bool {
    error < 0 && (error == alone || !strict && error == sys::ENOMEM)
}

/// `spawn` and `exec` of files that take much of the kernel's heap. `strict`: nobody else does,
/// so each file has one answer.
fn heap(rounds: u64, strict: bool) -> i64 {
    let (mut loaded, mut refused) = (0, 0);
    for _ in 0..if strict { 1 } else { rounds } {
        for (path, alone) in LARGE {
            let pid = sys::spawn(path, b"");
            if pid > 0 {
                expect!(1, alone, 0);
                expect!(2, end_of(pid), RELOCATED);
                loaded += 1;
            } else {
                if !refusal(pid, alone, strict) {
                    println!("forker: heap: spawn {path} gave {pid}, alone {alone}");
                    return 3;
                }
                refused += 1;
            }
            let child = sys::fork();
            if child == 0 {
                let error = sys::exec(path, b"");
                sys::exit(if refusal(error, alone, strict) { 0 } else { 1 });
            }
            if child > 0 {
                let code = end_of(child);
                expect!(4, code == 0 || alone == 0 && code == RELOCATED, true);
                expect!(5, strict && alone == 0 && code != RELOCATED, false);
                if code == RELOCATED {
                    loaded += 1;
                } else {
                    refused += 1;
                }
            } else {
                expect!(6, refusal(child, sys::ENOMEM, strict) && !strict, true);
            }
        }
    }
    println!("forker: large files loaded {loaded} times, refused {refused}");
    expect!(7, refused > 0 && (!strict || loaded == 2), true);
    0
}
