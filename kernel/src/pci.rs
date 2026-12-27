//! The PCIe host bridge (`pci-host-ecam-generic`) and the functions on its root bus. The
//! bridge's probe enumerates the bus; each function a driver claims then becomes a node of the
//! device graph (`devices::probe_all`). For a modern virtio function the probe places its BARs
//! in the bridge's 32-bit memory window, routes its INTx pin through `interrupt-map`, finds its
//! IOMMU stream through `iommu-map`, and binds it.
//!
//! Only the root bus is scanned (QEMU `virt` puts `-device`s there); bridges and functions
//! without a driver are listed and left alone. BARs go in the 32-bit window only: the
//! 64-bit window of QEMU `virt` (512 GiB up) is where user address spaces live (K6).
//! Interrupts are INTx (level, through the GIC); MSI needs an ITS driver.

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

use devgraph::ProbeError;
use fdt::Node;
use kcore::resources::{claim_mmio, claim_owned};
use kcore::sync::IrqCell;
use mmio::{MmioRegion, MmioView};
use pci::dt::HostBridge;
use pci::{Address, BUS_CONFIG_SIZE, FUNCTION_CONFIG_SIZE, Function, Window};
use virtio::pci::Layout;

use crate::devices::{DRIVERS, Driver, Probe};
use crate::interrupts::IrqError;
use crate::virtio::{Binding, Device, Regs};

/// One host bridge, kept for the whole boot.
struct Bridge {
    hb: HostBridge<'static>,
    /// The root bus's configuration space.
    ecam: &'static MmioRegion,
    /// The 32-bit memory window; BARs are allocated from it.
    window: IrqCell<Window>,
}

/// Every bridge probed.
static BRIDGES: IrqCell<Vec<&'static Bridge>> = IrqCell::new(Vec::new());

/// Where a function's BARs were put: CPU address and size, by BAR index.
type Placement = [Option<(u64, u64)>; 6];

/// A function found on a root bus.
pub struct PciFunction {
    bridge: &'static Bridge,
    pub addr: Address,
    vendor: u16,
    device: u16,
    class: u32,
    /// Set by the first probe and reused by later ones, so that binding again takes no new
    /// window space and writes no BAR.
    placement: IrqCell<Option<Placement>>,
}

/// The function's path in the device graph.
impl core::fmt::Display for PciFunction {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}/{}", self.bridge_node().path(), self.addr)
    }
}

/// A function's registers while one driver owns them. Dropping it turns off memory decoding
/// and bus mastering; the BARs are still claimed then, so no newer owner can exist yet.
pub struct PciHw {
    function: &'static PciFunction,
    pub layout: Layout,
    /// Mapped BARs by index.
    pub bars: [Option<Regs>; 6],
}

impl PciHw {
    pub fn set_bus_master(&self, on: bool) {
        self.function.config().enable(true, on);
    }
}

impl Drop for PciHw {
    fn drop(&mut self) {
        self.function.config().enable(false, false);
    }
}

/// Bytes of the bridges' memory windows handed out to BARs.
pub fn window_used() -> u64 {
    BRIDGES.with(|b| b.iter().map(|b| b.window.with(|w| w.used())).sum())
}

impl PciFunction {
    /// A view of its configuration space.
    pub fn config(&self) -> Function<MmioView<'static>> {
        let at = self.addr.ecam_offset(self.bridge.hb.first_bus);
        Function::new(self.bridge.ecam.view(at, FUNCTION_CONFIG_SIZE))
    }

    /// The host bridge's DT node.
    pub fn bridge_node(&self) -> Node<'static> {
        self.bridge.hb.node
    }

    /// The phandle of the IOMMU its DMA goes through, if the DT puts one in front of it.
    pub fn iommu(&self) -> Option<u32> {
        self.bridge.hb.stream(self.addr).map(|(phandle, _)| phandle)
    }

    /// The interrupt controller its INTx pin is routed to, if it is.
    pub fn interrupt_parent(&self) -> Option<Node<'static>> {
        let pin = self.config().interrupt_pin();
        self.bridge
            .hb
            .intx(self.addr, pin)
            .map(|(parent, _)| parent)
    }
}

