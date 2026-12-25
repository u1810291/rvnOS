//! A PCI host bridge described by its device-tree node (`pci-host-ecam-generic`: Linux
//! `Documentation/devicetree/bindings/pci/host-generic-pci.yaml`).
//!
//! * `reg`: the ECAM window, whose first bus is the first of `bus-range`.
//! * `ranges`: CPU windows onto PCI space. A child address is three cells; bits 24–25 of
//!   the first (`phys.hi`) give the space (1 = I/O, 2 = 32-bit memory, 3 = 64-bit memory) and
//!   bit 30 marks it prefetchable (IEEE 1275 PCI binding; Linux v6.12 `drivers/of/address.c`,
//!   `of_bus_pci_get_flags`).
//! * `interrupt-map` / `interrupt-map-mask`: INTx routing, keyed by the function's unit
//!   address and pin (see [`fdt::Node::interrupt_map`]).
//! * `iommu-map` / `iommu-map-mask`: Requester ID → IOMMU and stream ID (Linux
//!   `Documentation/devicetree/bindings/pci/pci-iommu.txt`).

use fdt::{Node, Region, Specifier};

use crate::{Address, Window};

const SPACE_IO: u32 = 1;
const SPACE_MEM32: u32 = 2;
const SPACE_MEM64: u32 = 3;
const PREFETCHABLE: u32 = 1 << 30;

#[derive(Debug)]
pub struct HostBridge<'a> {
    pub node: Node<'a>,
    /// The ECAM window (CPU physical address).
    pub ecam: Region,
    pub first_bus: u8,
    pub last_bus: u8,
    /// The 32-bit non-prefetchable memory window.
    pub mem32: Option<Window>,
    /// A 64-bit memory window, if the bridge has one.
    pub mem64: Option<Window>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// `#address-cells`/`#size-cells` are not 3/2, or `ranges` is malformed.
    BadRanges,
    NoEcam,
    /// The ECAM window is smaller than `bus-range` needs.
    EcamTooSmall,
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Error::BadRanges => "malformed PCI ranges",
            Error::NoEcam => "no ECAM window",
            Error::EcamTooSmall => "ECAM window smaller than the bus range",
        }
    }
}

