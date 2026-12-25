//! PCI: configuration space, function enumeration, BAR sizing and assignment, and capability
//! lists. [`dt`] describes a host bridge from its device-tree node.
//!
//! Sources:
//! * Type 0 configuration header offsets and bits: Linux v6.12
//!   `include/uapi/linux/pci_regs.h` (PCI Local Bus Specification 3.0, §6.1).
//! * ECAM: each function's 4 KiB configuration space sits at
//!   `bus << 20 | device << 15 | function << 12` from the window base (Linux v6.12
//!   `include/linux/pci-ecam.h`, `PCIE_ECAM_BUS_SHIFT` 20 and `PCIE_ECAM_DEVFN_SHIFT` 12).
//! * BAR sizing: write all ones, read back, restore, with decoding disabled meanwhile (the
//!   comment above `PCI_BASE_ADDRESS_0` in `pci_regs.h`; Linux `__pci_read_base`).
//! * Requester ID layout `bus[15:8] device[7:3] function[2:0]`: Linux
//!   `Documentation/devicetree/bindings/pci/pci-iommu.txt`.
//!
//! Configuration space is reached through [`mmio::Io`] windows, so this crate never sees a
//! pointer. Only the root bus is enumerated: bridges are reported, not configured.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod dt;

use alloc::vec::Vec;
use core::fmt;

use mmio::Io;

pub const VENDOR_ID: usize = 0x00;
pub const DEVICE_ID: usize = 0x02;
pub const COMMAND: usize = 0x04;
pub const STATUS: usize = 0x06;
pub const CLASS_REVISION: usize = 0x08;
pub const HEADER_TYPE: usize = 0x0e;
pub const BASE_ADDRESS_0: usize = 0x10;
pub const SUBSYSTEM_ID: usize = 0x2e;
pub const CAPABILITY_LIST: usize = 0x34;
pub const INTERRUPT_PIN: usize = 0x3d;

pub const COMMAND_MEMORY: u16 = 0x2;
pub const COMMAND_IO: u16 = 0x1;
pub const COMMAND_MASTER: u16 = 0x4;
pub const COMMAND_INTX_DISABLE: u16 = 0x400;
pub const STATUS_CAP_LIST: u16 = 0x10;

pub const HEADER_TYPE_MASK: u8 = 0x7f;
pub const HEADER_TYPE_NORMAL: u8 = 0;
pub const HEADER_TYPE_MFD: u8 = 0x80;

pub const CAP_ID_VNDR: u8 = 0x09;

/// Vendor ID read from an absent function.
pub const NO_VENDOR: u16 = 0xffff;

/// Bytes of configuration space per function through ECAM.
pub const FUNCTION_CONFIG_SIZE: usize = 4096;
/// Bytes of ECAM space per bus.
pub const BUS_CONFIG_SIZE: usize = 1 << 20;

/// Linux `PCI_FIND_CAP_TTL`: a capability list longer than this is malformed (a loop).
const CAP_TTL: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Address {
    pub bus: u8,
    pub device: u8,
    pub function: u8,
}

impl Address {
    pub const fn new(bus: u8, device: u8, function: u8) -> Self {
        Self {
            bus,
            device,
            function,
        }
    }

    /// Requester ID: `bus[15:8] device[7:3] function[2:0]`.
    pub fn rid(&self) -> u32 {
        u32::from(self.bus) << 8 | u32::from(self.device) << 3 | u32::from(self.function)
    }

    /// Offset of this function's configuration space in an ECAM window starting at bus
    /// `first_bus`.
    pub fn ecam_offset(&self, first_bus: u8) -> usize {
        (usize::from(self.bus - first_bus) * BUS_CONFIG_SIZE)
            | usize::from(self.device) << 15
            | usize::from(self.function) << 12
    }

