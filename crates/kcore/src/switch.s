// Kernel thread context switch. Comments must not contain braces (global_asm! format string).
//
// kcore_context_switch(prev: *mut Context, next: *const Context)
// Saves the AAPCS64 callee-saved registers x19-x30 and SP of the running thread into
// *prev and loads them from *next. Everything else is caller-saved and already on the
// stack of whoever called this. No FP/SIMD state: the kernel is built soft-float.
// Context layout (thread.rs): x19..x30 at 0..88, sp at 96.

.section .text, "ax"
.global kcore_context_switch
kcore_context_switch:
    stp     x19, x20, [x0, #0]
    stp     x21, x22, [x0, #16]
    stp     x23, x24, [x0, #32]
    stp     x25, x26, [x0, #48]
    stp     x27, x28, [x0, #64]
    stp     x29, x30, [x0, #80]
    mov     x9, sp
    str     x9, [x0, #96]
    ldp     x19, x20, [x1, #0]
    ldp     x21, x22, [x1, #16]
    ldp     x23, x24, [x1, #32]
    ldp     x25, x26, [x1, #48]
    ldp     x27, x28, [x1, #64]
    ldp     x29, x30, [x1, #80]
    ldr     x9, [x1, #96]
    mov     sp, x9
    ret

// First instruction of every new thread (its saved x30). x19 = entry, x20 = argument.
.global kcore_thread_trampoline
kcore_thread_trampoline:
    mov     x0, x19
    mov     x1, x20
    bl      kcore_thread_start
    b       park
