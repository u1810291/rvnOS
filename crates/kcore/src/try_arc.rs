//! [`TryArc`]: a reference-counted pointer whose allocation can be refused, which `Arc` offers
//! no stable way to ask for. There are no weak references, so one count is the whole state.
//! The orderings are those of `alloc::sync::Arc`.

use core::alloc::Layout;
use core::marker::PhantomData;
use core::ops::Deref;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicUsize, Ordering, fence};

struct Block<T> {
    /// Holders of this block; it is freed by the one that brings this to zero.
    count: AtomicUsize,
    value: T,
}

/// A counted reference to a `T` on the heap.
pub struct TryArc<T> {
    block: NonNull<Block<T>>,
    /// Dropping the last holder drops a `Block<T>`.
    _owns: PhantomData<Block<T>>,
}

// SAFETY: a holder reaches the value by shared reference while others on other CPUs may do the
// same (`T: Sync`), and whichever holder is last drops it, or gets it mutably, on its own CPU
// (`T: Send`). The count is atomic.
unsafe impl<T: Send + Sync> Send for TryArc<T> {}
// SAFETY: as above; `&TryArc<T>` gives `&T` and clones, nothing more.
unsafe impl<T: Send + Sync> Sync for TryArc<T> {}

impl<T> TryArc<T> {
    /// `Err` hands `value` back if there is no memory.
    pub fn try_new(value: T) -> Result<Self, T> {
        let layout = Layout::new::<Block<T>>();
        // SAFETY: the layout is not empty: it holds the count.
        let raw = unsafe { alloc::alloc::alloc(layout) }.cast::<Block<T>>();
        let Some(block) = NonNull::new(raw) else {
            return Err(value);
        };
        // SAFETY: fresh memory with the layout of a `Block<T>`, owned here alone.
        unsafe {
            block.write(Block {
                count: AtomicUsize::new(1),
                value,
            })
        };
        Ok(Self {
            block,
            _owns: PhantomData,
        })
    }

    fn count(&self) -> &AtomicUsize {
        // SAFETY: the block lives while this holder does.
        unsafe { &self.block.as_ref().count }
    }

    /// The value, if `this` is its only holder. The acquire load pairs with the release of the
    /// holders that are gone, so what they did with the value happened before what the caller
    /// does with it. With no weak references nobody can become a holder meanwhile: that takes
    /// a clone of `this`, which is borrowed mutably.
    pub fn get_mut(this: &mut Self) -> Option<&mut T> {
        if this.count().load(Ordering::Acquire) != 1 {
            return None;
        }
        // SAFETY: the only holder, borrowed mutably for as long as the result is.
        Some(unsafe { &mut this.block.as_mut().value })
    }
}

impl<T> Deref for TryArc<T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: the block lives while this holder does, and nobody has the value mutably
        // while there is more than one holder or this one is borrowed.
        unsafe { &self.block.as_ref().value }
    }
}

impl<T> Clone for TryArc<T> {
    fn clone(&self) -> Self {
        // Relaxed: the new holder comes from an existing one, which keeps the block alive.
        let before = self.count().fetch_add(1, Ordering::Relaxed);
        // A count that wrapped would free the block under its holders.
        assert!(before <= isize::MAX as usize, "reference count overflow");
        Self {
            block: self.block,
            _owns: PhantomData,
        }
    }
}

impl<T> Drop for TryArc<T> {
    fn drop(&mut self) {
        if self.count().fetch_sub(1, Ordering::Release) != 1 {
            return;
        }
        fence(Ordering::Acquire); // every other holder's last use happened before this
        // SAFETY: the count reached zero: no reference to the block is left. It was allocated
        // with this layout in `try_new`, and is dropped and freed once.
        unsafe {
            self.block.drop_in_place();
            alloc::alloc::dealloc(self.block.as_ptr().cast(), Layout::new::<Block<T>>());
        }
    }
}
