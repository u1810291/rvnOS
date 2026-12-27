//! Device binding: the early console, then the dependency graph for everything else.
//!
//! Every driver is listed in [`DRIVERS`] with the DT `compatible` strings it handles and the
//! supplier properties it can do without. `devgraph` turns the DT into a graph, and each
//! probe runs once, after its suppliers, and is timed against [`PROBE_BUDGET_MS`]. With one
//! CPU and no threads a probe cannot be preempted, so the budget is checked when it returns
//! (reported as OVER BUDGET); drivers bound their own polling. Preemptive timeouts need
//! kernel threads (K5).
//! `devgraph.fail=<compatible>` on the command line makes that driver's probe report a
//! timeout without running, to exercise failure handling.
//!
//! Boot output is the summary plus every node that is not bound; `devgraph.verbose` (or the
//! `devices` shell command) prints the full table. Console output is boot time: every byte
//! is an MMIO write (about 3 µs per byte at the Pixel's 3 Mbaud; Track 2 T2-B01: Google
//! saved 1.6 s on the 2016 Pixel by trimming bootloader UART logging).

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;

use devgraph::dt::{self, DriverMatch, DtGraph};
use devgraph::{NodeId, Outcome, ProbeError, RebindError, RemoveError, Summary};
use fdt::{Fdt, Node};
use kcore::resources::{OwnedMmio, claim_mmio, claim_owned};
use kcore::sync::{BootCell, IrqCell};
use mmio::MmioRegion;
use pl011::Pl011;
use samsung_uart::SamsungUart;

use crate::cmdline::Cmdline;
use crate::console::EarlyConsole;
use crate::interrupts::Line;
use crate::wait::SleepLock;

pub const PROBE_BUDGET_MS: u64 = 50;

/// What a probe function gets: its node and the whole DT.
pub struct Probe {
    pub node: Node<'static>,
    pub fdt: Fdt<'static>,
}

impl Probe {
    /// Claims (and maps) the node's `reg` entry `index`.
    pub fn claim(&self, index: usize) -> Result<MmioRegion, ProbeError> {
        let reg = self
            .node
            .mmio_region(index)
            .ok_or(ProbeError::Failed("no CPU-addressable reg"))?;
        claim_mmio(reg.base, reg.size).map_err(|_| ProbeError::Failed("MMIO claim refused"))
    }

    /// As [`Self::claim`], given back when the driver instance is dropped.
    pub fn claim_owned(&self, index: usize) -> Result<OwnedMmio, ProbeError> {
        let reg = self
            .node
            .mmio_region(index)
            .ok_or(ProbeError::Failed("no CPU-addressable reg"))?;
        claim_owned(reg.base, reg.size).map_err(|_| ProbeError::Failed("MMIO claim refused"))
    }

    /// The node's interrupt `index`, to [`Line::attach`] a handler to.
    pub fn irq(&self, index: usize) -> Result<Line, ProbeError> {
        crate::interrupts::resolve(self.node, index)
    }
}

/// A driver whose value is one bound device: all of the device's state is in it, so a driver
/// binds any number of devices, and each can be removed and bound again ([`unbind`],
/// [`bind`]).
pub trait Driver: Send + Sync {
    /// Sets the device up. On an error everything acquired must be given back, which
    /// `OwnedMmio` and dropping the half-built value do.
    fn probe(p: &Probe) -> Result<Arc<Self>, ProbeError>
    where
        Self: Sized;

    /// Stops the device: no interrupt, no DMA, no longer offered to consumers. On an error the
    /// device must still work. Called from a thread; devices that depend on this one are
    /// already removed. The registers are given back when the last reference drops.
    fn remove(&self) -> Result<(), &'static str>;

    /// The machine is about to turn off or reset: stop the interrupts and DMA the next kernel
    /// would not expect. Takes bounded time. The instance stays bound. Called from a thread,
    /// consumers before their suppliers. Most devices need nothing.
    fn shutdown(&self) {}
}

#[derive(Clone, Copy)]
enum ProbeFn {
    Instance(fn(&Probe) -> Result<Arc<dyn Driver>, ProbeError>),
    /// A driver that keeps its state in statics and stays for the whole boot.
    Fixed(fn(&Probe) -> Result<(), ProbeError>),
}

pub struct DriverEntry {
    pub name: &'static str,
    pub matches: DriverMatch<'static>,
    probe: ProbeFn,
}

fn probe_instance<D: Driver + 'static>(p: &Probe) -> Result<Arc<dyn Driver>, ProbeError> {
    D::probe(p).map(|d| d as Arc<dyn Driver>)
}

const fn driver<D: Driver + 'static>(
    name: &'static str,
    compatible: &'static [&'static str],
) -> DriverEntry {
    entry(name, compatible, ProbeFn::Instance(probe_instance::<D>))
}

