//! Exception dispatch. `vectors.s` builds a [`TrapFrame`] and calls `kcore_exception_entry`.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::mm::Resolved;
use crate::sync::BootCell;

/// Registers saved on exception entry. Layout shared with `vectors.s`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct TrapFrame {
    pub x: [u64; 31],
    pub elr: u64,
    pub spsr: u64,
    pub esr: u64,
    pub far: u64,
    /// EL0 stack pointer of the interrupted thread.
    pub sp_el0: u64,
}

const _: () = assert!(core::mem::size_of::<TrapFrame>() == 288);

/// SPSR_EL1 for entering a program: EL0t, AArch64, no interrupt masked, flags clear (Arm ARM,
/// SPSR_EL1).
pub const SPSR_EL0T: u64 = 0;

impl TrapFrame {
    /// Makes the return from this frame start a program: at `entry` with stack `sp`, `arg0` and
    /// `arg1` in x0 and x1, every other general register zero, at EL0.
    pub fn start_user(&mut self, entry: u64, sp: u64, arg0: u64, arg1: u64) {
        self.x = [0; 31];
        self.x[0] = arg0;
        self.x[1] = arg1;
        self.elr = entry;
        self.sp_el0 = sp;
        self.spsr = SPSR_EL0T;
    }
}

/// Exception Syndrome Register value (Arm ARM D23.2.41, ESR_EL1).
#[derive(Debug, Clone, Copy)]
pub struct Esr(pub u64);

pub const EC_UNKNOWN: u8 = 0x00;
pub const EC_SVC64: u8 = 0x15;
pub const EC_SYSREG: u8 = 0x18;
pub const EC_IABT_LOWER: u8 = 0x20;
pub const EC_IABT_CURRENT: u8 = 0x21;
pub const EC_PC_ALIGN: u8 = 0x22;
pub const EC_DABT_LOWER: u8 = 0x24;
pub const EC_DABT_CURRENT: u8 = 0x25;
pub const EC_SP_ALIGN: u8 = 0x26;
pub const EC_SERROR: u8 = 0x2f;
pub const EC_BRK64: u8 = 0x3c;

impl Esr {
    pub fn class(self) -> u8 {
        ((self.0 >> 26) & 0x3f) as u8
    }

    pub fn iss(self) -> u32 {
        (self.0 & 0x01ff_ffff) as u32
    }

    /// Whether FAR_EL1 holds a valid faulting address for this exception (aborts and
    /// alignment faults); for other classes its value is UNKNOWN.
    pub fn far_valid(self) -> bool {
        matches!(
            self.class(),
            EC_IABT_LOWER
                | EC_IABT_CURRENT
                | EC_DABT_LOWER
                | EC_DABT_CURRENT
                | EC_PC_ALIGN
                | EC_SP_ALIGN
        )
    }

    pub fn brk_immediate(self) -> Option<u16> {
        (self.class() == EC_BRK64).then_some(self.iss() as u16)
    }

    pub fn class_name(self) -> &'static str {
        match self.class() {
            EC_UNKNOWN => "unknown/undefined instruction",
            EC_SVC64 => "SVC (AArch64)",
            EC_SYSREG => "trapped system register access or system instruction",
            EC_IABT_LOWER | EC_IABT_CURRENT => "instruction abort",
            EC_PC_ALIGN => "PC alignment fault",
            EC_DABT_LOWER | EC_DABT_CURRENT => "data abort",
            EC_SP_ALIGN => "SP alignment fault",
            EC_SERROR => "SError",
            EC_BRK64 => "BRK (AArch64)",
            _ => "other",
        }
    }
}

/// Returns `true` if it handled the synchronous exception (and adjusted `frame.elr`).
pub type SyncHandler = fn(&mut TrapFrame) -> bool;
pub type IrqHandler = fn(&mut TrapFrame);
/// An SVC from EL0: read arguments from the frame, write the result to `frame.x[0]`.
pub type SyscallHandler = fn(&mut TrapFrame);
/// Why [`UserFaultHandler`] is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserFault {
    /// The exception the syndrome in the frame describes.
    Exception,
    /// A write the program may make needed a copy of a shared page, and there was no memory.
    OutOfMemory,
}

