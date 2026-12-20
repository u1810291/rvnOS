//! ARM PrimeCell Real Time Clock (PL031): a 32-bit seconds counter with a match interrupt.
//! Register map: PL031 Technical Reference Manual (DDI 0224), §3.3. On QEMU `virt` it counts
//! seconds since the Unix epoch, seeded from the host clock. (The Pixel's RTC lives in the
//! S2MPG10 PMIC instead; this driver is QEMU-only.)

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use mmio::Io;

const DR: usize = 0x000; // data (current count), read-only
const MR: usize = 0x004; // match
const CR: usize = 0x00c; // control: bit 0 = started
const IMSC: usize = 0x010; // interrupt mask set/clear: bit 0 = enabled
const RIS: usize = 0x014; // raw interrupt status
const ICR: usize = 0x01c; // interrupt clear

pub const PART_NUMBER: u16 = 0x031;

pub struct Pl031<I> {
    io: I,
}

impl<I: Io> Pl031<I> {
    /// Checks the PrimeCell ID; starts the counter if firmware left it stopped.
    pub fn new(io: I) -> Result<Self, &'static str> {
        amba::expect(&io, PART_NUMBER)?;
        if io.read32(CR) & 1 == 0 {
            io.write32(CR, 1);
        }
        Ok(Self { io })
    }

    pub fn seconds(&self) -> u32 {
        self.io.read32(DR)
    }

    /// Raises the interrupt when the counter equals `seconds`.
    pub fn set_alarm(&self, seconds: u32) {
        self.io.write32(ICR, 1);
        self.io.write32(MR, seconds);
        self.io.write32(IMSC, 1);
    }

    pub fn alarm_pending(&self) -> bool {
        self.io.read32(RIS) & 1 != 0
    }

    /// Acknowledges and disables the alarm (call from the interrupt handler).
    pub fn clear_alarm(&self) {
        self.io.write32(IMSC, 0);
        self.io.write32(ICR, 1);
    }
}

/// Calendar date and time (UTC) from Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: i64,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl DateTime {
    /// Proleptic Gregorian conversion (H. Hinnant's `civil_from_days`).
    pub fn from_unix(seconds: u64) -> Self {
        let days = (seconds / 86_400) as i64;
        let rem = seconds % 86_400;
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = yoe + era * 400 + i64::from(month <= 2);
        Self {
            year,
            month,
            day,
            hour: (rem / 3600) as u8,
            minute: (rem / 60 % 60) as u8,
            second: (rem % 60) as u8,
        }
    }
}

impl core::fmt::Display for DateTime {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::mock::MockIo;

    fn rtc() -> Pl031<MockIo> {
        let io = MockIo::new(0x1000);
        amba::fake_id(&io, PART_NUMBER, 1);
        Pl031::new(io).unwrap()
    }

    #[test]
    fn rejects_other_parts() {
        let io = MockIo::new(0x1000);
        amba::fake_id(&io, 0x061, 1);
        assert!(Pl031::new(io).is_err());
    }

    #[test]
    fn starts_a_stopped_counter_and_arms_alarm() {
        let rtc = rtc();
        assert_eq!(rtc.io.get(CR), 1);
        rtc.io.set(DR, 1_766_000_000);
        assert_eq!(rtc.seconds(), 1_766_000_000);
        rtc.set_alarm(1_766_000_002);
        assert_eq!(rtc.io.get(MR), 1_766_000_002);
        assert_eq!(rtc.io.get(IMSC), 1);
        rtc.clear_alarm();
        assert_eq!(rtc.io.get(IMSC), 0);
    }

    #[test]
    fn calendar_conversion() {
        assert_eq!(
            DateTime::from_unix(0).to_string(),
            "1970-01-01 00:00:00 UTC"
        );
        assert_eq!(
            DateTime::from_unix(951_782_400).to_string(),
            "2000-02-29 00:00:00 UTC"
        );
        assert_eq!(
            DateTime::from_unix(1_766_235_045).to_string(),
            "2025-12-20 12:50:45 UTC"
        );
        assert_eq!(
            DateTime::from_unix(4_107_542_399).to_string(),
            "2100-02-28 23:59:59 UTC"
        );
    }
}
