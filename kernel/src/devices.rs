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
use alloc::vec::Vec;

use devgraph::dt::{self, DriverMatch, DtGraph};
use devgraph::{Outcome, ProbeError, Summary};
use fdt::{Fdt, Node};
use kcore::resources::claim_mmio;
use kcore::sync::BootCell;
use mmio::MmioRegion;
use pl011::Pl011;
use samsung_uart::SamsungUart;

use crate::cmdline::Cmdline;
use crate::console::EarlyConsole;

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
}

pub struct Driver {
    pub name: &'static str,
    pub matches: DriverMatch<'static>,
    pub probe: fn(&Probe) -> Result<(), ProbeError>,
}

const fn driver(
    name: &'static str,
    compatible: &'static [&'static str],
    probe: fn(&Probe) -> Result<(), ProbeError>,
) -> Driver {
    Driver {
        name,
        matches: DriverMatch {
            compatible,
            optional: &[],
        },
        probe,
    }
}

pub static DRIVERS: &[Driver] = &[
    driver("gic-v3", &["arm,gic-v3"], crate::interrupts::probe),
    driver(
        "arm-timer",
        &["arm,armv8-timer", "arm,armv7-timer"],
        crate::tick::probe,
    ),
    driver("pl031-rtc", &["arm,pl031"], crate::rtc::probe),
    driver("pl061-gpio", &["arm,pl061"], crate::gpio::probe),
    driver("gpio-keys", &["gpio-keys"], crate::gpio::keys_probe),
    driver("virtio-mmio", &["virtio,mmio"], crate::virtio::probe),
    driver("smmu-v3", &["arm,smmu-v3"], crate::iommu::probe),
    driver("pci-host", &["pci-host-ecam-generic"], crate::pci::probe),
    driver("pl011", &["arm,pl011"], secondary_uart),
    driver("gs101-uart", &["google,gs101-uart"], secondary_uart),
    driver(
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
    graph: DtGraph<'static>,
    summary: Summary,
    fault: Option<&'static str>,
    verbose: bool,
}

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
    let budget = kcore::timer::frequency() * PROBE_BUDGET_MS / 1000;
    let summary = g
        .graph
        .run(budget, kcore::timer::counter, |_, b, _deadline| {
            if fault.is_some_and(|c| b.node.is_compatible(c)) {
                return Err(ProbeError::TimedOut); // injected
            }
            (DRIVERS[b.driver].probe)(&Probe { node: b.node, fdt })
        });
    crate::timeline::mark("probed");
    let devices = DEVICES.set(Devices {
        graph: g,
        summary,
        fault,
        verbose: cmdline.has("devgraph.verbose"),
    });
    print_devices(devices, !devices.verbose);
    summary
}

pub fn summary() -> Option<(Summary, Option<&'static str>)> {
    DEVICES.get().map(|d| (d.summary, d.fault))
}

pub fn print() {
    if let Some(d) = DEVICES.get() {
        print_devices(d, false);
    }
}

/// `quiet`: only nodes that are not bound or early (failures, timeouts, skips, cycles).
fn print_devices(d: &Devices, quiet: bool) {
    let s = &d.summary;
    let freq = kcore::timer::frequency();
    let entries = d.graph.graph.entries();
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
    for u in &d.graph.unmanaged {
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
