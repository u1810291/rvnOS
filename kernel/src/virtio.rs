//! virtio devices, whichever bus they sit on: virtio-mmio slots from the DT, or modern
//! virtio-pci functions found by [`crate::pci`]. Both become a [`Device`], which the disk,
//! display and input services bind to: it hands out the transport, acknowledges the
//! device's interrupt, and supplies DMA memory (through the device's IOMMU domain when the
//! DT puts one in front of it).
//!
//! A driven device must be DMA-coherent (QEMU `virt` marks every virtio-mmio node
//! `dma-coherent`, and its PCIe host bridge): the DMA buffers get no cache maintenance.
//! Only the first device of each driven type is bound.

use alloc::boxed::Box;
use alloc::string::String;

use devgraph::ProbeError;
use fdt::Node;
use mmio::{MmioRegion, MmioView};
use pci::Function;
use virtio::pci::{Layout, PciTransport, Region};
use virtio::transport::F_ACCESS_PLATFORM;
use virtio::{MmioTransport, Transport as _};

use crate::devices::Probe;
use crate::dma;

/// How a device is reached.
pub enum Binding {
    Mmio(&'static MmioRegion),
    Pci {
        func: Function<MmioView<'static>>,
        layout: Layout,
        /// Mapped BARs by index.
        bars: [Option<&'static MmioRegion>; 6],
    },
}

/// Where a device's interrupt arrives.
pub enum Irq {
    /// Entry 0 of the node's `interrupts`.
    Node(Node<'static>),
    /// A specifier for the interrupt controller `parent` (a routed PCI INTx pin).
    Routed {
        parent: Node<'static>,
        spec: fdt::Specifier,
    },
}

pub struct Device {
    /// DT path or PCI address, for messages.
    pub label: &'static str,
    pub device_id: u32,
    pub binding: Binding,
    pub irq: Irq,
    /// The IOMMU (phandle) and stream the device's DMA goes through.
    pub iommu: Option<(u32, u32)>,
}

/// The transport a bound device's driver uses.
pub enum Transport {
    Mmio(MmioTransport<&'static MmioRegion>),
    Pci(PciTransport<MmioView<'static>>),
}

macro_rules! each {
    ($self:ident, $t:ident => $e:expr) => {
        match $self {
            Transport::Mmio($t) => $e,
            Transport::Pci($t) => $e,
        }
    };
}

impl virtio::Transport for Transport {
    fn device_id(&self) -> u32 {
        each!(self, t => t.device_id())
    }
    fn read_status(&self) -> u32 {
        each!(self, t => t.read_status())
    }
    fn write_status(&self, status: u32) {
        each!(self, t => t.write_status(status))
    }
    fn device_features(&self) -> u64 {
        each!(self, t => t.device_features())
    }
    fn write_driver_features(&self, features: u64) {
        each!(self, t => t.write_driver_features(features))
    }
    fn queue_max(&self, index: u16) -> u16 {
        each!(self, t => t.queue_max(index))
    }
    fn queue_enabled(&self, index: u16) -> bool {
        each!(self, t => t.queue_enabled(index))
    }
    fn enable_queue(&self, index: u16, size: u16, desc: u64, avail: u64, used: u64) {
        each!(self, t => t.enable_queue(index, size, desc, avail, used))
    }
    fn notify(&self, index: u16) {
        each!(self, t => t.notify(index))
    }
    fn ack_interrupt(&self) -> u32 {
        each!(self, t => t.ack_interrupt())
    }
    fn config_generation(&self) -> u32 {
        each!(self, t => t.config_generation())
    }
    fn config8(&self, offset: usize) -> u8 {
        each!(self, t => t.config8(offset))
    }
    fn write_config8(&self, offset: usize, value: u8) {
        each!(self, t => t.write_config8(offset, value))
    }
    fn config32(&self, offset: usize) -> u32 {
        each!(self, t => t.config32(offset))
    }
    fn write_config32(&self, offset: usize, value: u32) {
        each!(self, t => t.write_config32(offset, value))
    }
}

fn window(bars: &[Option<&'static MmioRegion>; 6], r: Region) -> Option<MmioView<'static>> {
    let bar = (*bars.get(usize::from(r.bar))?)?;
    let offset = usize::try_from(r.offset).ok()?;
    let len = usize::try_from(r.length).ok()?;
    (offset.checked_add(len)? <= mmio::Io::size(bar)).then(|| bar.view(offset, len))
}

/// Why a virtio device could not be set up (transport, interrupt or DMA domain). Contained: the
/// device stays unbound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceError {
    Transport(virtio::Error),
    /// Behind an IOMMU but without VIRTIO_F_ACCESS_PLATFORM: it would take IOVAs for
    /// physical addresses.
    BypassesIommu,
    Irq(crate::interrupts::IrqError),
    /// The interrupt could not be registered through the device tree (devgraph's own message).
    IrqSetup(&'static str),
    Iommu(crate::iommu::IommuError),
}

impl DeviceError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Transport(e) => e.as_str(),
            Self::BypassesIommu => "device bypasses its IOMMU (no VIRTIO_F_ACCESS_PLATFORM)",
            Self::Irq(e) => e.as_str(),
            Self::IrqSetup(why) => why,
            Self::Iommu(e) => e.as_str(),
        }
    }
}

impl core::fmt::Display for DeviceError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<virtio::Error> for DeviceError {
    fn from(e: virtio::Error) -> Self {
        Self::Transport(e)
    }
}

impl From<crate::interrupts::IrqError> for DeviceError {
    fn from(e: crate::interrupts::IrqError) -> Self {
        Self::Irq(e)
    }
}

impl From<crate::iommu::IommuError> for DeviceError {
    fn from(e: crate::iommu::IommuError) -> Self {
        Self::Iommu(e)
    }
}

/// Why a driver service could not bind its virtio device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    Block(crate::block::BlockError),
    Display(crate::display::BindError),
    Input(crate::input::BindError),
}

impl BindError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Block(e) => e.as_str(),
            Self::Display(e) => e.as_str(),
            Self::Input(e) => e.as_str(),
        }
    }
}

