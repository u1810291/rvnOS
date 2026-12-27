//! The interrupt handler table (D2.2 in docs/driver-framework/IMPLEMENTATION-PLAN.md).
//!
//! A handler is anything that implements [`IrqHandler`]: a plain `fn()` or a closure that
//! owns (or borrows for `'static`) the device it serves. So two instances of one driver each
//! install their own handler with their own state, with no per-driver `static`.
//!
//! The table only stores and looks handlers up; the interrupt controller, masking and
//! acknowledgement stay in the kernel.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

/// Code that runs when its interrupt fires. Called from interrupt context with interrupts
/// masked: it must not block or sleep.
pub trait IrqHandler: Sync {
    fn handle(&self);
}

impl<F: Fn() + Sync> IrqHandler for F {
    fn handle(&self) {
        self();
    }
}

/// A handler that lives as long as the kernel (a registered handler is never freed while its
/// line can still fire).
pub type Handler = &'static dyn IrqHandler;

/// Why a handler could not be installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The INTID is past the end of the table.
    OutOfRange,
    /// The line already has a handler and the caller asked for exclusive use.
    InUse,
}

/// One slot per INTID.
pub struct Table<const N: usize> {
    slots: [Option<Handler>; N],
}

impl<const N: usize> Table<N> {
    pub const fn new() -> Self {
        Self { slots: [None; N] }
    }

    /// Installs `handler` for `intid`, replacing any earlier one.
    pub fn install(&mut self, intid: usize, handler: Handler) -> Result<(), Error> {
        *self.slots.get_mut(intid).ok_or(Error::OutOfRange)? = Some(handler);
        Ok(())
    }

    /// Installs `handler` only if `intid` has none (shared lines are not supported).
    pub fn install_exclusive(&mut self, intid: usize, handler: Handler) -> Result<(), Error> {
        if self.is_set(intid) {
            return Err(Error::InUse);
        }
        self.install(intid, handler)
    }

    pub fn is_set(&self, intid: usize) -> bool {
        self.get(intid).is_some()
    }

    /// The handler for `intid`. `Handler` is `Copy`, so the caller can drop its lock on the
    /// table before running it (a handler may itself install another).
    pub fn get(&self, intid: usize) -> Option<Handler> {
        self.slots.get(intid).copied().flatten()
    }

    /// Removes and returns the handler for `intid`.
    pub fn remove(&mut self, intid: usize) -> Option<Handler> {
        self.slots.get_mut(intid)?.take()
    }
}

impl<const N: usize> Default for Table<N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::{AtomicU32, Ordering};

    struct Counter {
        hits: AtomicU32,
    }

    impl IrqHandler for Counter {
        fn handle(&self) {
            self.hits.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn leak(c: Counter) -> &'static Counter {
        std::boxed::Box::leak(std::boxed::Box::new(c))
    }

    #[test]
    fn empty_slot_has_no_handler() {
        let t = Table::<8>::new();
        assert!(t.get(3).is_none());
        assert!(!t.is_set(3));
    }

    #[test]
    fn handler_runs_against_its_own_instance() {
        let a = leak(Counter {
            hits: AtomicU32::new(0),
        });
        let b = leak(Counter {
            hits: AtomicU32::new(0),
        });
        let mut t = Table::<8>::new();
        t.install(2, a).unwrap();
        t.install(5, b).unwrap();
        t.get(5).unwrap().handle();
        t.get(5).unwrap().handle();
        t.get(2).unwrap().handle();
        assert_eq!(a.hits.load(Ordering::Relaxed), 1);
        assert_eq!(b.hits.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_closure_and_a_fn_are_handlers() {
        static HITS: AtomicU32 = AtomicU32::new(0);
        fn plain() {
            HITS.fetch_add(10, Ordering::Relaxed);
        }
        let n: &'static AtomicU32 = std::boxed::Box::leak(std::boxed::Box::new(AtomicU32::new(0)));
        let closure: Handler = std::boxed::Box::leak(std::boxed::Box::new(move || {
            n.fetch_add(1, Ordering::Relaxed);
        }));
        let func: Handler = std::boxed::Box::leak(std::boxed::Box::new(plain as fn()));
        let mut t = Table::<4>::new();
        t.install(0, closure).unwrap();
        t.install(1, func).unwrap();
        t.get(0).unwrap().handle();
        t.get(1).unwrap().handle();
        assert_eq!(n.load(Ordering::Relaxed), 1);
        assert_eq!(HITS.load(Ordering::Relaxed), 10);
    }

    #[test]
    fn exclusive_install_refuses_a_taken_line() {
        let a = leak(Counter {
            hits: AtomicU32::new(0),
        });
        let b = leak(Counter {
            hits: AtomicU32::new(0),
        });
        let mut t = Table::<4>::new();
        t.install_exclusive(1, a).unwrap();
        assert_eq!(t.install_exclusive(1, b), Err(Error::InUse));
        t.get(1).unwrap().handle();
        assert_eq!(a.hits.load(Ordering::Relaxed), 1);
        assert_eq!(b.hits.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn out_of_range_is_an_error_not_a_panic() {
        let a = leak(Counter {
            hits: AtomicU32::new(0),
        });
        let mut t = Table::<4>::new();
        assert_eq!(t.install(4, a), Err(Error::OutOfRange));
        assert_eq!(t.install_exclusive(99, a), Err(Error::OutOfRange));
        assert!(t.get(99).is_none());
        assert!(t.remove(99).is_none());
    }

    #[test]
    fn remove_frees_the_line() {
        let a = leak(Counter {
            hits: AtomicU32::new(0),
        });
        let mut t = Table::<4>::new();
        t.install(0, a).unwrap();
        assert!(t.remove(0).is_some());
        assert!(t.get(0).is_none());
        t.install_exclusive(0, a).unwrap();
    }
}
