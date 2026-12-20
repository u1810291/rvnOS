//! Arm GICv3 interrupt controller: distributor (GICD) and redistributor (GICR).
//!
//! Register map and programming model: Arm Generic Interrupt Controller Architecture
//! Specification, GIC architecture version 3 and version 4 (IHI 0069), chapter 12.
//! The CPU interface is system registers (ICC_*_EL1); this crate drives it through
//! [`CpuInterface`], which the trusted core implements, so this crate stays free of `unsafe`.
//!
//! Model: affinity routing on (ARE_NS), all interrupts Non-secure Group 1, one priority.
//! Works with both GIC security configurations seen so far: QEMU `virt` without
//! `secure=on` (single security state, DS=1) and the Pixel's GIC, which EL3 firmware has
//! already set up with two security states (assumed DS=0; verify on device in V3).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use mmio::Io;

/// The GIC CPU interface (ICC system registers) of the CPU running the code.
pub trait CpuInterface {
    /// Sets ICC_SRE_EL1.SRE; returns whether the system register interface is now enabled.
    fn enable_system_registers(&self) -> bool;
    fn set_priority_mask(&self, mask: u8);
    fn set_binary_point(&self, value: u8);
    fn enable_group1(&self, enable: bool);
    /// Reads ICC_IAR1_EL1: the highest-priority pending INTID, now active (1023 if none).
    fn acknowledge(&self) -> u32;
    /// Writes ICC_EOIR1_EL1.
    fn end_of_interrupt(&self, intid: u32);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Level,
    Edge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Timeout(&'static str),
    NoSystemRegisters,
    BadIntId(u32),
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Error::Timeout(what) => what,
            Error::NoSystemRegisters => {
                "ICC_SRE_EL1.SRE stuck at 0 (system register interface disabled by a higher EL)"
            }
            Error::BadIntId(_) => "interrupt ID out of range for this operation",
        }
    }
}

/// INTIDs 1020–1023 are special (1023 = no pending interrupt).
pub const FIRST_SPECIAL_INTID: u32 = 1020;
/// RD_base + SGI_base frames of one redistributor (GICv3). GICv4 adds two more frames.
pub const REDIST_FRAME_SIZE: usize = 0x20000;
pub const DEFAULT_PRIORITY: u8 = 0xa0;
const DEFAULT_POLL_LIMIT: u32 = 1_000_000;

mod gicd {
    pub const CTLR: usize = 0x0000;
    pub const TYPER: usize = 0x0004;
    pub const IGROUPR: usize = 0x0080;
    pub const ISENABLER: usize = 0x0100;
    pub const ICENABLER: usize = 0x0180;
    pub const ICPENDR: usize = 0x0280;
    pub const ICACTIVER: usize = 0x0380;
    pub const IPRIORITYR: usize = 0x0400;
    pub const ICFGR: usize = 0x0c00;
    pub const IROUTER: usize = 0x6000;

    pub const CTLR_ENABLE_G1: u32 = 1 << 0;
    pub const CTLR_ENABLE_G1A: u32 = 1 << 1;
    pub const CTLR_ARE_NS: u32 = 1 << 4;
    pub const CTLR_RWP: u32 = 1 << 31;
}

mod gicr {
    pub const CTLR: usize = 0x0000;
    pub const TYPER: usize = 0x0008;
    pub const WAKER: usize = 0x0014;
    pub const SGI_BASE: usize = 0x1_0000;
    pub const IGROUPR0: usize = SGI_BASE + 0x0080;
    pub const ISENABLER0: usize = SGI_BASE + 0x0100;
    pub const ICENABLER0: usize = SGI_BASE + 0x0180;
    pub const ICPENDR0: usize = SGI_BASE + 0x0280;
    pub const ICACTIVER0: usize = SGI_BASE + 0x0380;
    pub const IPRIORITYR: usize = SGI_BASE + 0x0400;
    pub const ICFGR1: usize = SGI_BASE + 0x0c04;

    pub const CTLR_RWP: u32 = 1 << 3;
    pub const TYPER_VLPIS: u64 = 1 << 1;
    pub const TYPER_LAST: u64 = 1 << 4;
    pub const WAKER_PROCESSOR_SLEEP: u32 = 1 << 1;
    pub const WAKER_CHILDREN_ASLEEP: u32 = 1 << 2;
}