/// Functions enumerated and not yet collected by the device graph.
static FOUND: IrqCell<Vec<&'static PciFunction>> = IrqCell::new(Vec::new());

/// The functions enumerated since the last call.
pub fn take_found() -> Vec<&'static PciFunction> {
    FOUND.with(core::mem::take)
}

/// Why one PCI function could not be bound. Contained: its node of the device graph fails, the
/// rest of the bus is still configured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PciError {
    NotCoherent,
    /// Its virtio capabilities could not be read.
    Layout(virtio::Error),
    /// A virtio structure lives in I/O space.
    IoBar,
    WindowFull,
    BarClaimRefused,
    NoInterruptRoute,
    IommuNotBound,
    UnexpectedHeader,
    /// Its routed interrupt specifier was not accepted.
    Irq(IrqError),
    /// The driver service's own bind failed.
    Driver(crate::virtio::BindError),
}

impl PciError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NotCoherent => "DMA not coherent (cache maintenance not supported)",
            Self::Layout(e) => e.as_str(),
            Self::IoBar => "virtio structures in I/O space",
            Self::WindowFull => "memory window full",
            Self::BarClaimRefused => "BAR claim refused",
            Self::NoInterruptRoute => "no interrupt-map entry for its INTx pin",
            Self::IommuNotBound => "its IOMMU is not bound",
            Self::UnexpectedHeader => "unexpected header type",
            Self::Irq(e) => e.as_str(),
            Self::Driver(e) => e.as_str(),
        }
    }
}

impl core::fmt::Display for PciError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    let hb = HostBridge::from_node(p.node).map_err(|e| ProbeError::Failed(e.as_str()))?;
    let window = hb
        .mem32
        .ok_or(ProbeError::Failed("no 32-bit memory window"))?;
    // The root bus's configuration space only (1 MiB of the ECAM window).
    let ecam: &'static MmioRegion = Box::leak(Box::new(
        claim_mmio(hb.ecam.base, BUS_CONFIG_SIZE as u64)
            .map_err(|_| ProbeError::Failed("ECAM claim refused"))?,
    ));
    let addrs = pci::enumerate(ecam, hb.first_bus, hb.first_bus);
    kprintln!(
        "  pci        : {} root bus {:02x}: {} functions; memory window {:#x}..{:#x}{}",
        p.node.path(),
        hb.first_bus,
        addrs.len(),
        window.cpu_base,
        window.cpu_base + window.size,
        if p.node.property("iommu-map").is_some() {
            ", DMA through the IOMMU"
        } else {
            ""
        }
    );
    let bridge: &'static Bridge = Box::leak(Box::new(Bridge {
        hb,
        ecam,
        window: IrqCell::new(window),
    }));
    BRIDGES.with(|b| b.push(bridge));
    let mut found = Vec::with_capacity(addrs.len());
    for addr in addrs {
        // Every function's stream has a device behind it, whether or not a driver claims it.
        if let Some((_, sid)) = bridge.hb.stream(addr) {
            crate::iommu::note_stream(sid);
        }
        let cfg = ecam.view(addr.ecam_offset(bridge.hb.first_bus), FUNCTION_CONFIG_SIZE);
        let func = Function::new(cfg);
        let function: &'static PciFunction = Box::leak(Box::new(PciFunction {
            bridge,
            addr,
            vendor: func.vendor_id(),
            device: func.device_id(),
            class: func.class(),
            placement: IrqCell::new(None),
        }));
        let what = match crate::devices::pci_driver(function) {
            Some(driver) => DRIVERS[driver].name,
            None if virtio::pci::device_id(&func).is_ok() => {
                "no driver for this virtio device type"
            }
            None if func.header_type() != pci::HEADER_TYPE_NORMAL => "bridge (not configured)",
            None => "no driver",
        };
        let PciFunction {
            vendor,
            device,
            class,
            ..
        } = *function;
        kprintln!("  pci        : {addr} {vendor:04x}:{device:04x} class {class:06x}: {what}");
        found.push(function);
    }
    FOUND.with(|f| f.append(&mut found));
    Ok(())
}

