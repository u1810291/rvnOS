//! Worked example of a driver crate. Start a new driver by copying this directory.
//!
//! The device below is made up for this example: it is not real hardware and the register map
//! is defined here, not in any datasheet. A real driver must cite its source (datasheet,
//! specification, or code at a pinned revision) for every register, bit and timing, and mark
//! facts it could not verify as unverified (project rule: every hardware fact needs a source).
//!
//! The shape every driver crate follows (docs/driver-framework/DRIVER-GUIDE.md):
//! * `#![forbid(unsafe_code)]`: the crate reaches hardware only through [`mmio::Io`];
//! * the driver is generic over `Io`, so host tests run it against `MockIo`;
//! * `new` verifies the device identity before touching anything else, and returns an error
//!   (not a panic) for a device it does not recognise;
//! * the kernel glue (`kernel/src/<name>.rs`) is a few lines: claim the register window,
//!   build the driver, register the interrupt handler.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use mmio::Io;

const ID: usize = 0x00; // read-only identity
const CTRL: usize = 0x04; // bit 0: counting; bit 1: interrupt enable
const LOAD: usize = 0x08; // value the counter restarts from
const VALUE: usize = 0x0c; // current count, read-only
const STATUS: usize = 0x10; // bit 0: expired; write 1 to clear

/// What `ID` reads on this made-up device.
pub const DEVICE_ID: u32 = 0x4558_4d50; // "EXMP"

const CTRL_RUN: u32 = 1 << 0;
const CTRL_IRQ: u32 = 1 << 1;
const STATUS_EXPIRED: u32 = 1 << 0;

/// Why a device was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The `ID` register did not hold [`DEVICE_ID`]; the value read is carried along.
    WrongDevice(u32),
    /// A count of zero would expire immediately and never run.
    ZeroCount,
}

pub struct CountdownTimer<I> {
    io: I,
}

impl<I: Io> CountdownTimer<I> {
    /// Checks the device identity, then leaves the timer stopped with its interrupt off.
    pub fn new(io: I) -> Result<Self, Error> {
        let id = io.read32(ID);
        if id != DEVICE_ID {
            return Err(Error::WrongDevice(id));
        }
        io.write32(CTRL, 0);
        io.write32(STATUS, STATUS_EXPIRED);
        Ok(Self { io })
    }

    /// Counts down from `count`; raises the interrupt when it reaches zero, if `irq`.
    pub fn start(&self, count: u32, irq: bool) -> Result<(), Error> {
        if count == 0 {
            return Err(Error::ZeroCount);
        }
        self.io.write32(LOAD, count);
        self.io
            .write32(CTRL, CTRL_RUN | if irq { CTRL_IRQ } else { 0 });
        Ok(())
    }

    pub fn stop(&self) {
        self.io.write32(CTRL, 0);
    }

    pub fn remaining(&self) -> u32 {
        self.io.read32(VALUE)
    }

    pub fn expired(&self) -> bool {
        self.io.read32(STATUS) & STATUS_EXPIRED != 0
    }

    /// Acknowledges the expiry (call from the interrupt handler); returns whether one was pending.
    pub fn acknowledge(&self) -> bool {
        let pending = self.expired();
        if pending {
            self.io.write32(STATUS, STATUS_EXPIRED);
        }
        pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::mock::MockIo;

    /// A register file with this device's one non-memory behaviour: a write of 1 to a STATUS
    /// bit clears it (the plain mock would store the 1 and read it back as "still expired").
    fn device() -> MockIo {
        let io = MockIo::new(0x100).on_write(|offset, value, regs| {
            if offset == STATUS {
                let kept = regs.get(&STATUS).copied().unwrap_or(0) & !value;
                regs.insert(STATUS, kept);
            }
        });
        io.set(ID, u64::from(DEVICE_ID));
        io
    }

    #[test]
    fn refuses_a_device_with_another_identity() {
        let io = MockIo::new(0x100);
        io.set(ID, 0x1234);
        assert_eq!(
            CountdownTimer::new(io).err(),
            Some(Error::WrongDevice(0x1234))
        );
    }

    #[test]
    fn identity_is_checked_before_anything_is_written() {
        let io = MockIo::new(0x100);
        let timer = CountdownTimer::new(&io);
        assert!(timer.is_err());
        assert!(
            io.writes().is_empty(),
            "a refused device must not be written"
        );
    }

    #[test]
    fn new_leaves_the_timer_stopped() {
        let io = device();
        io.set(CTRL, u64::from(CTRL_RUN));
        let _timer = CountdownTimer::new(&io).unwrap();
        assert_eq!(io.get(CTRL), 0);
    }

    #[test]
    fn start_loads_the_count_and_enables_the_interrupt() {
        let io = device();
        let timer = CountdownTimer::new(&io).unwrap();
        timer.start(500, true).unwrap();
        assert_eq!(io.get(LOAD), 500);
        assert_eq!(io.get(CTRL), u64::from(CTRL_RUN | CTRL_IRQ));
        timer.start(500, false).unwrap();
        assert_eq!(io.get(CTRL), u64::from(CTRL_RUN));
        timer.stop();
        assert_eq!(io.get(CTRL), 0);
    }

    #[test]
    fn a_zero_count_is_refused_without_touching_the_device() {
        let io = device();
        let timer = CountdownTimer::new(&io).unwrap();
        io.clear_log();
        assert_eq!(timer.start(0, true), Err(Error::ZeroCount));
        assert!(io.writes().is_empty());
    }

    #[test]
    fn acknowledge_clears_only_a_pending_expiry() {
        let io = device();
        let timer = CountdownTimer::new(&io).unwrap();
        assert!(!timer.acknowledge());
        io.clear_log();
        io.set(STATUS, u64::from(STATUS_EXPIRED));
        assert!(timer.expired());
        assert!(timer.acknowledge());
        assert!(!timer.expired(), "the expiry must be cleared");
        assert_eq!(io.writes(), vec![(STATUS, u64::from(STATUS_EXPIRED))]);
    }
}