/// Decodes an `arm,gic-v3` device-tree interrupt specifier `<type number flags [partition]>`
/// into an INTID and trigger. Type 0 = SPI (INTID 32 + n), 1 = PPI (INTID 16 + n).
/// Flags bits 3:0: 1/2 = edge, 4/8 = level. Extended SPI/PPI ranges are not supported.
pub fn decode_specifier(cells: &[u32]) -> Option<(u32, Trigger)> {
    let (&kind, &number, &flags) = (cells.first()?, cells.get(1)?, cells.get(2)?);
    let intid = match kind {
        0 if number < FIRST_SPECIAL_INTID - 32 => 32 + number,
        1 if number < 16 => 16 + number,
        _ => return None,
    };
    let trigger = match flags & 0xf {
        1 | 2 => Trigger::Edge,
        _ => Trigger::Level,
    };
    Some((intid, trigger))
}

/// GICD_IROUTER value targeting a CPU, from its packed affinity `Aff3:Aff2:Aff1:Aff0`.
pub fn irouter_value(affinity: u32) -> u64 {
    (u64::from(affinity >> 24) << 32) | u64::from(affinity & 0x00ff_ffff)
}

/// ICC_SGI1R_EL1 value sending SGI `intid` (0–15) to the one CPU with packed affinity
/// `affinity` (IHI 0069 §12.11.25): TargetList bit `Aff0 % 16`, RS = `Aff0 / 16`, Aff1–3.
pub fn sgi1r_value(intid: u32, affinity: u32) -> Option<u64> {
    if intid >= 16 {
        return None;
    }
    let aff = |n: u32| u64::from((affinity >> (8 * n)) & 0xff);
    let aff0 = aff(0);
    Some(
        (1 << (aff0 % 16))
            | (aff(1) << 16)
            | (u64::from(intid) << 24)
            | (aff(2) << 32)
            | ((aff0 / 16) << 44)
            | (aff(3) << 48),
    )
}

/// Finds the redistributor of the CPU with packed affinity `affinity` inside a redistributor
/// region, returning its offset. Walks frames until GICR_TYPER.Last.
pub fn find_redistributor<R: Io + ?Sized>(
    region: &R,
    affinity: u32,
    stride: Option<usize>,
) -> Option<usize> {
    let mut off = 0usize;
    while off.checked_add(REDIST_FRAME_SIZE)? <= region.size() {
        let typer = region.read64(off + gicr::TYPER);
        if (typer >> 32) as u32 == affinity {
            return Some(off);
        }
        if typer & gicr::TYPER_LAST != 0 {
            return None;
        }
        let step = match stride {
            Some(s) if s > 0 => s,
            _ if typer & gicr::TYPER_VLPIS != 0 => 2 * REDIST_FRAME_SIZE,
            _ => REDIST_FRAME_SIZE,
        };
        off = off.checked_add(step)?;
    }
    None
}

fn set_priority<I: Io>(io: &I, base: usize, intid: usize, priority: u8) {
    let word = base + (intid & !3);
    let shift = (intid % 4) * 8;
    let v = io.read32(word);
    io.write32(
        word,
        (v & !(0xff << shift)) | (u32::from(priority) << shift),
    );
}

fn set_trigger<I: Io>(io: &I, icfgr: usize, index_in_reg: usize, trigger: Trigger) {
    let bit = 1u32 << (index_in_reg * 2 + 1);
    let v = io.read32(icfgr);
    io.write32(
        icfgr,
        if trigger == Trigger::Edge {
            v | bit
        } else {
            v & !bit
        },
    );
}

fn poll<I: Io>(io: &I, reg: usize, mask: u32, limit: u32, what: &'static str) -> Result<(), Error> {
    for _ in 0..limit {
        if io.read32(reg) & mask == 0 {
            return Ok(());
        }
    }
    Err(Error::Timeout(what))
}

pub struct Distributor<D> {
    io: D,
    lines: u32,
    poll_limit: u32,
}