/// Any other synchronous exception from EL0, except the copy-on-write faults that are resolved
/// here. Must not return to the faulting code.
pub type UserFaultHandler = fn(&mut TrapFrame, UserFault) -> !;
/// Runs just before every return to EL0, with IRQs masked, and may change where that goes (e.g. to
/// act on a pending kill or signal). Must return with them masked.
pub type UserReturnHook = fn(&mut TrapFrame);

static SYNC_HANDLER: BootCell<SyncHandler> = BootCell::new();
static IRQ_HANDLER: BootCell<IrqHandler> = BootCell::new();
static SYSCALL_HANDLER: BootCell<SyscallHandler> = BootCell::new();
static USER_FAULT_HANDLER: BootCell<UserFaultHandler> = BootCell::new();
static USER_RETURN_HOOK: BootCell<UserReturnHook> = BootCell::new();

pub fn set_syscall_handler(handler: SyscallHandler) {
    SYSCALL_HANDLER.set(handler);
}

pub fn set_user_fault_handler(handler: UserFaultHandler) {
    USER_FAULT_HANDLER.set(handler);
}

pub fn set_user_return_hook(hook: UserReturnHook) {
    USER_RETURN_HOOK.set(hook);
}

pub fn set_sync_handler(handler: SyncHandler) {
    SYNC_HANDLER.set(handler);
}

pub fn set_irq_handler(handler: IrqHandler) {
    IRQ_HANDLER.set(handler);
}

/// Bytes of each CPU's overflow stack (`vectors.s` hard-codes the shift).
pub const OVERFLOW_STACK_SIZE: usize = 1 << 15;

#[repr(C, align(16))]
struct OverflowStacks([[u8; OVERFLOW_STACK_SIZE]; crate::smp::MAX_CPUS]);

/// Where `vectors.s` runs the report when a kernel stack overflows into its guard.
#[unsafe(no_mangle)]
static mut KCORE_OVERFLOW_STACKS: OverflowStacks =
    OverflowStacks([[0; OVERFLOW_STACK_SIZE]; crate::smp::MAX_CPUS]);

/// The pseudo exception kind `vectors.s` passes for an overflow.
const KIND_STACK_OVERFLOW: u64 = 16;

const VECTOR_NAMES: [&str; 16] = [
    "sync (SP_EL0)",
    "IRQ (SP_EL0)",
    "FIQ (SP_EL0)",
    "SError (SP_EL0)",
    "sync",
    "IRQ",
    "FIQ",
    "SError",
    "sync from EL0/AArch64",
    "IRQ from EL0/AArch64",
    "FIQ from EL0/AArch64",
    "SError from EL0/AArch64",
    "sync from EL0/AArch32",
    "IRQ from EL0/AArch32",
    "FIQ from EL0/AArch32",
    "SError from EL0/AArch32",
];

#[unsafe(no_mangle)]
extern "C" fn kcore_exception_entry(kind: u64, frame: &mut TrapFrame) {
    match kind {
        4 => {
            if crate::user::fixup_copy_fault(frame) {
                return;
            }
            if SYNC_HANDLER.get().is_some_and(|handler| handler(frame)) {
                return;
            }
            fatal(kind, frame)
        }
        5 => match IRQ_HANDLER.get() {
            Some(handler) => handler(frame),
            None => fatal(kind, frame),
        },
        // From EL0 (AArch64).
        8 => {
            match (
                Esr(frame.esr).class(),
                SYSCALL_HANDLER.get(),
                USER_FAULT_HANDLER.get(),
            ) {
                (EC_SVC64, Some(syscall), _) => syscall(frame),
                (_, _, Some(fault)) => match crate::user::resolve_user_fault(frame) {
                    Resolved::Yes => {}
                    Resolved::NotOurs => fault(frame, UserFault::Exception),
                    Resolved::OutOfMemory => fault(frame, UserFault::OutOfMemory),
                },
                _ => fatal(kind, frame),
            }
            before_user_return(frame);
        }
        9 => {
            match IRQ_HANDLER.get() {
                Some(handler) => handler(frame),
                None => fatal(kind, frame),
            }
            before_user_return(frame);
        }
        KIND_STACK_OVERFLOW => stack_overflow(frame),
        _ => fatal(kind, frame),
    }
}

fn before_user_return(frame: &mut TrapFrame) {
    if let Some(hook) = USER_RETURN_HOOK.get() {
        hook(frame);
    }
}

