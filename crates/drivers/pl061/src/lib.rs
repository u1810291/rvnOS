//! ARM PrimeCell GPIO (PL061): 8 pins, per-pin direction and interrupt configuration.
//! Register map: PL061 Technical Reference Manual (DDI 0190), §3.3. GPIODATA is address-masked:
//! offset `mask << 2` accesses only the pins in `mask`.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use mmio::Io;

const DIR: usize = 0x400; // 1 = output
const IS: usize = 0x404; // interrupt sense: 1 = level
const IBE: usize = 0x408; // both edges
const IEV: usize = 0x40c; // event: 1 = rising edge / high level
const IE: usize = 0x410; // interrupt enable
const MIS: usize = 0x418; // masked interrupt status
const IC: usize = 0x41c; // interrupt clear

pub const PART_NUMBER: u16 = 0x061;
pub const PINS: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Rising,
    Falling,
    Both,
}

pub struct Pl061<I> {
    io: I,
}

impl<I: Io> Pl061<I> {
    /// Checks the PrimeCell ID and masks all pin interrupts.
    pub fn new(io: I) -> Result<Self, &'static str> {
        amba::expect(&io, PART_NUMBER)?;
        io.write32(IE, 0);
        io.write32(IC, 0xff);
        Ok(Self { io })
    }

    fn update(&self, reg: usize, pin: u8, set: bool) {
        let v = self.io.read32(reg);
        let bit = 1 << pin;
        self.io.write32(reg, if set { v | bit } else { v & !bit });
    }

    /// Configures `pin` as an input interrupting on `edge` (masked until [`Self::enable`]).
    pub fn configure_edge_input(&self, pin: u8, edge: Edge) -> Result<(), &'static str> {
        if pin >= PINS {
            return Err("PL061 pin out of range");
        }
        self.update(IE, pin, false);
        self.update(DIR, pin, false);
        self.update(IS, pin, false);
        self.update(IBE, pin, edge == Edge::Both);
        self.update(IEV, pin, edge == Edge::Rising);
        self.io.write32(IC, 1 << pin);
        Ok(())
    }

    pub fn enable(&self, pin: u8) {
        self.update(IE, pin, true);
    }

    /// Masks `pin`'s interrupt and drops a pending one.
    pub fn disable(&self, pin: u8) {
        self.update(IE, pin, false);
        self.io.write32(IC, 1 << pin);
    }

    pub fn level(&self, pin: u8) -> bool {
        self.io.read32((1usize << pin) << 2) != 0
    }

    /// Returns and clears the pins with a pending (enabled) interrupt.
    pub fn take_pending(&self) -> u8 {
        let pending = self.io.read32(MIS) & 0xff;
        self.io.write32(IC, pending);
        pending as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::mock::MockIo;

    fn gpio() -> Pl061<MockIo> {
        let io = MockIo::new(0x1000);
        amba::fake_id(&io, PART_NUMBER, 1);
        Pl061::new(io).unwrap()
    }

    #[test]
    fn rising_edge_input_on_pin_3() {
        let g = gpio();
        g.io.set(DIR, 0xff);
        g.io.set(IS, 0xff);
        g.configure_edge_input(3, Edge::Rising).unwrap();
        g.enable(3);
        assert_eq!(g.io.get(DIR), 0xf7);
        assert_eq!(g.io.get(IS), 0xf7, "edge-sensitive");
        assert_eq!(g.io.get(IBE) & 8, 0);
        assert_eq!(g.io.get(IEV), 8, "rising");
        assert_eq!(g.io.get(IE), 8);
        assert!(g.configure_edge_input(8, Edge::Both).is_err());
    }

    #[test]
    fn disabling_a_pin_leaves_the_others_enabled() {
        let g = gpio();
        g.enable(3);
        g.enable(5);
        g.disable(3);
        assert_eq!(g.io.get(IE), 1 << 5);
        assert_eq!(g.io.writes().last(), Some(&(IC, 1 << 3)));
    }

    #[test]
    fn pending_interrupts_are_cleared() {
        let g = gpio();
        g.io.set(MIS, 0x08);
        assert_eq!(g.take_pending(), 0x08);
        assert_eq!(g.io.writes().last(), Some(&(IC, 0x08)));
    }

    #[test]
    fn masked_data_read() {
        let g = gpio();
        g.io.set(0x020, 0x08); // pin 3 data via address mask 1 << 3
        assert!(g.level(3));
        assert!(!g.level(2));
    }
}
