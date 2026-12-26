//! Secondary CPU bring-up through PSCI CPU_ON.
//!
//! The boot CPU allocates a stack and a one-page [`SecondaryBoot`] record holding its own
//! MMU configuration, cleans the record to the point of coherency (the new CPU reads it with
//! caches off), and calls CPU_ON with `kcore_secondary_entry` (entry.s) as the entry point.
//! The secondary drops from EL2 if needed, turns on the MMU with the boot CPU's kernel tables (TTBR1) and the early identity map
//! of the image's GiB (only to reach the high half),
//! sets its stack and TPIDR_EL1, and calls the kernel's `kernel_secondary_main(cpu)`.

use core::sync::atomic::{AtomicBool, Ordering};

use crate::psci::{self, Conduit};

pub const MAX_CPUS: usize = 8;
/// 64 KiB per secondary, like the boot stack.
const STACK_PAGES: usize = 16;

/// Read by entry.s with the MMU off: field offsets are part of the contract.
#[repr(C)]
struct SecondaryBoot {
    stack_top: u64, // 0
    ttbr1: u64,     // 8
    tcr: u64,       // 16
    mair: u64,      // 24
    sctlr: u64,     // 32
    cpu_id: u64,    // 40
}

static SECONDARIES_STARTED: AtomicBool = AtomicBool::new(false);
static ONLINE: [AtomicBool; MAX_CPUS] = [const { AtomicBool::new(false) }; MAX_CPUS];

unsafe extern "C" {
    fn kcore_secondary_entry();
}

unsafe extern "Rust" {
    /// Provided by the kernel crate.
    fn kernel_secondary_main(cpu: usize) -> !;
}

pub fn secondaries_started() -> bool {
    SECONDARIES_STARTED.load(Ordering::Acquire)
}

/// Whether CPU `cpu` has reached Rust (the boot CPU always has).
pub fn is_online(cpu: usize) -> bool {
    cpu == 0 || ONLINE.get(cpu).is_some_and(|o| o.load(Ordering::Acquire))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartError {
    BadCpuId,
    MmuOff,
    NoMemory,
    /// PSCI status code (DEN0022 Table 6: -2 INVALID_PARAMETERS, -4 ALREADY_ON,
    /// -5 ON_PENDING, -6 INTERNAL_FAILURE, -9 INVALID_ADDRESS).
    Psci(i64),
    /// CPU_ON succeeded but the CPU never reached Rust.
    Timeout,
}

/// Starts logical CPU `cpu` (1..MAX_CPUS) with MPIDR affinity `mpidr` and waits up to
/// `timeout_ticks` (counter ticks) for it to come online.
pub fn start_cpu(
    conduit: Conduit,
    cpu: usize,
    mpidr: u64,
    timeout_ticks: u64,
) -> Result<(), StartError> {
    if cpu == 0 || cpu >= MAX_CPUS || is_online(cpu) {
        return Err(StartError::BadCpuId);
    }
    if !crate::mm::is_enabled() {
        return Err(StartError::MmuOff);
    }
    SECONDARIES_STARTED.store(true, Ordering::Release);
    let stack = crate::mm::alloc_frames(STACK_PAGES, 1).ok_or(StartError::NoMemory)?;
    let mut record = crate::mm::alloc_frames(1, 1).ok_or(StartError::NoMemory)?;
    let boot = SecondaryBoot {
        stack_top: crate::mm::phys_to_virt(stack.phys()) + (STACK_PAGES as u64) * mm::PAGE_SIZE,
        ttbr1: read_sysreg!("ttbr1_el1"),
        tcr: read_sysreg!("tcr_el1"),
        mair: read_sysreg!("mair_el1"),
        sctlr: read_sysreg!("sctlr_el1"),
        cpu_id: cpu as u64,
    };
    let fields = [
        boot.stack_top,
        boot.ttbr1,
        boot.tcr,
        boot.mair,
        boot.sctlr,
        boot.cpu_id,
    ];
    for (slot, value) in record
        .as_bytes_mut()
        .as_chunks_mut::<8>()
        .0
        .iter_mut()
        .zip(fields)
    {
        *slot = value.to_le_bytes();
    }
    crate::mm::clean_dcache(record.phys(), core::mem::size_of::<SecondaryBoot>() as u64);

    let entry = crate::mm::virt_to_phys(kcore_secondary_entry as *const () as usize as u64);
    let status = psci::cpu_on(conduit, mpidr, entry, record.phys());
    if status != 0 {
        return Err(StartError::Psci(status)); // frames freed on drop: the CPU never started
    }
    // From here the CPU owns its stack and record for good.
    stack.leak();
    record.leak();
    let start = crate::timer::counter();
    while !is_online(cpu) {
        if crate::timer::counter() - start > timeout_ticks {
            return Err(StartError::Timeout);
        }
        core::hint::spin_loop();
    }
    Ok(())
}

/// Entered from entry.s on a secondary CPU: MMU and caches on, stack set, IRQs masked.
#[unsafe(no_mangle)]
extern "C" fn kcore_secondary_main(boot: &SecondaryBoot) -> ! {
    let cpu = boot.cpu_id as usize;
    ONLINE[cpu].store(true, Ordering::Release);
    // SAFETY: `kernel_secondary_main` is the kernel's secondary entry with this signature.
    unsafe { kernel_secondary_main(cpu) }
}
