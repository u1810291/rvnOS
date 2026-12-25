// Kernel entry: Linux arm64 Image header, then the primary CPU's path to Rust.
//
// Boot protocol (what QEMU `-kernel` and Pixel ABL both implement): Linux
// Documentation/arch/arm64/booting.rst. The loader places the Image at a 2 MiB-aligned
// base + text_offset and jumps to offset 0 with the MMU off, D-cache off, x0 = physical
// address of the DTB, x1..x3 = 0, at EL2 or Non-secure EL1, CNTFRQ_EL0 programmed.
// Which EL Pixel ABL uses is unknown (Track 2 §12); both are handled.
//
// Nothing here may use absolute addresses: the image is linked at 0 and runs wherever it
// was loaded. adr/adrp are PC-relative. Absolute pointers in data are fixed up below.
//
// Comments in this file must not contain braces (global_asm! format string).

.section .text.head, "ax"
.global _start
_start:
    b       primary_entry           // code0
    .long   0                       // code1
    .quad   0                       // text_offset
    .quad   __image_size            // image_size: memory footprint incl. BSS and boot stack
    .quad   0xa                     // flags: LE, 4 KiB pages, any 2 MiB-aligned base
    .quad   0                       // res2
    .quad   0                       // res3
    .quad   0                       // res4
    .ascii  "ARM\x64"               // magic
    .long   0                       // res5

primary_entry:
    isb
    mrs     x21, cntvct_el0         // T0: counter at the first instruction we own
    mov     x19, x0                 // DTB physical address
    msr     daifset, #0xf
    mrs     x20, CurrentEL
    ubfx    x20, x20, #2, #2        // entry exception level
    cmp     x20, #2
    b.eq    el2_to_el1
    cmp     x20, #1
    b.eq    el1_entry
    b       park                    // EL3 / EL0: not a valid boot-protocol entry

// Configure EL2 so it gets out of the way, then drop to EL1 at `target`. The kernel does not
// use EL2 yet (no hypervisor, no pKVM). Shared by the boot CPU and secondaries.
.macro EL2_TO_EL1 target
    mov     x0, #(1 << 31)          // HCR_EL2: RW (EL1 is AArch64); E2H=0, no traps, no stage 2
    msr     hcr_el2, x0
    isb
    mrs     x0, cnthctl_el2
    orr     x0, x0, #3              // EL1PCTEN | EL1PCEN: EL1 may use physical counter/timer
    msr     cnthctl_el2, x0
    msr     cntvoff_el2, xzr        // virtual counter == physical counter, on every CPU
    mov     x0, #0x33ff             // CPTR_EL2: RES1 bits only, no FP/SIMD/trace traps
    msr     cptr_el2, x0
    msr     hstr_el2, xzr
    mrs     x0, id_aa64pfr0_el1
    ubfx    x0, x0, #24, #4         // GIC system register interface implemented?
    cbz     x0, 1f
    mrs     x0, S3_4_C12_C9_5       // ICC_SRE_EL2
    orr     x0, x0, #1              // SRE
    orr     x0, x0, #8              // Enable: EL1 may set ICC_SRE_EL1.SRE
    msr     S3_4_C12_C9_5, x0
    isb
1:
    mov     x0, #0x3c5              // SPSR_EL2: EL1h, DAIF masked
    msr     spsr_el2, x0
    adr     x0, \target
    msr     elr_el2, x0
    eret
.endm

el2_to_el1:
    EL2_TO_EL1 el1_entry

el1_entry:
    // SCTLR_EL1 = RES1 (0x30d00800) | I (instruction cache on: the only cache usable with the
    // MMU off, a free boot-time win) | SA (stack alignment checking). MMU, D-cache and
    // alignment checks stay off.
    movz    x0, #0x1808
    movk    x0, #0x30d0, lsl #16
    msr     sctlr_el1, x0
    isb
    mov     x0, #(3 << 20)          // CPACR_EL1.FPEN = 0b11: FP/SIMD not trapped at EL0 or EL1
    msr     cpacr_el1, x0           // (the kernel is soft-float; only EL0 code uses the registers)
    isb

    adrp    x0, __boot_stack_top
    add     x0, x0, :lo12:__boot_stack_top
    mov     sp, x0
    msr     tpidr_el1, xzr          // logical CPU id 0 (kcore::cpu::id)

    adrp    x0, __bss_start
    add     x0, x0, :lo12:__bss_start
    adrp    x1, __bss_end
    add     x1, x1, :lo12:__bss_end
2:  cmp     x0, x1
    b.hs    3f
    stp     xzr, xzr, [x0], #16
    b       2b

    // Self-relocate: apply R_AARCH64_RELATIVE entries (*(base + offset) = base + addend).
3:  adrp    x22, __image_start
    add     x22, x22, :lo12:__image_start   // load base (link address is 0)
    adrp    x0, __rela_start
    add     x0, x0, :lo12:__rela_start
    adrp    x1, __rela_end
    add     x1, x1, :lo12:__rela_end
4:  cmp     x0, x1
    b.hs    5f
    ldp     x2, x3, [x0], #16       // r_offset, r_info
    ldr     x4, [x0], #8            // r_addend
    cmp     x3, #1027               // R_AARCH64_RELATIVE, symbol index 0
    b.ne    park                    // anything else: the link is wrong; stop rather than run
    add     x4, x4, x22
    str     x4, [x22, x2]
    b       4b

5:  adrp    x0, exception_vectors
    add     x0, x0, :lo12:exception_vectors
    msr     vbar_el1, x0
    isb

    mov     x0, x19                 // dtb_phys
    mov     x1, x20                 // entry_el
    mov     x2, x21                 // t0
    mov     x3, x22                 // load_base
    bl      kcore_boot_main

// Secondary CPUs: PSCI CPU_ON enters here with the MMU off, at EL2 or EL1, x0 = physical
// address of a SecondaryBoot record (smp.rs; layout must match the offsets below). The
// record was cleaned to the point of coherency, so it is readable with caches off.
.global kcore_secondary_entry
kcore_secondary_entry:
    msr     daifset, #0xf
    mov     x19, x0
    mrs     x20, CurrentEL
    ubfx    x20, x20, #2, #2
    cmp     x20, #2
    b.eq    secondary_el2
    cmp     x20, #1
    b.eq    secondary_el1
    b       park

secondary_el2:
    EL2_TO_EL1 secondary_el1

secondary_el1:
    ldr     x0, [x19, #24]          // mair
    msr     mair_el1, x0
    ldr     x0, [x19, #16]          // tcr
    msr     tcr_el1, x0
    ldr     x0, [x19, #8]           // ttbr0: the boot CPU's identity map
    msr     ttbr0_el1, x0
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    ldr     x0, [x19, #32]          // sctlr: MMU, caches, WXN as on the boot CPU
    msr     sctlr_el1, x0
    isb
    mov     x0, #(3 << 20)          // CPACR_EL1.FPEN = 0b11: FP/SIMD not trapped at EL0 or EL1
    msr     cpacr_el1, x0           // (the kernel is soft-float; only EL0 code uses the registers)
    isb
    adrp    x0, exception_vectors
    add     x0, x0, :lo12:exception_vectors
    msr     vbar_el1, x0
    isb
    ldr     x0, [x19, #0]           // stack_top
    mov     sp, x0
    ldr     x0, [x19, #40]          // cpu_id
    msr     tpidr_el1, x0
    mov     x0, x19
    bl      kcore_secondary_main

.global park
park:
    wfe
    b       park
