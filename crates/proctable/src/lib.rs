//! The process table: who is whose child, who waits, and when an entry goes
//! (docs/design/processes-from-disk.md, "Parents, wait and removal").
//!
//! The kernel holds one [`Table`] behind one lock, and every method here is one transition made
//! under it. Nothing here calls out or wakes anybody: threads to wake are flagged and drained with
//! [`Table::next_wake`], and a removed payload is returned, both to be dealt with after the lock is
//! released (a payload may own files and memory).
//!
//! Every process has a list of members, its threads ([`members`]). A thread is found by its key
//! until it runs. The process ends when the last member has left, with the first cause given to
//! [`Table::end`] as its status.
//!
//! A signal ([`Table::send`]) waits at the process until a member takes it on its way to EL0
//! ([`Table::next_signal`]). One whose default ends the process does so in the step that sends it,
//! or that lets a member take it. A call that sleeps ends for a signal only in a member that has
//! claimed it ([`Table::interrupted`]), so no other member can take it meanwhile.
//!
//! Most threads on their way to EL0 have nothing to do there. So each has a flag that it reads
//! without the lock ([`Asked`]): whenever no method runs and the flag of a thread that has begun is
//! clear, [`Table::next_signal`] would give it nothing, [`Table::must_leave`] and
//! [`Table::interrupted`] would be false.
//!
//! Processes can be signalled as a [`Job`]: those the kernel started for one purpose and all their
//! descendants. An entry holds the number of its job, so that a process whose parent has ended is
//! still reached. A process that is ending gets no more children, so signal 9 to a job leaves none
//! of it ([`Table::signal_job`]).
//!
//! Each process has IDs, a user and groups (docs/design/users-and-permissions.md). They lie in its
//! entry, under the table's lock, and nowhere else. A child gets its parent's, and only user 0
//! changes its own ([`Table::set_credentials`]). Whoever looks at them and acts later does so on
//! the condition that they are still the same ([`Changes`]).
//!
//! An entry is running, or finished with a status, or dead: finished with nobody left who may
//! ask for it. A dead entry is invisible to every lookup and only waits for [`Table::collect`],
//! so that [`Table::finish`] needs no memory however many entries it ends.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod members;

use alloc::vec::Vec;

use cred::{Credentials, may_signal};
use members::Members;
pub use members::{AddError, Exec, Futex, Key, Left, Next};
use signal::{Action, Change, Set, Signal};

pub type Pid = u64;
/// The number of a job; 0 for a process that belongs to none.
pub type Job = u64;

/// Entries at most, running and finished together.
pub const MAX_ENTRIES: usize = 256;
/// The last entries are for children of the kernel (the shell, boot, tests): a process's child
/// is refused while this many or fewer are free, so no program can keep the kernel from
/// starting one.
pub const KERNEL_ENTRIES: usize = 16;
// The numbers below are choices, not measurements.
/// The entries before those, for children of user 0 and of the kernel: so that user 0 can start
/// what ends the processes of a user who has filled the table.
pub const ROOT_ENTRIES: usize = 16;
/// Entries of one ordinary user at most, so that one user leaves room for others.
pub const USER_PROCESSES: usize = 64;
/// Threads of all processes of one ordinary user at most, so that one user leaves half of the
/// system's threads to others.
pub const USER_THREADS: usize = 256;

/// Why a new process was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertError {
    /// As many entries as the parent may fill the table to exist ([`Table::may_insert`]).
    Full,
    /// The parent's user has as many processes or threads as it may have.
    UserLimit,
    /// The parent's IDs are not those the caller looked at.
    Changed,
    NoMemory,
    /// The parent is ending, or has ended.
    ParentEnding,
}

/// Says whether the IDs a caller looked at are still those of the process: it counts the changes
/// of one process's IDs. Only that of the same process means anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Changes(u64);

/// Why [`Table::set_credentials`] refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetError {
    /// The calling thread must leave its process.
    Leaving,
    /// The process is not of user 0.
    NotAllowed,
}

/// What [`Table::begin_exec`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeginExec {
    /// The other threads are to leave; the caller asks [`Table::poll_exec`].
    Begun,
    /// The caller must leave its process.
    Leaving,
    /// The process's IDs are not those the caller looked at.
    Changed,
}

