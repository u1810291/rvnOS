//! The flag that lets a thread go by without the lock ([`Asked`]).
//!
//! These tests and the interleavings work on a [`Checked`] table. Before each call it compares every flag
//! with what the table holds, so after each change that is followed by another call.

use super::*;
use crate::tests::{begin_exec, insert};
use core::cell::Cell;
use std::rc::Rc;

use Signal::{ChildExit, Interrupt, Kill, Terminate};

/// Clear at first, so that [`Table::begin`] has to set it.
#[derive(Clone, Default)]
pub struct Flag(Rc<Cell<bool>>);

impl Flag {
    pub fn is_set(&self) -> bool {
        self.0.get()
    }
}

impl Asked for Flag {
    fn raise(&self) {
        self.0.set(true);
    }

    fn clear(&self) {
        self.0.set(false);
    }
}

pub struct Checked<P, S, T, M> {
    table: Table<P, S, T, M, Flag>,
    /// How often a flag was found clear: without that the comparison says nothing.
    pub clear: Cell<usize>,
}

impl<P, S: Copy + BySignal, T: Copy, M> Checked<P, S, T, M> {
    pub fn new() -> Self {
        Self {
            table: Table::new(),
            clear: Cell::new(0),
        }
    }

    pub fn check(&self) {
        for e in &self.table.entries {
            for (key, flag, something) in e.members.asked() {
                assert!(flag.is_set() || !something, "{}: {key} is not told", e.pid);
                self.clear
                    .set(self.clear.get() + usize::from(!flag.is_set()));
            }
        }
    }
}

impl<P, S: Copy + BySignal, T: Copy, M> core::ops::Deref for Checked<P, S, T, M> {
    type Target = Table<P, S, T, M, Flag>;

    fn deref(&self) -> &Self::Target {
        self.check();
        &self.table
    }
}

impl<P, S: Copy + BySignal, T: Copy, M> core::ops::DerefMut for Checked<P, S, T, M> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.check();
        &mut self.table
    }
}

type T = Checked<(), u32, usize, ()>;

const HANDLER: Action = Action::Handler {
    entry: 0x1000,
    restorer: 0x2000,
};

/// A process whose threads run and have found nothing to do, with their flags.
fn process(t: &mut T, parent: Option<Pid>, threads: usize) -> (Pid, Vec<Key>, Vec<Flag>) {
    let (pid, first) = insert(t, parent, (), ()).unwrap();
    let mut keys = vec![first];
    keys.extend((1..threads).map(|_| t.add(pid, first, (), 0, 64).unwrap()));
    let flags = vec![Flag::default(); 0];
    let mut p = (pid, keys, flags);
    for &key in &p.1 {
        let flag = Flag::default();
        t.begin(key, key as usize, flag.clone()).unwrap();
        assert!(flag.is_set(), "a new thread has not looked yet");
        p.2.push(flag);
    }
    settle(t, &p);
    p
}

/// Every thread looks, as on its way to EL0, until there is nothing.
fn settle(t: &mut T, (pid, keys, flags): &(Pid, Vec<Key>, Vec<Flag>)) {
    for (&key, flag) in keys.iter().zip(flags) {
        while t.next_signal(*pid, key) != Next::Nothing {
            assert!(flag.is_set(), "cleared though it was given something");
        }
        assert!(!flag.is_set(), "nothing is left, and the flag stays");
    }
}

fn set(flags: &[Flag]) -> Vec<bool> {
    flags.iter().map(Flag::is_set).collect()
}

fn only(signal: Signal) -> Set {
    Set::EMPTY.with(signal)
}

#[test]
fn the_end_and_exec_tell_every_thread() {
    let mut t = T::new();
    let (pid, _, flags) = process(&mut t, None, 3);
    t.end(pid, 1, None);
    assert_eq!(set(&flags), [true; 3]);

    let (pid, _, flags) = process(&mut t, None, 2);
    t.send_from_kernel(pid, Kill);
    assert_eq!(set(&flags), [true; 2]);

    let (pid, keys, flags) = process(&mut t, None, 3);
    assert!(begin_exec(&mut t, pid, keys[1]));
    assert!(flags[0].is_set() && flags[2].is_set());
}

