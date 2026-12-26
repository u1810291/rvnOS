//! Kernel thread stacks with guard pages (F3).
//!
//! The kernel's linear map is built from 2 MiB and 1 GiB blocks, so one page of it cannot be
//! made absent without splitting a block. Stacks therefore live in their own virtual range in
//! TTBR1 (level-0 slot 256, away from the linear map at slot 0). Each stack has a 64 KiB slot
//! aligned to 64 KiB: the 32 KiB stack is mapped in the upper half and the lower half is left
//! unmapped, so running off the bottom of a stack takes a translation fault instead of writing
//! into a neighbour. The frames are the same ones the allocator hands out; only a second
//! (stack-region) mapping is added, and removed again when the stack is freed.
//!
//! `vectors.s` recognises an overflow by the stack pointer alone: bit 47 set (this region) and
//! bit 15 clear (the guard half of a slot). Keep the constants below in step with it.

use core::arch::asm;
use core::sync::atomic::{AtomicBool, Ordering};

use mm::PAGE_SIZE;
use mm::paging::{self, Attributes};

use super::{OwnedFrames, PhysTables, ROOT, alloc_frames, alloc_pages_raw};
use crate::sync::IrqCell;

/// First address of the kernel stack region.
pub const BASE: u64 = 0xffff_8000_0000_0000;
/// Pages of stack per thread.
pub const STACK_PAGES: usize = 8;
/// Bytes per slot: the stack in the upper half, the guard in the lower half.
pub const SLOT: u64 = 2 * STACK_PAGES as u64 * PAGE_SIZE;
/// Slots (and so threads with a guarded stack) at most.
pub const SLOTS: usize = 4096;

const _: () = assert!(
    SLOT == 1 << 16,
    "vectors.s tests bit 15 of the stack pointer"
);
const _: () = assert!(BASE == 1 << 47 | 0xffff_0000_0000_0000);
const _: () = assert!(SLOTS.is_multiple_of(64));

/// Rollback: `kstack=linear` puts stacks back in the linear map, contiguous and unguarded.
static LINEAR: AtomicBool = AtomicBool::new(false);

pub fn set_linear(linear: bool) {
    LINEAR.store(linear, Ordering::Relaxed);
}

pub fn is_guarded() -> bool {
    !LINEAR.load(Ordering::Relaxed)
}

struct Slots {
    used: [u64; SLOTS / 64],
    in_use: usize,
    /// Page-table frames the region has needed so far. They stay for the life of the kernel
    /// (slots are reused), so the total is bounded by the region's size.
    tables: usize,
}

static STATE: IrqCell<Slots> = IrqCell::new(Slots {
    used: [0; SLOTS / 64],
    in_use: 0,
    tables: 0,
});

/// A thread's kernel stack: `STACK_PAGES` frames, mapped with a guard below them unless the
/// kernel booted with `kstack=linear`.
#[derive(Debug)]
pub struct KernelStack {
    frames: OwnedFrames,
    /// The slot in the stack region, or `None` for a stack reached through the linear map.
    slot: Option<usize>,
}

impl KernelStack {
    /// Allocates and maps a stack. `None` if out of frames, slots or page tables.
    pub fn new() -> Option<Self> {
        let frames = alloc_frames(STACK_PAGES, 1)?;
        if !is_guarded() {
            return Some(Self { frames, slot: None });
        }
        let root = ROOT.with(|r| *r)?;
        // One lock covers picking the slot and writing the tables: two CPUs that both found an
        // empty table entry would each build a table and one mapping would be lost.
        let slot = STATE.with(|s| {
            let i = s.used.iter().position(|&w| w != u64::MAX)?;
            let slot = i * 64 + (!s.used[i]).trailing_zeros() as usize;
            let first = slot_base(slot) + SLOT - STACK_PAGES as u64 * PAGE_SIZE;
            let mut mem = PhysTables {
                alloc: || alloc_pages_raw(1, 1),
                allocated: 0,
            };
            let mapped = paging::map(
                &mut mem,
                root,
                first,
                frames.phys(),
                STACK_PAGES as u64 * PAGE_SIZE,
                Attributes::KERNEL_DATA,
            );
            s.tables += mem.allocated;
            if mapped.is_err() {
                // Out of table frames part-way: take back what was written.
                remove(root, first, STACK_PAGES);
                return None;
            }
            s.used[i] |= 1 << (slot % 64);
            s.in_use += 1;
            Some(slot)
        })?;
        // New entries only: visible to the table walker after a barrier.
        // SAFETY: barriers only.
        unsafe { asm!("dsb ishst", "isb", options(nostack, preserves_flags)) };
        Some(Self {
            frames,
            slot: Some(slot),
        })
    }

    /// The initial stack pointer: one past the highest stack address.
    pub fn top(&self) -> u64 {
        match self.slot {
            Some(slot) => slot_base(slot) + SLOT,
            None => super::phys_to_virt(self.frames.phys()) + STACK_PAGES as u64 * PAGE_SIZE,
        }
    }

    /// Lowest mapped stack address.
    pub fn bottom(&self) -> u64 {
        self.top() - STACK_PAGES as u64 * PAGE_SIZE
    }

    /// The unmapped guard range below the stack, if it has one.
    pub fn guard(&self) -> Option<(u64, u64)> {
        self.slot.map(|s| (slot_base(s), self.bottom()))
    }
}

/// Removes `pages` pages starting at `first` from the tables and from every CPU's TLB.
fn remove(root: u64, first: u64, pages: usize) {
    let mut mem = PhysTables {
        alloc: || None,
        allocated: 0,
    };
    // SAFETY: barrier only.
    unsafe { asm!("dsb ishst", options(nostack, preserves_flags)) };
    for i in 0..pages as u64 {
        let va = first + i * PAGE_SIZE;
        if paging::unmap_page(&mut mem, root, va).is_ok() {
            // SAFETY: TLB maintenance only: drops `va` (all ASIDs) on every CPU.
            unsafe {
                asm!("tlbi vaae1is, {}", in(reg) va >> 12, options(nostack, preserves_flags))
            };
        }
    }
    // SAFETY: barriers only.
    unsafe { asm!("dsb ish", "isb", options(nostack, preserves_flags)) };
}

impl Drop for KernelStack {
    fn drop(&mut self) {
        let Some(slot) = self.slot else { return };
        let first = slot_base(slot) + SLOT - STACK_PAGES as u64 * PAGE_SIZE;
        if let Some(root) = ROOT.with(|r| *r) {
            STATE.with(|_| remove(root, first, STACK_PAGES));
        }
        // The stack is unreachable on every CPU now; the slot and the frames can be reused
        // (the frames go back to the allocator when `self.frames` drops after this).
        STATE.with(|s| {
            s.used[slot / 64] &= !(1 << (slot % 64));
            s.in_use -= 1;
        });
    }
}

fn slot_base(slot: usize) -> u64 {
    BASE + slot as u64 * SLOT
}

/// Guarded stacks alive now, and page-table frames the stack region holds.
pub fn stats() -> (usize, usize) {
    STATE.with(|s| (s.in_use, s.tables))
}

/// The physical frames behind a stack address, for self-tests (`None` if unmapped).
pub fn translate(va: u64) -> Option<u64> {
    let root = ROOT.with(|r| *r)?;
    let mem = PhysTables {
        alloc: || None,
        allocated: 0,
    };
    paging::translate(&mem, root, va).map(|t| t.0)
}
