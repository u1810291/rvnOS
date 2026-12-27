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
use core::sync::atomic::{AtomicBool, Ordering};

use crate::mm::{AddressSpace, KernelStack};
use crate::smp::MAX_CPUS;
use crate::sync::IrqCell;

#[repr(C)]
#[derive(Default)]
struct Context {
    x19_x30: [u64; 12],
    sp: u64,
}

const _: () = assert!(core::mem::size_of::<Context>() == 104);

/// State of a user thread that only needs to move when the CPU switches between user threads:
/// FP/SIMD (q0..q31, FPSR, FPCR; layout shared with `fp.s`, the kernel is soft-float and never
/// touches them) and TPIDR_EL0, which EL0 writes and the kernel does not use.
#[repr(C, align(16))]
struct FpState {
    q: [u128; 32],
    fpsr: u64,
    fpcr: u64,
    tpidr: u64,
}

const _: () = assert!(core::mem::size_of::<FpState>() == 544);

pub struct Thread {
    ctx: UnsafeCell<Context>,
    /// FP/SIMD registers and TPIDR_EL0, for user threads only (zero at creation: nothing
    /// leaks between processes). Accessed under the same ownership rule as `ctx`.
    fp: Option<UnsafeCell<alloc::boxed::Box<FpState>>>,
    running: AtomicBool,
    /// `None` for a context adopted from boot (it runs on the CPU's boot stack).
    _stack: Option<KernelStack>,
    /// User address space (`None`: kernel thread, runs on the empty kernel TTBR0).
    /// Holding the `Arc` keeps the tables alive while the thread can still run.
    aspace: Option<Arc<AddressSpace>>,
    id: usize,
}

// SAFETY: `ctx` is written only by `switch_to` on the CPU that is switching this thread out
// (it holds the `running` flag) and read only when switching it in (after the flag was
// acquired by compare-and-swap); the flag's acquire/release orders those accesses.
unsafe impl Sync for Thread {}
// SAFETY: as above; the stack frames are plain owned memory.
unsafe impl Send for Thread {}

impl Thread {
    /// The thread's kernel stack (`None` for a context adopted from boot).
    pub fn stack(&self) -> Option<&KernelStack> {
        self._stack.as_ref()
    }

    pub fn id(&self) -> usize {
        self.id
    }

    pub fn address_space(&self) -> Option<&Arc<AddressSpace>> {
        self.aspace.as_ref()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
}

unsafe extern "C" {
    fn kcore_context_switch(prev: *mut Context, next: *const Context);
    fn kcore_thread_trampoline();
    fn kcore_fp_save(state: *mut FpState);
    fn kcore_fp_load(state: *const FpState);
}

/// Thread running on each CPU, and the one just switched away from (until finished).
static CURRENT: [IrqCell<Option<Arc<Thread>>>; MAX_CPUS] = [const { IrqCell::new(None) }; MAX_CPUS];
static LAST: [IrqCell<Option<Arc<Thread>>>; MAX_CPUS] = [const { IrqCell::new(None) }; MAX_CPUS];
/// Entry functions by address, so the trampoline gets a typed `fn` back without transmute.
type EntryTable = alloc::vec::Vec<(usize, fn(usize) -> !)>;
static ENTRIES: IrqCell<EntryTable> = IrqCell::new(alloc::vec::Vec::new());

/// Makes the context already executing on this CPU a thread (boot code, secondary idle
/// loop). Fails if this CPU already has a current thread.
pub fn adopt_current(id: usize) -> Option<Arc<Thread>> {
    let cpu = crate::cpu::id();
    let t = Arc::new(Thread {
        ctx: UnsafeCell::new(Context::default()),
        fp: None,
        running: AtomicBool::new(true),
        _stack: None,
        aspace: None,
        id,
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
                q: [0; 32],
                fpsr: 0,
                fpcr: 0,
                tpidr: 0,
            }))
        }),
        running: AtomicBool::new(false),
        _stack: Some(stack),
        aspace,
        id,
    }))
}

pub fn current() -> Option<Arc<Thread>> {
    CURRENT[crate::cpu::id()].with(|c| c.clone())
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
    let ttbr0 = next
        .aspace
        .as_ref()
        .map_or_else(crate::mm::kernel_ttbr0, |a| a.ttbr0());
    if read_sysreg!("ttbr0_el1") != ttbr0 {
        write_sysreg!("ttbr0_el1", ttbr0);
        // SAFETY: barrier only.
        unsafe { core::arch::asm!("isb", options(nostack, preserves_flags)) };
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
        unsafe { kcore_fp_save(state) };
        state.tpidr = read_sysreg!("tpidr_el0");
    }
    if let Some(state) = load {
        // SAFETY: as above.
        unsafe { kcore_fp_load(state) };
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
