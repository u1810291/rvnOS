//! Interrupt controller binding, per-CPU bring-up, IPIs and IRQ dispatch.
//!
//! One distributor (shared; its read-modify-write updates take `DIST_LOCK`) and one
//! redistributor frame per CPU (each CPU touches only its own). SGIs and PPIs are banked per
//! CPU, so every SGI/PPI registered on the boot CPU is recorded in `LOCAL` and enabled again
//! by each secondary in [`init_secondary`].

use alloc::sync::Arc;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use devgraph::ProbeError;
use fdt::Node;
use gic_v3::{CpuInterface, Distributor, Redistributor, Trigger};
use kcore::exception::TrapFrame;
use kcore::smp::MAX_CPUS;
use kcore::sync::{BootCell, IrqCell, SpinLock};
use mmio::{MmioRegion, MmioView};

use crate::devices::Probe;

/// Adapter from the driver's trait to kcore's system-register accessors.
struct SysregCpuInterface;

impl CpuInterface for SysregCpuInterface {
    fn enable_system_registers(&self) -> bool {
        kcore::gic_cpu::enable_system_registers()
    }
    fn set_priority_mask(&self, mask: u8) {
        kcore::gic_cpu::set_priority_mask(mask)
    }
    fn set_binary_point(&self, value: u8) {
        kcore::gic_cpu::set_binary_point(value)
    }
    fn enable_group1(&self, enable: bool) {
        kcore::gic_cpu::enable_group1(enable)
    }
    fn acknowledge(&self) -> u32 {
        kcore::gic_cpu::acknowledge()
    }
    fn end_of_interrupt(&self, intid: u32) {
        kcore::gic_cpu::end_of_interrupt(intid)
    }
}

struct Gic {
    dist: Distributor<MmioRegion>,
    /// The whole redistributor region; each CPU uses its own frame inside it.
    gicr: MmioRegion,
    stride: Option<usize>,
    /// Identifies the GIC in `interrupt-parent` references without a DT search.
    phandle: u32,
    cells: usize,
}

static GIC: BootCell<Gic> = BootCell::new();
static DIST_LOCK: SpinLock = SpinLock::new();
/// Offset of each CPU's redistributor frame in `gicr` (usize::MAX = not set up).
static FRAMES: [AtomicUsize; MAX_CPUS] = [const { AtomicUsize::new(usize::MAX) }; MAX_CPUS];
/// SGIs/PPIs (INTID < 32) enabled on the boot CPU, to repeat on each secondary.
static LOCAL: IrqCell<[Option<Trigger>; 32]> = IrqCell::new([None; 32]);

const MAX_INTID: usize = gic_v3::FIRST_SPECIAL_INTID as usize;

/// Handles one interrupt line. The handler is a value: a driver puts its per-device state in it
/// (the device, its wait queue) and registers one per device, instead of keeping that state in
/// statics that allow one device only. `handle` runs in interrupt context: acknowledge the
/// device, wake a waiter, return; no blocking and no heap allocation.
pub trait IrqHandler: Send + Sync {
    fn handle(&self);
}

/// Adapter for the plain-function handlers that need no state.
struct FnHandler(fn());

impl IrqHandler for FnHandler {
    fn handle(&self) {
        (self.0)();
    }
}

pub fn leak(handler: fn()) -> &'static dyn IrqHandler {
    alloc::boxed::Box::leak(alloc::boxed::Box::new(FnHandler(handler)))
}

/// What the table holds. The kernel's own lines (tick, IPIs) and drivers that stay for the
/// whole boot use `Static`, which costs dispatch no reference counting; `Shared` belongs to a
/// driver that can be removed.
#[derive(Clone)]
enum Handler {
    Static(&'static dyn IrqHandler),
    Shared(Arc<dyn IrqHandler>),
}

type HandlerTable = [Option<Handler>; MAX_INTID];
static HANDLERS: IrqCell<HandlerTable> = IrqCell::new([const { None }; MAX_INTID]);
/// The INTID whose `Shared` handler each CPU is running. Set under the `HANDLERS` lock and
/// cleared after the CPU's reference is gone, so once [`release`] has emptied the slot and no
/// CPU shows the INTID, no reference is left in interrupt context.
const IDLE: u32 = u32::MAX;
static RUNNING: [AtomicU32; MAX_CPUS] = [const { AtomicU32::new(IDLE) }; MAX_CPUS];
static UNHANDLED: IrqCell<u64> = IrqCell::new(0);

fn gic_error(e: gic_v3::Error) -> ProbeError {
    match e {
        gic_v3::Error::Timeout(_) => ProbeError::TimedOut,
        other => ProbeError::Failed(other.as_str()),
    }
}

fn local_frame(gic: &Gic) -> Option<Redistributor<MmioView<'_>>> {
    let offset = FRAMES[kcore::cpu::id()].load(Ordering::Acquire);
    (offset != usize::MAX)
        .then(|| Redistributor::new(gic.gicr.view(offset, gic_v3::REDIST_FRAME_SIZE)))
}