/// Whether [`probe_virtio`] handles `function`: a modern virtio function of a driven type.
pub fn is_virtio(function: &PciFunction) -> bool {
    virtio::pci::device_id(&function.config()).is_ok_and(crate::virtio::drives)
}

/// Binds the driver of a virtio function ([`is_virtio`]).
pub fn probe_virtio(function: &'static PciFunction) -> Result<Arc<dyn Driver>, ProbeError> {
    bind_virtio(function).map_err(|e| ProbeError::Failed(e.as_str()))
}

/// Puts the BARs that hold virtio structures into the bridge's memory window, the first time.
/// Nothing owns the function before that, so its registers can be written; later calls only
/// return the addresses.
fn place(function: &'static PciFunction, layout: &Layout) -> Result<Placement, PciError> {
    if let Some(placement) = function.placement.with(|p| *p) {
        return Ok(placement);
    }
    let bridge = function.bridge;
    let func = function.config();
    let used = |bar: u8| {
        [
            Some(layout.common),
            Some(layout.notify),
            Some(layout.isr),
            layout.device,
        ]
        .iter()
        .flatten()
        .any(|r| r.bar == bar)
    };
    func.enable(false, false);
    // A copy of the window: nothing is used up unless every BAR fits.
    let mut window = bridge.window.with(|w| *w);
    let mut program = [None; 6];
    let mut placement: Placement = [None; 6];
    for bar in func.size_bars().into_iter().flatten() {
        if !used(bar.index) {
            continue;
        }
        if bar.kind == pci::BarKind::Io {
            return Err(PciError::IoBar);
        }
        let (pci_addr, cpu_addr) = window.alloc(bar.size).ok_or(PciError::WindowFull)?;
        program[usize::from(bar.index)] = Some((bar, pci_addr));
        placement[usize::from(bar.index)] = Some((cpu_addr, bar.size));
    }
    bridge.window.with(|w| *w = window);
    for (bar, pci_addr) in program.into_iter().flatten() {
        func.set_bar(&bar, pci_addr);
    }
    function.placement.with(|p| *p = Some(placement));
    Ok(placement)
}

/// Claims the BARs a virtio function's structures live in, routes its interrupt, and binds
/// it.
fn bind_virtio(function: &'static PciFunction) -> Result<Arc<dyn Driver>, PciError> {
    let (hb, addr) = (&function.bridge.hb, function.addr);
    let func = function.config();
    // The match succeeded on this ID, so it cannot fail here.
    let device_id = virtio::pci::device_id(&func).map_err(PciError::Layout)?;
    if func.header_type() != pci::HEADER_TYPE_NORMAL {
        return Err(PciError::UnexpectedHeader);
    }
    if hb.node.property("dma-coherent").is_none() {
        return Err(PciError::NotCoherent);
    }
    let layout = Layout::read(&func).map_err(PciError::Layout)?;
    let mut bars: [Option<Regs>; 6] = [const { None }; 6];
    for (slot, placed) in bars.iter_mut().zip(place(function, &layout)?) {
        if let Some((base, size)) = placed {
            let region = claim_owned(base, size).map_err(|_| PciError::BarClaimRefused)?;
            *slot = Some(Regs::whole(region));
        }
    }
    let pin = func.interrupt_pin();
    let (parent, spec) = hb.intx(addr, pin).ok_or(PciError::NoInterruptRoute)?;
    let iommu = hb.stream(addr);
    if iommu.is_some_and(|(phandle, _)| !crate::iommu::is_bound(phandle)) {
        return Err(PciError::IommuNotBound);
    }
    let line = crate::interrupts::resolve_spec(parent, spec.cells()).map_err(PciError::Irq)?;
    // Every BAR is claimed: the function is this driver's alone.
    let hw = PciHw {
        function,
        layout,
        bars,
    };
    // Memory decoding for the BARs; bus mastering (DMA) only while a driver is bound.
    func.enable(true, false);
    let dev = Device {
        label: alloc::format!("pci {addr}").into(),
        path: alloc::format!("{function}"),
        device_id,
        binding: Binding::Pci(Box::new(hw)),
        line,
        iommu,
    };
    crate::virtio::bind(dev).map_err(PciError::Driver)
}
