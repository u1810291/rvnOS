//! CPU identification and control.

use core::arch::asm;

pub fn current_el() -> u8 {
    ((read_sysreg!("CurrentEL") >> 2) & 3) as u8
}

/// Logical CPU number (0 = boot CPU), kept in TPIDR_EL1 by the entry code.
pub fn id() -> usize {
    read_sysreg!("tpidr_el1") as usize
}

/// Whether the atomic instructions of FEAT_LSE are there: ID_AA64ISAR0_EL1.Atomic, bits
/// 23:20, is 0b0010 (Arm ARM, ID_AA64ISAR0_EL1). EL0 cannot read the register here.
pub fn has_lse() -> bool {
    (read_sysreg!("id_aa64isar0_el1") >> 20) & 0xf >= 2
}

pub fn midr() -> u64 {
    read_sysreg!("midr_el1")
}

pub fn mpidr() -> u64 {
    read_sysreg!("mpidr_el1")
}

/// Affinity packed as `Aff3:Aff2:Aff1:Aff0` (the GICR_TYPER format).
pub fn affinity() -> u32 {
    let m = mpidr();
    ((((m >> 32) & 0xff) << 24) | (m & 0x00ff_ffff)) as u32
}

/// Core name from MIDR_EL1 (implementer 0x41 = Arm; part numbers per each core's TRM).
pub fn core_name(midr: u64) -> &'static str {
    let implementer = (midr >> 24) & 0xff;
    let part = (midr >> 4) & 0xfff;
    match (implementer, part) {
        (0x41, 0xd03) => "Cortex-A53",
        (0x41, 0xd05) => "Cortex-A55",
        (0x41, 0xd07) => "Cortex-A57",
        (0x41, 0xd08) => "Cortex-A72",
        (0x41, 0xd0b) => "Cortex-A76",
        (0x41, 0xd44) => "Cortex-X1",
        _ => "unknown core",
    }
}

/// Sleeps until an interrupt (or other wake-up event) arrives.
pub fn wait_for_interrupt() {
    // SAFETY: WFI only pauses the CPU; acts as a compiler barrier (no `nomem`).
    unsafe { asm!("wfi", options(nostack, preserves_flags)) };
}

/// Masks interrupts and parks the CPU forever.
pub fn halt() -> ! {
    crate::irq::disable();
    loop {
        // SAFETY: WFE only pauses the CPU.
        unsafe { asm!("wfe", options(nostack, preserves_flags)) };
    }
}

/// Immediate of the breakpoint raised by [`selftest_breakpoint`].
pub const SELFTEST_BRK_IMM: u16 = 0x4b31;

/// Executes `brk #SELFTEST_BRK_IMM`. Without a synchronous-exception hook that skips it, the
/// kernel panics; the self-test uses it to prove exception entry and return work.
pub fn selftest_breakpoint() {
    // SAFETY: raises a synchronous exception handled by kcore's vectors; registers are saved
    // and restored by `exception_common`.
    unsafe { asm!("brk #0x4b31", options(nostack)) };
}

/// Executes `brk #0xdead`, which no hook handles: exercises the unhandled-exception path
/// (register dump, panic, power-off) on demand (`crashtest` on the command line).
pub fn unhandled_breakpoint() {
    // SAFETY: raises a synchronous exception; kcore's vectors report it and panic.
    unsafe { asm!("brk #0xdead", options(nostack)) };
}

/// Reads an unmapped kernel address: a data abort at EL1 (`crashtest=dabt`, test of the panic
/// report). Never use otherwise.
pub fn crashtest_data_abort() {
    // SAFETY: deliberately faults; the vectors report the exception and panic. The address
    // lies in a hole of the high half that no mapping covers.
    unsafe {
        asm!(
            "ldr {t}, [{a}]",
            a = in(reg) 0xffff_ff00_0000_0000_u64,
            t = out(reg) _,
            options(nostack)
        )
    };
}

/// Branches to an unmapped kernel address: an instruction abort at EL1 (`crashtest=iabt`).
pub fn crashtest_instruction_abort() {
    // SAFETY: deliberately faults on the instruction fetch; the vectors report it and panic.
    unsafe {
        asm!(
            "blr {a}",
            a = in(reg) 0xffff_ff00_0000_0000_u64,
            clobber_abi("C"),
            options(nostack)
        )
    };
}

/// Keeps the counters and timers from EL0 on this CPU: each access from there traps. The fields of
/// CNTKCTL_EL1 that allow them are UNKNOWN after a reset (Arm ARM, CNTKCTL_EL1), and firmware may
/// have set them.
pub fn deny_el0_timers() {
    write_sysreg!("cntkctl_el1", 0);
    // SAFETY: barrier only.
    unsafe { asm!("isb", options(nostack, preserves_flags)) };
}

/// Whether the CPU implements FEAT_PAN (ID_AA64MMFR1_EL1.PAN, bits 23:20, Arm ARM D23.2.78).
pub fn has_pan() -> bool {
    (read_sysreg!("id_aa64mmfr1_el1") >> 20) & 0xf != 0
}

/// Turns on Privileged Access Never on this CPU (call after the MMU is on): from now on any
/// privileged load or store to a page that EL0 can access faults, so the kernel cannot read
/// or write user memory except through the unprivileged `LDTR`/`STTR` copies in `user.rs`.
/// SCTLR_EL1.SPAN is cleared so every exception entry sets PAN again (the user-copy fix-up
/// path and `eret` to EL0 restore the right value from SPSR). Returns false, changing
/// nothing, if the CPU lacks PAN.
pub fn enable_pan() -> bool {
    if !has_pan() {
        return false;
    }
    const SCTLR_SPAN: u64 = 1 << 23;
    write_sysreg!("sctlr_el1", read_sysreg!("sctlr_el1") & !SCTLR_SPAN);
    // SAFETY: `msr pan, #1` (encoded by hand: the soft-float target does not enable the
    // feature in the assembler) only sets PSTATE.PAN.
    unsafe { asm!(".inst 0xd500419f", "isb", options(nostack, preserves_flags)) };
    true
}

/// Whether PSTATE.PAN is set on this CPU.
pub fn pan_active() -> bool {
    has_pan() && (read_sysreg!("s3_0_c4_c2_3") >> 22) & 1 == 1
}
