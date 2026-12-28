//! The threads of one process: who they are, whether they must leave, and who is to be woken
//! (docs/design/threads-pipes-signals.md, P3.2).

use alloc::vec::Vec;

/// Names a member, also before its thread runs. Never reused.
pub type Key = u64;

/// Why a member was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddError {
    /// The process is ending, or one of its threads is in `exec`.
    Leaving,
    /// It has as many threads as it may have.
    Limit,
    NoMemory,
}

/// How an `exec` stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exec {
    /// Other threads have not left yet. The caller is woken when they have.
    Wait,
    /// The process is ending: the caller must leave.
    Ended,
    /// The caller is the only thread.
    Alone,
}

/// What is left of a process when a member has gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left<S> {
    Others,
    /// Only the thread in `exec`, which has been flagged to be woken.
    Exec,
    /// Nobody: the process has ended with this status.
    Last(S),
}

struct Member<T, M> {
    key: Key,
    /// Once it runs.
    thread: Option<T>,
    /// Until it runs.
    start: Option<M>,
    tid_address: u64,
    /// Sleeps in `wait`, or is about to.
    waiting: bool,
    /// To be woken.
    wake: bool,
}

pub(crate) struct Members<S, T, M> {
    list: Vec<Member<T, M>>,
    /// The first cause of the process's end.
    ending: Option<S>,
    /// The member in `exec`.
    exec: Option<Key>,
    /// Whether any `wake` flag may be set, so that most processes need no search.
    flagged: bool,
}

impl<S: Copy, T: Copy, M> Members<S, T, M> {
    pub fn new() -> Self {
        Self {
            list: Vec::new(),
            ending: None,
            exec: None,
            flagged: false,
        }
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    #[cfg(test)]
    pub fn keys(&self) -> Vec<Key> {
        self.list.iter().map(|m| m.key).collect()
    }

    pub fn ending(&self) -> Option<S> {
        self.ending
    }

    fn find(&mut self, key: Key) -> Option<&mut Member<T, M>> {
        self.list.iter_mut().find(|m| m.key == key)
    }

    /// Sets the `wake` flag of the members that `which` accepts.
    fn flag(&mut self, which: impl Fn(&Member<T, M>) -> bool) {
        for m in self.list.iter_mut().filter(|m| which(m)) {
            m.wake = true;
            self.flagged = true;
        }
    }

    pub fn add(
        &mut self,
        key: Key,
        start: M,
        tid_address: u64,
        limit: usize,
    ) -> Result<(), (AddError, M)> {
        if self.ending.is_some() || self.exec.is_some() {
            return Err((AddError::Leaving, start));
        }
        if self.list.len() >= limit {
            return Err((AddError::Limit, start));
        }
        if self.list.try_reserve(1).is_err() {
            return Err((AddError::NoMemory, start));
        }
        self.list.push(Member {
            key,
            thread: None,
            start: Some(start),
            tid_address,
            waiting: false,
            wake: false,
        });
        Ok(())
    }

    pub fn cancel(&mut self, key: Key) -> Option<M> {
        let at = self.list.iter().position(|m| m.key == key)?;
        self.list.swap_remove(at).start
    }

    pub fn begin(&mut self, key: Key, thread: T) -> Option<M> {
        let m = self.find(key)?;
        m.thread = Some(thread);
        m.wake = false;
        m.start.take()
    }

    pub fn end(&mut self, status: S, by: Option<Key>) -> bool {
        let first = self.ending.is_none();
        self.ending.get_or_insert(status);
        self.flag(|m| Some(m.key) != by);
        first
    }

    pub fn must_leave(&self, key: Key) -> bool {
        self.ending.is_some() || self.exec.is_some_and(|k| k != key)
    }

    pub fn begin_exec(&mut self, key: Key) -> bool {
        if self.must_leave(key) {
            return false;
        }
        self.exec = Some(key);
        self.flag(|m| m.key != key);
        true
    }

    pub fn poll_exec(&mut self, key: Key) -> Exec {
        if self.must_leave(key) {
            return Exec::Ended;
        }
        if self.list.len() > 1 {
            return Exec::Wait;
        }
        self.exec = None;
        if let Some(m) = self.find(key) {
            m.tid_address = 0;
        }
        Exec::Alone
    }

    pub fn tid_address(&self, key: Key) -> u64 {
        let member = self.list.iter().find(|m| m.key == key);
        member
            .filter(|_| self.ending.is_none())
            .map_or(0, |m| m.tid_address)
    }

    pub fn leave(&mut self, key: Key, otherwise: S) -> Left<S> {
        let Some(at) = self.list.iter().position(|m| m.key == key) else {
            return Left::Others;
        };
        self.list.swap_remove(at);
        match self.list.as_slice() {
            [] => {
                self.list = Vec::new(); // the entry may stay for long
                Left::Last(*self.ending.get_or_insert(otherwise))
            }
            [m] if self.exec == Some(m.key) => {
                self.flag(|_| true);
                Left::Exec
            }
            _ => Left::Others,
        }
    }

    pub fn set_waiting(&mut self, key: Key, waiting: bool) {
        if let Some(m) = self.find(key) {
            m.waiting = waiting;
        }
    }

    pub fn is_waiting(&self) -> bool {
        self.list.iter().any(|m| m.waiting)
    }

    /// Flags the members that sleep in `wait`: what they look for may have changed.
    pub fn flag_waiting(&mut self) {
        self.flag(|m| m.waiting);
        for m in &mut self.list {
            m.waiting = false;
        }
    }

    pub fn next_wake(&mut self) -> Option<T> {
        if !self.flagged {
            return None;
        }
        for m in self.list.iter_mut().filter(|m| m.wake) {
            if m.thread.is_some() {
                m.wake = false;
                return m.thread;
            }
        }
        self.flagged = false;
        None
    }
}