    /// The `phys.hi` cell of this function's DT unit address (IEEE 1275 PCI binding:
    /// `bus << 16 | device << 11 | function << 8`).
    pub fn phys_hi(&self) -> u32 {
        self.rid() << 8
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:02x}:{:02x}.{}",
            self.bus, self.device, self.function
        )
    }
}

/// Functions present on `bus`, given an ECAM window whose offset 0 is bus `first_bus`.
pub fn enumerate<I: Io>(ecam: &I, first_bus: u8, bus: u8) -> Vec<Address> {
    let mut found = Vec::new();
    for device in 0..32 {
        let addr = Address::new(bus, device, 0);
        let at = addr.ecam_offset(first_bus);
        if ecam.read16(at + VENDOR_ID) == NO_VENDOR {
            continue;
        }
        found.push(addr);
        if ecam.read8(at + HEADER_TYPE) & HEADER_TYPE_MFD == 0 {
            continue;
        }
        for function in 1..8 {
            let addr = Address::new(bus, device, function);
            if ecam.read16(addr.ecam_offset(first_bus) + VENDOR_ID) != NO_VENDOR {
                found.push(addr);
            }
        }
    }
    found
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarKind {
    Memory32,
    Memory64,
    Io,
}

/// A base address register that decodes something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    /// First of the one or two registers it occupies (0..=5).
    pub index: u8,
    pub kind: BarKind,
    pub prefetchable: bool,
    /// Bytes decoded (a power of two; the BAR must be aligned to it).
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capability {
    pub id: u8,
    /// Offset in configuration space.
    pub offset: usize,
}

/// One function's configuration space (type 0 header).
pub struct Function<C: Io> {
    cfg: C,
}

impl<C: Io> Function<C> {
    pub fn new(cfg: C) -> Self {
        Self { cfg }
    }

    pub fn config(&self) -> &C {
        &self.cfg
    }

    pub fn vendor_id(&self) -> u16 {
        self.cfg.read16(VENDOR_ID)
    }

    pub fn device_id(&self) -> u16 {
        self.cfg.read16(DEVICE_ID)
    }

    /// Class code (base class, subclass, programming interface) in the low 24 bits.
    pub fn class(&self) -> u32 {
        self.cfg.read32(CLASS_REVISION) >> 8
    }

    pub fn revision(&self) -> u8 {
        self.cfg.read8(CLASS_REVISION)
    }

    /// Header layout (0 = normal device, 1 = bridge), without the multi-function bit.
    pub fn header_type(&self) -> u8 {
        self.cfg.read8(HEADER_TYPE) & HEADER_TYPE_MASK
    }

    pub fn subsystem_id(&self) -> u16 {
        self.cfg.read16(SUBSYSTEM_ID)
    }

    /// INTx pin the function uses: 1 = INTA … 4 = INTD, 0 = none.
    pub fn interrupt_pin(&self) -> u8 {
        self.cfg.read8(INTERRUPT_PIN)
    }

    pub fn command(&self) -> u16 {
        self.cfg.read16(COMMAND)
    }

    pub fn set_command(&self, value: u16) {
        self.cfg.write16(COMMAND, value)
    }

    /// Sets or clears memory decoding and bus mastering (DMA). INTx stays enabled.
    pub fn enable(&self, memory: bool, master: bool) {
        let mut cmd = self.command() & !(COMMAND_MEMORY | COMMAND_MASTER | COMMAND_INTX_DISABLE);
        if memory {
            cmd |= COMMAND_MEMORY;
        }
        if master {
            cmd |= COMMAND_MASTER;
        }
        self.set_command(cmd);
    }

    /// The capability list, in order. Stops at a malformed pointer or after `CAP_TTL`
    /// entries (a loop).
    pub fn capabilities(&self) -> Capabilities<'_, C> {
        let first = if self.cfg.read16(STATUS) & STATUS_CAP_LIST != 0 {
            self.cfg.read8(CAPABILITY_LIST)
        } else {
            0
        };
        Capabilities {
            cfg: &self.cfg,
            next: first,
            left: CAP_TTL,
        }
    }

    /// Sizes the six BARs of a type 0 header. Memory and I/O decoding are off while the
    /// registers hold all ones, and the original values and command are restored.
    pub fn size_bars(&self) -> [Option<Bar>; 6] {
        let mut bars = [None; 6];
        let cmd = self.command();
        self.set_command(cmd & !(COMMAND_MEMORY | COMMAND_IO));
        let mut i = 0;
        while i < 6 {
            let reg = BASE_ADDRESS_0 + 4 * i;
            let low = self.probe_register(reg);
            let orig = self.cfg.read32(reg);
            let index = i as u8;
            i += 1;
            if low == 0 {
                continue;
            }
            if orig & 1 != 0 {
                // I/O space decodes at most 16 address bits here.
                let decoded = low & !0x3;
                bars[usize::from(index)] = Some(Bar {
                    index,
                    kind: BarKind::Io,
                    prefetchable: false,
                    size: u64::from(!decoded & 0xffff) + 1,
                });
                continue;
            }
            let prefetchable = orig & 0x8 != 0;
            let (kind, mask) = if (orig >> 1) & 0x3 == 0x2 && i < 6 {
                let high = self.probe_register(BASE_ADDRESS_0 + 4 * i);
                i += 1;
                (
                    BarKind::Memory64,
                    u64::from(high) << 32 | u64::from(low & !0xf),
                )
            } else {
                (
                    BarKind::Memory32,
                    0xffff_ffff_0000_0000 | u64::from(low & !0xf),
                )
            };
            let size = (!mask).wrapping_add(1);
            if size.is_power_of_two() {
                bars[usize::from(index)] = Some(Bar {
                    index,
                    kind,
                    prefetchable,
                    size,
                });
            }
        }
        self.set_command(cmd);
        bars
    }

    /// Writes all ones to a BAR register, returns what reads back, restores the original.
    fn probe_register(&self, reg: usize) -> u32 {
        let orig = self.cfg.read32(reg);
        self.cfg.write32(reg, 0xffff_ffff);
        let value = self.cfg.read32(reg);
        self.cfg.write32(reg, orig);
        value
    }

    /// Places memory BAR `bar` at PCI bus address `addr` (aligned to its size).
    pub fn set_bar(&self, bar: &Bar, addr: u64) {
        let reg = BASE_ADDRESS_0 + 4 * usize::from(bar.index);
        self.cfg.write32(reg, addr as u32);
        if bar.kind == BarKind::Memory64 {
            self.cfg.write32(reg + 4, (addr >> 32) as u32);
        }
    }

    /// The PCI bus address memory BAR `bar` currently decodes.
    pub fn bar_address(&self, bar: &Bar) -> u64 {
        let reg = BASE_ADDRESS_0 + 4 * usize::from(bar.index);
        let low = u64::from(self.cfg.read32(reg) & !0xf);
        if bar.kind == BarKind::Memory64 {
            low | u64::from(self.cfg.read32(reg + 4)) << 32
        } else {
            low
        }
    }
}

