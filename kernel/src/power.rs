//! System power state via PSCI.

use fdt::Fdt;
use kcore::psci::{self, Conduit};
use kcore::sync::BootCell;

static CONDUIT: BootCell<Conduit> = BootCell::new();
static OFF_ON_PANIC: BootCell<bool> = BootCell::new();

pub fn init(fdt: &Fdt, off_on_panic: bool) {
    OFF_ON_PANIC.set(off_on_panic);
    let node = fdt.find_compatible(&["arm,psci-1.0", "arm,psci-0.2", "arm,psci"]);
    let conduit = match node.and_then(|n| n.prop_str("method")) {
        Some("smc") => Conduit::Smc,
        Some("hvc") => Conduit::Hvc,
        _ => {
            kprintln!("  psci       : none (poweroff/reboot will halt)");
            return;
        }
    };
    let (major, minor) = psci::version(conduit);
    kprintln!("  psci       : v{major}.{minor} via {conduit:?}");
    CONDUIT.set(conduit);
}

pub fn conduit() -> Option<Conduit> {
    CONDUIT.get().copied()
}

pub fn available() -> bool {
    CONDUIT.get().is_some()
}

pub fn off() -> ! {
    if let Some(&conduit) = CONDUIT.get() {
        kprintln!("power: PSCI SYSTEM_OFF");
        psci::system_off(conduit)
    }
    kprintln!("power: no PSCI, halting");
    kcore::cpu::halt()
}

pub fn reset() -> ! {
    if let Some(&conduit) = CONDUIT.get() {
        kprintln!("power: PSCI SYSTEM_RESET");
        psci::system_reset(conduit)
    }
    kprintln!("power: no PSCI, halting");
    kcore::cpu::halt()
}

/// In test runs a panic powers off so the harness sees the result immediately; otherwise the
/// CPU halts with the message on the console.
pub fn panic_action() -> ! {
    if OFF_ON_PANIC.get() == Some(&true) {
        off()
    }
    kcore::cpu::halt()
}
