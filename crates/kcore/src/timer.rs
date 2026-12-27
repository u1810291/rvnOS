//! Arm generic timer, EL1 virtual timer (Arm ARM D11). The virtual counter equals the
//! physical one: when entered at EL2, `entry.s` sets CNTVOFF_EL2 = 0.

use core::arch::asm;

/// CNTFRQ_EL0, programmed by firmware (boot protocol requirement). 0 means firmware did not.
pub fn frequency() -> u64 {
    read_sysreg!("cntfrq_el0") & 0xffff_ffff
}

/// CNTVCT_EL0, ordered after preceding instructions.
pub fn counter() -> u64 {
    // SAFETY: ISB only synchronises the instruction stream.
    unsafe { asm!("isb", options(nostack, preserves_flags)) };
    read_sysreg!("cntvct_el0")
}

/// CNTVCT_EL0 without the instruction barrier of [`counter`]: it may be read slightly early
/// relative to nearby instructions. Enough for timestamps in logs, not for measurements.
pub fn counter_unordered() -> u64 {
    read_sysreg!("cntvct_el0")
}

pub fn ticks_to_us(ticks: u64, frequency: u64) -> u64 {
    if frequency == 0 {
        return 0;
    }
    (u128::from(ticks) * 1_000_000 / u128::from(frequency)) as u64
}

/// Fires the virtual timer interrupt when the counter reaches `deadline` (absolute compare
/// value, so periodic ticks do not drift).
pub fn set_virtual_deadline(deadline: u64) {
    write_sysreg!("cntv_cval_el0", deadline);
    write_sysreg!("cntv_ctl_el0", 1); // ENABLE, IMASK clear
    // SAFETY: ISB only synchronises the instruction stream.
    unsafe { asm!("isb", options(nostack, preserves_flags)) };
}

pub fn stop_virtual_timer() {
    write_sysreg!("cntv_ctl_el0", 0);
    // SAFETY: ISB only synchronises the instruction stream.
    unsafe { asm!("isb", options(nostack, preserves_flags)) };
}