impl<D: Io> Distributor<D> {
    pub fn new(io: D) -> Self {
        let typer = io.read32(gicd::TYPER);
        let lines = (((typer & 0x1f) + 1) * 32).min(FIRST_SPECIAL_INTID);
        Self {
            io,
            lines,
            poll_limit: DEFAULT_POLL_LIMIT,
        }
    }

    pub fn with_poll_limit(mut self, limit: u32) -> Self {
        self.poll_limit = limit;
        self
    }

    /// Number of INTIDs the distributor implements (SGIs + PPIs + SPIs).
    pub fn lines(&self) -> u32 {
        self.lines
    }

    pub fn io(&self) -> &D {
        &self.io
    }

    fn wait_rwp(&self) -> Result<(), Error> {
        poll(
            &self.io,
            gicd::CTLR,
            gicd::CTLR_RWP,
            self.poll_limit,
            "GICD_CTLR.RWP did not clear",
        )
    }

    /// Disables, then re-enables the distributor with every SPI disabled, inactive, not
    /// pending, Group 1, level-triggered and at the default priority.
    pub fn init(&self) -> Result<(), Error> {
        self.io.write32(gicd::CTLR, 0);
        self.wait_rwp()?;
        let lines = self.lines as usize;
        for word in 1..lines / 32 {
            let off = word * 4;
            self.io.write32(gicd::IGROUPR + off, !0);
            self.io.write32(gicd::ICENABLER + off, !0);
            self.io.write32(gicd::ICPENDR + off, !0);
            self.io.write32(gicd::ICACTIVER + off, !0);
        }
        self.wait_rwp()?;
        let priorities = u32::from_ne_bytes([DEFAULT_PRIORITY; 4]);
        for intid in (32..lines).step_by(4) {
            self.io.write32(gicd::IPRIORITYR + intid, priorities);
        }
        for word in 2..lines / 16 {
            self.io.write32(gicd::ICFGR + word * 4, 0);
        }
        self.io.write32(
            gicd::CTLR,
            gicd::CTLR_ARE_NS | gicd::CTLR_ENABLE_G1A | gicd::CTLR_ENABLE_G1,
        );
        self.wait_rwp()
    }

    /// Configures and enables SPI `intid`, routed to the CPU given by `route`
    /// (see [`irouter_value`]).
    pub fn enable_spi(&self, intid: u32, trigger: Trigger, route: u64) -> Result<(), Error> {
        if !(32..self.lines).contains(&intid) {
            return Err(Error::BadIntId(intid));
        }
        let i = intid as usize;
        let bit = 1u32 << (i % 32);
        self.io.write32(gicd::ICENABLER + (i / 32) * 4, bit);
        self.wait_rwp()?;
        set_trigger(&self.io, gicd::ICFGR + (i / 16) * 4, i % 16, trigger);
        set_priority(&self.io, gicd::IPRIORITYR, i, DEFAULT_PRIORITY);
        self.io.write64(gicd::IROUTER + i * 8, route);
        self.io.write32(gicd::ISENABLER + (i / 32) * 4, bit);
        Ok(())
    }

    pub fn disable_spi(&self, intid: u32) -> Result<(), Error> {
        if !(32..self.lines).contains(&intid) {
            return Err(Error::BadIntId(intid));
        }
        let i = intid as usize;
        self.io
            .write32(gicd::ICENABLER + (i / 32) * 4, 1 << (i % 32));
        self.wait_rwp()
    }
}

/// One CPU's redistributor; `io` covers its RD_base and SGI_base frames.
pub struct Redistributor<R> {
    io: R,
    poll_limit: u32,
}

impl<R: Io> Redistributor<R> {
    pub fn new(io: R) -> Self {
        Self {
            io,
            poll_limit: DEFAULT_POLL_LIMIT,
        }
    }

    pub fn with_poll_limit(mut self, limit: u32) -> Self {
        self.poll_limit = limit;
        self
    }

    pub fn io(&self) -> &R {
        &self.io
    }

    /// Packed affinity from GICR_TYPER.
    pub fn affinity(&self) -> u32 {
        (self.io.read64(gicr::TYPER) >> 32) as u32
    }

    fn wait_rwp(&self) -> Result<(), Error> {
        poll(
            &self.io,
            gicr::CTLR,
            gicr::CTLR_RWP,
            self.poll_limit,
            "GICR_CTLR.RWP did not clear",
        )
    }

