//! What the two programs for signals share (signaler and stormer): ends of children, numbers through
//! pipes, and the functions that hold values in all registers or make calls with any stack pointer.

#![allow(dead_code)] // neither program uses all of it

use core::sync::atomic::AtomicU64;

use ulib::sys;

/// Returns `$code` from the calling function, with a message, if the two differ.
macro_rules! expect {
    ($code:expr, $got:expr, $want:expr) => {{
        let (got, want) = ($got, $want);
        if got != want {
            eprintln!(
                "{}: check {} failed: got {got:?}, want {want:?}",
                env!("CARGO_BIN_NAME"),
                $code
            );
            return $code;
        }
    }};
}

/// The code of the child `pid`, or 1000 and the signal that ended it; -1 for another result.
pub fn end_of(pid: i64) -> i64 {
    match sys::wait(pid) {
        Ok((got, status)) if got as i64 == pid => {
            sys::exited(status).map_or(1000 + sys::ended_by(status) as i64, i64::from)
        }
        _ => -1,
    }
}

/// Runs `f` in a child and gives its end, as [`end_of`].
pub fn in_child(f: impl FnOnce() -> i64) -> i64 {
    match sys::fork() {
        0 => sys::exit(f()),
        child if child < 0 => child,
        child => end_of(child),
    }
}

/// Gives up user 0: the process is of `user` and the group of the same number from here on.
pub fn become_user(user: u32) -> i64 {
    let mut ids = [0; 20];
    ids[0] = user;
    ids[1] = user;
    sys::set_ids(&ids)
}

/// Runs `parts` until one fails, and gives its number.
pub fn all_of(parts: &[fn() -> i64]) -> i64 {
    let results = parts.iter().map(|part| part());
    results.into_iter().find(|&code| code != 0).unwrap_or(0)
}

/// Reads one number from the pipe `fd`; 0 at its end.
pub fn number_from(fd: u32) -> u64 {
    let mut bytes = [0; 8];
    match sys::read(fd.into(), &mut bytes) {
        8 => u64::from_le_bytes(bytes),
        _ => 0,
    }
}

pub fn number_to(fd: u32, number: u64) {
    sys::write_to(fd.into(), &number.to_le_bytes());
}

pub fn ms_since(from: u64) -> u64 {
    (sys::clock_ticks() - from) * 1000 / sys::clock_frequency().max(1)
}

/// Where [`signals_stackless`] was given its last frame.
pub static SEEN: AtomicU64 = AtomicU64::new(0);

pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 16) % n
    }
}

// Registers as `signaler_hold` reads and writes them: x0 to x30, NZCV, FPSR, FPCR, the first
// argument of the call, a word not used, q0 to q31.
pub const NZCV: usize = 31;
pub const FPSR: usize = 32;
pub const FPCR: usize = 33;
pub const ARGUMENT: usize = 34;
pub const WORDS: usize = 100;

// signaler_hold(want, got): sets every register EL0 has, except SP and TPIDR_EL0, to its value in
// `want`, counts x0 down to 0, which changes no other register and no flag, makes the system call x8
// with the argument from `want` in x0, and stores what all registers hold then in `got`. The stack
// pointer stays below all that is kept, as the frames of signals come below it.
//
// signaler_trash: what handlers return to. Overwrites every register and returns from the signal.
//
// signals_call_at(sp, number, a0, a1): a system call with the stack pointer `sp`, which may be any:
// nothing is loaded or stored with it. signals_wait_at(sp, word): sleeps at the futex `word` as long
// as it holds 0, again and again, with the stack pointer `sp` all the time. signals_stackless: a
// handler that needs no stack; it stores its second argument, the address of the frame, in SEEN.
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

.global signals_call_at
signals_call_at:
    stp     x19, x30, [sp, #-16]!
    mov     x19, sp
    mov     sp, x0
    mov     x8, x1
    mov     x0, x2
    mov     x1, x3
    svc     #0
    mov     sp, x19
    ldp     x19, x30, [sp], #16
    ret

.global signals_wait_at
signals_wait_at:
    mov     sp, x0
    mov     x19, x1
1:  mov     x0, x19
    mov     x1, #0
    mov     x2, #-1                 // for ever
    mov     x8, #26                 // futex_wait
    svc     #0
    b       1b

.global signals_stackless
signals_stackless:
    adrp    x9, {seen}
    str     x1, [x9, :lo12:{seen}]
    ret
"#,
    seen = sym SEEN,
);

unsafe extern "C" {
    /// Keeps what the calling convention says it keeps.
    pub safe fn signaler_hold(want: &[u64; WORDS], got: &mut [u64; WORDS]);
    /// Only its address is used.
    pub fn signaler_trash();
    /// Keeps what the calling convention says it keeps.
    pub safe fn signals_call_at(sp: u64, number: u64, a0: u64, a1: u64) -> i64;
    pub safe fn signals_wait_at(sp: u64, word: u64) -> !;
    /// Only its address is used.
    pub fn signals_stackless();
}

/// Random values for [`signaler_hold`], of which a program may set all.
pub fn any_registers(r: &mut Random) -> [u64; WORDS] {
    let mut want: [u64; WORDS] = core::array::from_fn(|_| r.next());
    want[NZCV] &= 0xf << 28;
    want[FPSR] &= 0x0800_009f; // QC and the cumulative exceptions
    want[FPCR] &= 0x03c0_0000; // DN, FZ and RMode
    want
}