#[test]
fn a_signal_a_mask_and_an_action_tell() {
    let mut t = T::new();
    let p = process(&mut t, None, 2);
    let (pid, keys, flags) = &p;
    t.set_action(*pid, Interrupt, HANDLER);
    assert_eq!(set(flags), [false; 2], "no signal waits");
    t.send(*pid, *pid, Some(Interrupt)).unwrap();
    assert_eq!(set(flags), [true; 2]);
    settle(&mut t, &p);

    // One that all block, then one that a thread lets in again. The first round of the handler
    // above has blocked it for the first thread.
    for &key in keys {
        t.change_mask(*pid, key, Change::Block(only(Interrupt)));
    }
    t.send(*pid, *pid, Some(Interrupt)).unwrap();
    settle(&mut t, &p);
    t.change_mask(*pid, keys[1], Change::Unblock(only(Interrupt)));
    assert!(flags[1].is_set(), "it waited for this");
    settle(&mut t, &p);

    // An action that ends the process once the mask lets it.
    t.set_action(*pid, Terminate, Action::Ignore);
    t.send(*pid, *pid, Some(Terminate)).unwrap();
    assert_eq!(set(flags), [false; 2], "an ignored signal asks nothing");
    t.set_action(*pid, Terminate, Action::Default);
    for &key in keys {
        t.change_mask(*pid, key, Change::Block(only(Terminate)));
    }
    t.send(*pid, *pid, Some(Terminate)).unwrap();
    settle(&mut t, &p);
    t.set_action(*pid, Terminate, HANDLER);
    settle(&mut t, &p);
    t.set_action(*pid, Terminate, Action::Default);
    settle(&mut t, &p);
    t.change_mask(*pid, keys[0], Change::Unblock(only(Terminate)));
    assert_eq!(set(flags), [true; 2], "the process ends");
}

#[test]
fn a_signal_given_back_tells_the_others() {
    let mut t = T::new();
    let p = process(&mut t, None, 3);
    let (pid, keys, flags) = &p;
    t.set_action(*pid, Interrupt, HANDLER);
    t.send(*pid, *pid, Some(Interrupt)).unwrap();
    assert!(t.interrupted(*pid, keys[0]));
    // The others look and find nothing: it is claimed.
    for i in [1, 2] {
        assert_eq!(t.next_signal(*pid, keys[i]), Next::Nothing);
    }
    assert_eq!(set(flags), [true, false, false]);
    t.leave(*pid, keys[0], 0);
    assert_eq!(set(&flags[1..]), [true; 2]);
}

#[test]
fn a_thread_that_could_not_be_made_tells_the_others() {
    let mut t = T::new();
    let p = process(&mut t, None, 1);
    let (pid, keys, flags) = &p;
    t.set_action(*pid, Interrupt, HANDLER);
    let new = t.add(*pid, keys[0], (), 0, 64).unwrap();
    t.change_mask(*pid, keys[0], Change::Block(only(Interrupt)));
    t.send(*pid, *pid, Some(Interrupt)).unwrap(); // the new one would take it
    settle(&mut t, &p);
    t.cancel(*pid, new);
    assert!(
        flags[0].is_set(),
        "one look too many is allowed, none too few"
    );
}

#[test]
fn only_the_last_look_clears_and_waiting_does_not_set() {
    let mut t = T::new();
    let p = process(&mut t, None, 2);
    let (pid, keys, flags) = &p;
    let (child, child_key) = insert(&mut t, Some(*pid), (), ()).unwrap();

    // The paths of a lock between threads and of `wait` cost no look at the table.
    assert!(t.futex_enter(*pid, keys[0], 8));
    assert_eq!(t.futex_state(*pid, keys[0]), Futex::Waiting);
    assert_eq!(t.futex_wake(*pid, 8, 1), 1);
    assert_eq!(t.futex_state(*pid, keys[0]), Futex::Chosen);
    assert!(t.futex_cancel(*pid, keys[0]));
    assert_eq!(t.wait(*pid, keys[1], None, true), Wait::Running);
    t.set_action(*pid, Interrupt, HANDLER);
    t.set_action(*pid, ChildExit, HANDLER);
    t.change_mask(*pid, keys[0], Change::Block(only(Terminate)));
    assert_eq!(set(flags), [false; 2]);

    // Asking in any other way leaves it set.
    t.begin(child_key, 9, Flag::default()).unwrap();
    t.leave(child, child_key, 0);
    t.finish(child);
    assert_eq!(set(flags), [true; 2], "the child's end is a signal here");
    assert!(!t.must_leave(*pid, keys[0]));
    assert!(t.interrupted(*pid, keys[0]));
    assert!(!t.interrupted(*pid, keys[1]));
    assert_eq!(t.wait(*pid, keys[1], None, false), Wait::Finished(child, 0));
    while t.next_wake().is_some() {}
    assert_eq!(set(flags), [true; 2]);
    assert_ne!(t.next_signal(*pid, keys[0]), Next::Nothing);
    assert_eq!(set(flags), [true; 2], "there may be a second one");
    settle(&mut t, &p);
}
