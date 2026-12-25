//! Graphs built from the real QEMU and Pixel 6 Pro device trees.

use devgraph::Outcome;
use devgraph::dt::{self, DriverMatch, DtGraph};
use fdt::Fdt;

const QEMU: &[u8] = include_bytes!("../../fdt/tests/fixtures/qemu-virt-gicv3.dtb");
const RAVEN: &[u8] = include_bytes!("../../fdt/tests/fixtures/gs101-raven-mainline.dtb");

fn path_of(g: &DtGraph, id: usize) -> String {
    g.graph.entries()[id].payload.node.path().to_string()
}

fn deps(g: &DtGraph, path: &str) -> Vec<String> {
    let e = g
        .graph
        .entries()
        .iter()
        .find(|e| e.payload.node.path().to_string() == path)
        .expect(path);
    e.deps.iter().map(|&d| path_of(g, d)).collect()
}

fn wave(g: &DtGraph, path: &str) -> Option<usize> {
    g.graph
        .entries()
        .iter()
        .find(|e| e.payload.node.path().to_string() == path)
        .and_then(|e| e.wave)
}

const fn required(compatible: &'static [&'static str]) -> DriverMatch<'static> {
    DriverMatch {
        compatible,
        optional: &[],
    }
}

/// Same compatible lists the kernel's driver table uses (kernel/src/devices.rs).
const KERNEL_DRIVERS: &[DriverMatch] = &[
    required(&["arm,gic-v3"]),
    required(&["arm,armv8-timer", "arm,armv7-timer"]),
    required(&["arm,pl031"]),
    required(&["arm,pl061"]),
    required(&["gpio-keys"]),
    required(&["virtio,mmio"]),
    required(&["arm,smmu-v3"]),
    required(&["pci-host-ecam-generic"]),
    required(&["arm,pl011"]),
    required(&["google,gs101-uart"]),
    required(&["arm,psci-1.0", "arm,psci-0.2", "arm,psci"]),
];

#[test]
fn qemu_graph() {
    let fdt = Fdt::new(QEMU).unwrap();
    let g = dt::build(&fdt, KERNEL_DRIVERS);
    assert_eq!(
        g.graph.len(),
        32 + 8,
        "32 virtio slots + gic, timer, rtc, gpio, keys, uart, psci, pcie"
    );
    // INTx pins route to the GIC through interrupt-map.
    assert_eq!(deps(&g, "/pcie@10000000"), ["/intc@8000000"]);
    assert_eq!(deps(&g, "/gpio-keys"), ["/pl061@9030000"]);
    assert_eq!(deps(&g, "/pl061@9030000"), ["/intc@8000000"]);
    assert_eq!(deps(&g, "/timer"), ["/intc@8000000"]);
    assert_eq!(
        deps(&g, "/intc@8000000"),
        Vec::<String>::new(),
        "self interrupt-parent dropped"
    );
    assert_eq!(wave(&g, "/intc@8000000"), Some(0));
    assert_eq!(wave(&g, "/gpio-keys"), Some(2));
    assert_eq!(g.graph.summary().waves, 3);
    // The fixed clock has no driver: recorded, not an edge.
    let unmanaged: Vec<String> = g
        .unmanaged
        .iter()
        .map(|u| u.supplier.path().to_string())
        .collect();
    assert!(unmanaged.iter().all(|p| p == "/apb-pclk"), "{unmanaged:?}");
    assert_eq!(unmanaged.len(), 3, "pl011, pl031, pl061");
}

const CMUS: &[&str] = &[
    "google,gs101-cmu-top",
    "google,gs101-cmu-peric0",
    "google,gs101-cmu-peric1",
    "google,gs101-cmu-misc",
    "google,gs101-cmu-apm",
    "google,gs101-cmu-hsi0",
    "google,gs101-cmu-hsi2",
];

/// Hypothetical GS101 driver set for the Track 2 §4.2 chain CMU → pinctrl → USI → UART.
fn raven_drivers(cmu_optional: &'static [&'static str]) -> [DriverMatch<'static>; 6] {
    [
        required(&["arm,gic-v3"]),
        DriverMatch {
            compatible: CMUS,
            optional: cmu_optional,
        },
        required(&["google,gs101-pinctrl"]),
        required(&["google,gs101-usi"]),
        required(&["google,gs101-uart"]),
        required(&["google,gs101-peric0-sysreg", "google,gs101-peric1-sysreg"]),
    ]
}

