//! The display device class (D2.8 in docs/plans/driver-and-linux-parity-plan.md).
//!
//! A display driver implements [`DisplayDevice`]; the system calls find displays in a
//! [`Registry`] and use only the trait, so they work with any display (virtio, the Pixel's
//! later) and are testable on the host against a fake.
//!
//! The class owns the rules every display needs: the first display listed is the active one,
//! its framebuffer has at most one owner, and a display cannot be removed while owned.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::any::Any;

/// A rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// The part of `self` inside a `width` × `height` screen (empty if none).
    pub fn clip(self, width: u32, height: u32) -> Rect {
        let x = self.x.min(width);
        let y = self.y.min(height);
        Rect {
            x,
            y,
            width: self.width.min(width - x),
            height: self.height.min(height - y),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// Where a framebuffer lives, for mapping into a process. Pixels are 4 bytes each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Framebuffer {
    pub phys: u64,
    pub bytes: usize,
    pub width: u32,
}

impl Framebuffer {
    /// Bytes per row (4 bytes per pixel, rows packed).
    pub fn stride(&self) -> u32 {
        self.width * 4
    }
}

/// Why a request failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No display is in service.
    NoDisplay,
    /// A process already owns the framebuffer.
    Busy,
    /// The device did not complete the request; the driver's own description.
    Device(&'static str),
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NoDisplay => "no display",
            Self::Busy => "the framebuffer has an owner",
            Self::Device(why) => why,
        }
    }
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A display with one framebuffer. Methods take `&self`: the implementation serialises
/// requests itself.
pub trait DisplayDevice: Any + Send + Sync {
    /// The device's place in the device graph.
    fn path(&self) -> &str;
    /// `(width, height)` in pixels. Still answers while the device is being removed.
    fn size(&self) -> (u32, u32);
    /// Where the framebuffer lives; `None` when the device is out of service.
    fn framebuffer(&self) -> Option<Framebuffer>;
    /// Fills `rect` (clipped to the screen) with `color` (`0x00RRGGBB`) and shows it.
    fn fill(&self, rect: Rect, color: u32) -> Result<(), Error>;
    /// Shows `rect` (clipped) of the framebuffer, which may have been drawn into directly.
    fn flush(&self, rect: Rect) -> Result<(), Error>;
    /// The framebuffer pixel at `(x, y)`; `None` outside it or out of service.
    fn pixel(&self, x: u32, y: u32) -> Option<u32>;
}

/// Identifies a registered device. Never reused within one registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Id(pub u32);

/// Who has a display's framebuffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Free,
    Owned(u64),
    /// The display is being removed: nobody can claim or draw on it.
    Removing,
}

struct Entry {
    id: Id,
    device: Arc<dyn DisplayDevice>,
    owner: Owner,
}

/// The displays in service, in the order they were registered. The first is the active one.
///
/// Nothing here calls a device, so it can be kept under a spinlock. A removed handle is
/// returned, to be dropped outside it.
#[derive(Default)]
pub struct Registry {
    next: u32,
    displays: Vec<Entry>,
}

impl Registry {
    pub const fn new() -> Self {
        Self {
            next: 0,
            displays: Vec::new(),
        }
    }

    /// Adds a display at the end of the list, with a free framebuffer.
    pub fn register(&mut self, device: Arc<dyn DisplayDevice>) -> Id {
        let id = Id(self.next);
        self.next += 1;
        self.displays.push(Entry {
            id,
            device,
            owner: Owner::Free,
        });
        id
    }

    /// The first display listed, even while it is being removed. It cannot change while a
    /// process owns its framebuffer: an owned display cannot be removed, and new ones go to
    /// the end of the list.
    pub fn active(&self) -> Option<Arc<dyn DisplayDevice>> {
        self.displays.first().map(|e| e.device.clone())
    }

    /// The active display, for a request to it: none while it is being removed, as callers
    /// queueing for the device would starve the removal. Never the next display instead.
    pub fn drawable(&self) -> Option<Arc<dyn DisplayDevice>> {
        self.displays
            .first()
            .filter(|e| e.owner != Owner::Removing)
            .map(|e| e.device.clone())
    }

    /// Makes `owner` the owner of the active display's framebuffer. [`Self::release`] gives
    /// it up.
    pub fn claim(&mut self, owner: u64) -> Result<Arc<dyn DisplayDevice>, Error> {
        let entry = self.displays.first_mut().ok_or(Error::NoDisplay)?;
        match entry.owner {
            Owner::Free => {
                entry.owner = Owner::Owned(owner);
                Ok(entry.device.clone())
            }
            Owner::Owned(_) => Err(Error::Busy),
            Owner::Removing => Err(Error::NoDisplay),
        }
    }

    /// Gives up `owner`'s framebuffer, if it has one.
    pub fn release(&mut self, owner: u64) {
        for entry in &mut self.displays {
            if entry.owner == Owner::Owned(owner) {
                entry.owner = Owner::Free;
            }
        }
    }

    /// The owner of the active display's framebuffer, if any.
    pub fn owner(&self) -> Option<u64> {
        match self.displays.first()?.owner {
            Owner::Owned(owner) => Some(owner),
            Owner::Free | Owner::Removing => None,
        }
    }

    /// Starts removing a display: from here nobody can claim it. It stays listed until
    /// [`Self::unregister`], or goes back into service with [`Self::cancel_remove`].
    pub fn begin_remove(&mut self, id: Id) -> Result<(), Error> {
        let entry = self.entry(id).ok_or(Error::NoDisplay)?;
        match entry.owner {
            Owner::Free => {
                entry.owner = Owner::Removing;
                Ok(())
            }
            Owner::Owned(_) => Err(Error::Busy),
            Owner::Removing => Err(Error::NoDisplay),
        }
    }

