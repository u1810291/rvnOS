//! Samsung Exynos-family UART as used by Google GS101 (`compatible = "google,gs101-uart"`),
//! the Pixel 6 Pro debug console at 0x10a00000 (reached through USB-C SBU, track 1 §3.5).
//!
//! Interface facts (register offsets, bit positions, access width), all at Linux commit
//! 1e61db4fe7c3:
//! * offsets and bits: `include/linux/serial_s3c.h` (UFCON 0x08, UTRSTAT 0x10, UFSTAT 0x18,
//!   UTXH 0x20, URXH 0x24; UFCON.FIFOMODE bit 0; UTRSTAT.TXFE bit 1, RXDR bit 0;
//!   S5PV210 UFSTAT.TXFULL bit 24, RXFULL bit 8, RX count bits 7:0);
//! * GS101 needs 32-bit register access: `drivers/tty/serial/samsung_tty.c`,
//!   `gs101_serial_drv_data` has `.iotype = UPIO_MEM32`. [`mmio::Io`] only does 32/64-bit.
//!
//! This is an independent implementation of that interface, not a translation of the Linux
//! driver. Policy: inherit the bootloader's configuration (ABL prints on this UART); never
//! reprogram baud or FIFO settings, which would need the CMU/USI clock drivers.
//!
//! Status: unit-tested against a register model only. First hardware contact is experiment
//! E3 (Track 2 §11.2).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use hal::console::Console;
use mmio::Io;

const UFCON: usize = 0x08;
const UTRSTAT: usize = 0x10;
const UFSTAT: usize = 0x18;
const UTXH: usize = 0x20;
const URXH: usize = 0x24;

const UFCON_FIFO_ENABLE: u32 = 1 << 0;
const UTRSTAT_RX_READY: u32 = 1 << 0;
const UTRSTAT_TX_BUFFER_EMPTY: u32 = 1 << 1;
const UFSTAT_RX_COUNT: u32 = 0xff;
const UFSTAT_RX_FULL: u32 = 1 << 8;
const UFSTAT_TX_FULL: u32 = 1 << 24;

pub const DEFAULT_SPIN_LIMIT: u32 = 1_000_000;

pub struct SamsungUart<I> {
    io: I,
    fifo: bool,
    spin_limit: u32,
}

impl<I: Io> SamsungUart<I> {
    /// Adopts a UART already configured by the bootloader.
    pub fn new(io: I) -> Self {
        let fifo = io.read32(UFCON) & UFCON_FIFO_ENABLE != 0;
        Self {
            io,
            fifo,
            spin_limit: DEFAULT_SPIN_LIMIT,
        }
    }

    pub fn with_spin_limit(mut self, limit: u32) -> Self {
        self.spin_limit = limit;
        self
    }

    pub fn fifo_enabled(&self) -> bool {
        self.fifo
    }

    fn tx_ready(&self) -> bool {
        if self.fifo {
            self.io.read32(UFSTAT) & UFSTAT_TX_FULL == 0
        } else {
            self.io.read32(UTRSTAT) & UTRSTAT_TX_BUFFER_EMPTY != 0
        }
    }

    pub fn put(&self, byte: u8) -> bool {
        for _ in 0..self.spin_limit {
            if self.tx_ready() {
                self.io.write32(UTXH, u32::from(byte));
                return true;
            }
        }
        false
    }

    pub fn get(&self) -> Option<u8> {
        let ready = if self.fifo {
            let st = self.io.read32(UFSTAT);
            st & (UFSTAT_RX_COUNT | UFSTAT_RX_FULL) != 0
        } else {
            self.io.read32(UTRSTAT) & UTRSTAT_RX_READY != 0
        };
        ready.then(|| self.io.read32(URXH) as u8)
    }
}

impl<I: Io> Console for SamsungUart<I> {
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
    use mmio::mock::{Access, MockIo};

    fn fifo_uart() -> SamsungUart<MockIo> {
        let io = MockIo::new(0xc0); // DT reg size on raven
        io.set(UFCON, UFCON_FIFO_ENABLE.into());
        SamsungUart::new(io)
    }

    #[test]
    fn fifo_mode_waits_for_tx_full_to_clear() {
        let uart = fifo_uart();
        uart.io
            .script_reads(UFSTAT, [UFSTAT_TX_FULL.into(), UFSTAT_TX_FULL.into()]);
        assert!(uart.put(b'k'));
        assert_eq!(uart.io.reads_of(UFSTAT), 3);
        assert_eq!(uart.io.writes(), [(UTXH, b'k'.into())]);
    }

    #[test]
    fn non_fifo_mode_waits_for_tx_buffer_empty() {
        let uart = SamsungUart::new(MockIo::new(0xc0));
        assert!(!uart.fifo_enabled());
        uart.io.script_reads(UTRSTAT, [0]);
        uart.io.set(UTRSTAT, UTRSTAT_TX_BUFFER_EMPTY.into());
        assert!(uart.put(b'k'));
        assert_eq!(uart.io.reads_of(UTRSTAT), 2);
        assert_eq!(uart.io.reads_of(UFSTAT), 0);
    }

    #[test]
    fn only_32_bit_accesses() {
        let uart = fifo_uart();
        uart.write_bytes(b"hi\n");
        let _ = uart.get();
        assert!(
            uart.io
                .log()
                .iter()
                .all(|a| matches!(a, Access::Read32 { .. } | Access::Write32 { .. }))
        );
        let sent: Vec<u8> = uart.io.writes().iter().map(|&(_, v)| v as u8).collect();
        assert_eq!(sent, b"hi\r\n");
    }

    #[test]
    fn never_reconfigures_the_port() {
        let uart = fifo_uart();
        uart.write_bytes(b"x");
        assert!(uart.io.writes().iter().all(|&(off, _)| off == UTXH));
    }

    #[test]
    fn fifo_receive_uses_count_and_full_flag() {
        let uart = fifo_uart();
        assert_eq!(uart.get(), None);
        uart.io.set(UFSTAT, 3);
        uart.io.set(URXH, b'r'.into());
        assert_eq!(uart.get(), Some(b'r'));
        uart.io.set(UFSTAT, UFSTAT_RX_FULL.into()); // full with count field wrapped to 0
        assert_eq!(uart.get(), Some(b'r'));
    }

    #[test]
    fn wedged_uart_drops_output() {
        let uart = fifo_uart().with_spin_limit(5);
        uart.io.set(UFSTAT, UFSTAT_TX_FULL.into());
        uart.write_bytes(b"abc");
        assert!(uart.io.writes().is_empty());
    }
}
