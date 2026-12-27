//! The boot console: whichever UART `/chosen/stdout-path` names.

use core::fmt::{self, Write};

use hal::console::{Console, Writer};
use kcore::sync::{BootCell, SpinLock};
use mmio::MmioRegion;
use pl011::Pl011;
use samsung_uart::SamsungUart;

pub enum EarlyConsole {
    Pl011(Pl011<MmioRegion>),
    Samsung(SamsungUart<MmioRegion>),
}

impl Console for EarlyConsole {
    fn write_bytes(&self, bytes: &[u8]) {
        match self {
            EarlyConsole::Pl011(u) => u.write_bytes(bytes),
            EarlyConsole::Samsung(u) => u.write_bytes(bytes),
        }
    }

    fn read_byte(&self) -> Option<u8> {
        match self {
            EarlyConsole::Pl011(u) => u.read_byte(),
            EarlyConsole::Samsung(u) => u.read_byte(),
        }
    }
}

static CONSOLE: BootCell<EarlyConsole> = BootCell::new();
/// Serialises output between CPUs so lines do not interleave mid-way.
static OUTPUT: SpinLock = SpinLock::new();

pub fn install(console: EarlyConsole) {
    CONSOLE.set(console);
}

pub fn kind() -> &'static str {
    match CONSOLE.get() {
        Some(EarlyConsole::Pl011(_)) => "pl011",
        Some(EarlyConsole::Samsung(u)) if u.fifo_enabled() => {
            "gs101-uart, FIFO mode, inherited config"
        }
        Some(EarlyConsole::Samsung(_)) => "gs101-uart, inherited config",
        None => "none",
    }
}

pub fn read_byte() -> Option<u8> {
    CONSOLE.get()?.read_byte()
}

/// Writes raw bytes (e.g. from user space) under the output lock.
pub fn write_bytes(bytes: &[u8]) {
    if let Some(console) = CONSOLE.get() {
        OUTPUT.with_reentrant(|| console.write_bytes(bytes));
    }
}

/// Releases the output lock whoever holds it. **Panic path only**, after the other CPUs were
/// told to stop: one of them may have halted in the middle of a print.
pub fn force_unlock() {
    OUTPUT.force_unlock();
}

/// Takes the output lock and never lets go, with interrupts masked (fault injection for the
/// panic report: a CPU that cannot be stopped and holds the console).
pub fn crashtest_hold_forever() -> ! {
    OUTPUT.with(|| {
        loop {
            core::hint::spin_loop();
        }
    })
}

/// Prints atomically with respect to other CPUs and this CPU's interrupt handlers. A panic
/// while this CPU is printing still gets its message out (re-entrant path).
pub fn print(args: fmt::Arguments<'_>) {
    if let Some(console) = CONSOLE.get() {
        OUTPUT.with_reentrant(|| {
            let _ = Writer(console).write_fmt(args);
        });
    }
}