#[test]
fn raven_has_a_cmu_sysreg_cycle() {
    // Finding (mainline DT at 1e61db4f): each peripheral CMU names its sysreg
    // (`samsung,sysreg`) while that sysreg takes its clock from the same CMU. With every
    // edge required, the whole CMU → pinctrl → USI → UART chain is stuck behind the cycle.
    let fdt = Fdt::new(RAVEN).unwrap();
    let g = dt::build(&fdt, &raven_drivers(&[]));
    let stuck = |p: &str| {
        g.graph
            .entries()
            .iter()
            .find(|e| e.payload.node.path().to_string() == p)
            .unwrap()
            .outcome
            == Outcome::Cycle
    };
    assert!(stuck("/soc@0/clock-controller@10800000"));
    assert!(stuck("/soc@0/syscon@10820000"));
    assert!(stuck("/soc@0/usi@10a000c0/serial@10a00000"));
}

#[test]
fn raven_bus_chain_matches_track2_dependency_graph() {
    // A CMU can come up without its sysreg (that link only configures clock gating), so its
    // driver declares the property optional; the graph relaxes exactly those edges.
    let fdt = Fdt::new(RAVEN).unwrap();
    let g = dt::build(&fdt, &raven_drivers(&["samsung,sysreg"]));
    let s = g.graph.summary();
    assert_eq!(s.cycle, 0);
    assert!(s.relaxed > 0);
    let uart = "/soc@0/usi@10a000c0/serial@10a00000";
    let d = deps(&g, uart);
    assert!(
        d.contains(&"/soc@0/usi@10a000c0".to_string()),
        "parent bus edge: {d:?}"
    );
    assert!(d.contains(&"/soc@0/interrupt-controller@10400000".to_string()));
    assert!(
        d.iter().any(|p| p.starts_with("/soc@0/clock-controller@")),
        "{d:?}"
    );
    assert!(d.iter().any(|p| p.starts_with("/soc@0/pinctrl@")), "{d:?}");
    let usi = deps(&g, "/soc@0/usi@10a000c0");
    assert!(
        usi.iter()
            .any(|p| p.starts_with("/soc@0/clock-controller@")),
        "{usi:?}"
    );
    assert!(
        usi.iter().any(|p| p.contains("syscon@")),
        "USI needs its sysreg: {usi:?}"
    );
    // sysreg (needs CMU clock) → USI → UART: the UART sits deeper than the USI.
    assert!(wave(&g, uart).unwrap() > wave(&g, "/soc@0/usi@10a000c0").unwrap());
    assert!(wave(&g, "/soc@0/usi@10a000c0").unwrap() > wave(&g, "/soc@0/syscon@10820000").unwrap());
    assert!(
        g.unmanaged
            .iter()
            .any(|u| u.supplier.path().to_string() == "/clock-1"),
        "oscclk"
    );
}

/// With `iommu=smmuv3` the PCIe host bridge waits for the SMMU (`iommu-map`): no PCI device
/// is bound before its DMA can be confined.
#[test]
fn qemu_smmu_graph() {
    let fdt = Fdt::new(include_bytes!(
        "../../fdt/tests/fixtures/qemu-virt-gicv3-smmuv3.dtb"
    ))
    .unwrap();
    let g = dt::build(&fdt, KERNEL_DRIVERS);
    assert_eq!(g.graph.len(), 32 + 9, "the SMMU joins the graph");
    assert_eq!(deps(&g, "/smmuv3@9050000"), ["/intc@8000000"]);
    assert_eq!(
        deps(&g, "/pcie@10000000"),
        ["/smmuv3@9050000", "/intc@8000000"]
    );
    assert_eq!(wave(&g, "/smmuv3@9050000"), Some(1));
    assert_eq!(wave(&g, "/pcie@10000000"), Some(2));
    assert_eq!(g.graph.summary().cycle, 0);
}