fn be32(data: &[u8], cell: usize) -> Option<u32> {
    let b = data.get(cell * 4..cell * 4 + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn cells(data: &[u8], at: usize, n: usize) -> Option<u64> {
    (0..n).try_fold(0u64, |acc, i| {
        Some(acc << 32 | u64::from(be32(data, at + i)?))
    })
}

impl<'a> HostBridge<'a> {
    pub fn from_node(node: Node<'a>) -> Result<Self, Error> {
        if node.prop_u32("#address-cells") != Some(3) || node.prop_u32("#size-cells") != Some(2) {
            return Err(Error::BadRanges);
        }
        let ecam = node.mmio_region(0).ok_or(Error::NoEcam)?;
        let (first_bus, last_bus) = match node.property("bus-range") {
            Some(r) => (
                be32(r, 0).ok_or(Error::BadRanges)?.min(255) as u8,
                be32(r, 1).ok_or(Error::BadRanges)?.min(255) as u8,
            ),
            None => (0, 255),
        };
        let buses = u64::from(last_bus.saturating_sub(first_bus)) + 1;
        if ecam.size < buses * crate::BUS_CONFIG_SIZE as u64 {
            return Err(Error::EcamTooSmall);
        }
        let parent_cells = node.parent().map_or(2, |p| p.address_cells()) as usize;
        if parent_cells > 2 {
            return Err(Error::BadRanges);
        }
        let ranges = node.property("ranges").ok_or(Error::BadRanges)?;
        let entry = 3 + parent_cells + 2;
        if ranges.len() % (entry * 4) != 0 {
            return Err(Error::BadRanges);
        }
        let (mut mem32, mut mem64) = (None, None);
        for i in 0..ranges.len() / (entry * 4) {
            let at = i * entry;
            let hi = be32(ranges, at).ok_or(Error::BadRanges)?;
            let pci = cells(ranges, at + 1, 2).ok_or(Error::BadRanges)?;
            let parent = cells(ranges, at + 3, parent_cells).ok_or(Error::BadRanges)?;
            let size = cells(ranges, at + 3 + parent_cells, 2).ok_or(Error::BadRanges)?;
            let cpu = node.translate(parent).ok_or(Error::BadRanges)?;
            let window = Window::new(pci, cpu, size, hi & PREFETCHABLE != 0);
            match (hi >> 24) & 3 {
                SPACE_MEM32 if mem32.is_none() && hi & PREFETCHABLE == 0 => mem32 = Some(window),
                SPACE_MEM64 if mem64.is_none() => mem64 = Some(window),
                SPACE_IO | SPACE_MEM32 | SPACE_MEM64 => {} // I/O space is not used
                _ => {}
            }
        }
        Ok(Self {
            node,
            ecam,
            first_bus,
            last_bus,
            mem32,
            mem64,
        })
    }

    /// Where INTx `pin` (1 = INTA … 4 = INTD) of the function at `addr` on the root bus
    /// arrives: the interrupt controller and its specifier.
    pub fn intx(&self, addr: Address, pin: u8) -> Option<(Node<'a>, Specifier)> {
        let mask = self.node.interrupt_map_mask();
        let key = [addr.phys_hi(), 0, 0, u32::from(pin)];
        self.node
            .interrupt_map()?
            .find(|e| e.matches(&key, &mask))
            .map(|e| (e.parent, e.parent_spec))
    }

    /// The IOMMU (its phandle) and stream ID that DMA from the function at `addr` carries.
    /// `None`: the DT puts no IOMMU in front of it.
    pub fn stream(&self, addr: Address) -> Option<(u32, u32)> {
        let mask = self.node.prop_u32("iommu-map-mask").unwrap_or(u32::MAX);
        let rid = addr.rid() & mask;
        self.node
            .id_map("iommu-map")
            .find_map(|e| e.map(rid).map(|sid| (e.phandle, sid)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fdt::Fdt;

    const SMMU_DT: &[u8] = include_bytes!("../../../fdt/tests/fixtures/qemu-virt-gicv3-smmuv3.dtb");
    const PLAIN_DT: &[u8] = include_bytes!("../../../fdt/tests/fixtures/qemu-virt-gicv3.dtb");

    /// Expected values from `dtc -I dtb -O dts` of the fixtures (QEMU 8.2.0 `virt`).
    #[test]
    fn qemu_host_bridge() {
        let fdt = Fdt::new(SMMU_DT).unwrap();
        let node = fdt.find_compatible(&["pci-host-ecam-generic"]).unwrap();
        let hb = HostBridge::from_node(node).unwrap();
        assert_eq!(
            hb.ecam,
            Region {
                base: 0x40_1000_0000,
                size: 0x1000_0000
            }
        );
        assert_eq!((hb.first_bus, hb.last_bus), (0, 255));
        assert_eq!(
            hb.mem32,
            Some(Window::new(0x1000_0000, 0x1000_0000, 0x2eff_0000, false))
        );
        assert_eq!(
            hb.mem64,
            Some(Window::new(
                0x80_0000_0000,
                0x80_0000_0000,
                0x80_0000_0000,
                false
            ))
        );

        let gic = fdt.find_compatible(&["arm,gic-v3"]).unwrap();
        let (parent, spec) = hb.intx(Address::new(0, 1, 0), 1).unwrap();
        assert_eq!(parent.offset(), gic.offset());
        assert_eq!(spec.cells(), [0, 4, 4], "SPI 4, level high");
        assert_eq!(
            hb.intx(Address::new(0, 3, 0), 1).unwrap().1.cells(),
            [0, 6, 4]
        );
        assert!(
            hb.intx(Address::new(0, 1, 0), 0).is_none(),
            "pin 0: no INTx"
        );

        let smmu = fdt.find_compatible(&["arm,smmu-v3"]).unwrap();
        assert_eq!(
            hb.stream(Address::new(0, 1, 0)),
            Some((smmu.prop_u32("phandle").unwrap(), 8))
        );
    }

    #[test]
    fn without_an_iommu_there_is_no_stream() {
        let fdt = Fdt::new(PLAIN_DT).unwrap();
        let node = fdt.find_compatible(&["pci-host-ecam-generic"]).unwrap();
        let hb = HostBridge::from_node(node).unwrap();
        assert_eq!(hb.stream(Address::new(0, 1, 0)), None);
        assert!(hb.intx(Address::new(0, 1, 0), 1).is_some());
    }
}
