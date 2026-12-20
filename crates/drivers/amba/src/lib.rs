//! AMBA PrimeCell identification registers (the last 32 bytes of every PrimeCell's 4 KiB
//! window): PeriphID0–3 at 0xFE0–0xFEC, PCellID0–3 at 0xFF0–0xFFC, low byte of each.
//! Layout: the PrimeCell TRMs (e.g. PL011 DDI 0183, PL031 DDI 0224, PL061 DDI 0190), §"Peripheral
//! identification registers". Drivers check the part number before touching anything else.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use mmio::Io;

const PERIPH_ID0: usize = 0xfe0;
const CELL_ID0: usize = 0xff0;
/// PCellID0–3 = 0x0D, 0xF0, 0x05, 0xB1.
pub const PRIMECELL_CELL_ID: u32 = 0xb105_f00d;
/// JEP106 code of ARM Ltd as it appears in PeriphID ("A" = 0x41).
pub const DESIGNER_ARM: u8 = 0x41;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrimeCellId {
    pub part: u16,
    pub designer: u8,
    pub revision: u8,
}

fn id_word<I: Io>(io: &I, base: usize) -> u32 {
    (0..4).fold(0, |acc, i| {
        acc | ((io.read32(base + i * 4) & 0xff) << (8 * i))
    })
}

/// `None` if the window is too small or the cell ID is not the PrimeCell constant.
pub fn identify<I: Io>(io: &I) -> Option<PrimeCellId> {
    if io.size() < 0x1000 || id_word(io, CELL_ID0) != PRIMECELL_CELL_ID {
        return None;
    }
    let p = id_word(io, PERIPH_ID0);
    Some(PrimeCellId {
        part: (p & 0xfff) as u16,
        designer: ((p >> 12) & 0xff) as u8,
        revision: ((p >> 20) & 0xf) as u8,
    })
}

/// Checks for an ARM PrimeCell with part number `part`.
pub fn expect<I: Io>(io: &I, part: u16) -> Result<PrimeCellId, &'static str> {
    match identify(io) {
        Some(id) if id.part == part && id.designer == DESIGNER_ARM => Ok(id),
        Some(_) => Err("PrimeCell ID does not match the driver"),
        None => Err("no PrimeCell ID (not an AMBA PrimeCell, or wrong address)"),
    }
}

/// Sets ID registers in a mock to describe an ARM part (for driver tests).
#[cfg(any(test, feature = "mock"))]
pub fn fake_id(io: &mmio::mock::MockIo, part: u16, revision: u8) {
    let periph = u32::from(part) | (u32::from(DESIGNER_ARM) << 12) | (u32::from(revision) << 20);
    for i in 0..4 {
        io.set(PERIPH_ID0 + i * 4, u64::from((periph >> (8 * i)) & 0xff));
        io.set(
            CELL_ID0 + i * 4,
            u64::from((PRIMECELL_CELL_ID >> (8 * i)) & 0xff),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::mock::MockIo;

    #[test]
    fn decodes_ids() {
        let io = MockIo::new(0x1000);
        assert_eq!(identify(&io), None);
        fake_id(&io, 0x061, 1);
        assert_eq!(
            identify(&io),
            Some(PrimeCellId {
                part: 0x061,
                designer: 0x41,
                revision: 1
            })
        );
        assert!(expect(&io, 0x061).is_ok());
        assert!(expect(&io, 0x031).is_err());
        assert!(
            expect(&MockIo::new(0x200), 0x061).is_err(),
            "window too small"
        );
    }
}
