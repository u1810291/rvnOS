//! virtio devices, whichever bus they sit on: virtio-mmio slots from the DT, or modern
//! virtio-pci functions found by [`crate::pci`]. Both become a [`Device`], which the disk,
//! display and input services bind to: it hands out the transport, acknowledges the
//! device's interrupt, and supplies DMA memory (through the device's IOMMU domain when the
//! DT puts one in front of it).
//!
//! A driven device must be DMA-coherent (QEMU `virt` marks every virtio-mmio node
//! `dma-coherent`, and its PCIe host bridge): the DMA buffers get no cache maintenance.
//! Every disk, display and input device is bound, each as an instance of its own.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;

use devgraph::ProbeError;
use kcore::resources::OwnedMmio;
use mmio::Io;
use virtio::pci::{PciTransport, Region};
use virtio::transport::F_ACCESS_PLATFORM;
use virtio::{MmioTransport, Transport as _};

use crate::devices::{Driver, Probe};
use crate::dma;
use crate::interrupts::{IrqHandler, Line};
use crate::iommu::Domain;
use crate::pci::PciHw;

/// Device registers (a whole claim, or a window of one). Clones share the claim, which is
/// given back when the last of them is dropped.
#[derive(Clone)]
pub struct Regs {
    region: Arc<OwnedMmio>,
    offset: usize,
    len: usize,
}

impl Regs {
    pub fn whole(region: OwnedMmio) -> Self {
        Self {
            len: region.size(),
            offset: 0,
            region: Arc::new(region),
        }
    }

    /// `offset..offset + len` of these registers, if it lies inside them.
    pub fn window(&self, offset: usize, len: usize) -> Option<Regs> {
        (offset.checked_add(len)? <= self.len).then(|| Regs {
            region: self.region.clone(),
            offset: self.offset + offset,
            len,
        })
    }

    /// The offset in the claim of an access of `width` bytes, checked against this window.
    #[track_caller]
    fn at(&self, offset: usize, width: usize) -> usize {
        mmio::check_access(self.len, offset, width);
        self.offset + offset
    }
}

impl Io for Regs {
    fn size(&self) -> usize {
        self.len
    }
    #[track_caller]
    fn read8(&self, offset: usize) -> u8 {
        self.region.read8(self.at(offset, 1))
    }
    #[track_caller]
    fn write8(&self, offset: usize, value: u8) {
        self.region.write8(self.at(offset, 1), value)
    }
    #[track_caller]
    fn read16(&self, offset: usize) -> u16 {
        self.region.read16(self.at(offset, 2))
    }
    #[track_caller]
    fn write16(&self, offset: usize, value: u16) {
        self.region.write16(self.at(offset, 2), value)
    }
    #[track_caller]
    fn read32(&self, offset: usize) -> u32 {
        self.region.read32(self.at(offset, 4))
    }
    #[track_caller]
    fn write32(&self, offset: usize, value: u32) {
        self.region.write32(self.at(offset, 4), value)
    }
    #[track_caller]
    fn read64(&self, offset: usize) -> u64 {
        self.region.read64(self.at(offset, 8))
    }
    #[track_caller]
    fn write64(&self, offset: usize, value: u64) {
        self.region.write64(self.at(offset, 8), value)
    }
}

/// How a device is reached.
pub enum Binding {
    Mmio(Regs),
    Pci(Box<PciHw>),
}

/// One virtio device, owned by the instance that drives it: dropping it gives the registers
/// back.
pub struct Device {
    /// DT path or PCI address, for messages.
    pub label: Arc<str>,
    /// Its path in the device graph ([`crate::devices::unbind`]).
    pub path: String,
    pub device_id: u32,
    pub binding: Binding,
    /// Where its interrupt arrives.
    pub line: Line,
    /// The IOMMU (phandle) and stream the device's DMA goes through.
    pub iommu: Option<(u32, u32)>,
}

/// What the self-tests of refused removals and failed probes take hold of.
pub struct Parts {
    pub line: Line,
    /// The instance's handler on `line`. Drop it before an unbind, which waits for it.
    pub handler: Arc<dyn IrqHandler>,
    /// The IOMMU (phandle) and stream of the device's DMA.
    pub iommu: Option<(u32, u32)>,
}

