//! Exception dispatch. `vectors.s` builds a [`TrapFrame`] and calls `kcore_exception_entry`.

use crate::sync::BootCell;

/// Registers saved on exception entry. Layout shared with `vectors.s`.
#[repr(C)]
#[derive(Debug)]
pub struct TrapFrame {
    pub x: [u64; 31],
    pub elr: u64,
    pub spsr: u64,
    pub esr: u64,
    pub far: u64,
    _reserved: u64,
}

const _: () = assert!(core::mem::size_of::<TrapFrame>() == 288);

/// Exception Syndrome Register value (Arm ARM D23.2.41, ESR_EL1).
#[derive(Debug, Clone, Copy)]
pub struct Esr(pub u64);

pub const EC_UNKNOWN: u8 = 0x00;
pub const EC_SVC64: u8 = 0x15;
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

    pub fn brk_immediate(self) -> Option<u16> {
        (self.class() == EC_BRK64).then_some(self.iss() as u16)
    }

    pub fn class_name(self) -> &'static str {
        match self.class() {
            EC_UNKNOWN => "unknown/undefined instruction",
            EC_SVC64 => "SVC (AArch64)",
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

static SYNC_HANDLER: BootCell<SyncHandler> = BootCell::new();
static IRQ_HANDLER: BootCell<IrqHandler> = BootCell::new();

pub fn set_sync_handler(handler: SyncHandler) {
    SYNC_HANDLER.set(handler);
}

pub fn set_irq_handler(handler: IrqHandler) {
    IRQ_HANDLER.set(handler);
}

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
            if SYNC_HANDLER.get().is_some_and(|handler| handler(frame)) {
                return;
            }
            fatal(kind, frame)
        }
        5 => match IRQ_HANDLER.get() {
            Some(handler) => handler(frame),
            None => fatal(kind, frame),
        },
        _ => fatal(kind, frame),
    }
}

fn fatal(kind: u64, frame: &TrapFrame) -> ! {
    let esr = Esr(frame.esr);
    panic!(
        "unhandled exception: {} — {} (EC {:#04x}, ISS {:#x})\n  ELR {:#018x}  FAR {:#018x}  SPSR {:#x}\n  x0 {:#x}  x1 {:#x}  x29 {:#x}  x30 {:#x}",
        VECTOR_NAMES.get(kind as usize).copied().unwrap_or("?"),
        esr.class_name(),
        esr.class(),
        esr.iss(),
        frame.elr,
        frame.far,
        frame.spsr,
        frame.x[0],
        frame.x[1],
        frame.x[29],
        frame.x[30],
    )
}
