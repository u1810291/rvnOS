//! Wall-clock time from a PL031 RTC (QEMU virt). The Pixel's RTC is in its PMIC (later).
//!
//! The smallest [`Driver`]: copy it for a new device that has one interrupt.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};

use devgraph::ProbeError;
use kcore::resources::OwnedMmio;
use kcore::sync::IrqCell;
use pl031::{DateTime, Pl031};

use crate::devices::{Driver, DtDriver, Probe};
use crate::interrupts::{IrqHandler, Line};

pub struct Rtc {
    chip: Pl031<OwnedMmio>,
    line: Line,
    alarms: AtomicU64,
}

/// The RTC that tells the system's time: the first one bound.
static SYSTEM: IrqCell<Option<Arc<Rtc>>> = IrqCell::new(None);

impl DtDriver for Rtc {
    fn probe(p: &Probe) -> Result<Arc<Self>, ProbeError> {
        let rtc = Arc::new(Rtc {
            chip: Pl031::new(p.claim_owned(0)?).map_err(ProbeError::Failed)?,
            line: p.irq(0)?,
            alarms: AtomicU64::new(0),
        });
        rtc.line.attach(rtc.clone())?;
        kprintln!(
            "  rtc        : {}",
            DateTime::from_unix(u64::from(rtc.chip.seconds()))
        );
        SYSTEM.with(|s| {
            s.get_or_insert_with(|| rtc.clone());
        });
        Ok(rtc)
    }
}

impl Driver for Rtc {
    fn remove(&self) -> Result<(), &'static str> {
        self.line.release().map_err(|e| e.as_str())?;
        self.chip.clear_alarm();
        // Dropped outside the lock: it may be the last reference but the caller's.
        let was_system = SYSTEM.with(|s| s.take_if(|rtc| core::ptr::eq(&**rtc, self)));
        drop(was_system);
        Ok(())
    }

    /// A masked alarm cannot fire into the next boot.
    fn shutdown(&self) {
        self.chip.clear_alarm();
    }
}

impl IrqHandler for Rtc {
    fn handle(&self) {
        self.chip.clear_alarm();
        self.alarms.fetch_add(1, Ordering::Relaxed);
    }
}

fn system() -> Option<Arc<Rtc>> {
    SYSTEM.with(|s| s.clone())
}

/// Seconds since the Unix epoch, if an RTC is bound.
pub fn now() -> Option<u32> {
    system().map(|rtc| rtc.chip.seconds())
}

/// Arms the alarm `seconds` from now; returns the target time.
pub fn alarm_in(seconds: u32) -> Option<u32> {
    let rtc = system()?;
    let target = rtc.chip.seconds().wrapping_add(seconds);
    rtc.chip.set_alarm(target);
    Some(target)
}

/// Alarms delivered since the RTC was bound.
pub fn alarms() -> u64 {
    system().map_or(0, |rtc| rtc.alarms.load(Ordering::Relaxed))
}
