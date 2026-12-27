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
    msr     tpidrro_el0, xzr        // EL0 can read it and its reset value is unknown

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
    add     x22, x22, :lo12:__image_start   // load base (physical; the link address is 0)
    movz    x23, #0xffff, lsl #48           // PHYS_OFFSET (mm.rs): the kernel runs at load base + this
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
    add     x4, x4, x23             // pointers hold high-half virtual addresses
    str     x4, [x22, x2]           // (stored through the physical address: the MMU is off)
    b       4b

    // Early page tables (in BSS, see early_pt at the end of this file), just enough to run
    // Rust at the high-half addresses the relocations now point to: one level-1 table of 1 GiB
    // blocks shared by TTBR0 (identity, only to survive the instruction that turns the MMU on)
    // and TTBR1 (VA = PA + PHYS_OFFSET). Mapped: GiB 0 as device (the UART is there on QEMU
    // virt and, per Track 1, on GS101), the GiB holding the image, and the GiB holding the
    // DTB, as normal memory. SCTLR_EL1.C stays 0, so data accesses are still uncached until
    // mm::enable builds the real tables. mm::enable replaces TTBR1; the image's GiB stays
    // identity-mapped through early_pt for secondary CPUs only.
5:  lsr     x2, x22, #39
    cbnz    x2, park                // image above 512 GiB: not supported by the early tables
    adrp    x24, early_pt
    add     x24, x24, :lo12:early_pt
    add     x0, x24, #8192          // level-1 table
    orr     x1, x0, #3              // table descriptor
    str     x1, [x24, #0]           // TTBR0 level 0, entry 0
    str     x1, [x24, #4096]        // TTBR1 level 0, entry 0 (PA bits 47:39 = 0)
    movz    x5, #0x405              // block: AF, device-nGnRE (MAIR index 1), EL1 RW
    movk    x5, #0x60, lsl #48      //        PXN | UXN
    mov     x6, #0x701              // block: AF, inner shareable, normal (MAIR index 0), EL1 RW
    str     x5, [x0, #0]            // GiB 0: device
    lsr     x2, x22, #30
    orr     x3, x6, x2, lsl #30
    str     x3, [x0, x2, lsl #3]    // the image's GiB
    cbz     x19, 8f
    lsr     x2, x19, #30
    orr     x3, x6, x2, lsl #30
    str     x3, [x0, x2, lsl #3]    // the DTB's GiB
8:  mrs     x1, id_aa64mmfr0_el1
    and     x1, x1, #0xf
    mov     x2, #5
    cmp     x1, x2
    csel    x1, x1, x2, lo          // IPS = PARange, capped at 48 bits (no 52-bit descriptors)
    mov     x2, #0x3510             // TCR_EL1: T0SZ 16, WBWA inner shareable walks, 4 KiB
    movk    x2, #0xb510, lsl #16    //          T1SZ 16 likewise, TG1 = 4 KiB
    orr     x2, x2, x1, lsl #32
    mov     x3, #0x04ff             // MAIR_EL1: index 0 normal write-back, index 1 device-nGnRE
    msr     mair_el1, x3
    msr     tcr_el1, x2
    msr     ttbr0_el1, x24
    add     x0, x24, #4096
    msr     ttbr1_el1, x0
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    mrs     x0, sctlr_el1
    orr     x0, x0, #1              // M
    msr     sctlr_el1, x0
    isb
    adr     x0, 6f
    add     x0, x0, x23
    br      x0                      // continue at the high-half alias of the next instruction

6:  adrp    x0, __boot_stack_top    // PC-relative from a high-half PC: high-half addresses now
    add     x0, x0, :lo12:__boot_stack_top
    mov     sp, x0
    adrp    x1, early_pt
    add     x1, x1, :lo12:early_pt
    sub     x1, x1, x23
    add     x1, x1, #12288          // all-zero level 0: nothing below 2^48 is mapped
    msr     ttbr0_el1, x1
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    adrp    x0, exception_vectors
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
    mov     x0, #(3 << 20)          // CPACR_EL1.FPEN = 0b11: FP/SIMD not trapped at EL0 or EL1
    msr     cpacr_el1, x0
    isb
    ldr     x0, [x19, #24]          // mair
    msr     mair_el1, x0
    ldr     x0, [x19, #16]          // tcr
    msr     tcr_el1, x0
    adrp    x0, early_pt
    add     x0, x0, :lo12:early_pt
    msr     ttbr0_el1, x0           // identity map of the image's GiB, only to reach the high half
    ldr     x0, [x19, #8]           // ttbr1: the kernel's linear map
    msr     ttbr1_el1, x0
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    ldr     x0, [x19, #32]          // sctlr: MMU, caches as on the boot CPU
    bic     x0, x0, #(1 << 19)      // but not WXN yet: the identity map is writable and executable
    msr     sctlr_el1, x0
    isb
    movz    x23, #0xffff, lsl #48   // PHYS_OFFSET
    adr     x0, 7f
    add     x0, x0, x23
    br      x0

7:  adrp    x1, early_pt
    add     x1, x1, :lo12:early_pt
    sub     x1, x1, x23
    add     x1, x1, #12288          // empty level 0
    msr     ttbr0_el1, x1
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    mrs     x0, sctlr_el1
    orr     x0, x0, #(1 << 19)      // WXN
    msr     sctlr_el1, x0
    isb
    add     x19, x19, x23           // the boot record, through the linear map
    adrp    x0, exception_vectors
    add     x0, x0, :lo12:exception_vectors
    msr     vbar_el1, x0
    isb
    ldr     x0, [x19, #0]           // stack_top
    mov     sp, x0
    ldr     x0, [x19, #40]          // cpu_id
    msr     tpidr_el1, x0
    msr     tpidrro_el0, xzr        // EL0 can read it and its reset value is unknown
    mov     x0, x19
    bl      kcore_secondary_main

.global park
park:
    wfe
    b       park

// Early translation tables (see primary path): TTBR0 level 0, TTBR1 level 0, the shared
// level 1, and an all-zero level 0 that TTBR0 points to once the identity map is no longer
// needed (kernel threads run on it; user address spaces replace it).
.pushsection .bss.early_pt, "aw", @nobits
.balign 4096
.global kcore_early_pt
kcore_early_pt:
early_pt:
    .skip 16384
.popsection