    /// Puts a display that could not be removed back into service, where it was.
    pub fn cancel_remove(&mut self, id: Id) {
        if let Some(entry) = self.entry(id)
            && entry.owner == Owner::Removing
        {
            entry.owner = Owner::Free;
        }
    }

    /// Takes a display off the list.
    pub fn unregister(&mut self, id: Id) -> Option<Arc<dyn DisplayDevice>> {
        let at = self.displays.iter().position(|e| e.id == id)?;
        Some(self.displays.remove(at).device)
    }

    /// The displays listed, the active one first.
    pub fn devices(&self) -> impl Iterator<Item = &Arc<dyn DisplayDevice>> {
        self.displays.iter().map(|e| &e.device)
    }

    pub fn len(&self) -> usize {
        self.displays.len()
    }

    pub fn is_empty(&self) -> bool {
        self.displays.is_empty()
    }

    fn entry(&mut self, id: Id) -> Option<&mut Entry> {
        self.displays.iter_mut().find(|e| e.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(&'static str);

    impl DisplayDevice for Fake {
        fn path(&self) -> &str {
            self.0
        }
        fn size(&self) -> (u32, u32) {
            (16, 16)
        }
        fn framebuffer(&self) -> Option<Framebuffer> {
            None
        }
        fn fill(&self, _: Rect, _: u32) -> Result<(), Error> {
            Ok(())
        }
        fn flush(&self, _: Rect) -> Result<(), Error> {
            Ok(())
        }
        fn pixel(&self, _: u32, _: u32) -> Option<u32> {
            None
        }
    }

    fn two() -> (Registry, Id, Id) {
        let mut r = Registry::new();
        let a = r.register(Arc::new(Fake("a")));
        let b = r.register(Arc::new(Fake("b")));
        (r, a, b)
    }

    fn paths(r: &Registry) -> Vec<&str> {
        r.devices().map(|d| d.path()).collect()
    }

    fn path(d: Option<Arc<dyn DisplayDevice>>) -> Option<alloc::string::String> {
        d.map(|d| d.path().into())
    }

    #[test]
    fn clip_keeps_the_part_on_screen() {
        assert_eq!(
            Rect::new(12, 12, 100, 100).clip(16, 16),
            Rect::new(12, 12, 4, 4)
        );
        assert!(Rect::new(500, 0, 1, 1).clip(16, 16).is_empty());
        assert_eq!(Rect::new(10, 3, 0, 1).clip(16, 16), Rect::new(10, 3, 0, 1));
    }

    #[test]
    fn an_empty_registry_has_no_display() {
        let mut r = Registry::new();
        assert!(r.is_empty());
        assert!(r.active().is_none());
        assert!(r.drawable().is_none());
        assert_eq!(r.owner(), None);
        assert_eq!(r.claim(1).err(), Some(Error::NoDisplay));
        r.release(1);
        assert_eq!(r.begin_remove(Id(0)), Err(Error::NoDisplay));
        r.cancel_remove(Id(0));
        assert!(r.unregister(Id(0)).is_none());
    }

    #[test]
    fn one_owner_at_a_time() {
        let (mut r, _, _) = two();
        assert_eq!(path(r.claim(1).ok()), Some("a".into()));
        assert_eq!(r.owner(), Some(1));
        assert_eq!(r.claim(2).err(), Some(Error::Busy));
        assert_eq!(r.claim(1).err(), Some(Error::Busy));
        r.release(2);
        assert_eq!(r.owner(), Some(1), "only the owner releases");
        r.release(1);
        assert_eq!(r.owner(), None);
        assert!(r.claim(2).is_ok());
    }

    #[test]
    fn an_owned_display_cannot_be_removed() {
        let (mut r, a, b) = two();
        r.claim(1).map(|_| ()).unwrap();
        assert_eq!(r.begin_remove(a), Err(Error::Busy));
        assert_eq!(r.owner(), Some(1));
        assert_eq!(r.begin_remove(b), Ok(()), "the other one has no owner");
    }

    #[test]
    fn a_display_being_removed_stays_first_but_takes_no_requests() {
        let (mut r, a, _) = two();
        assert_eq!(r.begin_remove(a), Ok(()));
        assert_eq!(path(r.active()), Some("a".into()));
        assert!(r.drawable().is_none(), "not the second display");
        assert_eq!(r.claim(1).err(), Some(Error::NoDisplay));
        assert_eq!(r.owner(), None);
        r.release(1);
        assert!(r.drawable().is_none(), "release does not undo a removal");
        assert_eq!(r.begin_remove(a), Err(Error::NoDisplay));
        assert_eq!(r.len(), 2);
    }

    #[test]
    fn a_refused_removal_keeps_its_place() {
        let (mut r, a, _) = two();
        r.begin_remove(a).unwrap();
        r.cancel_remove(a);
        assert_eq!(paths(&r), ["a", "b"]);
        assert_eq!(path(r.drawable()), Some("a".into()));
        assert!(r.claim(1).is_ok());
        r.cancel_remove(a);
        assert_eq!(r.owner(), Some(1), "cancel does not take a framebuffer");
    }

    #[test]
    fn a_display_registered_again_goes_to_the_end() {
        let (mut r, a, b) = two();
        r.begin_remove(a).unwrap();
        assert!(r.unregister(a).is_some());
        assert_eq!(path(r.drawable()), Some("b".into()));
        let again = r.register(Arc::new(Fake("a")));
        assert_ne!(again, a, "an id must not be reused");
        assert_ne!(again, b);
        assert_eq!(paths(&r), ["b", "a"]);
        assert!(r.unregister(a).is_none());
        assert_eq!(r.len(), 2);
    }
}
