//! The PCIe host bridge (`pci-host-ecam-generic`): enumerates the root bus, places the BARs
//! of modern virtio functions in the bridge's 32-bit memory window, routes their INTx pin
//! through `interrupt-map`, finds their IOMMU stream through `iommu-map`, and binds them.
//!
//! Only the root bus is scanned (QEMU `virt` puts `-device`s there); bridges and functions
//! without a driver are listed and left alone. BARs go in the 32-bit window only: the
//! 64-bit window of QEMU `virt` (512 GiB up) is where user address spaces live (K6).
//! Interrupts are INTx (level, through the GIC); MSI needs an ITS driver.

use alloc::boxed::Box;

use devgraph::ProbeError;
use kcore::resources::claim_mmio;
use mmio::MmioRegion;
use pci::dt::HostBridge;
use pci::{Address, BUS_CONFIG_SIZE, FUNCTION_CONFIG_SIZE, Function, Window};
use virtio::pci::Layout;

use crate::devices::Probe;
use crate::virtio::{Binding, Device, Irq};

pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    let hb = HostBridge::from_node(p.node).map_err(|e| ProbeError::Failed(e.as_str()))?;
    let mut window = hb
        .mem32
        .ok_or(ProbeError::Failed("no 32-bit memory window"))?;
    // The root bus's configuration space only (1 MiB of the ECAM window).
    let ecam: &'static MmioRegion = Box::leak(Box::new(
        claim_mmio(hb.ecam.base, BUS_CONFIG_SIZE as u64)
            .map_err(|_| ProbeError::Failed("ECAM claim refused"))?,
    ));
    let found = pci::enumerate(ecam, hb.first_bus, hb.first_bus);
    kprintln!(
        "  pci        : {} root bus {:02x}: {} functions; memory window {:#x}..{:#x}{}",
        p.node.path(),
        hb.first_bus,
        found.len(),
        window.cpu_base,
        window.cpu_base + window.size,
        if p.node.property("iommu-map").is_some() {
            ", DMA through the IOMMU"
        } else {
            ""
        }
    );
    for addr in found {
        let cfg = ecam.view(addr.ecam_offset(hb.first_bus), FUNCTION_CONFIG_SIZE);
        let func = Function::new(cfg);
        let (vendor, device, class) = (func.vendor_id(), func.device_id(), func.class());
        let result = match virtio::pci::device_id(&func) {
            Ok(id) if func.header_type() == pci::HEADER_TYPE_NORMAL => {
                bind_virtio(&hb, &mut window, addr, func, id).map(|bound| {
                    if bound {
                        "bound"
                    } else {
                        "no driver for this virtio device type"
                    }
                })
            }
            Ok(_) => Err("unexpected header type"),
            Err(_) if func.header_type() != pci::HEADER_TYPE_NORMAL => {
                Ok("bridge (not configured)")
            }
            Err(_) => Ok("no driver"),
        };
        match result {
            Ok(what) => kprintln!(
                "  pci        : {addr} {vendor:04x}:{device:04x} class {class:06x}: {what}"
            ),
            Err(why) => kprintln!(
                "  pci        : {addr} {vendor:04x}:{device:04x} class {class:06x}: FAILED ({why})"
            ),
        }
    }
    Ok(())
}

/// Assigns the BARs a virtio function's structures live in, routes its interrupt, and binds
/// it. `Ok(false)`: no driver for its device type.
fn bind_virtio(
    hb: &HostBridge<'static>,
    window: &mut Window,
    addr: Address,
    func: Function<mmio::MmioView<'static>>,
    device_id: u32,
) -> Result<bool, &'static str> {
    if hb.node.property("dma-coherent").is_none() {
        return Err("DMA not coherent (cache maintenance not supported)");
    }
    let layout = Layout::read(&func).map_err(|e| e.as_str())?;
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
    let mut bars: [Option<&'static MmioRegion>; 6] = [None; 6];
    for bar in func.size_bars().into_iter().flatten() {
        if !used(bar.index) {
            continue;
        }
        if bar.kind == pci::BarKind::Io {
            return Err("virtio structures in I/O space");
        }
        let (pci_addr, cpu_addr) = window.alloc(bar.size).ok_or("memory window full")?;
        func.set_bar(&bar, pci_addr);
        let region = claim_mmio(cpu_addr, bar.size).map_err(|_| "BAR claim refused")?;
        bars[usize::from(bar.index)] = Some(Box::leak(Box::new(region)));
    }
    let pin = func.interrupt_pin();
    let (parent, spec) = hb
        .intx(addr, pin)
        .ok_or("no interrupt-map entry for its INTx pin")?;
    let iommu = hb.stream(addr);
    if let Some((phandle, sid)) = iommu {
        if !crate::iommu::is_bound(phandle) {
            return Err("its IOMMU is not bound");
        }
        crate::iommu::note_stream(sid);
    }
    // Memory decoding for the BARs; bus mastering (DMA) only while a driver is bound.
    func.enable(true, false);
    let dev = Device {
        label: crate::virtio::label(alloc::format!("pci {addr}")),
        device_id,
        binding: Binding::Pci { func, layout, bars },
        irq: Irq::Routed { parent, spec },
        iommu,
    };
    crate::virtio::bind(dev)
}