impl core::fmt::Display for BindError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Device {
    /// A fresh transport onto the device (dropping it resets the device).
    pub fn transport(&'static self) -> Result<Transport, DeviceError> {
        let t = match &self.binding {
            Binding::Mmio(regs) => Transport::Mmio(MmioTransport::new(*regs)?),
            Binding::Pci { layout, bars, .. } => {
                Transport::Pci(PciTransport::new(self.device_id, layout, |r| {
                    window(bars, r)
                })?)
            }
        };
        if self.iommu.is_some() && t.device_features() & F_ACCESS_PLATFORM == 0 {
            // It would take IOVAs for physical addresses (QEMU: iommu_platform=on).
            return Err(DeviceError::BypassesIommu);
        }
        Ok(t)
    }

    /// Reads and acknowledges the device's interrupt causes. For interrupt handlers: touches
    /// only the status register (virtio-mmio) or ISR byte (virtio-pci).
    pub fn ack_interrupt(&self) -> u32 {
        match &self.binding {
            Binding::Mmio(regs) => virtio::mmio::ack_interrupt(*regs),
            Binding::Pci { layout, bars, .. } => {
                window(bars, layout.isr).map_or(0, |isr| virtio::pci::ack_interrupt(&isr))
            }
        }
    }

    /// Installs the interrupt handler.
    pub fn register_irq(&self, handler: fn()) -> Result<(), DeviceError> {
        self.register_handler(crate::interrupts::leak(handler))
    }

    /// Installs a handler that carries its own state (the device it serves).
    pub fn register_handler(
        &self,
        handler: &'static dyn crate::interrupts::IrqHandler,
    ) -> Result<(), DeviceError> {
        match &self.irq {
            Irq::Node(node) => crate::interrupts::register_irq_with(*node, 0, handler)
                .map(|_| ())
                .map_err(|e| match e {
                    ProbeError::Failed(why) => DeviceError::IrqSetup(why),
                    _ => DeviceError::IrqSetup("interrupt registration failed"),
                }),
            Irq::Routed { parent, spec } => {
                crate::interrupts::register_exclusive_with(*parent, spec.cells(), handler)?;
                Ok(())
            }
        }
    }

    /// DMA memory for a new binding: a fresh IOMMU domain when the device is behind one.
    pub fn dma(&self) -> Result<dma::Allocator, DeviceError> {
        match self.iommu {
            None => Ok(dma::Allocator::Direct),
            Some((phandle, sid)) => Ok(dma::Allocator::Mapped(crate::iommu::attach(
                phandle, sid, self.label,
            )?)),
        }
    }

    /// Lets the device master the bus (DMA), or stops it. virtio-mmio devices always can.
    pub fn set_bus_master(&self, on: bool) {
        if let Binding::Pci { func, .. } = &self.binding {
            func.enable(true, on);
        }
    }
}

/// Whether a service here drives virtio devices of type `device_id`.
pub fn drives(device_id: u32) -> bool {
    matches!(
        device_id,
        virtio_blk::DEVICE_ID | virtio_gpu::DEVICE_ID | virtio_input::DEVICE_ID
    )
}

/// Binds `dev` to the service for its device type, if any. `Ok(false)`: no driver.
pub fn bind(dev: Device) -> Result<bool, BindError> {
    let id = dev.device_id;
    if !drives(id) {
        return Ok(false);
    }
    let dev: &'static Device = Box::leak(Box::new(dev));
    match id {
        virtio_blk::DEVICE_ID => crate::block::bind(dev).map_err(BindError::Block)?,
        virtio_gpu::DEVICE_ID => crate::display::bind(dev).map_err(BindError::Display)?,
        _ => crate::input::bind(dev).map_err(BindError::Input)?,
    }
    Ok(true)
}

/// A `'static` label for messages (devices live for the whole boot).
pub fn label(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// virtio-mmio slots: identification, then binding of the driven device types.
pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    let io = p.claim(0)?;
    let id = match virtio::mmio::identify(&io) {
        Err(_) => return Err(ProbeError::Failed("no virtio-mmio magic")),
        Ok(None) => return Err(ProbeError::Absent),
        Ok(Some(id)) => id,
    };
    kprintln!(
        "  virtio     : {} {} device (ID {}), transport v{}, vendor {:#x}",
        p.node.path(),
        virtio::device_name(id.device_id),
        id.device_id,
        id.version,
        id.vendor_id
    );
    if !drives(id.device_id) {
        return Ok(());
    }
    if p.node.property("dma-coherent").is_none() {
        return Err(ProbeError::Failed(
            "DMA not coherent (cache maintenance not supported)",
        ));
    }
    if p.node.property("iommus").is_some() {
        return Err(ProbeError::Failed(
            "behind an IOMMU (supported for PCI functions only)",
        ));
    }
    if id.version != 2 {
        return Err(ProbeError::Failed(
            "legacy transport (QEMU: -global virtio-mmio.force-legacy=false)",
        ));
    }
    let dev = Device {
        label: label(alloc::format!("{}", p.node.path())),
        device_id: id.device_id,
        binding: Binding::Mmio(Box::leak(Box::new(io))),
        irq: Irq::Node(p.node),
        iommu: None,
    };
    bind(dev)
        .map(|_| ())
        .map_err(|e| ProbeError::Failed(e.as_str()))
}
