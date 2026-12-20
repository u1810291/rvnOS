//! GICv3 CPU interface system registers (IHI 0069, §12.11). Encodings are written as
//! S3_<op1>_C<n>_C<m>_<op2> so the assembler does not need a GIC feature flag.

use core::arch::asm;

fn isb() {
    // SAFETY: ISB only synchronises the instruction stream.
    unsafe { asm!("isb", options(nostack, preserves_flags)) };
}

/// Sets ICC_SRE_EL1.SRE and reports whether it stuck (EL2/EL3 may forbid it).
pub fn enable_system_registers() -> bool {
    let sre = read_sysreg!("S3_0_C12_C12_5");
    write_sysreg!("S3_0_C12_C12_5", sre | 1);
    isb();
    read_sysreg!("S3_0_C12_C12_5") & 1 == 1
}

/// ICC_PMR_EL1: interrupts with priority values below `mask` are signalled.
pub fn set_priority_mask(mask: u8) {
    write_sysreg!("S3_0_C4_C6_0", u64::from(mask));
}

/// ICC_BPR1_EL1.
pub fn set_binary_point(value: u8) {
    write_sysreg!("S3_0_C12_C12_3", u64::from(value));
}

/// ICC_IGRPEN1_EL1.
pub fn enable_group1(enable: bool) {
    write_sysreg!("S3_0_C12_C12_7", u64::from(enable));
    isb();
}

/// ICC_IAR1_EL1: acknowledges the highest-priority pending Group 1 interrupt.
pub fn acknowledge() -> u32 {
    let intid = (read_sysreg!("S3_0_C12_C12_0") & 0x00ff_ffff) as u32;
    // SAFETY: barrier only; completes the acknowledge before later device accesses.
    unsafe { asm!("dsb sy", options(nostack, preserves_flags)) };
    intid
}

/// ICC_EOIR1_EL1: priority drop + deactivate (EOImode 0).
pub fn end_of_interrupt(intid: u32) {
    write_sysreg!("S3_0_C12_C12_1", u64::from(intid));
    isb();
}

/// ICC_SGI1R_EL1: sends a Group 1 SGI (value from `gic_v3::sgi1r_value`). A DSB first makes
/// this CPU's earlier memory writes visible to the target before its handler runs.
pub fn send_sgi1(value: u64) {
    // SAFETY: barrier only.
    unsafe { asm!("dsb ishst", options(nostack, preserves_flags)) };
    write_sysreg!("S3_0_C12_C11_5", value);
    isb();
}
