//! The display device class in the kernel: the registry of displays in service. A display
//! driver registers an `Arc<dyn DisplayDevice>` when it binds and unregisters it when it
//! unbinds; the system calls find displays here and use only the trait. The first display
//! listed is the active one.
//!
//! A reference to a display is only had from here, so once it is delisted no new one can
//! appear, and [`crate::devices::unbind`] can wait for the last one.
//!
//! No device is called or dropped with the registry locked.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use displaydev::{DisplayDevice, Error, Framebuffer, Id, Rect, Registry};
use kcore::sync::IrqCell;

static REGISTRY: IrqCell<Registry> = IrqCell::new(Registry::new());

pub fn register(display: Arc<dyn DisplayDevice>) -> Id {
    REGISTRY.with(|r| r.register(display))
}

/// Refuses further claims of `id`, which stays listed: see [`Registry::begin_remove`].
pub fn begin_remove(id: Id) -> Result<(), Error> {
    REGISTRY.with(|r| r.begin_remove(id))
}

pub fn cancel_remove(id: Id) {
    REGISTRY.with(|r| r.cancel_remove(id));
}

pub fn unregister(id: Id) {
    // The removed handle drops here, outside the lock.
    drop(REGISTRY.with(|r| r.unregister(id)));
}

/// The active display, even while it is being removed.
pub fn active() -> Option<Arc<dyn DisplayDevice>> {
    // Returned, so that it is never dropped under the lock.
    REGISTRY.with(|r| r.active())
}

/// The active display, for a request to it: none while it is being removed.
pub fn drawable() -> Option<Arc<dyn DisplayDevice>> {
    REGISTRY.with(|r| r.drawable())
}

/// Number of displays in service.
pub fn count() -> usize {
    REGISTRY.with(|r| r.len())
}

/// The paths in the device graph of the displays in service, the active one first.
pub fn paths() -> Vec<String> {
    let displays: Vec<_> = REGISTRY.with(|r| r.devices().cloned().collect());
    displays.iter().map(|d| d.path().into()).collect()
}

/// `(width, height)`, or `None` without a display.
pub fn size() -> Option<(u32, u32)> {
    Some(active()?.size())
}

/// Fills `rect` (clipped to the screen) with `color` and shows it.
pub fn fill(rect: Rect, color: u32) -> Result<(), Error> {
    drawable().ok_or(Error::NoDisplay)?.fill(rect, color)
}

/// Makes `pid` the owner of the active display's framebuffer and returns where it lives, for
/// mapping into the process. [`release`] gives it up.
pub fn claim(pid: u64) -> Result<Framebuffer, Error> {
    // Ownership first: from here the display cannot be removed, so the framebuffer stays.
    let display = REGISTRY.with(|r| r.claim(pid))?;
    display.framebuffer().ok_or_else(|| {
        release(pid);
        Error::NoDisplay
    })
}

/// Gives up `pid`'s framebuffer, if it has one.
pub fn release(pid: u64) {
    REGISTRY.with(|r| r.release(pid));
}

/// The process that owns the active display's framebuffer, if any.
pub fn owner() -> Option<u64> {
    REGISTRY.with(|r| r.owner())
}

/// Shows `rect` (clipped) of the framebuffer, which a process has drawn into directly.
pub fn flush(rect: Rect) -> Result<(), Error> {
    drawable().ok_or(Error::NoDisplay)?.flush(rect)
}

/// The framebuffer pixel at `(x, y)`.
pub fn pixel(x: u32, y: u32) -> Option<u32> {
    drawable()?.pixel(x, y)
}
