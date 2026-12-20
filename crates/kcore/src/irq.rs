//! Interrupt masking (PSTATE.I) on the current CPU.

use core::arch::asm;

const DAIF_I: u64 = 1 << 7;

pub fn are_masked() -> bool {
    read_sysreg!("daif") & DAIF_I != 0
}

/// Unmasks IRQs. Safe: every IRQ is dispatched to safe Rust handlers through the GIC.
pub fn enable() {
    // SAFETY: changes only PSTATE.I; acts as a compiler barrier.
    unsafe { asm!("msr daifclr, #2", options(nostack, preserves_flags)) };
}

pub fn disable() {
    // SAFETY: changes only PSTATE.I; acts as a compiler barrier.
    unsafe { asm!("msr daifset, #2", options(nostack, preserves_flags)) };
}

/// Runs `f` with IRQs masked, restoring the previous mask state afterwards.
pub fn without_interrupts<R>(f: impl FnOnce() -> R) -> R {
    let was_masked = are_masked();
    disable();
    let result = f();
    if !was_masked {
        enable();
    }
    result
}
