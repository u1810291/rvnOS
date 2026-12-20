//! Wall-clock time from a PL031 RTC (QEMU virt). The Pixel's RTC is in its PMIC (later).

use devgraph::ProbeError;
use kcore::sync::{BootCell, IrqCell};
use mmio::MmioRegion;
use pl031::{DateTime, Pl031};

use crate::devices::Probe;

static RTC: BootCell<Pl031<MmioRegion>> = BootCell::new();
static ALARMS: IrqCell<u64> = IrqCell::new(0);

pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    let rtc = Pl031::new(p.claim(0)?).map_err(ProbeError::Failed)?;
    kprintln!(
        "  rtc        : {}",
        DateTime::from_unix(u64::from(rtc.seconds()))
    );
    RTC.set(rtc);
    crate::interrupts::register_irq(p.node, 0, on_alarm)?;
    Ok(())
}

fn on_alarm() {
    if let Some(rtc) = RTC.get() {
        rtc.clear_alarm();
    }
    ALARMS.with(|n| *n += 1);
}

/// Seconds since the Unix epoch, if an RTC is bound.
pub fn now() -> Option<u32> {
    RTC.get().map(Pl031::seconds)
}

/// Arms the alarm `seconds` from now; returns the target time.
pub fn alarm_in(seconds: u32) -> Option<u32> {
    let rtc = RTC.get()?;
    let target = rtc.seconds().wrapping_add(seconds);
    rtc.set_alarm(target);
    Some(target)
}

pub fn alarms() -> u64 {
    ALARMS.with(|n| *n)
}
