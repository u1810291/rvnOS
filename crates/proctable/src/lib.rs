//! The process table: who is whose child, who waits, and when an entry goes
//! (docs/design/processes-from-disk.md, "Parents, wait and removal").
//!
//! The kernel holds one [`Table`] behind one lock, and every method here is one transition made
//! under it. Nothing here calls out or wakes anybody: a waiter to wake and a removed payload are
//! returned, to be dealt with after the lock is released (a payload may own files and memory).
//!
//! An entry is running, or finished with a status, or dead: finished with nobody left who may
//! ask for it. A dead entry is invisible to every lookup and only waits for [`Table::collect`],
//! so that [`Table::finish`] needs no memory however many entries it ends.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;

pub type Pid = u64;

/// Entries at most, running and finished together.
pub const MAX_ENTRIES: usize = 256;
/// The last entries are for children of the kernel (the shell, boot, tests): a process's child
/// is refused while this many or fewer are free, so no program can keep the kernel from
/// starting one.
pub const KERNEL_ENTRIES: usize = 16;

/// Why [`Table::insert`] refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertError {
    /// As many entries as the parent may fill the table to exist ([`Table::is_full`]).
    Full,
    NoMemory,
}

/// What [`Table::wait`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait<S> {
    /// No such child of the caller.
    NoChild,
    /// Such a child exists and none has finished.
    Running,
    /// This child has finished. It stays until [`Table::remove_child`].
    Finished(Pid, S),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Parent {
    Kernel,
    Process(Pid),
    /// Its parent has ended.
    Nobody,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State<S> {
    Running,
    Finished(S),
    Dead,
}

struct Entry<P, S, W> {
    pid: Pid,
    parent: Parent,
    state: State<S>,
    /// Who to wake when a child of this process finishes.
    waiter: Option<W>,
    kill: bool,
    payload: P,
}

/// `P` is what the kernel keeps for a process, `S` how one ended, `W` who to wake.
pub struct Table<P, S, W> {
    /// Sorted by pid: pids only grow, and a new entry goes to the end.
    entries: Vec<Entry<P, S, W>>,
    /// The last pid given out. Never reused.
    last: Pid,
}

impl<P, S: Copy, W: Copy> Default for Table<P, S, W> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P, S: Copy, W: Copy> Table<P, S, W> {
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
            last: 0,
        }
    }

    /// Entries held, dead ones not yet collected included.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether no child of `parent` (`None`: of the kernel) can be added.
    pub fn is_full(&self, parent: Option<Pid>) -> bool {
        let limit = match parent {
            None => MAX_ENTRIES,
            Some(_) => MAX_ENTRIES - KERNEL_ENTRIES,
        };
        self.entries.len() >= limit
    }

    fn index(&self, pid: Pid) -> Option<usize> {
        let at = self.entries.binary_search_by_key(&pid, |e| e.pid).ok()?;
        (!matches!(self.entries[at].state, State::Dead)).then_some(at)
    }

    fn entry(&self, pid: Pid) -> Option<&Entry<P, S, W>> {
        self.entries.get(self.index(pid)?)
    }

    fn entry_mut(&mut self, pid: Pid) -> Option<&mut Entry<P, S, W>> {
        let at = self.index(pid)?;
        self.entries.get_mut(at)
    }

    /// Adds a running process, a child of the process `parent` or of the kernel (`None`). A
    /// refused payload comes back.
    pub fn insert(&mut self, parent: Option<Pid>, payload: P) -> Result<Pid, (InsertError, P)> {
        if self.is_full(parent) {
            return Err((InsertError::Full, payload));
        }
        if self.entries.try_reserve(1).is_err() {
            return Err((InsertError::NoMemory, payload));
        }
        let parent = match parent {
            None => Parent::Kernel,
            Some(p) if self.status(p).is_some_and(|s| s.is_none()) => Parent::Process(p),
            Some(_) => Parent::Nobody,
        };
        self.last += 1;
        self.entries.push(Entry {
            pid: self.last,
            parent,
            state: State::Running,
            waiter: None,
            kill: false,
            payload,
        });
        Ok(self.last)
    }

    /// Takes out an entry whatever its state: for a process that never started.
    pub fn remove(&mut self, pid: Pid) -> Option<P> {
        let at = self.index(pid)?;
        Some(self.entries.remove(at).payload)
    }

    pub fn get(&self, pid: Pid) -> Option<&P> {
        self.entry(pid).map(|e| &e.payload)
    }

    pub fn get_mut(&mut self, pid: Pid) -> Option<&mut P> {
        self.entry_mut(pid).map(|e| &mut e.payload)
    }

    /// `Some(None)` while it runs, `Some(Some(status))` once finished.
    pub fn status(&self, pid: Pid) -> Option<Option<S>> {
        self.entry(pid).map(|e| match e.state {
            State::Finished(s) => Some(s),
            _ => None,
        })
    }

    /// Every process: pid, status (`None` while it runs), payload.
    pub fn iter(&self) -> impl Iterator<Item = (Pid, Option<S>, &P)> {
        self.entries.iter().filter_map(|e| match e.state {
            State::Running => Some((e.pid, None, &e.payload)),
            State::Finished(s) => Some((e.pid, Some(s), &e.payload)),
            State::Dead => None,
        })
    }

    /// Records that a running process ended. Its finished children die; its running ones
    /// become orphans, which die when they finish. It stays itself if a running process or the
    /// kernel is its parent, and dies at once if it is an orphan. Returns the parent's waiter,
    /// to be woken. The caller then drains [`Self::collect`].
    pub fn finish(&mut self, pid: Pid, status: S) -> Option<W> {
        let at = self.index(pid)?;
        let e = &mut self.entries[at];
        if !matches!(e.state, State::Running) {
            return None;
        }
        e.waiter = None;
        let parent = e.parent;
        e.state = if parent == Parent::Nobody {
            State::Dead
        } else {
            State::Finished(status)
        };
        for child in &mut self.entries {
            if child.parent == Parent::Process(pid) {
                child.parent = Parent::Nobody;
                if matches!(child.state, State::Finished(_)) {
                    child.state = State::Dead;
                }
            }
        }
        match parent {
            Parent::Process(p) => self.entry_mut(p)?.waiter.take(),
            Parent::Kernel | Parent::Nobody => None,
        }
    }

    /// Removes one dead entry and returns its payload, to be dropped with no lock held.
    pub fn collect(&mut self) -> Option<P> {
        let at = self
            .entries
            .iter()
            .position(|e| matches!(e.state, State::Dead))?;
        Some(self.entries.remove(at).payload)
    }

    /// Looks for a finished child of `parent`: the child `which`, or any. If there is such a
    /// child but none has finished, `waiter` is registered to be woken when a child finishes;
    /// in every other case the waiter slot is left empty.
    pub fn wait(&mut self, parent: Pid, which: Option<Pid>, waiter: Option<W>) -> Wait<S> {
        let mut found = Wait::NoChild;
        for e in &self.entries {
            if e.parent != Parent::Process(parent) || which.is_some_and(|w| w != e.pid) {
                continue;
            }
            match e.state {
                State::Finished(s) => {
                    found = Wait::Finished(e.pid, s);
                    break;
                }
                State::Running => found = Wait::Running,
                State::Dead => {}
            }
        }
        if let Some(e) = self.entry_mut(parent) {
            e.waiter = match found {
                Wait::Running => waiter,
                _ => None,
            };
        }
        found
    }

    pub fn clear_waiter(&mut self, pid: Pid) {
        if let Some(e) = self.entry_mut(pid) {
            e.waiter = None;
        }
    }

    /// Who waits for a child of `pid`.
    pub fn waiter(&self, pid: Pid) -> Option<W> {
        self.entry(pid)?.waiter
    }

    /// Removes a finished child of `parent`.
    pub fn remove_child(&mut self, parent: Pid, child: Pid) -> Option<P> {
        let e = self.entry(child)?;
        if e.parent != Parent::Process(parent) || !matches!(e.state, State::Finished(_)) {
            return None;
        }
        self.remove(child)
    }

    /// Removes a finished child of the kernel.
    pub fn reap(&mut self, pid: Pid) -> Option<(P, S)> {
        let e = self.entry(pid)?;
        let State::Finished(status) = e.state else {
            return None;
        };
        if e.parent != Parent::Kernel {
            return None;
        }
        Some((self.remove(pid)?, status))
    }

    /// Marks a running process to be killed and returns its payload.
    pub fn kill(&mut self, pid: Pid) -> Option<&P> {
        let e = self.entry_mut(pid)?;
        if !matches!(e.state, State::Running) {
            return None;
        }
        e.kill = true;
        Some(&e.payload)
    }

    pub fn killed(&self, pid: Pid) -> bool {
        self.entry(pid).is_some_and(|e| e.kill)
    }
}

#[cfg(test)]
mod tests;
