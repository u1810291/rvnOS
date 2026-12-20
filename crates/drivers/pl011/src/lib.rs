//! ARM PrimeCell UART (PL011), the QEMU `virt` console.
//!
//! Register map: ARM PrimeCell UART (PL011) Technical Reference Manual, DDI 0183, §3.2–3.3.
//! Line settings (baud, format) are inherited from firmware: QEMU needs none, and changing them
//! needs the UART reference clock, which the kernel does not manage yet.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use hal::console::Console;
use mmio::Io;

const DR: usize = 0x000;
const FR: usize = 0x018;
const CR: usize = 0x030;

const FR_RXFE: u32 = 1 << 4;
const FR_TXFF: u32 = 1 << 5;
const CR_UARTEN: u32 = 1 << 0;
const CR_TXE: u32 = 1 << 8;
const CR_RXE: u32 = 1 << 9;

/// Polls of a full TX FIFO before a byte is dropped.
pub const DEFAULT_SPIN_LIMIT: u32 = 1_000_000;

pub struct Pl011<I> {
    io: I,
    spin_limit: u32,
}

impl<I: Io> Pl011<I> {
    pub fn new(io: I) -> Self {
        Self {
            io,
            spin_limit: DEFAULT_SPIN_LIMIT,
        }
    }

    pub fn with_spin_limit(mut self, limit: u32) -> Self {
        self.spin_limit = limit;
        self
    }

    /// Turns on the UART, transmitter and receiver, keeping every other control bit.
    pub fn enable(&self) {
        let cr = self.io.read32(CR);
        self.io.write32(CR, cr | CR_UARTEN | CR_TXE | CR_RXE);
    }

    /// Sends one byte; `false` if the TX FIFO stayed full for the whole spin limit.
    pub fn put(&self, byte: u8) -> bool {
        for _ in 0..self.spin_limit {
            if self.io.read32(FR) & FR_TXFF == 0 {
                self.io.write32(DR, u32::from(byte));
                return true;
            }
        }
        false
    }

    pub fn get(&self) -> Option<u8> {
        if self.io.read32(FR) & FR_RXFE != 0 {
            None
        } else {
            Some(self.io.read32(DR) as u8)
        }
    }
}

impl<I: Io> Console for Pl011<I> {
    fn write_bytes(&self, bytes: &[u8]) {
        for &b in bytes {
            if (b == b'\n' && !self.put(b'\r')) || !self.put(b) {
                return;
            }
        }
    }

    fn read_byte(&self) -> Option<u8> {
        self.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::mock::MockIo;

    #[test]
    fn writes_translate_newlines() {
        let uart = Pl011::new(MockIo::new(0x1000));
        uart.write_bytes(b"a\n");
        assert_eq!(
            uart.io.writes(),
            [(DR, b'a'.into()), (DR, b'\r'.into()), (DR, b'\n'.into())]
        );
    }

    #[test]
    fn waits_while_tx_fifo_full() {
        let uart = Pl011::new(MockIo::new(0x1000));
        uart.io.script_reads(FR, [FR_TXFF.into(), FR_TXFF.into()]);
        assert!(uart.put(b'x'));
        assert_eq!(uart.io.reads_of(FR), 3);
        assert_eq!(uart.io.writes(), [(DR, b'x'.into())]);
    }

    #[test]
    fn gives_up_instead_of_hanging() {
        let uart = Pl011::new(MockIo::new(0x1000)).with_spin_limit(10);
        uart.io.set(FR, FR_TXFF.into());
        uart.write_bytes(b"lost");
        assert!(uart.io.writes().is_empty());
        assert_eq!(
            uart.io.reads_of(FR),
            10,
            "stops after the first dropped byte"
        );
    }

    #[test]
    fn enable_preserves_other_control_bits() {
        let uart = Pl011::new(MockIo::new(0x1000));
        uart.io.set(CR, 1 << 14); // RTSEn, set by firmware
        uart.enable();
        assert_eq!(
            uart.io.get(CR) as u32,
            (1 << 14) | CR_UARTEN | CR_TXE | CR_RXE
        );
    }

    #[test]
    fn reads_only_when_rx_fifo_not_empty() {
        let uart = Pl011::new(MockIo::new(0x1000));
        uart.io.set(FR, FR_RXFE.into());
        assert_eq!(uart.get(), None);
        uart.io.set(FR, 0);
        uart.io.set(DR, 0x141); // error bits above the data byte are discarded
        assert_eq!(uart.get(), Some(0x41));
    }
}
