//! What `execer fb` calls `exec` on: says it runs, waits while another process takes the
//! framebuffer, then loads from the address the old program had it mapped at (`ulib::fb::BASE`),
//! which must kill it. In assembly, as the load is of an address nothing in this program owns.
//! Exits with 1 if it survives.

#![no_std]
#![no_main]

use ulib as _; // the panic handler

core::arch::global_asm!(
    r#"
.section .text._start, "ax"
.global _start
_start:
    mov     x0, #1
    adrp    x1, touch_line
    add     x1, x1, :lo12:touch_line
    mov     x2, #19
    mov     x8, #1                  // write
    svc     #0
    mov     x0, #2000
    mov     x8, #3                  // sleep_ms
    svc     #0
    movz    x9, #0x2000, lsl #16    // 0x80_2000_0000: ulib::fb::BASE
    movk    x9, #0x80, lsl #32
    ldr     w0, [x9]
    mov     x0, #1
    mov     x8, #0                  // exit
    svc     #0
1:  b       1b

.section .rodata.touch, "a"
touch_line: .ascii "touch: new program\n"
"#
);