/// Finds, wakes and resets this CPU's redistributor and enables its CPU interface.
fn init_this_cpu(gic: &Gic) -> Result<usize, gic_v3::Error> {
    let affinity = kcore::cpu::affinity();
    let offset = gic_v3::find_redistributor(&gic.gicr, affinity, gic.stride).ok_or(
        gic_v3::Error::Timeout("no redistributor matches this CPU's affinity"),
    )?;
    let redist = Redistributor::new(gic.gicr.view(offset, gic_v3::REDIST_FRAME_SIZE));
    redist.init()?;
    gic_v3::init_cpu_interface(&SysregCpuInterface)?;
    FRAMES[kcore::cpu::id()].store(offset, Ordering::Release);
    Ok(offset)
}

pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    let node = p.node;
    if node.prop_u32("#redistributor-regions").unwrap_or(1) != 1 {
        return Err(ProbeError::Failed(
            "more than one redistributor region (not supported yet)",
        ));
    }
    let dist = Distributor::new(p.claim(0)?);
    let gicr = p.claim(1)?;
    dist.init().map_err(gic_error)?;
    let phandle = node
        .prop_u32("phandle")
        .ok_or(ProbeError::Failed("GIC node has no phandle"))?;
    let gic = GIC.set(Gic {
        dist,
        gicr,
        stride: node.prop_u64("redistributor-stride").map(|s| s as usize),
        phandle,
        cells: node.prop_u32("#interrupt-cells").unwrap_or(3) as usize,
    });
    let offset = init_this_cpu(gic).map_err(gic_error)?;
    kprintln!(
        "  gic        : GICv3, {} INTIDs, boot CPU frame {:#x} (affinity {:#x})",
        gic.dist.lines(),
        gic.gicr.base() + offset,
        kcore::cpu::affinity()
    );
    kcore::exception::set_irq_handler(dispatch);
    Ok(())
}

pub fn is_ready() -> bool {
    GIC.get().is_some()
}

/// Why an interrupt could not be registered or a secondary CPU's interface could not start.
/// Contained for a device (it stays unbound), fatal for a CPU's own interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrqError {
    /// The controller driver is not up yet.
    NotInitialised,
    NotReady,
    NoRedistributor,
    /// This CPU's redistributor frame was not found.
    NoRedistributorForCpu,
    /// The interrupt parent is not the GIC.
    WrongParent,
    BadSpecifier,
    /// The line already has a handler (sharing is not supported).
    InUse,
    OutOfRange,
    /// Nothing to release on this line.
    NotRegistered,
    /// A handler cannot release its own line: it would wait for itself.
    InHandler,
    Gic(gic_v3::Error),
}

impl IrqError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NotInitialised => "interrupt controller not initialised",
            Self::NotReady => "interrupt controller not ready",
            Self::NoRedistributor => "no redistributor frame",
            Self::NoRedistributorForCpu => "no redistributor frame for this CPU",
            Self::WrongParent => "interrupt parent is not the GIC",
            Self::BadSpecifier => "unsupported interrupt specifier",
            Self::InUse => "interrupt line already in use (sharing not supported)",
            Self::OutOfRange => "INTID out of range",
            Self::NotRegistered => "no handler on this interrupt line",
            Self::InHandler => "interrupt line released from its own handler",
            Self::Gic(e) => e.as_str(),
        }
    }
}

impl core::fmt::Display for IrqError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<gic_v3::Error> for IrqError {
    fn from(e: gic_v3::Error) -> Self {
        Self::Gic(e)
    }
}