/// A kernel stack ran into its guard (`vectors.s` found the stack pointer there; x0 of the
/// frame holds it, x0 and x1 themselves are lost). Never returns.
fn stack_overflow(frame: &TrapFrame) -> ! {
    use crate::mm::kstack;
    let sp = frame.x[0];
    let slot = (sp - kstack::BASE) / kstack::SLOT;
    let base = kstack::BASE + slot * kstack::SLOT;
    let esr = Esr(frame.esr);
    panic!(
        "KERNEL STACK OVERFLOW on cpu {}: sp {:#018x} is {} bytes below the stack of slot {} (stack {:#018x}..{:#018x}, guard below it)\n  {} (EC {:#04x}, ISS {:#x})  ELR {:#018x}  FAR {:#018x}  SPSR {:#x}\n  x29 {:#x}  x30 {:#x}  (x0 and x1 are not preserved)",
        crate::cpu::id(),
        sp,
        base + kstack::SLOT / 2 - sp,
        slot,
        base + kstack::SLOT / 2,
        base + kstack::SLOT,
        esr.class_name(),
        esr.class(),
        esr.iss(),
        frame.elr,
        frame.far,
        frame.spsr,
        frame.x[29],
        frame.x[30],
    )
}

const FRAME_WORDS: usize = core::mem::size_of::<TrapFrame>() / 8;
static FATAL_WORDS: [AtomicU64; FRAME_WORDS] = [const { AtomicU64::new(0) }; FRAME_WORDS];
static FATAL_KIND: AtomicU64 = AtomicU64::new(0);
static FATAL_VALID: AtomicBool = AtomicBool::new(false);

/// The trap frame of the exception that ended in a panic, for the panic report: all of
/// x0-x30, SP_EL0, ELR, SPSR, ESR and FAR, which the panic message alone cannot carry.
#[derive(Debug, Clone, Copy)]
pub struct FatalFrame {
    /// Vector number (index into the vector names).
    pub kind: u64,
    pub x: [u64; 31],
    pub elr: u64,
    pub spsr: u64,
    pub esr: u64,
    pub far: u64,
    pub sp_el0: u64,
}

impl FatalFrame {
    pub fn vector_name(&self) -> &'static str {
        VECTOR_NAMES.get(self.kind as usize).copied().unwrap_or("?")
    }
}

/// The frame saved by [`fatal`], if the panic came from an unhandled exception.
pub fn fatal_frame() -> Option<FatalFrame> {
    if !FATAL_VALID.load(Ordering::Acquire) {
        return None;
    }
    let w = |i: usize| FATAL_WORDS[i].load(Ordering::Relaxed);
    let mut x = [0; 31];
    for (i, r) in x.iter_mut().enumerate() {
        *r = w(i);
    }
    Some(FatalFrame {
        kind: FATAL_KIND.load(Ordering::Relaxed),
        x,
        elr: w(31),
        spsr: w(32),
        esr: w(33),
        far: w(34),
        sp_el0: w(35),
    })
}

/// Copies `frame` where the panic report can find it. Plain stores only (this may run before
/// the MMU is on, when exclusive accesses are not allowed); the first fatal exception wins.
fn record_fatal(kind: u64, frame: &TrapFrame) {
    if FATAL_VALID.load(Ordering::Relaxed) {
        return;
    }
    for (i, r) in frame.x.iter().enumerate() {
        FATAL_WORDS[i].store(*r, Ordering::Relaxed);
    }
    FATAL_WORDS[31].store(frame.elr, Ordering::Relaxed);
    FATAL_WORDS[32].store(frame.spsr, Ordering::Relaxed);
    FATAL_WORDS[33].store(frame.esr, Ordering::Relaxed);
    FATAL_WORDS[34].store(frame.far, Ordering::Relaxed);
    FATAL_WORDS[35].store(frame.sp_el0, Ordering::Relaxed);
    FATAL_KIND.store(kind, Ordering::Relaxed);
    FATAL_VALID.store(true, Ordering::Release);
}

fn fatal(kind: u64, frame: &TrapFrame) -> ! {
    record_fatal(kind, frame);
    let esr = Esr(frame.esr);
    panic!(
        "unhandled exception: {} — {} (EC {:#04x}, ISS {:#x})",
        VECTOR_NAMES.get(kind as usize).copied().unwrap_or("?"),
        esr.class_name(),
        esr.class(),
        esr.iss(),
    )
}
