//! virtio-mmio slots: identification, then binding of the device types with drivers
//! (block, GPU, input). Other device types are identified and left alone.
//!
//! A driven device must be marked `dma-coherent` in the DT (QEMU `virt` marks every
//! virtio-mmio node): the DMA buffers get no cache maintenance. Only the first device of each
//! driven type is bound; the kernel has one disk, one display and one input device so far.

use devgraph::ProbeError;
use mmio::MmioRegion;

use crate::devices::Probe;

pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    let io = p.claim(0)?;
    let id = match virtio_mmio::identify(&io) {
        Err(_) => return Err(ProbeError::Failed("no virtio-mmio magic")),
        Ok(None) => return Err(ProbeError::Absent),
        Ok(Some(id)) => id,
    };
    kprintln!(
        "  virtio     : {} {} device (ID {}), transport v{}, vendor {:#x}",
        p.node.path(),
        virtio_mmio::device_name(id.device_id),
        id.device_id,
        id.version,
        id.vendor_id
    );
    let bind: fn(&Probe, MmioRegion) -> Result<(), ProbeError> = match id.device_id {
        virtio_blk::DEVICE_ID => crate::block::probe,
        virtio_gpu::DEVICE_ID => crate::display::probe,
        virtio_input::DEVICE_ID => crate::input::probe,
        _ => return Ok(()),
    };
    if p.node.property("dma-coherent").is_none() {
        return Err(ProbeError::Failed(
            "DMA not coherent (cache maintenance not supported)",
        ));
    }
    if id.version != 2 {
        return Err(ProbeError::Failed(
            "legacy transport (QEMU: -global virtio-mmio.force-legacy=false)",
        ));
    }
    bind(p, io)
}
