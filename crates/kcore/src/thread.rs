//! Kernel thread contexts and the context switch.
//!
//! A [`Thread`] is a saved register context plus (for created threads) its own stack. The
//! scheduler policy lives elsewhere; this module only guarantees the switch is sound:
//! * contexts are reference-counted (`Arc`), and the CPU running a thread holds a
//!   reference, so a running thread's stack can never be freed;
//! * a thread is switched to only if its `running` flag was clear (an atomic
//!   compare-and-swap), so one thread never runs on two CPUs at once;
//! * the previous thread's flag is cleared only after its registers are saved, by the code
//!   that runs next on the same CPU ([`finish_switch`]).
//!
//! Switches happen with IRQs masked: from a voluntary yield, or from the IRQ path after
//! EOI (preemption). A preempted thread's interrupted state stays in the trap frame on its
//! own stack and is restored by `eret` when it is switched back in.

use alloc::sync::Arc;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::mm::{AddressSpace, KernelStack};
use crate::smp::MAX_CPUS;
use crate::sync::{CacheAligned, IrqCell};

#[repr(C)]
#[derive(Default)]
struct Context {
    x19_x30: [u64; 12],
    sp: u64,
}

const _: () = assert!(core::mem::size_of::<Context>() == 104);

/// The FP/SIMD registers of a user thread. The layout is shared with `fp.s`. The kernel is
/// soft-float and never touches them.
#[repr(C, align(16))]
#[derive(Debug, Clone, Copy)]
pub struct UserFp {
    pub q: [u128; 32],
    pub fpsr: u64,
    pub fpcr: u64,
}

const _: () = assert!(core::mem::size_of::<UserFp>() == 528);

impl UserFp {
    const ZERO: Self = Self {
        q: [0; 32],
        fpsr: 0,
        fpcr: 0,
    };
}

/// State of a user thread that only needs to move when the CPU switches between user threads:
/// FP/SIMD, and TPIDR_EL0, which EL0 writes and the kernel does not use.
struct FpState {
    fp: UserFp,
    tpidr: u64,
}

/// What the owner of a thread keeps with it, to be found from the running thread without a lock
/// that other CPUs use ([`with_current`]). Nothing here reads it or gives it a meaning.
pub struct Note {
    /// 0 at first.
    pub words: [AtomicU64; 2],
    /// Set at first.
    pub flag: AtomicBool,
}

pub struct Thread {
    ctx: UnsafeCell<Context>,
    /// FP/SIMD registers and TPIDR_EL0, for user threads only (zero at creation: nothing
    /// leaks between processes). Accessed under the same ownership rule as `ctx`.
    fp: Option<UnsafeCell<alloc::boxed::Box<FpState>>>,
    running: AtomicBool,
    /// `None` for a context adopted from boot (it runs on the CPU's boot stack).
    _stack: Option<KernelStack>,
    /// User address space (`None`: kernel thread, runs on the empty kernel TTBR0).
    /// Holding the `Arc` keeps the tables alive while the thread can still run. Only the thread
    /// itself replaces the `Arc` ([`replace_address_space`], with IRQs masked, together with
    /// TTBR0) or gives it up ([`leave_address_space`], on its way out; it keeps its FP state
    /// and stays on the kernel's TTBR0). Other CPUs read it in [`switch_to`] and through
    /// [`Thread::address_space`], hence the lock.
    aspace: IrqCell<Option<Arc<AddressSpace>>>,
    id: usize,
    /// On a line of its own: other CPUs may set the flag while the thread runs.
    note: CacheAligned<Note>,
}

// SAFETY: `ctx` is written only by `switch_to` on the CPU that is switching this thread out
// (it holds the `running` flag) and read only when switching it in (after the flag was
// acquired by compare-and-swap); the flag's acquire/release orders those accesses. `fp` is
// accessed by the same CPU at those points, and by the running thread itself with IRQs masked
// (`reset_user_registers`), so never by two at once. `aspace` is behind its own lock.
unsafe impl Sync for Thread {}
// SAFETY: as above; the stack frames are plain owned memory.
unsafe impl Send for Thread {}

impl Note {
    const fn new() -> Self {
        Self {
            words: [const { AtomicU64::new(0) }; 2],
            flag: AtomicBool::new(true),
        }
    }
}

impl Thread {
    /// The thread's kernel stack (`None` for a context adopted from boot).
    pub fn stack(&self) -> Option<&KernelStack> {
        self._stack.as_ref()
    }

    pub fn id(&self) -> usize {
        self.id
    }