const fn fixed(
    name: &'static str,
    compatible: &'static [&'static str],
    probe: fn(&Probe) -> Result<(), ProbeError>,
) -> DriverEntry {
    entry(name, compatible, ProbeFn::Fixed(probe))
}

const fn entry(
    name: &'static str,
    compatible: &'static [&'static str],
    probe: ProbeFn,
) -> DriverEntry {
    DriverEntry {
        name,
        matches: DriverMatch {
            compatible,
            optional: &[],
        },
        probe,
    }
}

pub static DRIVERS: &[DriverEntry] = &[
    fixed("gic-v3", &["arm,gic-v3"], crate::interrupts::probe),
    fixed(
        "arm-timer",
        &["arm,armv8-timer", "arm,armv7-timer"],
        crate::tick::probe,
    ),
    driver::<crate::rtc::Rtc>("pl031-rtc", &["arm,pl031"]),
    driver::<crate::gpio::Gpio>("pl061-gpio", &["arm,pl061"]),
    driver::<crate::gpio::GpioKeys>("gpio-keys", &["gpio-keys"]),
    fixed("virtio-mmio", &["virtio,mmio"], crate::virtio::probe),
    fixed("smmu-v3", &["arm,smmu-v3"], crate::iommu::probe),
    fixed("pci-host", &["pci-host-ecam-generic"], crate::pci::probe),
    fixed("pl011", &["arm,pl011"], secondary_uart),
    fixed("gs101-uart", &["google,gs101-uart"], secondary_uart),
    fixed(
        "psci",
        &["arm,psci-1.0", "arm,psci-0.2", "arm,psci"],
        no_psci,
    ),
];

fn secondary_uart(_: &Probe) -> Result<(), ProbeError> {
    Err(ProbeError::Failed(
        "only the boot console UART is supported",
    ))
}

fn no_psci(_: &Probe) -> Result<(), ProbeError> {
    Err(ProbeError::Failed("PSCI method missing or unknown"))
}

pub fn console_from_dt(fdt: &Fdt) -> Result<EarlyConsole, &'static str> {
    let (node, _options) = fdt.stdout().ok_or("no usable /chosen/stdout-path")?;
    let reg = node
        .mmio_region(0)
        .ok_or("console node has no CPU-addressable reg")?;
    let io = claim_mmio(reg.base, reg.size).map_err(|_| "console MMIO claim refused")?;
    if node.is_compatible("arm,pl011") {
        let uart = Pl011::new(io);
        uart.enable();
        Ok(EarlyConsole::Pl011(uart))
    } else if node.is_compatible("google,gs101-uart") {
        Ok(EarlyConsole::Samsung(SamsungUart::new(io)))
    } else {
        Err("no driver for the stdout-path device")
    }
}

struct Devices {
    fdt: Fdt<'static>,
    graph: IrqCell<DtGraph<'static>>,
    /// The instance of every bound [`Driver`].
    instances: IrqCell<Instances>,
    /// Held across [`bind`] and [`unbind`]: one change to the graph at a time.
    changing: SleepLock<()>,
    fault: Option<&'static str>,
    verbose: bool,
}

type Instances = BTreeMap<NodeId, Arc<dyn Driver>>;

static DEVICES: BootCell<Devices> = BootCell::new();

/// Builds and runs the device graph. Call once, with interrupts masked.
pub fn probe_all(fdt: Fdt<'static>, cmdline: &Cmdline<'static>) -> Summary {
    let matches: Vec<DriverMatch> = DRIVERS.iter().map(|d| d.matches).collect();
    let mut g = dt::build(&fdt, &matches);
    crate::timeline::mark("graph-built");
    let console = fdt.stdout().map(|(n, _)| n.offset());
    let early: Vec<usize> = g
        .graph
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            Some(e.payload.node.offset()) == console
                || (DRIVERS[e.payload.driver].name == "psci" && crate::power::available())
        })
        .map(|(id, _)| id)
        .collect();
    for id in early {
        g.graph.mark_early(id);
    }
    let fault = cmdline.value("devgraph.fail");
    let mut instances = Instances::new();
    let summary = g
        .graph
        .run(budget(), kcore::timer::counter, |id, b, _deadline| {
            if fault.is_some_and(|c| b.node.is_compatible(c)) {
                return Err(ProbeError::TimedOut); // injected
            }
            let p = Probe { node: b.node, fdt };
            match DRIVERS[b.driver].probe {
                ProbeFn::Instance(probe) => {
                    instances.insert(id, probe(&p)?);
                    Ok(())
                }
                ProbeFn::Fixed(probe) => probe(&p),
            }
        });
    crate::timeline::mark("probed");
    let devices = DEVICES.set(Devices {
        fdt,
        graph: IrqCell::new(g),
        instances: IrqCell::new(instances),
        changing: SleepLock::new(),
        fault,
        verbose: cmdline.has("devgraph.verbose"),
    });
    devices.changing.install(());
    print_devices(devices, !devices.verbose);
    summary
}