/// On a secondary CPU: bring up its redistributor and CPU interface and enable every SGI/PPI
/// the boot CPU registered.
pub fn init_secondary() -> Result<(), IrqError> {
    let gic = GIC.get().ok_or(IrqError::NotInitialised)?;
    init_this_cpu(gic)?;
    let redist = local_frame(gic).ok_or(IrqError::NoRedistributor)?;
    let local = LOCAL.with(|l| *l);
    for (intid, trigger) in local
        .iter()
        .enumerate()
        .filter_map(|(i, t)| t.map(|t| (i as u32, t)))
    {
        let r = if intid < 16 {
            redist.enable_sgi(intid)
        } else {
            redist.enable_ppi(intid, trigger)
        };
        r?;
    }
    Ok(())
}

/// Decodes interrupt `index` of `node` and installs `handler` for it. Returns the INTID.
pub fn register_irq(node: Node<'static>, index: usize, handler: fn()) -> Result<u32, ProbeError> {
    register_irq_with(node, index, leak(handler))
}

/// As [`register_irq`] for a handler that carries its device's state. The line must be free.
pub fn register_irq_with(
    node: Node<'static>,
    index: usize,
    handler: &'static dyn IrqHandler,
) -> Result<u32, ProbeError> {
    let line = resolve(node, index)?;
    register_handler(line.intid, line.trigger, handler)
        .map_err(|e| ProbeError::Failed(e.as_str()))?;
    Ok(line.intid)
}

/// An interrupt line a device is wired to.
#[derive(Debug, Clone, Copy)]
pub struct Line {
    intid: u32,
    trigger: Trigger,
}

impl Line {
    /// Installs the handler of a driver that can be removed. The line must be free.
    pub fn attach(self, handler: Arc<dyn IrqHandler>) -> Result<(), ProbeError> {
        register_shared(self.intid, self.trigger, handler)
            .map_err(|e| ProbeError::Failed(e.as_str()))
    }

    /// See [`release`].
    pub fn release(self) -> Result<(), IrqError> {
        release(self.intid)
    }
}

/// Decodes interrupt `index` of `node` without installing anything.
pub fn resolve(node: Node<'static>, index: usize) -> Result<Line, ProbeError> {
    let gic = GIC
        .get()
        .ok_or(ProbeError::Failed("interrupt controller not ready"))?;
    if node.interrupt_parent_phandle() != Some(gic.phandle) {
        return Err(ProbeError::Failed("interrupt parent is not the GIC"));
    }
    let spec = node
        .interrupts_with_cells(gic.cells)
        .and_then(|mut i| i.nth(index))
        .ok_or(ProbeError::Failed("interrupt specifier missing"))?;
    let (intid, trigger) = gic_v3::decode_specifier(spec.cells())
        .ok_or(ProbeError::Failed("unsupported interrupt specifier"))?;
    Ok(Line { intid, trigger })
}

/// Decodes `spec`, a specifier for the interrupt controller `parent` (a routed PCI INTx
/// pin), and installs `handler` for it. Refuses a line that already has a handler: shared
/// lines are not supported. Returns the INTID.
pub fn register_exclusive_with(
    parent: Node<'static>,
    spec: &[u32],
    handler: &'static dyn IrqHandler,
) -> Result<u32, IrqError> {
    let gic = GIC.get().ok_or(IrqError::NotReady)?;
    if parent.prop_u32("phandle") != Some(gic.phandle) || spec.len() != gic.cells {
        return Err(IrqError::WrongParent);
    }
    let (intid, trigger) = gic_v3::decode_specifier(spec).ok_or(IrqError::BadSpecifier)?;
    if HANDLERS.with(|h| h.get(intid as usize).is_some_and(|h| h.is_some())) {
        return Err(IrqError::InUse);
    }
    register_handler(intid, trigger, handler)?;
    Ok(intid)
}

/// Installs `handler` for `intid` and enables it: SGIs/PPIs on this CPU (and, through
/// `LOCAL`, on every secondary started later), SPIs routed to this CPU.
pub fn register(intid: u32, trigger: Trigger, handler: fn()) -> Result<(), IrqError> {
    install(intid, trigger, Handler::Static(leak(handler)), false)
}

/// Installs a stateful handler for `intid` and enables it. Refuses a line that already has a
/// handler ([`IrqError::InUse`]): lines are not shared.
pub fn register_handler(
    intid: u32,
    trigger: Trigger,
    handler: &'static dyn IrqHandler,
) -> Result<(), IrqError> {
    install(intid, trigger, Handler::Static(handler), true)
}

/// As [`register_handler`] for a handler that [`release`] frees.
pub fn register_shared(
    intid: u32,
    trigger: Trigger,
    handler: Arc<dyn IrqHandler>,
) -> Result<(), IrqError> {
    install(intid, trigger, Handler::Shared(handler), true)
}