    /// Wakes the redistributor and resets SGIs/PPIs to disabled, Group 1, default priority,
    /// PPIs level-triggered.
    pub fn init(&self) -> Result<(), Error> {
        let waker = self.io.read32(gicr::WAKER);
        self.io
            .write32(gicr::WAKER, waker & !gicr::WAKER_PROCESSOR_SLEEP);
        poll(
            &self.io,
            gicr::WAKER,
            gicr::WAKER_CHILDREN_ASLEEP,
            self.poll_limit,
            "GICR_WAKER.ChildrenAsleep did not clear",
        )?;
        self.io.write32(gicr::IGROUPR0, !0);
        self.io.write32(gicr::ICENABLER0, !0);
        self.io.write32(gicr::ICPENDR0, !0);
        self.io.write32(gicr::ICACTIVER0, !0);
        self.wait_rwp()?;
        let priorities = u32::from_ne_bytes([DEFAULT_PRIORITY; 4]);
        for word in 0..8 {
            self.io.write32(gicr::IPRIORITYR + word * 4, priorities);
        }
        self.io.write32(gicr::ICFGR1, 0);
        Ok(())
    }

    /// Configures and enables PPI `intid` (16–31).
    pub fn enable_ppi(&self, intid: u32, trigger: Trigger) -> Result<(), Error> {
        if !(16..32).contains(&intid) {
            return Err(Error::BadIntId(intid));
        }
        let bit = 1u32 << intid;
        self.io.write32(gicr::ICENABLER0, bit);
        self.wait_rwp()?;
        set_trigger(&self.io, gicr::ICFGR1, intid as usize - 16, trigger);
        set_priority(&self.io, gicr::IPRIORITYR, intid as usize, DEFAULT_PRIORITY);
        self.io.write32(gicr::ISENABLER0, bit);
        Ok(())
    }

    /// Enables SGI `intid` (0–15) on this redistributor. SGIs are always edge-triggered.
    pub fn enable_sgi(&self, intid: u32) -> Result<(), Error> {
        if intid >= 16 {
            return Err(Error::BadIntId(intid));
        }
        set_priority(&self.io, gicr::IPRIORITYR, intid as usize, DEFAULT_PRIORITY);
        self.io.write32(gicr::ISENABLER0, 1 << intid);
        Ok(())
    }

    pub fn disable_ppi(&self, intid: u32) -> Result<(), Error> {
        if !(16..32).contains(&intid) {
            return Err(Error::BadIntId(intid));
        }
        self.io.write32(gicr::ICENABLER0, 1 << intid);
        self.wait_rwp()
    }
}