pub struct Capabilities<'a, C: Io> {
    cfg: &'a C,
    next: u8,
    left: usize,
}

impl<C: Io> Iterator for Capabilities<'_, C> {
    type Item = Capability;

    fn next(&mut self) -> Option<Capability> {
        // Capabilities live after the 64-byte header, dword-aligned (the low two bits of
        // the pointer are reserved).
        let offset = usize::from(self.next & !0x3);
        if offset < 0x40 || self.left == 0 {
            return None;
        }
        self.left -= 1;
        let id = self.cfg.read8(offset);
        self.next = self.cfg.read8(offset + 1);
        Some(Capability { id, offset })
    }
}

/// A PCI memory window of the host bridge, handing out naturally aligned ranges for BARs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// Address of the window on the PCI bus.
    pub pci_base: u64,
    /// The same window as the CPU sees it.
    pub cpu_base: u64,
    pub size: u64,
    pub prefetchable: bool,
    next: u64,
}

impl Window {
    pub fn new(pci_base: u64, cpu_base: u64, size: u64, prefetchable: bool) -> Self {
        Self {
            pci_base,
            cpu_base,
            size,
            prefetchable,
            next: 0,
        }
    }

    /// `(pci address, cpu address)` of `size` bytes aligned to `size` (a power of two).
    pub fn alloc(&mut self, size: u64) -> Option<(u64, u64)> {
        if !size.is_power_of_two() {
            return None;
        }
        let pci = (self.pci_base + self.next).checked_next_multiple_of(size)?;
        let end = pci.checked_add(size)?;
        if end > self.pci_base.checked_add(self.size)? {
            return None;
        }
        self.next = end - self.pci_base;
        Some((pci, self.cpu_base + (pci - self.pci_base)))
    }

