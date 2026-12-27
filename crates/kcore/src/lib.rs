//! The trusted core ("kcore"): every line of `unsafe` and assembly in the kernel lives here or
//! in the `mmio` crate. Everything above it (drivers, kernel services) is safe Rust.
//!
//! Responsibilities: boot entry and self-relocation (`entry.s`), EL2→EL1 handoff, exception
//! vectors and dispatch, CPU system registers (interrupt mask, generic timer, GIC CPU
//! interface, PSCI calls), boot-time synchronisation cells, and issuing [`mmio::MmioRegion`]
//! capabilities so that no two drivers own the same registers.
//!
//! Execution model (milestone K4): the boot CPU runs alone, on the early 1 GiB-block
//! tables with caches off, until `mm::enable` (linear map in TTBR1, caches on, atomics legal); then `smp::start_cpu` brings up the
//! secondaries through PSCI. `sync` documents the two locking phases.

#![no_std]

extern crate alloc;

#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
compile_error!("kcore builds only for aarch64 bare-metal targets (aarch64-unknown-none-softfloat)");

macro_rules! read_sysreg {
    ($name:literal) => {{
        let value: u64;
        // SAFETY: reading this system register has no memory-safety effect.
        unsafe {
            core::arch::asm!(concat!("mrs {}, ", $name), out(reg) value, options(nostack, preserves_flags))
        };
        value
    }};
}

macro_rules! write_sysreg {
    ($name:literal, $value:expr) => {{
        let value: u64 = $value;
        // SAFETY: callers in this crate only write registers whose effects are confined to
        // timer, interrupt-controller or cache configuration documented at the call site.
        unsafe {
            core::arch::asm!(concat!("msr ", $name, ", {}"), in(reg) value, options(nostack, preserves_flags))
        };
    }};
}

pub mod boot;
pub mod cpu;
pub mod dma;
pub mod exception;
pub mod gic_cpu;
pub mod irq;
pub mod mm;
pub mod psci;
pub mod resources;
pub mod smp;
pub mod sync;
pub mod thread;
pub mod timer;
pub mod try_arc;
pub mod user;

core::arch::global_asm!(include_str!("entry.s"));
core::arch::global_asm!(include_str!("vectors.s"));
core::arch::global_asm!(include_str!("switch.s"));
core::arch::global_asm!(include_str!("user.s"));
core::arch::global_asm!(include_str!("fp.s"));
