//! CPU identification and control.

use core::arch::asm;

pub fn current_el() -> u8 {
    ((read_sysreg!("CurrentEL") >> 2) & 3) as u8
}

/// Logical CPU number (0 = boot CPU), kept in TPIDR_EL1 by the entry code.
pub fn id() -> usize {
    read_sysreg!("tpidr_el1") as usize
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
