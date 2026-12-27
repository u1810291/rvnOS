//! Checks what a program finds at its start, after `dirty` has filled everything and called
//! `exec` on it. The entry, in assembly, records every register before any compiled code runs,
//! and ORs together the 32 KiB of stack below what it records into. Exit code 0, or the number
//! of the first failing check.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU64, Ordering};

use ulib::{println, sys};

/// What the entry records (keep in sync with its offsets).
#[repr(C)]
struct Registers {
    x: [u64; 31],
    sp: u64,
    fpsr: u64,
    fpcr: u64,
    tpidr: u64,
    /// OR of the stack below this record.
    below: u64,
    nzcv: u64,
    unused: u64,
    q: [u128; 32],
}

const _: () = assert!(core::mem::size_of::<Registers>() == 816);

core::arch::global_asm!(
    r#"
.section .text._start, "ax"
.global _start
_start:
    sub     sp, sp, #816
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
    add     x9, sp, #816
    str     x9, [sp, #248]
    mrs     x9, fpsr
    mrs     x10, fpcr
    stp     x9, x10, [sp, #256]
    mrs     x9, tpidr_el0
    str     x9, [sp, #272]
    mrs     x9, nzcv
    str     x9, [sp, #288]
    str     xzr, [sp, #296]
    add     x9, sp, #304
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    str     q\n, [x9, #(16*\n)]
.endr
    mov     x9, sp
    sub     x10, sp, #32768
    mov     x11, #0
1:  ldr     x12, [x10], #8
    orr     x11, x11, x12
    cmp     x10, x9
    b.lo    1b
    str     x11, [sp, #280]
    mov     x2, sp                  // x0 and x1 are still argc and argv
    bl      fresh_main
"#
);

static BSS: [AtomicU64; 8192] = [const { AtomicU64::new(0) }; 8192];
static DATA: AtomicU64 = AtomicU64::new(0x1234);

fn check(argc: u64, argv: u64, at: &Registers) -> i64 {
    // The initial stack pointer: argv is at it.
    let sp = at.sp;
    let checks = [
        (10, argc == 1 && at.x[0] == 1),
        (11, at.x[1] == argv && sp == argv && sp.is_multiple_of(16)),
        (12, at.x[2..].iter().all(|&x| x == 0)),
        (13, at.q.iter().all(|&q| q == 0)),
        (14, at.fpsr == 0),
        (15, at.fpcr == 0),
        (16, at.tpidr == 0),
        (17, at.nzcv == 0),
        (18, at.below == 0),
        (
            19,
            core::hint::black_box(&BSS)
                .iter()
                .all(|w| w.load(Ordering::Relaxed) == 0),
        ),
        (
            20,
            core::hint::black_box(&DATA).load(Ordering::Relaxed) == 0x1234,
        ),
    ];
    for (code, ok) in checks {
        if !ok {
            println!("fresh: check {code} failed");
            return code;
        }
    }
    0
}

#[unsafe(no_mangle)]
extern "C" fn fresh_main(argc: u64, argv: u64, registers: &Registers) -> ! {
    sys::exit(check(argc, argv, registers))
}