pub fn summary() -> Option<(Summary, Option<&'static str>)> {
    DEVICES
        .get()
        .map(|d| (d.graph.with(|g| g.graph.summary()), d.fault))
}

fn budget() -> u64 {
    kcore::timer::frequency() * PROBE_BUDGET_MS / 1000
}

/// Why [`bind`] or [`unbind`] did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleError {
    /// No such device-tree node, or no driver for it.
    NoDevice,
    /// The driver stays for the whole boot (it does not implement [`Driver`]).
    Fixed,
    Remove(RemoveError),
    Rebind(RebindError),
    /// The driver could not stop the device; it is still bound.
    Refused(&'static str),
    Probe(ProbeError),
}

impl core::fmt::Display for LifecycleError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let device = |f: &mut core::fmt::Formatter<'_>, why: &str, id: NodeId| match DEVICES
            .get()
            .map(|d| d.graph.with(|g| g.graph.entries()[id].payload.node))
        {
            Some(node) => write!(f, "{why} {}", node.path()),
            None => f.write_str(why),
        };
        match *self {
            Self::NoDevice => f.write_str("no such device"),
            Self::Fixed => f.write_str("its driver cannot be removed or bound again"),
            Self::Remove(RemoveError::NotBound) => f.write_str("not bound"),
            Self::Remove(RemoveError::InUse { by }) => device(f, "in use by", by),
            Self::Rebind(RebindError::AlreadyBound) => f.write_str("already bound"),
            Self::Rebind(RebindError::NotProbeable) => f.write_str("in a dependency cycle"),
            Self::Rebind(RebindError::SupplierNotReady { supplier }) => {
                device(f, "needs", supplier)
            }
            Self::Refused(why) | Self::Probe(ProbeError::Failed(why)) => f.write_str(why),
            Self::Probe(ProbeError::Absent) => f.write_str("device absent"),
            Self::Probe(ProbeError::TimedOut) => f.write_str("probe timed out"),
        }
    }
}

impl Devices {
    fn find(&self, path: &str) -> Result<(NodeId, dt::Binding<'static>), LifecycleError> {
        let bindings: Vec<dt::Binding> = self
            .graph
            .with(|g| g.graph.entries().iter().map(|e| e.payload).collect());
        bindings
            .into_iter()
            .enumerate()
            .find(|(_, b)| alloc::format!("{}", b.node.path()) == path)
            .ok_or(LifecycleError::NoDevice)
    }
}

/// Removes the driver from the device at `path`. Refused while a device that depends on it is
/// bound. Call from a thread.
pub fn unbind(path: &str) -> Result<(), LifecycleError> {
    let d = DEVICES.get().ok_or(LifecycleError::NoDevice)?;
    let _changing = d.changing.lock();
    let (id, binding) = d.find(path)?;
    if matches!(DRIVERS[binding.driver].probe, ProbeFn::Fixed(_)) {
        return Err(LifecycleError::Fixed);
    }
    d.graph
        .with(|g| g.graph.check_remove(id))
        .map_err(LifecycleError::Remove)?;
    let instance = d
        .instances
        .with(|i| i.get(&id).cloned())
        .ok_or(LifecycleError::Remove(RemoveError::NotBound))?;
    instance.remove().map_err(LifecycleError::Refused)?;
    d.graph.with(|g| g.graph.mark_removed(id));
    // Both references go here, outside the locks: usually the last ones, which gives the
    // registers back.
    drop(d.instances.with(|i| i.remove(&id)));
    drop(instance);
    Ok(())
}

/// Stops every device for power-off or reset: the disks are made durable first, then each
/// bound instance gets [`Driver::shutdown`], consumers before their suppliers. Holds the
/// change lock to the end, so no bind or unbind interleaves. Call from a thread.
pub fn shutdown() {
    let Some(d) = DEVICES.get() else {
        crate::disks::shutdown();
        return;
    };
    let _changing = d.changing.lock();
    crate::disks::shutdown();
    let order = d.graph.with(|g| g.graph.shutdown_order());
    // Cloned out first: a driver is never called with an IrqCell locked.
    let instances: Vec<Arc<dyn Driver>> = d
        .instances
        .with(|i| order.iter().filter_map(|id| i.get(id).cloned()).collect());
    for instance in instances {
        instance.shutdown();
    }
}

