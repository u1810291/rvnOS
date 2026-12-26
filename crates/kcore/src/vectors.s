// EL1 exception vector table (Arm ARM D1.10.2): 16 entries of 0x80 bytes, 2 KiB aligned.
// Each entry saves x0/x1, puts its index in x0 and branches to a common path that builds a
// TrapFrame (see exception.rs; layout must match) and calls kcore_exception_entry.
// Comments in this file must not contain braces (global_asm! format string).

.equ FRAME_SIZE, 288        // x0..x30, ELR, SPSR, ESR, FAR, SP_EL0: 36 * 8

.macro VECTOR kind
    .balign 0x80
    sub     sp, sp, #FRAME_SIZE
    stp     x0, x1, [sp, #0]
    mov     x0, #\kind
    b       exception_common
.endm

// Entries taken from EL1 itself (kinds 4 to 7) first check that the stack has room for the
// frame, using no scratch register: x0 and sp are swapped by add and sub, tested, and swapped
// back. A stack pointer in the guard half (bit 15 clear) of a kernel stack slot (bit 47 set)
// would fault on the first store and loop forever, so that case goes to kcore_stack_overflow.
// The geometry is fixed by mm/kstack.rs. Entries from EL0 start on an empty stack: no check.
.macro VECTOR_EL1 kind
    .balign 0x80
    sub     sp, sp, #FRAME_SIZE
    add     sp, sp, x0              // sp = new sp + x0
    sub     x0, sp, x0              // x0 = new sp
    sub     sp, sp, x0              // sp = original x0
    tbz     x0, #47, 1f             // not in the kernel stack region
    tbnz    x0, #15, 1f             // in the stack half of its slot
    b       kcore_stack_overflow
1:  add     sp, sp, x0
    sub     x0, sp, x0              // x0 = original x0 again
    sub     sp, sp, x0              // sp = new sp again
    stp     x0, x1, [sp, #0]
    mov     x0, #\kind
    b       exception_common
.endm

.section .text.vectors, "ax"
.balign 2048
.global exception_vectors
exception_vectors:
    VECTOR 0    // current EL, SP_EL0: sync
    VECTOR 1    //                      IRQ
    VECTOR 2    //                      FIQ
    VECTOR 3    //                      SError
    VECTOR_EL1 4    // current EL, SP_ELx: sync
    VECTOR_EL1 5    //                      IRQ
    VECTOR_EL1 6    //                      FIQ
    VECTOR_EL1 7    //                      SError
    VECTOR 8    // lower EL, AArch64:   sync
    VECTOR 9    //                      IRQ
    VECTOR 10   //                      FIQ
    VECTOR 11   //                      SError
    VECTOR 12   // lower EL, AArch32:   sync
    VECTOR 13   //                      IRQ
    VECTOR 14   //                      FIQ
    VECTOR 15   //                      SError

// Entered from a vector with x0 = the stack pointer the frame would have had (inside a guard)
// and sp = the original x0. Switches to this CPU's overflow stack and reports kind 16. The
// original x0 and x1 are lost; the frame holds the overflowed stack pointer in x0.
.equ OVERFLOW_STACK_SHIFT, 15
kcore_stack_overflow:
    add     sp, sp, x0
    sub     x0, sp, x0
    sub     sp, sp, x0              // sp = the stack pointer in the guard again
    add     x1, sp, #FRAME_SIZE     // the stack pointer when the exception was taken
    mrs     x0, tpidr_el1           // logical CPU id
    lsl     x0, x0, #OVERFLOW_STACK_SHIFT
    mov     sp, x0
    adrp    x0, KCORE_OVERFLOW_STACKS
    add     x0, x0, :lo12:KCORE_OVERFLOW_STACKS
    add     x0, sp, x0
    add     x0, x0, #8, lsl #12     // top of this CPU's stack (1 << OVERFLOW_STACK_SHIFT)
    mov     sp, x0
    sub     sp, sp, #FRAME_SIZE
    stp     x1, xzr, [sp, #0]
    mov     x0, #16
    b       exception_common

exception_common:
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
    mrs     x1, elr_el1
    stp     x30, x1, [sp, #240]
    mrs     x1, spsr_el1
    mrs     x2, esr_el1
    stp     x1, x2, [sp, #256]
    mrs     x1, far_el1
    mrs     x2, sp_el0              // user stack pointer: per thread, so it must travel
    stp     x1, x2, [sp, #272]      // with the frame when a user thread is preempted

    mov     x1, sp
    bl      kcore_exception_entry

    ldp     x30, x1, [sp, #240]     // handlers may change ELR (e.g. skip a BRK) or SPSR
    msr     elr_el1, x1
    ldr     x1, [sp, #256]
    msr     spsr_el1, x1
    ldr     x1, [sp, #280]
    msr     sp_el0, x1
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
    ldp     x0, x1, [sp, #0]
    add     sp, sp, #FRAME_SIZE
    eret
