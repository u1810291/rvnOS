//! PSCI (Arm DEN0022) power management calls via SMC or HVC, per `/psci/method` in the DT.
//! Only whole-system calls are exposed: a raw call interface (e.g. CPU_ON with an arbitrary
//! entry address) would let safe code jump anywhere.

use core::arch::asm;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conduit {
    Smc,
    Hvc,
}

const PSCI_VERSION: u32 = 0x8400_0000;
const SYSTEM_OFF: u32 = 0x8400_0008;
const SYSTEM_RESET: u32 = 0x8400_0009;

const CPU_ON: u32 = 0xc400_0003;

fn call(conduit: Conduit, function: u32) -> u64 {
    call3(conduit, function, 0, 0, 0)
}

fn call3(conduit: Conduit, function: u32, a1: u64, a2: u64, a3: u64) -> u64 {
    let mut x0 = u64::from(function);
    // SAFETY: SMCCC call with no pointer arguments. Per SMCCC, x4–x17 may be clobbered;
    // x18–x30 and SP are preserved.
    unsafe {
        match conduit {
            Conduit::Smc => asm!("smc #0", inout("x0") x0, inout("x1") a1 => _,
                inout("x2") a2 => _, inout("x3") a3 => _, out("x4") _, out("x5") _,
                out("x6") _, out("x7") _, out("x8") _, out("x9") _, out("x10") _,
                out("x11") _, out("x12") _, out("x13") _, out("x14") _, out("x15") _,
                out("x16") _, out("x17") _, options(nostack)),
            Conduit::Hvc => asm!("hvc #0", inout("x0") x0, inout("x1") a1 => _,
                inout("x2") a2 => _, inout("x3") a3 => _, out("x4") _, out("x5") _,
                out("x6") _, out("x7") _, out("x8") _, out("x9") _, out("x10") _,
                out("x11") _, out("x12") _, out("x13") _, out("x14") _, out("x15") _,
                out("x16") _, out("x17") _, options(nostack)),
        }
    }
    x0
}

/// `(major, minor)`.
pub fn version(conduit: Conduit) -> (u16, u16) {
    let v = call(conduit, PSCI_VERSION) as u32;
    ((v >> 16) as u16, v as u16)
}

/// CPU_ON (DEN0022 §5.6): start the CPU with affinity `mpidr` at physical `entry` with
/// `context` in x0. Returns the PSCI status (0 = SUCCESS). Crate-private: only `smp` may pick
/// the entry point.
pub(crate) fn cpu_on(conduit: Conduit, mpidr: u64, entry: u64, context: u64) -> i64 {
    call3(conduit, CPU_ON, mpidr, entry, context) as i64
}

pub fn system_off(conduit: Conduit) -> ! {
    call(conduit, SYSTEM_OFF);
    crate::cpu::halt()
}

pub fn system_reset(conduit: Conduit) -> ! {
    call(conduit, SYSTEM_RESET);
    crate::cpu::halt()
}