/// Takes the handler off `intid`. On return the handler is not running on any CPU and will not
/// run again, so its driver can be torn down. An SPI is disabled in the distributor first; on
/// an error nothing has changed. SGIs and PPIs are banked per CPU and stay enabled: one that
/// still arrives is counted as unhandled.
///
/// Waits for a handler running on another CPU, so do not hold a lock that handler takes.
pub fn release(intid: u32) -> Result<(), IrqError> {
    let gic = GIC.get().ok_or(IrqError::NotInitialised)?;
    let slot = intid as usize;
    if slot >= MAX_INTID {
        return Err(IrqError::OutOfRange);
    }
    // A thread never sees its own CPU here: dispatch clears the mark before it can switch.
    if kcore::irq::without_interrupts(|| RUNNING[kcore::cpu::id()].load(Ordering::Relaxed) == intid)
    {
        return Err(IrqError::InHandler);
    }
    if HANDLERS.with(|h| h[slot].is_none()) {
        return Err(IrqError::NotRegistered);
    }
    if intid >= 32 {
        DIST_LOCK.with(|| gic.dist.disable_spi(intid))?;
    }
    let handler = HANDLERS.with(|h| h[slot].take());
    while RUNNING.iter().any(|r| r.load(Ordering::Acquire) == intid) {
        core::hint::spin_loop();
    }
    drop(handler); // possibly the last reference: here, not in interrupt context
    Ok(())
}

fn install(
    intid: u32,
    trigger: Trigger,
    handler: Handler,
    exclusive: bool,
) -> Result<(), IrqError> {
    let gic = GIC.get().ok_or(IrqError::NotInitialised)?;
    let slot = intid as usize;
    if slot >= MAX_INTID {
        return Err(IrqError::OutOfRange);
    }
    let taken = HANDLERS.with(|h| {
        if exclusive && h[slot].is_some() {
            return false;
        }
        h[slot] = Some(handler);
        true
    });
    if !taken {
        return Err(IrqError::InUse);
    }
    let result = enable(gic, intid, trigger);
    if result.is_err() {
        // Do not keep a handler (and the device it owns) on a line that never came up.
        drop(HANDLERS.with(|h| h[slot].take()));
    }
    result
}

fn enable(gic: &Gic, intid: u32, trigger: Trigger) -> Result<(), IrqError> {
    let result = if intid < 32 {
        let redist = local_frame(gic).ok_or(IrqError::NoRedistributorForCpu)?;
        LOCAL.with(|l| l[intid as usize] = Some(trigger));
        if intid < 16 {
            redist.enable_sgi(intid)
        } else {
            redist.enable_ppi(intid, trigger)
        }
    } else {
        let route = gic_v3::irouter_value(kcore::cpu::affinity());
        DIST_LOCK.with(|| gic.dist.enable_spi(intid, trigger, route))
    };
    Ok(result?)
}

/// Sends SGI `intid` to the CPU with packed affinity `affinity`.
pub fn send_sgi(intid: u32, affinity: u32) {
    if let Some(value) = gic_v3::sgi1r_value(intid, affinity) {
        kcore::gic_cpu::send_sgi1(value);
    }
}

pub fn unhandled_count() -> u64 {
    UNHANDLED.with(|n| *n)
}

fn dispatch(_frame: &mut TrapFrame) {
    let cpu = SysregCpuInterface;
    loop {
        let intid = cpu.acknowledge();
        if intid >= gic_v3::FIRST_SPECIAL_INTID {
            break;
        }
        crate::trace::event(crate::trace::Event::Irq, u64::from(intid), 0);
        // Copy the handler out so it may itself use HANDLERS (e.g. register another IRQ).
        let handler = HANDLERS.with(|h| {
            let handler = h[intid as usize].clone();
            if matches!(handler, Some(Handler::Shared(_))) {
                RUNNING[kcore::cpu::id()].store(intid, Ordering::Relaxed);
            }
            handler
        });
        match handler {
            Some(Handler::Static(handler)) => handler.handle(),
            Some(Handler::Shared(handler)) => {
                handler.handle();
                drop(handler);
                RUNNING[kcore::cpu::id()].store(IDLE, Ordering::Release);
            }
            None => UNHANDLED.with(|n| *n += 1),
        }
        cpu.end_of_interrupt(intid);
    }
    // All interrupts acknowledged and ended: a context switch requested by a handler
    // (timer slice, wake-up) happens here.
    crate::sched::preempt_point();
}