/// What [`Table::wait`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait<S> {
    /// No such child of the caller.
    NoChild,
    /// Such a child exists and none has finished, or another thread is taking the finished one.
    Running,
    /// This child has finished and is taken by the caller, who must call
    /// [`Table::remove_child`] or [`Table::give_back`].
    Finished(Pid, S),
    /// The caller must leave its process. Nothing was looked for.
    Leaving,
    /// As [`Self::Running`], and the caller, who wanted to sleep, has a signal to handle first
    /// ([`Table::interrupted`]).
    Interrupted,
}

/// What [`Table::watch`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch<S> {
    /// No such process.
    Gone,
    /// It runs, and the caller is woken when it finishes.
    Watching,
    /// It runs, and the caller is not told: it is no child of the kernel, or another thread
    /// watches it.
    Untold,
    Finished(S),
}

/// Why [`Table::send`] refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendError {
    NoProcess,
    /// It is another process, of another user, and the sender is not of user 0.
    NotAllowed,
}

/// The status of a process that a signal ends.
pub trait BySignal {
    fn by_signal(signal: Signal) -> Self;
}

/// The flag of a thread that says whether to ask the table on the way to EL0 and before a sleep.
///
/// Set under the table's lock with every change that may make the thread leave or give it a signal
/// to handle, and cleared only when [`Table::next_signal`] finds nothing for it.
pub trait Asked {
    /// Whoever then reads the flag as set, with no lock, takes the lock and finds the change.
    fn raise(&self);
    fn clear(&self);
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

struct Entry<P, S, T, M, A> {
    pid: Pid,
    parent: Parent,
    /// Kept when the parent ends.
    job: Job,
    state: State<S>,
    /// A thread of the parent has found it finished and is reporting it.
    taken: bool,
    /// The thread of the kernel that sleeps until it finishes.
    watcher: Option<T>,
    members: Members<S, T, M, A>,
    credentials: Credentials,
    changes: Changes,
    payload: P,
}

/// `P` is what the kernel keeps for a process, `S` how one ended, `T` a thread to wake, `M` what a
/// thread starts with, `A` its flag.
pub struct Table<P, S, T, M, A> {
    /// Sorted by pid: pids only grow, and a new entry goes to the end.
    entries: Vec<Entry<P, S, T, M, A>>,
    /// The last pid given out. Never reused.
    last: Pid,
    /// The last key given to a member of any process. Never reused.
    last_key: Key,
}

impl<P, S: Copy + BySignal, T: Copy, M, A: Asked> Default for Table<P, S, T, M, A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P, S: Copy + BySignal, T: Copy, M, A: Asked> Table<P, S, T, M, A> {
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
            last: 0,
            last_key: 0,
        }
    }

    /// Entries held, dead ones not yet collected included.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn index(&self, pid: Pid) -> Option<usize> {
        let at = self.entries.binary_search_by_key(&pid, |e| e.pid).ok()?;
        (!matches!(self.entries[at].state, State::Dead)).then_some(at)
    }

    fn entry(&self, pid: Pid) -> Option<&Entry<P, S, T, M, A>> {
        self.entries.get(self.index(pid)?)
    }

    fn entry_mut(&mut self, pid: Pid) -> Option<&mut Entry<P, S, T, M, A>> {
        let at = self.index(pid)?;
        self.entries.get_mut(at)
    }

    /// The IDs of `pid`, and what tells whether they are still the same.
    pub fn credentials(&self, pid: Pid) -> Option<(Credentials, Changes)> {
        self.entry(pid).map(|e| (e.credentials, e.changes))
    }

    /// Whether the IDs of `pid` are still those that `seen` was given with.
    pub fn unchanged(&self, pid: Pid, seen: Changes) -> bool {
        self.entry(pid).is_some_and(|e| e.changes == seen)
    }

    /// The thread `key` replaces all IDs of its process `pid`, in one step. Only a process of user 0
    /// may. It is not refused because the new user has too many processes: programs that do not look
    /// at the result would go on as user 0.
    pub fn set_credentials(
        &mut self,
        pid: Pid,
        key: Key,
        new: Credentials,
    ) -> Result<(), SetError> {
        if self.must_leave(pid, key) {
            return Err(SetError::Leaving);
        }
        let e = self.entry_mut(pid).ok_or(SetError::Leaving)?;
        if !e.credentials.is_root() {
            return Err(SetError::NotAllowed);
        }
        e.credentials = new;
        e.changes.0 += 1;
        Ok(())
    }

    /// The entries of `user` that are not dead, and the threads of them all.
    fn used_by(&self, user: u32) -> (usize, usize) {
        self.entries
            .iter()
            .filter(|e| e.credentials.user() == user && !matches!(e.state, State::Dead))
            .fold((0, 0), |(processes, threads), e| {
                (processes + 1, threads + e.members.len())
            })
    }

    /// The limits on a new process: of a child of a process with the IDs `parent`, or of the kernel
    /// (`None`), which no limit of a user refuses.
    fn room(&self, parent: Option<Credentials>) -> Result<(), InsertError> {
        let most = match parent {
            None => MAX_ENTRIES,
            Some(ids) if ids.is_root() => MAX_ENTRIES - KERNEL_ENTRIES,
            Some(_) => MAX_ENTRIES - KERNEL_ENTRIES - ROOT_ENTRIES,
        };
        if self.entries.len() >= most {
            return Err(InsertError::Full);
        }
        if let Some(ids) = parent.filter(|ids| !ids.is_root()) {
            let (processes, threads) = self.used_by(ids.user());
            if processes >= USER_PROCESSES || threads >= USER_THREADS {
                return Err(InsertError::UserLimit);
            }
        }
        Ok(())
    }

    /// The entry of a process that may have a child.
    ///
    /// A parent that is ending gets none: a signal 9 sent to its job or user has not reached the
    /// child, and will not. Linux refuses for the same reason (`copy_process` in `kernel/fork.c`).
    fn parent(&self, pid: Pid) -> Result<&Entry<P, S, T, M, A>, InsertError> {
        self.entry(pid)
            .filter(|e| e.members.ending().is_none())
            .ok_or(InsertError::ParentEnding)
    }

    /// Whether a child of `parent` (`None`: of the kernel) could be added now. The step that adds
    /// it asks again.
    pub fn may_insert(&self, parent: Option<Pid>) -> Result<(), InsertError> {
        let ids = match parent {
            Some(pid) => Some(self.parent(pid)?.credentials),
            None => None,
        };
        self.room(ids)
    }

    /// Adds a running process, a child of the kernel with the IDs `credentials`, that belongs to
    /// `job` (0: to none), with one member, whose key is returned with the pid. What is refused
    /// comes back.
    pub fn insert_from_kernel(
        &mut self,
        job: Job,
        credentials: Credentials,
        payload: P,
        start: M,
    ) -> Result<(Pid, Key), (InsertError, P, M)> {
        if let Err(why) = self.room(None) {
            return Err((why, payload, start));
        }
        self.add_entry(Parent::Kernel, job, credentials, payload, start)
    }

    /// [`Self::insert_from_kernel`] for a child of the process `parent`, whose job it shares and
    /// whose IDs it gets as they are in this step. [`InsertError::Changed`] if they are not those
    /// that `seen` was given with.
    pub fn insert(
        &mut self,
        parent: Pid,
        seen: Changes,
        payload: P,
        start: M,
    ) -> Result<(Pid, Key), (InsertError, P, M)> {
        self.add_child(parent, Some(seen), payload, start)
    }

    fn add_child(
        &mut self,
        parent: Pid,
        seen: Option<Changes>,
        payload: P,
        start: M,
    ) -> Result<(Pid, Key), (InsertError, P, M)> {
        let found = self.parent(parent).and_then(|e| {
            if seen.is_some_and(|seen| seen != e.changes) {
                return Err(InsertError::Changed);
            }
            Ok((e.job, e.credentials))
        });
        let checked = found.and_then(|(job, ids)| self.room(Some(ids)).map(|()| (job, ids)));
        match checked {
            Ok((job, ids)) => self.add_entry(Parent::Process(parent), job, ids, payload, start),
            Err(why) => Err((why, payload, start)),
        }
    }

    /// Adds what the limits have let through.
    fn add_entry(
        &mut self,
        parent: Parent,
        job: Job,
        credentials: Credentials,
        payload: P,
        start: M,
    ) -> Result<(Pid, Key), (InsertError, P, M)> {
        // The first process takes the room for all there may be: about 80 KiB without the IDs, which
        // with their counter add 84 bytes an entry before padding, 21 KiB in all. Grown by doubling,
        // the table was refused more room at 128 processes; probably no free run was that long.
        let room = MAX_ENTRIES - self.entries.len();
        if self.entries.try_reserve_exact(room).is_err() {
            return Err((InsertError::NoMemory, payload, start));
        }
        let mut members = Members::new();
        if let Err((_, start)) = members.add(self.last_key + 1, None, start, 0, 1, false) {
            return Err((InsertError::NoMemory, payload, start));
        }
        self.last_key += 1;
        self.last += 1;
        self.entries.push(Entry {
            pid: self.last,
            parent,
            job,
            state: State::Running,
            taken: false,
            watcher: None,
            members,
            credentials,
            changes: Changes(0),
            payload,
        });
        Ok((self.last, self.last_key))
    }

    /// [`Self::insert`] for a child that the thread `key` of `parent` forks: it has the actions of
    /// the process and the mask of the thread, and no signal waits for it. Its IDs are those of the
    /// parent in this step, whatever they were before: the caller holds the process's lock, which
    /// keeps them from changing.
    pub fn insert_forked(
        &mut self,
        parent: Pid,
        key: Key,
        payload: P,
        start: M,
    ) -> Result<(Pid, Key), (InsertError, P, M)> {
        let signals = self.entry(parent).map(|e| e.members.handed_down(key));
        let made = self.add_child(parent, None, payload, start)?;
        if let (Some(signals), Some(child)) = (signals, self.entry_mut(made.0)) {
            child.members.take_over(signals);
        }
        Ok(made)
    }

    /// Takes out an entry whatever its state: for a process that never started. The waiting threads
    /// of its parent are flagged: they may have no child left to wait for.
    pub fn remove(&mut self, pid: Pid) -> Option<P> {
        let at = self.index(pid)?;
        let entry = self.entries.remove(at);
        if let Parent::Process(parent) = entry.parent {
            self.flag_waiting(parent);
        }
        Some(entry.payload)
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

    /// Publishes the end of a process whose last member has left ([`Left::Last`]), with the
    /// status it was told then. Its finished children die; its running ones become orphans,
    /// which die when they finish. It stays itself if a running process or the kernel is its
    /// parent, and dies at once if it is an orphan. The parent's waiting threads are flagged, and
    /// a process that is the parent is sent the signal for an ended child: whoever handles it finds
    /// the status.
    /// `false`, with nothing changed, if it is not running or has members. The caller then
    /// drains [`Self::collect`] and [`Self::next_wake`].
    pub fn finish(&mut self, pid: Pid) -> bool {
        let Some(e) = self.entry_mut(pid) else {
            return false;
        };
        let (State::Running, 0, Some(status)) = (e.state, e.members.len(), e.members.ending())
        else {
            return false;
        };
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
        if let Parent::Process(p) = parent {
            self.flag_waiting(p);
            self.deliver(p, Signal::ChildExit);
        }
        true
    }

    fn flag_waiting(&mut self, pid: Pid) {
        if let Some(e) = self.entry_mut(pid) {
            e.members.flag_waiting();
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

    /// The thread `key` of `parent` looks for a finished child: the child `which`, or any. One
    /// that is found is taken by it in this step: no other thread finds it. If there is such a
    /// child but none has finished and it may `sleep`, the thread is marked to be woken when
    /// that may have changed, unless it has a signal to handle first; in every other case it is
    /// not marked.
    pub fn wait(&mut self, parent: Pid, key: Key, which: Option<Pid>, sleep: bool) -> Wait<S> {
        let leaving = self.must_leave(parent, key);
        let mut found = Wait::NoChild;
        for e in &mut self.entries {
            if leaving || e.parent != Parent::Process(parent) || which.is_some_and(|w| w != e.pid) {
                continue;
            }
            match e.state {
                State::Finished(s) if !e.taken => {
                    e.taken = true;
                    found = Wait::Finished(e.pid, s);
                    break;
                }
                State::Finished(_) | State::Running => found = Wait::Running,
                State::Dead => {}
            }
        }
        let mut waiting = sleep && matches!(found, Wait::Running);
        if let Some(e) = self.entry_mut(parent) {
            if waiting && e.members.interrupted(key) {
                found = Wait::Interrupted;
                waiting = false;
            }
            e.members.set_waiting(key, waiting);
        }
        if leaving { Wait::Leaving } else { found }
    }

    /// Whether a thread of `pid` waits for a child.
    pub fn is_waiting(&self, pid: Pid) -> bool {
        self.entry(pid).is_some_and(|e| e.members.is_waiting())
    }

    /// The child of `parent` that [`Self::wait`] gave to the caller.
    fn taken_child(&mut self, parent: Pid, child: Pid) -> Option<&mut Entry<P, S, T, M, A>> {
        self.entry_mut(child)
            .filter(|e| e.parent == Parent::Process(parent) && e.taken)
    }

    /// Removes a child taken with [`Self::wait`]. The other waiting threads of `parent` are
    /// flagged: they may have no child left to wait for.
    pub fn remove_child(&mut self, parent: Pid, child: Pid) -> Option<P> {
        self.taken_child(parent, child)?;
        self.remove(child)
    }

    /// Gives back a child taken with [`Self::wait`], for any thread of `parent` to find again.
    pub fn give_back(&mut self, parent: Pid, child: Pid) {
        if let Some(e) = self.taken_child(parent, child) {
            e.taken = false;
            self.flag_waiting(parent);
        }
    }

    /// `thread`, one of the kernel's, looks whether `pid` has finished. If not, and `pid` is a
    /// child of the kernel that no other thread watches, [`Self::next_wake`] gives `thread` once it
    /// has: looking and asking to be woken is one step. Whoever stops waiting before that calls
    /// [`Self::unwatch`]. Only the watcher may reap the process: otherwise it is not woken.
    pub fn watch(&mut self, pid: Pid, thread: T) -> Watch<S>
    where
        T: PartialEq,
    {
        let Some(e) = self.entry_mut(pid) else {
            return Watch::Gone;
        };
        if let State::Finished(status) = e.state {
            e.watcher = e.watcher.filter(|&w| w != thread);
            return Watch::Finished(status);
        }
        if e.parent != Parent::Kernel || e.watcher.is_some_and(|w| w != thread) {
            return Watch::Untold;
        }
        e.watcher = Some(thread);
        Watch::Watching
    }

    /// Undoes [`Self::watch`].
    pub fn unwatch(&mut self, pid: Pid, thread: T)
    where
        T: PartialEq,
    {
        if let Some(e) = self.entry_mut(pid) {
            e.watcher = e.watcher.filter(|&w| w != thread);
        }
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

    /// The bytes of heap that [`Self::add`] to `pid` takes now, for a caller that asks for them
    /// before it.
    pub fn add_growth(&self, pid: Pid) -> usize {
        self.entry(pid).map_or(0, |e| e.members.growth())
    }

    /// Adds a member to a running process; `limit` is the most it may have. `tid_address` is kept
    /// for [`Self::tid_address`]. It blocks the signals that the thread `by`, which makes it, does.
    /// What is refused comes back.
    pub fn add(
        &mut self,
        pid: Pid,
        by: Key,
        start: M,
        tid_address: u64,
        limit: usize,
    ) -> Result<Key, (AddError, M)> {
        let key = self.last_key + 1;
        let user_full = self.entry(pid).is_some_and(|e| {
            !e.credentials.is_root() && self.used_by(e.credentials.user()).1 >= USER_THREADS
        });
        let Some(e) = self.entry_mut(pid) else {
            return Err((AddError::Leaving, start));
        };
        e.members
            .add(key, Some(by), start, tid_address, limit, user_full)?;
        self.last_key = key;
        Ok(key)
    }

    /// Takes off a member whose thread could not be made. It may have been the one to take a
    /// signal, so another may be flagged.
    pub fn cancel(&mut self, pid: Pid, key: Key) -> Option<M> {
        self.entry_mut(pid)?.members.cancel(key)
    }

    /// The first thing a new thread does: `thread` is the member `key` from now on, and `asked` its
    /// flag until it leaves. Returns its process and what it starts with. It then asks
    /// [`Self::next_signal`]: until now it could not be woken.
    pub fn begin(&mut self, key: Key, thread: T, asked: A) -> Option<(Pid, M)> {
        let e = self.entries.iter_mut().find(|e| e.members.has(key))?;
        Some((e.pid, e.members.begin(key, thread, asked)?))
    }

    /// The threads of a running process.
    pub fn members(&self, pid: Pid) -> usize {
        self.entry(pid).map_or(0, |e| e.members.len())
    }

    /// Ends a running process with `status`, unless it is ending already: whether this was the
    /// first cause, `None` if there is no such process. All members but the calling one (`by`)
    /// are flagged to be woken.
    pub fn end(&mut self, pid: Pid, status: S, by: Option<Key>) -> Option<bool> {
        let e = self.entry_mut(pid)?;
        matches!(e.state, State::Running).then(|| e.members.end(status, by))
    }

    /// Whether the thread `key` has to leave process `pid`: it is ending, or another of its
    /// threads is in `exec`.
    pub fn must_leave(&self, pid: Pid, key: Key) -> bool {
        self.entry(pid).is_none_or(|e| e.members.must_leave(key))
    }

    /// The process `from` sends `signal` to `pid`; `None` only asks whether it may. Threads to wake
    /// are flagged. A finished process takes it, and nothing comes of that.
    pub fn send(&mut self, from: Pid, pid: Pid, signal: Option<Signal>) -> Result<(), SendError> {
        let to = self.entry(pid).ok_or(SendError::NoProcess)?;
        let allowed = from == pid
            || self
                .entry(from)
                .is_some_and(|from| may_signal(&from.credentials, &to.credentials));
        if !allowed {
            return Err(SendError::NotAllowed);
        }
        if let Some(signal) = signal {
            self.deliver(pid, signal);
        }
        Ok(())
    }

    /// [`Self::send`] by the kernel, which may signal every process. `false` if there is no such
    /// process.
    pub fn send_from_kernel(&mut self, pid: Pid, signal: Signal) -> bool {
        let known = self.entry(pid).is_some();
        self.deliver(pid, signal);
        known
    }

    /// Sends `signal` to every running process of `job`, in one step, and says to how many. Job 0
    /// is none, so nobody is reached. After signal 9 no process of the job runs its program again,
    /// and none is added by one of them. Threads to wake are flagged.
    pub fn signal_job(&mut self, job: Job, signal: Signal) -> usize {
        let reached = self
            .entries
            .iter_mut()
            .filter(|e| job != 0 && e.job == job && matches!(e.state, State::Running));
        reached.map(|e| e.members.send(signal)).count()
    }

    /// [`Self::signal_job`] for the processes of `user`. After signal 9 none of them is left to run
    /// its program: what each was about to add as a child is refused, as a process that is ending
    /// gets none. Only the kernel, or user 0 changing its IDs, can make another one of that user.
    pub fn signal_user(&mut self, user: u32, signal: Signal) -> usize {
        let reached = self
            .entries
            .iter_mut()
            .filter(|e| e.credentials.user() == user && matches!(e.state, State::Running));
        reached.map(|e| e.members.send(signal)).count()
    }

    /// Sends `signal` to `pid`, if it runs. Threads to wake are flagged.
    fn deliver(&mut self, pid: Pid, signal: Signal) {
        if let Some(e) = self.entry_mut(pid)
            && matches!(e.state, State::Running)
        {
            e.members.send(signal);
        }
    }

    /// Whether a call of the thread `key` that would sleep ends instead: the thread must leave, or
    /// has a signal to handle. It takes that signal for itself in this step, so that no other
    /// thread handles it and the call has failed for nothing. [`Self::next_signal`] gives it then;
    /// if the thread leaves instead, the signal waits for the others again.
    pub fn interrupted(&mut self, pid: Pid, key: Key) -> bool {
        self.entry_mut(pid)
            .is_none_or(|e| e.members.interrupted(key))
    }

    /// What the thread `key` does next on its way to EL0. A signal it is given is its own from
    /// this step on. It asks again after each, and goes on only after [`Next::Nothing`]. With
    /// [`Next::Leave`] others may be flagged: the end can come of a signal the thread had claimed.
    pub fn next_signal(&mut self, pid: Pid, key: Key) -> Next {
        self.entry_mut(pid)
            .map_or(Next::Leave, |e| e.members.next_signal(key))
    }

    /// Changes which signals the thread `key` blocks: those it did before. One that waits may now
    /// end the process or be for another thread, which is flagged.
    pub fn change_mask(&mut self, pid: Pid, key: Key, change: Change) -> Set {
        self.entry_mut(pid)
            .map_or(Set::EMPTY, |e| e.members.change_mask(key, change))
    }

    /// Sets what process `pid` does with `signal`: the action before, `None` for signal 9, whose
    /// action does not change. One that waits is dropped if it is ignored now.
    pub fn set_action(&mut self, pid: Pid, signal: Signal, action: Action) -> Option<Action> {
        self.entry_mut(pid)?.members.set_action(signal, action)
    }

    /// The thread `key` wants to be the only one of its process, if the IDs are still those that
    /// `seen` was given with. Once begun they stay until the `exec` is over, as every other thread
    /// must leave. The others are flagged; the caller then asks [`Self::poll_exec`].
    pub fn begin_exec(&mut self, pid: Pid, key: Key, seen: Changes) -> BeginExec {
        if self.must_leave(pid, key) {
            return BeginExec::Leaving;
        }
        if !self.unchanged(pid, seen) {
            return BeginExec::Changed;
        }
        let begun = self
            .entry_mut(pid)
            .is_some_and(|e| e.members.begin_exec(key));
        if begun {
            BeginExec::Begun
        } else {
            BeginExec::Leaving
        }
    }

    /// How the `exec` of the thread `key` stands. With [`Exec::Alone`] it is over: the thread is
    /// the only one, its thread id address is forgotten, and so are the handlers of the old
    /// program. A signal that waits may then end the process.
    pub fn poll_exec(&mut self, pid: Pid, key: Key) -> Exec {
        self.entry_mut(pid)
            .map_or(Exec::Ended, |e| e.members.poll_exec(key))
    }

    /// Where to report that the thread `key` leaves; 0 for nowhere, as when the process ends.
    pub fn tid_address(&self, pid: Pid, key: Key) -> u64 {
        self.entry(pid).map_or(0, |e| e.members.tid_address(key))
    }

    /// Takes the thread `key` off its process. If it was the last one the process ends, with the
    /// first cause, or `otherwise` if there was none; the caller then publishes it with
    /// [`Self::finish`].
    pub fn leave(&mut self, pid: Pid, key: Key, otherwise: S) -> Left<S> {
        self.entry_mut(pid)
            .map_or(Left::Others, |e| e.members.leave(key, otherwise))
    }

    /// The thread `key` waits at the futex `address` from now on: whoever wakes there may choose
    /// it. `false`, with nothing recorded, if it must leave. It then asks [`Self::futex_state`]
    /// before every sleep, and leaves with [`Self::futex_cancel`] unless it was chosen.
    pub fn futex_enter(&mut self, pid: Pid, key: Key, address: u64) -> bool {
        self.entry_mut(pid)
            .is_some_and(|e| e.members.futex_enter(key, address))
    }

    /// How the thread `key` stands after [`Self::futex_enter`].
    pub fn futex_state(&mut self, pid: Pid, key: Key) -> Futex {
        self.entry_mut(pid)
            .map_or(Futex::Leaving, |e| e.members.futex_state(key))
    }

    /// The thread `key` waits no more. Whether a waker had chosen it already: that wake was
    /// counted, so the caller must report it as one.
    pub fn futex_cancel(&mut self, pid: Pid, key: Key) -> bool {
        self.entry_mut(pid)
            .is_some_and(|e| e.members.futex_cancel(key))
    }

    /// Chooses up to `count` threads of `pid` that wait at exactly `address`, the longest waiting
    /// first, and flags them to be woken. How many.
    pub fn futex_wake(&mut self, pid: Pid, address: u64, count: usize) -> usize {
        self.entry_mut(pid)
            .map_or(0, |e| e.members.futex_wake(address, count))
    }

    /// Takes the flag off one thread to be woken and returns it, to be woken with no lock held.
    /// Whoever has made a change that flags calls this until it gives none. A thread that has
    /// not begun yet has no flag to act on: it looks for itself.
    pub fn next_wake(&mut self) -> Option<T> {
        self.entries.iter_mut().find_map(|e| {
            let finished = matches!(e.state, State::Finished(_));
            let watcher = || e.watcher.take_if(|_| finished);
            e.members.next_wake().or_else(watcher)
        })
    }
}

#[cfg(test)]
mod asked_tests;
#[cfg(test)]
mod credentials_tests;
#[cfg(test)]
mod interleaving_tests;
#[cfg(test)]
mod signal_tests;
#[cfg(test)]
mod tests;
