// EL0 entry and fault-safe user memory copies. Comments must not contain braces.

.section .text, "ax"

// kcore_enter_user(entry, user_sp, arg0, arg1): never returns. Clears every general register
// so no kernel value reaches EL0. SPSR 0 = EL0t, AArch64, interrupts unmasked.
.global kcore_enter_user
kcore_enter_user:
    msr     daifset, #0xf
    msr     elr_el1, x0
    msr     sp_el0, x1
    msr     spsr_el1, xzr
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

// Copies use LDTRB/STTRB: the access is checked with EL0 permissions, so a "user" pointer
// into kernel memory faults exactly as it would from EL0. A data abort anywhere between
// kcore_copy_from_user and kcore_user_copy_fixup resumes at the fixup, which returns the
// number of bytes not copied (x2).

// kcore_copy_from_user(kernel_dst, user_src, len) -> bytes not copied
.global kcore_copy_from_user
kcore_copy_from_user:
    cbz     x2, 2f
1:  ldtrb   w3, [x1]
    strb    w3, [x0], #1
    add     x1, x1, #1
    subs    x2, x2, #1
    b.ne    1b
2:  mov     x0, #0
    ret

// kcore_copy_to_user(user_dst, kernel_src, len) -> bytes not copied
.global kcore_copy_to_user
kcore_copy_to_user:
    cbz     x2, 4f
3:  ldrb    w3, [x1], #1
    sttrb   w3, [x0]
    add     x0, x0, #1
    subs    x2, x2, #1
    b.ne    3b
4:  mov     x0, #0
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
