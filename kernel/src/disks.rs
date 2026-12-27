//! The block device class in the kernel: the registry of disks in service. A disk driver
//! registers an `Arc<dyn BlockDevice>` when it binds and unregisters it when it unbinds;
//! consumers (a filesystem, later) find disks here and use only the trait.

use alloc::sync::Arc;
use alloc::vec::Vec;

use blockdev::{BlockDevice, Id, Registry};
use kcore::sync::IrqCell;

static REGISTRY: IrqCell<Registry> = IrqCell::new(Registry::new());

pub fn register(disk: Arc<dyn BlockDevice>) -> Id {
    REGISTRY.with(|r| r.register(disk))
}

pub fn unregister(id: Id) {
    // The removed handle drops here, outside the lock.
    drop(REGISTRY.with(|r| r.unregister(id)));
}

pub fn get(id: Id) -> Option<Arc<dyn BlockDevice>> {
    REGISTRY.with(|r| r.get(id))
}

/// The first disk in service.
pub fn first() -> Option<(Id, Arc<dyn BlockDevice>)> {
    REGISTRY.with(|r| r.first())
}

/// Every disk in service, in the order they were registered.
pub fn ids() -> Vec<Id> {
    REGISTRY.with(|r| r.ids().collect())
}

pub fn count() -> usize {
    REGISTRY.with(|r| r.len())
}

/// Makes every disk durable and takes it out of service, last registered first. One disk
/// failing does not stop the others. Call from a thread (a flush sleeps).
pub fn shutdown() {
    for id in ids().into_iter().rev() {
        let Some(disk) = get(id) else { continue };
        match disk.shutdown() {
            Ok(()) => kprintln!("power: disk {} safe to power off", id.0),
            Err(e) => kprintln!("power: disk {}: {e}", id.0),
        }
    }
}