/// Enables this CPU's interface: system registers, priority mask open, Group 1 on.
/// Call after the redistributor is awake.
pub fn init_cpu_interface<C: CpuInterface + ?Sized>(cpu: &C) -> Result<(), Error> {
    if !cpu.enable_system_registers() {
        return Err(Error::NoSystemRegisters);
    }
    cpu.set_priority_mask(0xff);
    cpu.set_binary_point(0);
    cpu.enable_group1(true);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::mock::MockIo;

    #[test]
    fn decodes_timer_specifiers_from_both_device_trees() {
        assert_eq!(decode_specifier(&[1, 0x0b, 4]), Some((27, Trigger::Level))); // QEMU virt
        assert_eq!(
            decode_specifier(&[1, 0x0b, 0xff08, 0]),
            Some((27, Trigger::Level))
        ); // raven
        assert_eq!(decode_specifier(&[0, 1, 4]), Some((33, Trigger::Level)));
        assert_eq!(decode_specifier(&[0, 5, 1]), Some((37, Trigger::Edge)));
        assert_eq!(decode_specifier(&[1, 16, 4]), None);
        assert_eq!(decode_specifier(&[0, 988, 4]), None);
        assert_eq!(decode_specifier(&[2, 0, 4]), None);
        assert_eq!(decode_specifier(&[1, 3]), None);
    }

    #[test]
    fn sgi_targets_aff0_numbered_and_aff1_numbered_cpus() {
        // QEMU virt: CPU 2 is Aff0 = 2.
        assert_eq!(sgi1r_value(1, 0x2), Some(0x0100_0004));
        // GS101: CPU 5 (A76) is Aff1 = 5, Aff0 = 0.
        assert_eq!(sgi1r_value(0, 0x500), Some(0x0005_0001));
        // Aff0 >= 16 uses the range selector; Aff3 lands in bits 55:48.
        assert_eq!(
            sgi1r_value(3, 0x0100_0011),
            Some((1 << 1) | (3 << 24) | (1 << 44) | (1 << 48))
        );
        assert_eq!(sgi1r_value(16, 0), None);
    }

    #[test]
    fn enable_sgi() {
        let rd = Redistributor::new(MockIo::new(REDIST_FRAME_SIZE));
        rd.enable_sgi(1).unwrap();
        assert_eq!(rd.io().writes().last(), Some(&(gicr::ISENABLER0, 1 << 1)));
        assert_eq!(rd.io().get(gicr::IPRIORITYR) as u32, 0xa0 << 8);
        assert_eq!(rd.enable_sgi(16), Err(Error::BadIntId(16)));
    }

    #[test]
    fn irouter_moves_aff3_to_bits_39_32() {
        assert_eq!(irouter_value(0x0102_0304), 0x1_0002_0304);
    }

    fn redist_region(affinities: &[u32], vlpis: bool) -> MockIo {
        let frame = if vlpis {
            2 * REDIST_FRAME_SIZE
        } else {
            REDIST_FRAME_SIZE
        };
        let io = MockIo::new(frame * affinities.len());
        for (i, &aff) in affinities.iter().enumerate() {
            let mut typer = u64::from(aff) << 32;
            if vlpis {
                typer |= gicr::TYPER_VLPIS;
            }
            if i + 1 == affinities.len() {
                typer |= gicr::TYPER_LAST;
            }
            io.set(i * frame + gicr::TYPER, typer);
        }
        io
    }

    #[test]
    fn finds_redistributor_by_affinity() {
        // DynamIQ (A55/A76/X1): MPIDR Aff1 = core number, Aff0 = 0.
        let io = redist_region(&[0x000, 0x100, 0x200, 0x300], false);
        assert_eq!(
            find_redistributor(&io, 0x200, None),
            Some(2 * REDIST_FRAME_SIZE)
        );
        assert_eq!(find_redistributor(&io, 0x400, None), None);
        let v4 = redist_region(&[0x000, 0x100], true);
        assert_eq!(
            find_redistributor(&v4, 0x100, None),
            Some(2 * REDIST_FRAME_SIZE)
        );
        assert_eq!(
            find_redistributor(&io, 0x100, Some(0)),
            Some(REDIST_FRAME_SIZE)
        );
    }

    #[test]
    fn distributor_init_sequence() {
        let io = MockIo::new(0x10000);
        io.set(gicd::TYPER, 2); // 96 INTIDs
        let dist = Distributor::new(io);
        assert_eq!(dist.lines(), 96);
        dist.init().unwrap();
        let io = dist.io();
        assert_eq!(io.writes().first(), Some(&(gicd::CTLR, 0)));
        assert_eq!(
            io.get(gicd::CTLR) as u32,
            gicd::CTLR_ARE_NS | gicd::CTLR_ENABLE_G1A | gicd::CTLR_ENABLE_G1
        );
        for word in [1, 2] {
            assert_eq!(io.get(gicd::IGROUPR + word * 4) as u32, !0);
            assert_eq!(io.get(gicd::ICENABLER + word * 4) as u32, !0);
        }
        assert_eq!(
            io.get(gicd::IGROUPR) as u32,
            0,
            "SGI/PPI groups are banked in the GICR"
        );
        assert_eq!(io.get(gicd::IPRIORITYR + 92) as u32, 0xa0a0_a0a0);
        assert_eq!(io.get(gicd::IPRIORITYR + 96), 0, "beyond implemented lines");
    }

    #[test]
    fn distributor_reports_rwp_timeout() {
        let io = MockIo::new(0x10000).on_write(|off, _, regs| {
            if off == gicd::CTLR {
                regs.insert(gicd::CTLR, u64::from(gicd::CTLR_RWP));
            }
        });
        let dist = Distributor::new(io).with_poll_limit(10);
        assert_eq!(
            dist.init(),
            Err(Error::Timeout("GICD_CTLR.RWP did not clear"))
        );
    }

    #[test]
    fn enable_spi_configures_route_trigger_priority() {
        let io = MockIo::new(0x10000);
        io.set(gicd::TYPER, 2);
        let dist = Distributor::new(io);
        dist.enable_spi(37, Trigger::Edge, irouter_value(0x100))
            .unwrap();
        let io = dist.io();
        assert_eq!(io.get(gicd::IROUTER + 37 * 8), 0x100);
        assert_eq!(io.get(gicd::ICFGR + 2 * 4) as u32, 1 << (5 * 2 + 1));
        assert_eq!(io.get(gicd::IPRIORITYR + 36) as u32, 0xa0 << 8);
        assert_eq!(io.writes().last(), Some(&(gicd::ISENABLER + 4, 1 << 5)));
        assert_eq!(
            dist.enable_spi(96, Trigger::Level, 0),
            Err(Error::BadIntId(96))
        );
        assert_eq!(
            dist.enable_spi(27, Trigger::Level, 0),
            Err(Error::BadIntId(27))
        );
    }

    fn sleeping_redistributor() -> MockIo {
        let io = MockIo::new(REDIST_FRAME_SIZE).on_write(|off, val, regs| {
            if off == gicr::WAKER && val as u32 & gicr::WAKER_PROCESSOR_SLEEP == 0 {
                regs.insert(gicr::WAKER, val & !u64::from(gicr::WAKER_CHILDREN_ASLEEP));
            }
        });
        io.set(
            gicr::WAKER,
            u64::from(gicr::WAKER_PROCESSOR_SLEEP | gicr::WAKER_CHILDREN_ASLEEP),
        );
        io
    }

    #[test]
    fn redistributor_wakes_and_resets_ppis() {
        let rd = Redistributor::new(sleeping_redistributor());
        rd.init().unwrap();
        let io = rd.io();
        assert_eq!(io.get(gicr::WAKER), 0);
        assert_eq!(io.get(gicr::IGROUPR0) as u32, !0);
        assert_eq!(io.get(gicr::ICENABLER0) as u32, !0);
        assert_eq!(io.get(gicr::IPRIORITYR + 28) as u32, 0xa0a0_a0a0);
    }

    #[test]
    fn redistributor_wake_timeout() {
        let io = MockIo::new(REDIST_FRAME_SIZE);
        io.set(gicr::WAKER, u64::from(gicr::WAKER_CHILDREN_ASLEEP));
        let rd = Redistributor::new(io).with_poll_limit(10);
        assert_eq!(
            rd.init(),
            Err(Error::Timeout("GICR_WAKER.ChildrenAsleep did not clear"))
        );
    }

    #[test]
    fn enable_virtual_timer_ppi() {
        let rd = Redistributor::new(MockIo::new(REDIST_FRAME_SIZE));
        rd.io().set(gicr::ICFGR1, !0);
        rd.enable_ppi(27, Trigger::Level).unwrap();
        let io = rd.io();
        assert_eq!(
            io.get(gicr::ICFGR1) as u32 & (1 << 23),
            0,
            "level-triggered"
        );
        assert_eq!(io.get(gicr::IPRIORITYR + 24) as u32, 0xa0 << 24);
        assert_eq!(io.writes().last(), Some(&(gicr::ISENABLER0, 1 << 27)));
        assert_eq!(rd.enable_ppi(5, Trigger::Level), Err(Error::BadIntId(5)));
    }

    struct FakeCpu(bool);
    impl CpuInterface for FakeCpu {
        fn enable_system_registers(&self) -> bool {
            self.0
        }
        fn set_priority_mask(&self, _: u8) {}
        fn set_binary_point(&self, _: u8) {}
        fn enable_group1(&self, _: bool) {}
        fn acknowledge(&self) -> u32 {
            1023
        }
        fn end_of_interrupt(&self, _: u32) {}
    }

    #[test]
    fn cpu_interface_requires_system_registers() {
        assert_eq!(init_cpu_interface(&FakeCpu(true)), Ok(()));
        assert_eq!(
            init_cpu_interface(&FakeCpu(false)),
            Err(Error::NoSystemRegisters)
        );
    }
}