/// The transport a bound device's driver uses.
pub enum Transport {
    Mmio(MmioTransport<Regs>),
    Pci(PciTransport<Regs>),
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

fn window(bars: &[Option<Regs>; 6], r: Region) -> Option<Regs> {
    let bar = bars.get(usize::from(r.bar))?.as_ref()?;
    let offset = usize::try_from(r.offset).ok()?;
    let len = usize::try_from(r.length).ok()?;
    bar.window(offset, len)
}

/// Why a virtio device could not be set up (transport, interrupt or DMA domain). Contained: the
/// device stays unbound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceError {
    Transport(virtio::Error),
    /// Behind an IOMMU but without VIRTIO_F_ACCESS_PLATFORM: it would take IOVAs for
    /// physical addresses.
    BypassesIommu,
    /// The interrupt handler could not be installed (devgraph's own message).
    IrqSetup(&'static str),
    Iommu(crate::iommu::IommuError),
}

impl DeviceError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Transport(e) => e.as_str(),
            Self::BypassesIommu => "device bypasses its IOMMU (no VIRTIO_F_ACCESS_PLATFORM)",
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
    pub fn transport(&self) -> Result<Transport, DeviceError> {
        let t = match &self.binding {
            Binding::Mmio(regs) => Transport::Mmio(MmioTransport::new(regs.clone())?),
            Binding::Pci(hw) => {
                Transport::Pci(PciTransport::new(self.device_id, &hw.layout, |r| {
                    window(&hw.bars, r)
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
            Binding::Mmio(regs) => virtio::mmio::ack_interrupt(regs),
            Binding::Pci(hw) => {
                window(&hw.bars, hw.layout.isr).map_or(0, |isr| virtio::pci::ack_interrupt(&isr))
            }
        }
    }

    /// Installs a handler on the device's line. The line holds it until it is released.
    pub fn attach(&self, handler: Arc<dyn IrqHandler>) -> Result<(), DeviceError> {
        self.line.attach(handler).map_err(|e| match e {
            ProbeError::Failed(why) => DeviceError::IrqSetup(why),
            _ => DeviceError::IrqSetup("interrupt registration failed"),
        })
    }

    /// DMA memory for a new binding: a fresh IOMMU domain when the device is behind one.
    pub fn dma(&self) -> Result<dma::Allocator, DeviceError> {
        match self.iommu {
            None => Ok(dma::Allocator::Direct),
            Some((phandle, sid)) => Ok(dma::Allocator::Mapped(crate::iommu::attach(
                phandle,
                sid,
                self.label.clone(),
            )?)),
        }
    }

    /// Lets the device master the bus (DMA), or stops it. virtio-mmio devices always can.
    pub fn set_bus_master(&self, on: bool) {
        if let Binding::Pci(hw) = &self.binding {
            hw.set_bus_master(on);
        }
    }

    /// Cuts the device off from memory: bus mastering off, then its IOMMU domain detached.
    /// Reset the device first.
    pub fn cut_off(&self, domain: Option<Domain>) -> Result<(), DeviceError> {
        self.set_bus_master(false);
        match domain {
            Some(domain) => Ok(crate::iommu::detach(domain)?),
            None => Ok(()),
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

/// Binds `dev`, of a type that [`drives`] accepts, to the service for it.
pub fn bind(dev: Device) -> Result<Arc<dyn Driver>, BindError> {
    match dev.device_id {
        virtio_blk::DEVICE_ID => crate::block::probe(dev).map_err(BindError::Block),
        virtio_gpu::DEVICE_ID => crate::display::probe(dev).map_err(BindError::Display),
        _ => crate::input::probe(dev).map_err(BindError::Input),
    }
}

/// A device of a type nobody drives: it stays bound, holding its registers only.
struct Undriven {
    _regs: Regs,
}

impl Driver for Undriven {
    fn remove(&self) -> Result<(), &'static str> {
        Ok(())
    }
}

/// virtio-mmio slots: identification, then binding of the driven device types.
pub fn probe(p: &Probe) -> Result<Arc<dyn Driver>, ProbeError> {
    // An empty slot gives its claim back.
    let io = p.claim_owned(0)?;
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
    let regs = Regs::whole(io);
    if !drives(id.device_id) {
        return Ok(Arc::new(Undriven { _regs: regs }));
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
    let path = alloc::format!("{}", p.node.path());
    let dev = Device {
        label: path.as_str().into(),
        path,
        device_id: id.device_id,
        binding: Binding::Mmio(regs),
        line: p.irq(0)?,
        iommu: None,
    };
    bind(dev).map_err(|e| ProbeError::Failed(e.as_str()))
}
