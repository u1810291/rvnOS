//! Entering EL0 and copying to and from user memory.
//!
//! User pointers are never dereferenced directly. Copies use unprivileged loads/stores
//! (`LDTRB`/`STTRB`, and `LDTR`/`STTR` for one aligned word), so a pointer into kernel memory
//! faults as it would from EL0, and an unmapped one takes a translation fault; either way the
//! exception handler resumes at the copy's fix-up and the caller gets an error instead of a
//! kernel panic.

use crate::exception::{EC_DABT_CURRENT, Esr, SPSR_EL0T, TrapFrame};
use crate::mm::{Resolved, USER_BASE, USER_TOP};

unsafe extern "C" {
    fn kcore_enter_user(entry: u64, sp: u64, arg0: u64, arg1: u64, spsr: u64) -> !;
    fn kcore_copy_from_user(dst: *mut u8, src: u64, len: usize) -> usize;
    fn kcore_copy_to_user(dst: u64, src: *const u8, len: usize) -> usize;
    fn kcore_resume_user(frame: *const TrapFrame, spsr: u64) -> !;
    fn kcore_load_user_u32(dst: *mut u32, src: u64) -> usize;
    fn kcore_store_user_u32(dst: u64, value: u32) -> usize;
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

/// SPSR_EL1.M[4:0] and DAIF (bits 9:6): all zero is EL0t, AArch64, no interrupt masked (Arm
/// ARM, SPSR_EL1). Bit 5 is reserved.
const SPSR_MODE_AND_MASKS: u64 = 0x3df;

/// Enters EL0 with every register of `frame`: x0..x30, SP_EL0, ELR and SPSR (a forked process
/// going on where its parent made the call). Whatever the frame says, the program runs at EL0
/// with interrupts unmasked. Never returns, like [`enter_user`].
pub fn resume_user(frame: &TrapFrame) -> ! {
    // SAFETY: `frame` is a whole `TrapFrame`, read with IRQs masked before the return; SPSR
    // selects EL0, so the program gets no privilege, and no register keeps a kernel value.
    unsafe { kcore_resume_user(frame, frame.spsr & !SPSR_MODE_AND_MASKS) }
}

/// Lets the current address space act on a data abort that refused a write (copy on write) or
/// found no translation (another thread was replacing the page). `NotOurs` for every other
/// exception.
pub(crate) fn resolve_user_fault(frame: &TrapFrame) -> Resolved {
    let write = mm::fault::is_write_permission_fault(frame.esr);
    if !write && !mm::fault::is_translation_fault(frame.esr) {
        return Resolved::NotOurs;
    }
    // TCR_EL1.TBI0 is 0 (entry.s), so a user address has no tag to strip from FAR.
    let Some(aspace) = crate::thread::current().and_then(|t| t.address_space()) else {
        return Resolved::NotOurs;
    };
    if write {
        aspace.resolve_write(frame.far)
    } else if aspace.resolve_translation(frame.far) {
        Resolved::Yes
    } else {
        Resolved::NotOurs
    }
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

/// Whether `address` is that of an aligned 32-bit word in user space.
fn user_word(address: u64) -> bool {
    address.is_multiple_of(4) && user_range(address, 4)
}

/// Reads the 32-bit word at user address `address` with one load, so that another thread's store of
/// a word is seen whole or not at all; the copies above go byte by byte. The Arm ARM (DDI 0487,
/// B2.2.1) makes an aligned load or store of one general-purpose register single-copy atomic; the
/// section was read in quotations of it only, and that it covers `LDTR`/`STTR` is not verified. An
/// unaligned address is a `Fault`.
pub fn load_u32(address: u64) -> Result<u32, Fault> {
    if !user_word(address) {
        return Err(Fault);
    }
    let mut value = 0;
    // SAFETY: `value` is a valid kernel word; user memory is accessed only through one
    // unprivileged load whose fault is recovered by `fixup_copy_fault`.
    let failed = unsafe { kcore_load_user_u32(&mut value, address) };
    if failed == 0 { Ok(value) } else { Err(Fault) }
}

/// Writes the 32-bit word at user address `address` with one store, as [`load_u32`] reads.
pub fn store_u32(address: u64, value: u32) -> Result<(), Fault> {
    if !user_word(address) {
        return Err(Fault);
    }
    // SAFETY: as in `load_u32`, with an unprivileged store and no kernel memory.
    let failed = unsafe { kcore_store_user_u32(address, value) };
    if failed == 0 { Ok(()) } else { Err(Fault) }
}

/// Called first for synchronous exceptions at EL1: a faulting user copy is retried if it wrote
/// to a page shared copy-on-write or met one that was being replaced, and otherwise (also when
/// there is no memory for the copy) resumed at its fix-up.
///
/// The fault runs on the kernel stack of the copying thread with IRQs masked. The callers of the
/// copies hold no spinlock ([`crate::sync::IrqCell`]) across them, so the locks of the address
/// space, frames and heap taken here are free. The retry cannot loop: after `Yes` the same
/// access cannot fault again until the address space changes again
/// ([`crate::mm::AddressSpace::resolve_write`], [`crate::mm::AddressSpace::resolve_translation`]).
pub(crate) fn fixup_copy_fault(frame: &mut TrapFrame) -> bool {
    let start = kcore_copy_from_user as *const () as u64;
    let fixup = kcore_user_copy_fixup as *const () as u64;
    if Esr(frame.esr).class() == EC_DABT_CURRENT && (start..fixup).contains(&frame.elr) {
        if resolve_user_fault(frame) != Resolved::Yes {
            frame.elr = fixup;
        }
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