/// Probes the device at `path` again after [`unbind`] or a failed probe. Refused until its
/// suppliers are bound. Call from a thread.
pub fn bind(path: &str) -> Result<(), LifecycleError> {
    let d = DEVICES.get().ok_or(LifecycleError::NoDevice)?;
    let _changing = d.changing.lock();
    let (id, binding) = d.find(path)?;
    let ProbeFn::Instance(probe) = DRIVERS[binding.driver].probe else {
        return Err(LifecycleError::Fixed);
    };
    d.graph
        .with(|g| g.graph.check_rebind(id))
        .map_err(LifecycleError::Rebind)?;
    let start = kcore::timer::counter();
    let result = probe(&Probe {
        node: binding.node,
        fdt: d.fdt,
    });
    let end = kcore::timer::counter();
    let result = result.map(|instance| {
        d.instances.with(|i| i.insert(id, instance));
    });
    d.graph
        .with(|g| g.graph.record(id, start, end, budget(), result));
    result.map_err(LifecycleError::Probe)
}

/// Path of the first device that driver `driver` matches.
pub fn path_of(driver: &str) -> Option<alloc::string::String> {
    let node = DEVICES.get()?.graph.with(|g| {
        g.graph
            .entries()
            .iter()
            .find(|e| DRIVERS[e.payload.driver].name == driver)
            .map(|e| e.payload.node)
    })?;
    Some(alloc::format!("{}", node.path()))
}

pub fn print() {
    if let Some(d) = DEVICES.get() {
        print_devices(d, false);
    }
}

/// `quiet`: only nodes that are not bound or early (failures, timeouts, skips, cycles).
fn print_devices(d: &Devices, quiet: bool) {
    // A copy: printing takes too long to hold the lock (it masks interrupts).
    let graph = d.graph.with(|g| g.clone());
    let s = graph.graph.summary();
    let freq = kcore::timer::frequency();
    let entries = graph.graph.entries();
    let total: u64 = entries.iter().map(|e| e.end.saturating_sub(e.start)).sum();
    kprintln!(
        "  devices    : {} nodes in {} waves: {} bound, {} early, {} absent; {} failed, {} timed out, {} skipped, {} in cycles; {} optional edges relaxed; probes {} us",
        s.nodes,
        s.waves,
        s.bound,
        s.early,
        s.absent,
        s.failed,
        s.timed_out,
        s.skipped,
        s.cycle,
        s.relaxed,
        kcore::timer::ticks_to_us(total, freq)
    );
    if let Some(c) = d.fault {
        kprintln!("  devices    : fault injection: probes of \"{c}\" report a timeout");
    }
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&i| (entries[i].wave.unwrap_or(usize::MAX), i));
    let mut absent: BTreeMap<&str, usize> = BTreeMap::new();
    for i in order {
        let e = &entries[i];
        let name = DRIVERS[e.payload.driver].name;
        if e.outcome == Outcome::Absent {
            *absent.entry(name).or_default() += 1;
            continue;
        }
        if quiet && e.outcome.is_ready() && !e.over_budget {
            continue;
        }
        let wave = e
            .wave
            .map_or(alloc::string::String::from("-"), |w| alloc::format!("{w}"));
        kprint!(
            "DEV {:<2} {:<8} {:<12} {}",
            wave,
            e.outcome.label(),
            name,
            e.payload.node.path()
        );
        match e.outcome {
            Outcome::Bound | Outcome::Failed(_) | Outcome::TimedOut | Outcome::Absent => {
                kprint!("  {} us", kcore::timer::ticks_to_us(e.end - e.start, freq));
            }
            _ => {}
        }
        match e.outcome {
            Outcome::Failed(why) => kprint!("  ({why})"),
            Outcome::Skipped { blocked_by } => {
                kprint!("  (blocked by {})", entries[blocked_by].payload.node.path())
            }
            _ => {}
        }
        if e.over_budget {
            kprint!("  OVER BUDGET");
        }
        if !e.deps.is_empty() && !quiet {
            kprint!("  <-");
            for &dep in &e.deps {
                kprint!(" {}", entries[dep].payload.node.path());
            }
        }
        kprintln!();
    }
    for (name, n) in absent {
        kprintln!("  devices    : {n} {name} node(s) absent (empty slot or no device)");
    }
    let mut suppliers: BTreeMap<usize, (Node<'static>, usize)> = BTreeMap::new();
    for u in &graph.unmanaged {
        suppliers
            .entry(u.supplier.offset())
            .or_insert((u.supplier, 0))
            .1 += 1;
    }
    for (node, consumers) in suppliers.values() {
        kprintln!(
            "  devices    : no driver for supplier {} ({}), used by {consumers} device(s): left as firmware configured it",
            node.path(),
            node.prop_str("compatible").unwrap_or("?")
        );
    }
}