    pub fn used(&self) -> u64 {
        self.next
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! A configuration-space model: byte-addressed registers, BARs that decode a fixed size
    //! (reading back the size mask after all ones are written), and absent functions that
    //! read as all ones.

    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    pub struct FakeFunction {
        bytes: RefCell<Vec<u8>>,
        /// `(register offset, writable address mask)` of BAR registers.
        bars: Vec<(usize, u32)>,
    }

    impl FakeFunction {
        pub fn new(vendor: u16, device: u16) -> Self {
            let f = Self {
                bytes: RefCell::new(vec![0; FUNCTION_CONFIG_SIZE]),
                bars: Vec::new(),
            };
            f.poke16(VENDOR_ID, vendor);
            f.poke16(DEVICE_ID, device);
            f
        }

        pub fn poke8(&self, at: usize, v: u8) {
            self.bytes.borrow_mut()[at] = v;
        }
        pub fn poke16(&self, at: usize, v: u16) {
            self.bytes.borrow_mut()[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
        pub fn poke32(&self, at: usize, v: u32) {
            self.bytes.borrow_mut()[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        pub fn peek32(&self, at: usize) -> u32 {
            let b = self.bytes.borrow();
            u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
        }

        /// A memory BAR at register `index` decoding `size` bytes; `flags` are its low bits
        /// (type, prefetchable).
        pub fn with_bar(mut self, index: usize, size: u64, flags: u32) -> Self {
            let reg = BASE_ADDRESS_0 + 4 * index;
            let mask = !(size - 1);
            self.bars.push((reg, (mask as u32) & !0xf));
            self.poke32(reg, flags);
            if flags & 0x6 == 0x4 {
                self.bars.push((reg + 4, (mask >> 32) as u32));
            }
            self
        }

        pub fn with_capabilities(self, caps: &[(usize, u8)]) -> Self {
            self.poke16(STATUS, STATUS_CAP_LIST);
            self.poke8(CAPABILITY_LIST, caps.first().map_or(0, |c| c.0 as u8));
            for (i, &(at, id)) in caps.iter().enumerate() {
                self.poke8(at, id);
                self.poke8(at + 1, caps.get(i + 1).map_or(0, |c| c.0 as u8));
            }
            self
        }

        fn write(&self, at: usize, bytes: &[u8]) {
            if bytes.len() == 4
                && let Some(&(_, mask)) = self.bars.iter().find(|b| b.0 == at)
            {
                let flags = self.peek32(at) & 0xf;
                let value = u32::from_le_bytes(bytes.try_into().unwrap());
                let flags = if self.bars.iter().any(|b| b.0 + 4 == at) {
                    0 // the high half of a 64-bit BAR has no flag bits
                } else {
                    flags
                };
                self.poke32(at, (value & mask) | flags);
                return;
            }
            if (BASE_ADDRESS_0..BASE_ADDRESS_0 + 24).contains(&at) {
                return; // an unimplemented BAR is hardwired to zero
            }
            self.bytes.borrow_mut()[at..at + bytes.len()].copy_from_slice(bytes);
        }
    }

    impl Io for FakeFunction {
        fn size(&self) -> usize {
            FUNCTION_CONFIG_SIZE
        }
        fn read8(&self, at: usize) -> u8 {
            self.bytes.borrow()[at]
        }
        fn write8(&self, at: usize, v: u8) {
            self.write(at, &[v])
        }
        fn read16(&self, at: usize) -> u16 {
            let b = self.bytes.borrow();
            u16::from_le_bytes([b[at], b[at + 1]])
        }
        fn write16(&self, at: usize, v: u16) {
            self.write(at, &v.to_le_bytes())
        }
        fn read32(&self, at: usize) -> u32 {
            self.peek32(at)
        }
        fn write32(&self, at: usize, v: u32) {
            self.write(at, &v.to_le_bytes())
        }
        fn read64(&self, _: usize) -> u64 {
            panic!("64-bit configuration access")
        }
        fn write64(&self, _: usize, _: u64) {
            panic!("64-bit configuration access")
        }
    }

    /// One bus of ECAM space with functions at chosen addresses.
    pub struct FakeEcam(pub BTreeMap<usize, FakeFunction>);

    impl FakeEcam {
        fn at(&self, offset: usize) -> Option<(&FakeFunction, usize)> {
            let base = offset & !(FUNCTION_CONFIG_SIZE - 1);
            self.0.get(&base).map(|f| (f, offset - base))
        }
    }

    impl Io for FakeEcam {
        fn size(&self) -> usize {
            BUS_CONFIG_SIZE
        }
        fn read8(&self, o: usize) -> u8 {
            self.at(o).map_or(0xff, |(f, at)| f.read8(at))
        }
        fn write8(&self, o: usize, v: u8) {
            if let Some((f, at)) = self.at(o) {
                f.write8(at, v)
            }
        }
        fn read16(&self, o: usize) -> u16 {
            self.at(o).map_or(0xffff, |(f, at)| f.read16(at))
        }
        fn write16(&self, o: usize, v: u16) {
            if let Some((f, at)) = self.at(o) {
                f.write16(at, v)
            }
        }
        fn read32(&self, o: usize) -> u32 {
            self.at(o).map_or(u32::MAX, |(f, at)| f.read32(at))
        }
        fn write32(&self, o: usize, v: u32) {
            if let Some((f, at)) = self.at(o) {
                f.write32(at, v)
            }
        }
        fn read64(&self, _: usize) -> u64 {
            panic!("64-bit configuration access")
        }
        fn write64(&self, _: usize, _: u64) {
            panic!("64-bit configuration access")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{FakeEcam, FakeFunction};
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn addresses_follow_the_ecam_and_rid_layouts() {
        let a = Address::new(1, 3, 2);
        assert_eq!(a.rid(), 0x11a);
        assert_eq!(a.ecam_offset(0), 1 << 20 | 3 << 15 | 2 << 12);
        assert_eq!(a.ecam_offset(1), 3 << 15 | 2 << 12, "window starts at bus 1");
        assert_eq!(a.phys_hi(), 0x1_1a00);
        assert_eq!(format!("{a}"), "01:03.2");
    }

    #[test]
    fn enumeration_finds_functions_and_skips_empty_slots() {
        let mut map = BTreeMap::new();
        let at = |d: u8, f: u8| Address::new(0, d, f).ecam_offset(0);
        map.insert(at(0, 0), FakeFunction::new(0x1b36, 0x0008));
        map.insert(at(2, 0), FakeFunction::new(0x1af4, 0x1042));
        let mfd = FakeFunction::new(0x8086, 0x1234);
        mfd.poke8(HEADER_TYPE, HEADER_TYPE_MFD);
        map.insert(at(5, 0), mfd);
        map.insert(at(5, 3), FakeFunction::new(0x8086, 0x1235));
        // Function 1 of a single-function device is not looked for.
        map.insert(at(2, 1), FakeFunction::new(0xdead, 0xbeef));
        let found = enumerate(&FakeEcam(map), 0, 0);
        assert_eq!(
            found,
            [
                Address::new(0, 0, 0),
                Address::new(0, 2, 0),
                Address::new(0, 5, 0),
                Address::new(0, 5, 3)
            ]
        );
    }

    #[test]
    fn bars_are_sized_and_placed() {
        // virtio-pci as QEMU builds it: BAR 1 is 4 KiB 32-bit (MSI-X), BAR 4 is a 16 KiB
        // 64-bit prefetchable window holding the virtio structures.
        let f = FakeFunction::new(0x1af4, 0x1042)
            .with_bar(1, 0x1000, 0)
            .with_bar(4, 0x4000, 0x4 | 0x8);
        f.poke16(COMMAND, COMMAND_MEMORY);
        let func = Function::new(&f);
        let bars = func.size_bars();
        assert_eq!(
            bars,
            [
                None,
                Some(Bar {
                    index: 1,
                    kind: BarKind::Memory32,
                    prefetchable: false,
                    size: 0x1000
                }),
                None,
                None,
                Some(Bar {
                    index: 4,
                    kind: BarKind::Memory64,
                    prefetchable: true,
                    size: 0x4000
                }),
                None,
            ]
        );
        assert_eq!(func.command(), COMMAND_MEMORY, "command restored");
        assert_eq!(f.peek32(BASE_ADDRESS_0 + 16), 0xc, "BAR restored");

        let bar = bars[4].unwrap();
        func.set_bar(&bar, 0x1000_4000);
        assert_eq!(func.bar_address(&bar), 0x1000_4000);
        func.enable(true, true);
        assert_eq!(func.command(), COMMAND_MEMORY | COMMAND_MASTER);
        func.enable(false, false);
        assert_eq!(func.command(), 0);
    }

    #[test]
    fn capability_lists_are_walked_and_loops_stop() {
        let f = FakeFunction::new(0x1af4, 0x1042).with_capabilities(&[
            (0x98, 0x11),
            (0x84, CAP_ID_VNDR),
            (0x70, CAP_ID_VNDR),
        ]);
        let ids: Vec<_> = Function::new(&f).capabilities().collect();
        assert_eq!(
            ids,
            [
                Capability {
                    id: 0x11,
                    offset: 0x98
                },
                Capability {
                    id: CAP_ID_VNDR,
                    offset: 0x84
                },
                Capability {
                    id: CAP_ID_VNDR,
                    offset: 0x70
                },
            ]
        );
        // A capability pointing at itself is a loop: the walk ends after CAP_TTL entries.
        f.poke8(0x71, 0x70);
        assert_eq!(Function::new(&f).capabilities().count(), CAP_TTL);
        // No list without STATUS.CAP_LIST.
        f.poke16(STATUS, 0);
        assert_eq!(Function::new(&f).capabilities().count(), 0);
    }

    #[test]
    fn windows_hand_out_aligned_ranges() {
        let mut w = Window::new(0x1000_0000, 0x1000_0000, 0x10_0000, false);
        assert_eq!(w.alloc(0x1000), Some((0x1000_0000, 0x1000_0000)));
        assert_eq!(w.alloc(0x4000), Some((0x1000_4000, 0x1000_4000)));
        assert_eq!(w.alloc(0x3000), None, "not a power of two");
        assert_eq!(w.alloc(0x20_0000), None, "larger than the window");
        let mut moved = Window::new(0x0, 0x8000_0000, 0x10_0000, false);
        assert_eq!(moved.alloc(0x1000), Some((0x0, 0x8000_0000)));
    }
}
