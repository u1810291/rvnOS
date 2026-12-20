//! virtio-mmio slots: identification only (device drivers are K7).

use devgraph::ProbeError;

use crate::devices::Probe;

pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    let io = p.claim(0)?;
    match virtio_mmio::identify(&io) {
        Err(_) => Err(ProbeError::Failed("no virtio-mmio magic")),
        Ok(None) => Err(ProbeError::Absent),
        Ok(Some(id)) => {
            kprintln!(
                "  virtio     : {} {} device (ID {}), transport v{}, vendor {:#x}",
                p.node.path(),
                virtio_mmio::device_name(id.device_id),
                id.device_id,
                id.version,
                id.vendor_id
            );
            Ok(())
        }
    }
}
