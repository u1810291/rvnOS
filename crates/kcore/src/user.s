// EL0 entry and fault-safe user memory copies. Comments must not contain braces.

.section .text, "ax"

// kcore_enter_user(entry, user_sp, arg0, arg1, spsr): never returns. Clears every general
// register so no kernel value reaches EL0. spsr is exception.rs SPSR_EL0T.
.global kcore_enter_user
kcore_enter_user:
    msr     daifset, #0xf
    msr     elr_el1, x0
    msr     sp_el0, x1
    msr     spsr_el1, x4
    mov     x0, x2
    mov     x1, x3
    mov     x2, xzr
    mov     x3, xzr
    mov     x4, xzr
    mov     x5, xzr
    mov     x6, xzr
    mov     x7, xzr
    mov     x8, xzr
    mov     x9, xzr
    mov     x10, xzr
    mov     x11, xzr
    mov     x12, xzr
    mov     x13, xzr
    mov     x14, xzr
    mov     x15, xzr
    mov     x16, xzr
    mov     x17, xzr
    mov     x18, xzr
    mov     x19, xzr
    mov     x20, xzr
    mov     x21, xzr
    mov     x22, xzr
    mov     x23, xzr
    mov     x24, xzr
    mov     x25, xzr
    mov     x26, xzr
    mov     x27, xzr
    mov     x28, xzr
    mov     x29, xzr
    mov     x30, xzr
    eret

// kcore_resume_user(frame, spsr): never returns. Loads every register of a TrapFrame
// (exception.rs: x0..x30 at 0, ELR at 248, SP_EL0 at 280) and returns to EL0. spsr is passed
// apart, already restricted to EL0t. The frame may be on this stack: IRQs stay masked, and
// nothing is stored.
.global kcore_resume_user
kcore_resume_user:
    msr     daifset, #0xf
    msr     spsr_el1, x1
    ldr     x1, [x0, #248]
    msr     elr_el1, x1
    ldr     x1, [x0, #280]
    msr     sp_el0, x1
    ldp     x2, x3, [x0, #16]
    ldp     x4, x5, [x0, #32]
    ldp     x6, x7, [x0, #48]
    ldp     x8, x9, [x0, #64]
    ldp     x10, x11, [x0, #80]
    ldp     x12, x13, [x0, #96]
    ldp     x14, x15, [x0, #112]
    ldp     x16, x17, [x0, #128]
    ldp     x18, x19, [x0, #144]
    ldp     x20, x21, [x0, #160]
    ldp     x22, x23, [x0, #176]
    ldp     x24, x25, [x0, #192]
    ldp     x26, x27, [x0, #208]
    ldp     x28, x29, [x0, #224]
    ldr     x30, [x0, #240]
    ldp     x0, x1, [x0, #0]
    eret

// Copies use LDTR/STTR and LDTRB/STTRB: the access is checked with EL0 permissions, so a "user"
// pointer into kernel memory faults exactly as it would from EL0. A data abort anywhere between
// kcore_copy_from_user and kcore_user_copy_fixup resumes at the fixup, which returns the
// number of bytes not copied (x2).
//
// From 8 bytes on they go 8 at a time, once single bytes have brought the user address to a
// multiple of 8. An aligned word lies in one page, so a fault means that none of it was accessed:
// x2, which changes only after the user access, stays exact, and trying again is safe. The kernel
// address may be unaligned: kernel memory is Normal and SCTLR_EL1.A is 0 (entry.s).

// kcore_copy_from_user(kernel_dst, user_src, len) -> bytes not copied
.global kcore_copy_from_user
kcore_copy_from_user:
    cmp     x2, #8
    b.lo    4f
1:  tst     x1, #7
    b.eq    2f
    ldtrb   w3, [x1]
    strb    w3, [x0], #1
    add     x1, x1, #1
    sub     x2, x2, #1
    b       1b
2:  cmp     x2, #8
    b.lo    4f
3:  ldtr    x3, [x1]
    str     x3, [x0], #8
    add     x1, x1, #8
    sub     x2, x2, #8
    cmp     x2, #8
    b.hs    3b
4:  cbz     x2, 6f
5:  ldtrb   w3, [x1]
    strb    w3, [x0], #1
    add     x1, x1, #1
    subs    x2, x2, #1
    b.ne    5b
6:  mov     x0, #0
    ret

// kcore_copy_to_user(user_dst, kernel_src, len) -> bytes not copied
.global kcore_copy_to_user
kcore_copy_to_user:
    cmp     x2, #8
    b.lo    4f
1:  tst     x0, #7
    b.eq    2f
    ldrb    w3, [x1], #1
    sttrb   w3, [x0]
    add     x0, x0, #1
    sub     x2, x2, #1
    b       1b
2:  cmp     x2, #8
    b.lo    4f
3:  ldr     x3, [x1], #8
    sttr    x3, [x0]
    add     x0, x0, #8
    sub     x2, x2, #8
    cmp     x2, #8
    b.hs    3b
4:  cbz     x2, 6f
5:  ldrb    w3, [x1], #1
    sttrb   w3, [x0]
    add     x0, x0, #1
    subs    x2, x2, #1
    b.ne    5b
6:  mov     x0, #0
    ret

// kcore_load_user_u32(kernel_dst, user_src) -> 0, or 1 if the load faulted. One LDTR of a W
// register; x2 is what the fix-up returns.
.global kcore_load_user_u32
kcore_load_user_u32:
    mov     x2, #1
    ldtr    w3, [x1]
    str     w3, [x0]
    mov     x0, #0
    ret

// kcore_store_user_u32(user_dst, value) -> 0, or 1 if the store faulted. One STTR.
.global kcore_store_user_u32
kcore_store_user_u32:
    mov     x2, #1
    sttr    w1, [x0]
    mov     x0, #0
    ret

// kcore_probe_read(addr) -> 0 if a privileged 32-bit load from addr succeeded, 1 if it
// faulted. Test hook for PAN: lies between the copy routines and the fix-up, so a fault
// resumes at the fix-up like a failed copy.
.global kcore_probe_read
kcore_probe_read:
    mov     x2, #1
    ldr     w3, [x0]
    mov     x0, #0
    ret

.global kcore_user_copy_fixup
kcore_user_copy_fixup:
    mov     x0, x2
    ret
