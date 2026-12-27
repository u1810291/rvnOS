//! Fills everything a new program must not see (general and FP/SIMD registers, FPSR, FPCR,
//! TPIDR_EL0, 64 KiB of bss, a word of data and 32 KiB of stack) and calls `exec` on
//! `/bin/fresh`, which checks it all (kernel/src/fstest/exec.rs, row `exec-state`). Written in
//! assembly so that nothing runs between the filling and the system call. Exits with 1 if `exec`
//! returns.

#![no_std]
#![no_main]

use ulib as _; // the panic handler

core::arch::global_asm!(
    r#"
.section .text._start, "ax"
.global _start
_start:
    mov     x9, #0x0f0f0f0f0f0f0f0f
    // The stack below sp.
    sub     x10, sp, #32768
    mov     x11, sp
1:  str     x9, [x10], #8
    cmp     x10, x11
    b.lo    1b
    // bss and a word of data.
    adrp    x10, dirty_bss
    add     x10, x10, :lo12:dirty_bss
    add     x11, x10, #16, lsl #12
2:  str     x9, [x10], #8
    cmp     x10, x11
    b.lo    2b
    adrp    x10, dirty_data
    str     x9, [x10, :lo12:dirty_data]
    msr     tpidr_el0, x9
    mov     x10, #0x00c00000        // FPCR.RMode: toward zero
    msr     fpcr, x10
    mov     x10, #0x1f              // FPSR: cumulative exception flags
    msr     fpsr, x10
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    movi    v\n\().16b, #0x5a
.endr
    cmp     x9, x9                  // sets Z and C
.irp n,4,5,6,7,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30
    mov     x\n, x9
.endr
    adrp    x0, dirty_path
    add     x0, x0, :lo12:dirty_path
    mov     x1, #10
    adrp    x2, dirty_args
    add     x2, x2, :lo12:dirty_args
    mov     x3, #6
    mov     x8, #19                 // exec
    svc     #0
    mov     x0, #1
    mov     x8, #0                  // exit
    svc     #0
3:  b       3b

.section .rodata.dirty, "a"
dirty_path: .ascii "/bin/fresh"
dirty_args: .asciz "fresh"

.section .data.dirty, "aw"
.balign 8
dirty_data: .quad 1

.section .bss.dirty, "aw", %nobits
.balign 16
dirty_bss: .zero 65536
"#
);