    pub fn note(&self) -> &Note {
        &self.note
    }

    /// A reference to the thread's address space now: the thread may replace it later.
    pub fn address_space(&self) -> Option<Arc<AddressSpace>> {
        self.aspace.with(|a| a.clone())
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
}

unsafe extern "C" {
    fn kcore_context_switch(prev: *mut Context, next: *const Context);
    fn kcore_thread_trampoline();
    fn kcore_fp_save(state: *mut UserFp);
    fn kcore_fp_load(state: *const UserFp);
}

/// Thread running on each CPU, and the one just switched away from (until finished).
static CURRENT: [IrqCell<Option<Arc<Thread>>>; MAX_CPUS] = [const { IrqCell::new(None) }; MAX_CPUS];
static LAST: [IrqCell<Option<Arc<Thread>>>; MAX_CPUS] = [const { IrqCell::new(None) }; MAX_CPUS];
/// Entry functions by address, so the trampoline gets a typed `fn` back without transmute.
type EntryTable = alloc::vec::Vec<(usize, fn(usize) -> !)>;
static ENTRIES: IrqCell<EntryTable> = IrqCell::new(alloc::vec::Vec::new());

// Both are allocated without a way to be refused.
const _: () = assert!(crate::mm::fits_a_block::<Thread>());
const _: () = assert!(crate::mm::fits_a_block::<FpState>());

/// Makes the context already executing on this CPU a thread (boot code, secondary idle
/// loop). Fails if this CPU already has a current thread.
pub fn adopt_current(id: usize) -> Option<Arc<Thread>> {
    let cpu = crate::cpu::id();
    let t = Arc::new(Thread {
        ctx: UnsafeCell::new(Context::default()),
        fp: None,
        running: AtomicBool::new(true),
        _stack: None,
        aspace: IrqCell::new(None),
        id,
        note: CacheAligned(Note::new()),
    });
    CURRENT[cpu].with(|c| {
        if c.is_some() {
            return None;
        }
        *c = Some(t.clone());
        Some(t)
    })
}

/// A new, not yet running thread that will call `entry(arg)` with IRQs enabled on its own
/// stack (`mm::kstack::STACK_PAGES` pages, with a guard below it unless `kstack=linear`).
/// `entry` must never return.
pub fn create(
    id: usize,
    entry: fn(usize) -> !,
    arg: usize,
    aspace: Option<Arc<AddressSpace>>,
) -> Option<Arc<Thread>> {
    let addr = entry as usize;
    ENTRIES.with(|e| {
        if !e.iter().any(|&(a, _)| a == addr) {
            e.push((addr, entry));
        }
    });
    let stack = KernelStack::new()?;
    let mut ctx = Context::default();
    ctx.x19_x30[0] = entry as usize as u64; // x19
    ctx.x19_x30[1] = arg as u64; // x20
    ctx.x19_x30[11] = kcore_thread_trampoline as *const () as usize as u64; // x30 (return address)
    ctx.sp = stack.top();
    Some(Arc::new(Thread {
        ctx: UnsafeCell::new(ctx),
        fp: aspace.is_some().then(|| {
            UnsafeCell::new(alloc::boxed::Box::new(FpState {
                fp: UserFp::ZERO,
                tpidr: 0,
            }))
        }),
        running: AtomicBool::new(false),
        _stack: Some(stack),
        aspace: IrqCell::new(aspace),
        id,
        note: CacheAligned(Note::new()),
    }))
}

/// [`create`] for the thread of a forked process: its FP/SIMD registers, FPSR, FPCR and
/// TPIDR_EL0 are those the calling user thread has now. `None` also if the caller is a kernel
/// thread.
pub fn create_forked(
    id: usize,
    entry: fn(usize) -> !,
    arg: usize,
    aspace: Arc<AddressSpace>,
) -> Option<Arc<Thread>> {
    let thread = create(id, entry, arg, Some(aspace))?;
    // Masked: the registers are the calling thread's throughout, and no switch comes between.
    crate::irq::without_interrupts(|| {
        // Only a user thread's registers are its own.
        current()?.fp.as_ref()?;
        // SAFETY: the new thread's block, which nothing else can reach before it is returned.
        let state = unsafe { &mut **thread.fp.as_ref()?.get() };
        // SAFETY: a valid, aligned state block of the layout `fp.s` expects. The kernel is
        // soft-float, so the registers still hold what the calling program left in them.
        unsafe { kcore_fp_save(&mut state.fp) };
        state.tpidr = read_sysreg!("tpidr_el0");
        Some(())
    })?;
    Some(thread)
}

pub fn current() -> Option<Arc<Thread>> {
    CURRENT[crate::cpu::id()].with(|c| c.clone())
}

/// Calls `f` with the calling thread; `None` before this CPU has one. In an interrupt handler that
/// is the thread it interrupted.
///
/// Takes only this CPU's own lock, and counts no reference: the count is shared with other CPUs.
/// `f` runs with interrupts masked and must not ask for the current thread again.
pub fn with_current<R>(f: impl FnOnce(&Thread) -> R) -> Option<R> {
    CURRENT[crate::cpu::id()].with(|c| c.as_deref().map(f))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchError {
    InterruptsEnabled,
    NoCurrentThread,
    /// The target is running (here or on another CPU).
    AlreadyRunning,
}

/// Switches this CPU to `next`; returns when the calling thread is switched back in.
/// Must be called with IRQs masked.
pub fn switch_to(next: Arc<Thread>) -> Result<(), SwitchError> {
    if !crate::irq::are_masked() {
        return Err(SwitchError::InterruptsEnabled);
    }
    let cpu = crate::cpu::id();
    let prev = CURRENT[cpu]
        .with(|c| c.clone())
        .ok_or(SwitchError::NoCurrentThread)?;
    if Arc::ptr_eq(&prev, &next) {
        return Ok(());
    }
    if next
        .running
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return Err(SwitchError::AlreadyRunning);
    }
    // Kernel mappings are identical in every address space, so TTBR0 can change here.
    let ttbr0 = next.aspace.with(|a| {
        a.as_ref()
            .map_or_else(crate::mm::kernel_ttbr0, |a| a.ttbr0())
    });
    if read_sysreg!("ttbr0_el1") != ttbr0 {
        set_ttbr0(ttbr0);
    }
    // SAFETY: the FP registers and TPIDR_EL0 belong to the thread this CPU is running
    // (`prev`), whose state block only this CPU touches; `next`'s block was acquired with its
    // `running` flag. The kernel never uses them, so they still hold `prev`'s values here.
    let (save, load) = unsafe {
        (
            prev.fp.as_ref().map(|fp| &mut **fp.get()),
            next.fp.as_ref().map(|fp| &**fp.get()),
        )
    };
    if let Some(state) = save {
        // SAFETY: a valid, aligned state block of the layout `fp.s` expects.
        unsafe { kcore_fp_save(&mut state.fp) };
        state.tpidr = read_sysreg!("tpidr_el0");
    }
    if let Some(state) = load {
        // SAFETY: as above.
        unsafe { kcore_fp_load(&state.fp) };
        write_sysreg!("tpidr_el0", state.tpidr);
    }
    let prev_ctx = prev.ctx.get();
    let next_ctx = next.ctx.get().cast_const();
    CURRENT[cpu].with(|c| *c = Some(next));
    LAST[cpu].with(|l| *l = Some(prev));
    // SAFETY: IRQs are masked and both contexts stay alive: `prev` is held in LAST until
    // `finish_switch`, `next` in CURRENT. This CPU owns `prev` (it is running it) and
    // acquired `next` through its `running` flag, so no other CPU touches either context.
    unsafe { kcore_context_switch(prev_ctx, next_ctx) };
    finish_switch();
    Ok(())
}

fn set_ttbr0(ttbr0: u64) {
    write_sysreg!("ttbr0_el1", ttbr0);
    // SAFETY: barrier only.
    unsafe { core::arch::asm!("isb", options(nostack, preserves_flags)) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceError {
    NoCurrentThread,
    /// The calling thread has no address space to replace.
    KernelThread,
}

/// Puts the calling user thread on the address space `new` and returns the one it had, for the
/// caller to drop. On an error nothing changes.
///
/// With IRQs masked the thread's reference and TTBR0_EL1 (root table and ASID in one write)
/// change together, so no switch sees one without the other; the ISB makes what follows use
/// the new tables. From then on this thread uses the old ones no more. Translations under the
/// old ASID may still be in TLBs; [`AddressSpace`]'s drop, once no thread holds it, removes
/// them from every CPU before its frames and its ASID can be used again.
pub fn replace_address_space(new: Arc<AddressSpace>) -> Result<Arc<AddressSpace>, ReplaceError> {
    crate::irq::without_interrupts(|| {
        let thread = current().ok_or(ReplaceError::NoCurrentThread)?;
        // Only user threads have an FP state block, and they keep their kind for life.
        if thread.fp.is_none() {
            return Err(ReplaceError::KernelThread);
        }
        let ttbr0 = new.ttbr0();
        let old = thread.aspace.with(|a| a.replace(new));
        set_ttbr0(ttbr0);
        old.ok_or(ReplaceError::KernelThread)
    })
}

/// Takes the calling user thread off its address space, onto the kernel's TTBR0, and returns it
/// for the caller to drop: a thread that ends lets go of the memory before anyone is told that
/// it has ended. It must not return to EL0 or touch user memory afterwards.
pub fn leave_address_space() -> Result<Arc<AddressSpace>, ReplaceError> {
    crate::irq::without_interrupts(|| {
        let thread = current().ok_or(ReplaceError::NoCurrentThread)?;
        let old = thread.aspace.with(Option::take);
        let old = old.ok_or(ReplaceError::KernelThread)?;
        set_ttbr0(crate::mm::kernel_ttbr0());
        Ok(old)
    })
}

/// Zeroes the FP/SIMD registers, FPSR, FPCR and TPIDR_EL0 of the running user thread, as a new
/// program finds them. Does nothing for a kernel thread.
pub fn reset_user_registers() {
    // Masked, so that no switch saves the old values over the zeroed block in between.
    crate::irq::without_interrupts(|| {
        let Some(thread) = current() else { return };
        let Some(fp) = thread.fp.as_ref() else {
            return;
        };
        // SAFETY: the block of the thread this CPU is running, which only `switch_to` on
        // this CPU touches besides here; IRQs are masked, so it cannot run meanwhile.
        let state = unsafe { &mut **fp.get() };
        state.fp = UserFp::ZERO;
        state.tpidr = 0;
        // SAFETY: a valid, aligned state block of the layout `fp.s` expects. The kernel is
        // soft-float, so loading the registers disturbs nothing of its own.
        unsafe { kcore_fp_load(&state.fp) };
        write_sysreg!("tpidr_el0", 0);
    })
}

/// The FP/SIMD registers of the running user thread as its program left them; `None` for a kernel
/// thread.
///
/// The kernel can be preempted before and after, and other threads then use the registers. But
/// [`switch_to`] saves them for the thread it leaves and loads them for the one it goes to, so
/// whenever a user thread runs, also here in the kernel, they hold its own values. Masked, all are
/// read between two such switches.
pub fn user_fp() -> Option<UserFp> {
    crate::irq::without_interrupts(|| {
        current()?.fp.as_ref()?;
        let mut fp = UserFp::ZERO;
        // SAFETY: a valid, aligned block of the layout `fp.s` expects.
        unsafe { kcore_fp_save(&mut fp) };
        Some(fp)
    })
}

/// Gives the running user thread these FP/SIMD registers, for the reasons in [`user_fp`]. Any value
/// will do: EL0 can write the same. TPIDR_EL0 stays. Does nothing for a kernel thread.
pub fn set_user_fp(fp: &UserFp) {
    crate::irq::without_interrupts(|| {
        if current().is_some_and(|t| t.fp.is_some()) {
            // SAFETY: as in `user_fp`. The kernel is soft-float, so loading the registers
            // disturbs nothing of its own; the thread's block is written when it is switched out.
            unsafe { kcore_fp_load(fp) };
        }
    })
}

/// Gives the running user thread `value` in TPIDR_EL0, as it starts. EL0 can write any value
/// there and the kernel does not use it.
pub fn set_user_tls(value: u64) {
    // One instruction, before or after which a switch saves and restores the register.
    if current().is_some_and(|t| t.fp.is_some()) {
        write_sysreg!("tpidr_el0", value);
    }
}

/// Runs on the thread that was just switched in: releases the previous thread.
fn finish_switch() {
    let cpu = crate::cpu::id();
    if let Some(prev) = LAST[cpu].with(Option::take) {
        prev.running.store(false, Ordering::Release);
    }
}

/// Called by the trampoline on a new thread's first run (IRQs masked). `entry` arrives as
/// the integer `create` stored; it is converted back by looking it up, not by transmute.
#[unsafe(no_mangle)]
extern "C" fn kcore_thread_start(entry: usize, arg: usize) -> ! {
    finish_switch();
    let func = ENTRIES.with(|e| e.iter().find(|&&(addr, _)| addr == entry).map(|&(_, f)| f));
    crate::irq::enable();
    match func {
        Some(f) => f(arg),
        None => panic!("thread started with an unknown entry point {entry:#x}"),
    }
}
