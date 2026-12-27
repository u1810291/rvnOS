//! System power state via PSCI.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use fdt::Fdt;
use kcore::psci::{self, Conduit};
use kcore::sync::BootCell;

use crate::sched::{self, PRIO_HIGH};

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

/// What to do once the devices are stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Off,
    Reset,
}

impl Action {
    fn run(self) -> ! {
        match self {
            Self::Off => off(),
            Self::Reset => reset(),
        }
    }
}

/// The power thread's `Tid` + 1 (0: none). Atomics only, so the key interrupt can read it.
static THREAD: AtomicUsize = AtomicUsize::new(0);
/// The request in progress: 0 none, else the counter value it came at << 2 | 1 (off) or 2
/// (reset). One word, so whoever loses the race for it also sees when the winner came.
static REQUEST: AtomicU64 = AtomicU64::new(0);
/// A repeat this soon after the first request is the same press (a button's contacts bounce for
/// milliseconds), not a decision to give up on the disks.
const REPEAT_MS: u64 = 1000;
/// `shutdown.stall`: the thread hangs before touching devices (test hook for the second-request
/// path). Stored at start so nothing is parsed during shutdown.
static STALL: AtomicBool = AtomicBool::new(false);

/// Spawns the thread that powers the machine off in order: disks made durable and drivers
/// stopped before PSCI. Needs the scheduler; without it every request acts at once.
pub fn start(stall: bool) {
    STALL.store(stall, Ordering::Relaxed);
    match sched::spawn(0, PRIO_HIGH, "power", thread, 0) {
        Some(tid) => THREAD.store(tid + 1, Ordering::Release),
        None => {
            kprintln!("power: cannot start the power thread; power-off will not wait for devices")
        }
    }
}

fn thread(_: usize) {
    // The request is checked before every park: an unpark that came first is not lost.
    let action = loop {
        match REQUEST.load(Ordering::Acquire) & 3 {
            1 => break Action::Off,
            2 => break Action::Reset,
            _ => sched::park(),
        }
    };
    if STALL.load(Ordering::Relaxed) {
        kprintln!("power: stalled (shutdown.stall)");
        loop {
            sched::sleep_ms(1000);
        }
    }
    kprintln!("power: shutting down");
    crate::devices::shutdown();
    action.run()
}

/// Asks for `action` once the devices are stopped. Safe in interrupt context: atomics and
/// `unpark` only. A second request, more than [`REPEAT_MS`] after the first, acts at once: that
/// is the way out when a driver hangs.
pub fn request(action: Action) {
    let code = match action {
        Action::Off => 1,
        Action::Reset => 2,
    };
    let tid = THREAD.load(Ordering::Acquire);
    if tid == 0 {
        action.run();
    }
    let now = kcore::timer::counter();
    // One compare-exchange decides which CPU is first.
    match REQUEST.compare_exchange(0, now << 2 | code, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => sched::unpark(tid - 1),
        Err(first)
            if now.saturating_sub(first >> 2) < kcore::timer::frequency() * REPEAT_MS / 1000 =>
        {
            kprintln!("power: already shutting down");
        }
        Err(_) => {
            kprintln!("power: second request, not waiting for devices");
            action.run();
        }
    }
}

/// For threads: asks for `action` and waits for it to happen.
pub fn shutdown(action: Action) -> ! {
    request(action);
    loop {
        sched::sleep_ms(1000);
    }
}
