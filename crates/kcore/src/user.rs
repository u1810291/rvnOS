//! Entering EL0 and copying to and from user memory.
//!
//! User pointers are never dereferenced directly. Copies use unprivileged loads/stores
//! (`LDTRB`/`STTRB`), so a pointer into kernel memory faults as it would from EL0, and an
//! unmapped one takes a translation fault; either way the exception handler resumes at the
//! copy's fix-up and the caller gets an error instead of a kernel panic.

use crate::exception::{EC_DABT_CURRENT, Esr, SPSR_EL0T, TrapFrame};
use crate::mm::{USER_BASE, USER_TOP};

unsafe extern "C" {
    fn kcore_enter_user(entry: u64, sp: u64, arg0: u64, arg1: u64, spsr: u64) -> !;
    fn kcore_copy_from_user(dst: *mut u8, src: u64, len: usize) -> usize;
    fn kcore_copy_to_user(dst: u64, src: *const u8, len: usize) -> usize;
    fn kcore_probe_read(addr: u64) -> u64;
    fn kcore_user_copy_fixup();
}

/// Drops to EL0 at `entry` with stack `sp` and `arg0`/`arg1` in x0/x1, on the calling
/// thread's address space. Never returns: the thread comes back only through exceptions.
/// Safe: EL0 code can reach only what the current address space maps for EL0.
pub fn enter_user(entry: u64, sp: u64, arg0: u64, arg1: u64) -> ! {
    // SAFETY: drops privilege; nothing of the kernel's state is exposed (registers cleared).
    unsafe { kcore_enter_user(entry, sp, arg0, arg1, SPSR_EL0T) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault;

fn user_range(addr: u64, len: usize) -> bool {
    addr >= USER_BASE
        && addr
            .checked_add(len as u64)
            .is_some_and(|end| end <= USER_TOP)
}

/// Copies `dst.len()` bytes from user address `src` into `dst`.
pub fn copy_from_user(dst: &mut [u8], src: u64) -> Result<(), Fault> {
    if !user_range(src, dst.len()) {
        return Err(Fault);
    }
    // SAFETY: `dst` is a valid kernel buffer of `dst.len()` bytes; user memory is accessed only
    // through unprivileged loads whose faults are recovered by `fixup_copy_fault`.
    let left = unsafe { kcore_copy_from_user(dst.as_mut_ptr(), src, dst.len()) };
    if left == 0 { Ok(()) } else { Err(Fault) }
}

/// Copies `src` to user address `dst`.
pub fn copy_to_user(dst: u64, src: &[u8]) -> Result<(), Fault> {
    if !user_range(dst, src.len()) {
        return Err(Fault);
    }
    // SAFETY: as in `copy_from_user`, with unprivileged stores.
    let left = unsafe { kcore_copy_to_user(dst, src.as_ptr(), src.len()) };
    if left == 0 { Ok(()) } else { Err(Fault) }
}

/// Called first for synchronous exceptions at EL1: resumes a faulting user copy at its fix-up.
pub(crate) fn fixup_copy_fault(frame: &mut TrapFrame) -> bool {
    let start = kcore_copy_from_user as *const () as u64;
    let fixup = kcore_user_copy_fixup as *const () as u64;
    if Esr(frame.esr).class() == EC_DABT_CURRENT && (start..fixup).contains(&frame.elr) {
        frame.elr = fixup;
        return true;
    }
    false
}

/// Test hook for PAN: performs a privileged (ordinary `LDR`) load from `addr` and reports
/// whether it faulted. Never use outside self-tests: it is exactly the access the kernel
/// must not make.
pub fn privileged_read_faults(addr: u64) -> bool {
    // SAFETY: a fault (the expected outcome for user memory under PAN, or for an unmapped
    // address) is recovered by `fixup_copy_fault`; a successful load reads 4 bytes the
    // caller named and discards them.
    unsafe { kcore_probe_read(addr) != 0 }
}
