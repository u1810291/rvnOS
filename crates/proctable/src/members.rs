//! The threads of one process: who they are, whether they must leave, who is to be woken,
//! and which signals wait for them (docs/design/threads-pipes-signals.md, P3.2, P3.3 and P3.5).

use alloc::vec::Vec;

use signal::{Action, Actions, Change, Effect, Set, Signal};

use crate::{Asked, BySignal};

/// Names a member, also before its thread runs. Never reused.
pub type Key = u64;

/// Why a member was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddError {
    /// The process is ending, or one of its threads is in `exec`.
    Leaving,
    /// It has as many threads as it may have.
    Limit,
    /// Its user has as many threads as it may have ([`USER_THREADS`](crate::USER_THREADS)).
    UserLimit,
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

/// How a thread stands that has called [`Table::futex_enter`](crate::Table::futex_enter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Futex {
    /// Nobody has chosen it. It is flagged to be woken when that, or whether it must leave, changes.
    Waiting,
    /// A waker has chosen it, and counted it.
    Chosen,
    /// The caller must leave its process, and was not chosen.
    Leaving,
    /// The caller has a signal to handle first ([`Table::interrupted`](crate::Table::interrupted)),
    /// and was not chosen.
    Interrupted,
}

/// What a thread does on its way to EL0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// It leaves its process.
    Leave,
    Nothing,
    /// It runs a handler. The signal waits no more, and the thread blocks it from now on.
    Handler {
        signal: Signal,
        entry: u64,
        restorer: u64,
        /// The signals it blocked before.
        mask: Set,
    },
}

/// Where a member waits, and its place among all that wait.
struct Place {
    address: u64,
    order: u64,
}

struct Member<T, M, A> {
    key: Key,
    /// Once it runs.
    thread: Option<T>,
    /// Until it runs.
    start: Option<M>,
    tid_address: u64,
    /// Sleeps in `wait`, or is about to.
    waiting: bool,
    /// Waits at a futex and has not been chosen by a waker.
    futex: Option<Place>,
    /// The signals it does not take.
    mask: Set,
    /// A signal it has taken off those that wait, to end a call that sleeps. It handles it on its
    /// way to EL0.
    claimed: Option<Signal>,
    /// To be woken.
    wake: bool,
    /// Once it runs. If it is clear, the table has nothing for the thread ([`Asked`]).
    asked: Option<A>,
}

pub(crate) struct Members<S, T, M, A> {
    list: Vec<Member<T, M, A>>,
    /// The first cause of the process's end.
    ending: Option<S>,
    /// The member in `exec`.
    exec: Option<Key>,
    /// Whether any `wake` flag may be set, so that most processes need no search.
    flagged: bool,
    /// The last order number given to one that waits at a futex. Never reused.
    last_order: u64,
    actions: Actions,
    /// Signals that were sent and that nobody has taken. None is ignored.
    waiting: Set,
    /// How many members have claimed one, so that most ways to EL0 need no search.
    claims: usize,
}

impl<S: Copy + BySignal, T: Copy, M, A: Asked> Members<S, T, M, A> {
    pub fn new() -> Self {
        Self {
            list: Vec::new(),
            ending: None,
            exec: None,
            flagged: false,
            last_order: 0,
            actions: Actions::DEFAULT,
            waiting: Set::EMPTY,
            claims: 0,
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

    pub fn has(&self, key: Key) -> bool {
        self.list.iter().any(|m| m.key == key)
    }

    fn find(&mut self, key: Key) -> Option<&mut Member<T, M, A>> {
        self.list.iter_mut().find(|m| m.key == key)
    }

    /// Sets the `wake` flag of the members that `which` accepts.
    fn flag(&mut self, which: impl Fn(&Member<T, M, A>) -> bool) {
        for m in self.list.iter_mut().filter(|m| which(m)) {
            m.wake = true;
            self.flagged = true;
        }
    }

    /// Tells every member that runs to ask the table before it goes to EL0 or sleeps. Needed with
    /// each change after which a member may have to leave or have a signal to handle. For all of
    /// them, as it only costs a store each: one too many asks once for nothing, one forgotten
    /// would run on.
    fn ask_all(&self) {
        for asked in self.list.iter().filter_map(|m| m.asked.as_ref()) {
            asked.raise();
        }
    }

    /// The bytes of heap that one more member takes now, 0 while there is room.
    pub fn growth(&self) -> usize {
        let held = self.list.capacity();
        if self.list.len() < held {
            return 0;
        }
        (2 * held).max(4) * size_of::<Member<T, M, A>>()
    }

    /// The new member blocks the signals that the member `by` does. `user_full`: the process's
    /// user may have no more threads.
    pub fn add(
        &mut self,
        key: Key,
        by: Option<Key>,
        start: M,
        tid_address: u64,
        limit: usize,
        user_full: bool,
    ) -> Result<(), (AddError, M)> {
        if self.ending.is_some() || self.exec.is_some() {
            return Err((AddError::Leaving, start));
        }
        if self.list.len() >= limit {
            return Err((AddError::Limit, start));
        }
        if user_full {
            return Err((AddError::UserLimit, start));
        }
        if self.list.try_reserve(1).is_err() {
            return Err((AddError::NoMemory, start));
        }
        let by = by.and_then(|by| self.find(by));
        let mask = by.map_or(Set::EMPTY, |m| m.mask);
        self.list.push(Member {
            key,
            thread: None,
            start: Some(start),
            tid_address,
            waiting: false,
            futex: None,
            mask,
            claimed: None,
            wake: false,
            asked: None,
        });
        Ok(())
    }

    pub fn cancel(&mut self, key: Key) -> Option<M> {
        let at = self.list.iter().position(|m| m.key == key)?;
        let gone = self.list.swap_remove(at);
        self.put_back(gone.claimed);
        self.look_again();
        gone.start
    }

    pub fn begin(&mut self, key: Key, thread: T, asked: A) -> Option<M> {
        let m = self.find(key)?;
        asked.raise(); // it has not looked yet
        m.thread = Some(thread);
        m.asked = Some(asked);
        m.wake = false;
        m.start.take()
    }

    pub fn end(&mut self, status: S, by: Option<Key>) -> bool {
        let first = self.ending.is_none();
        self.ending.get_or_insert(status);
        self.ask_all();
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
        self.ask_all();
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
        self.actions = self.actions.without_handlers();
        self.look_again();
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
        let gone = self.list.swap_remove(at);
        self.put_back(gone.claimed);
        match self.list.as_slice() {
            [] => {
                self.list = Vec::new(); // the entry may stay for long
                Left::Last(*self.ending.get_or_insert(otherwise))
            }
            [m] if self.exec == Some(m.key) => {
                self.look_again(); // for a signal put back
                self.flag(|_| true);
                Left::Exec
            }
            _ => {
                self.look_again();
                Left::Others
            }
        }
    }

    /// A signal that a member had claimed and will not handle waits again. Look again afterwards.
    fn put_back(&mut self, claimed: Option<Signal>) {
        if let Some(signal) = claimed {
            self.claims -= 1;
            self.waiting = self.waiting.with(signal);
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

    /// `false`, with nothing recorded, if the member must leave.
    pub fn futex_enter(&mut self, key: Key, address: u64) -> bool {
        if self.must_leave(key) {
            return false;
        }
        let order = self.last_order + 1;
        let Some(m) = self.find(key) else {
            return false;
        };
        m.futex = Some(Place { address, order });
        self.last_order = order;
        true
    }

    pub fn futex_state(&mut self, key: Key) -> Futex {
        match self.find(key).map(|m| m.futex.is_none()) {
            Some(true) => Futex::Chosen,
            Some(false) if !self.must_leave(key) => match self.interrupted(key) {
                true => Futex::Interrupted,
                false => Futex::Waiting,
            },
            _ => Futex::Leaving,
        }
    }

    pub fn futex_cancel(&mut self, key: Key) -> bool {
        self.find(key).is_some_and(|m| m.futex.take().is_none())
    }

    pub fn futex_wake(&mut self, address: u64, count: usize) -> usize {
        let mut chosen = 0;
        while chosen < count {
            let waiting = self.list.iter_mut().filter_map(|m| {
                let place = m.futex.as_ref().filter(|p| p.address == address)?;
                Some((place.order, m))
            });
            let Some((_, m)) = waiting.min_by_key(|(order, _)| *order) else {
                break;
            };
            m.futex = None;
            m.wake = true;
            self.flagged = true;
            chosen += 1;
        }
        chosen
    }

    /// Whether the member may take `signal`. One that has claimed the same signal does not: it
    /// blocks it as soon as it handles the first, and the second would wait while others sleep on.
    /// If it is the only one, it is asked when its handler returns.
    fn takes(&self, m: &Member<T, M, A>, signal: Signal) -> bool {
        !m.mask.contains(signal) && m.claimed != Some(signal) && !self.must_leave(m.key)
    }

    /// Acts on the signals that wait: drops the ignored ones, ends the process for one whose
    /// default does that, and flags a member for each that has a handler, if one may take it.
    ///
    /// Whenever a member could take a waiting signal, one such member has been flagged since the
    /// last change, or has yet to look on its way to EL0. So this follows every change of what
    /// waits, of a mask and of an action, and every member that goes: the flagged one could be the
    /// one that has gone, or blocks the signal now, while the others sleep on. `exec` needs no look
    /// when it begins: each member it drives out goes through [`Self::leave`].
    fn look_again(&mut self) {
        for signal in self.waiting.iter() {
            let effect = self.actions.effect(signal);
            if effect == Effect::Nothing {
                self.waiting = self.waiting.without(signal);
                continue;
            }
            // One that has not begun counts: it looks for itself when it does.
            let Some(at) = self.list.iter().position(|m| self.takes(m, signal)) else {
                continue;
            };
            if effect == Effect::End {
                self.end(S::by_signal(signal), None);
                return;
            }
            self.list[at].wake = true;
            self.flagged = true;
        }
        if !self.waiting.is_empty() {
            self.ask_all();
        }
    }

    pub fn send(&mut self, signal: Signal) {
        if signal == Signal::Kill {
            self.end(S::by_signal(signal), None);
            return;
        }
        self.waiting = self.waiting.with(signal);
        self.look_again();
    }

    pub fn interrupted(&mut self, key: Key) -> bool {
        if self.must_leave(key) {
            return true;
        }
        if self.waiting.is_empty() && self.claims == 0 {
            return false;
        }
        let (waiting, actions) = (self.waiting, self.actions);
        let Some(m) = self.find(key) else {
            return true;
        };
        if m.claimed.is_some() {
            return true;
        }
        let handled = |s: &Signal| matches!(actions.effect(*s), Effect::Handler { .. });
        let mask = m.mask;
        let Some(signal) = waiting.iter().find(|s| !mask.contains(*s) && handled(s)) else {
            return false;
        };
        m.claimed = Some(signal);
        // Set already, as the signal waited. Said again so that a claim does not depend on that.
        if let Some(asked) = &m.asked {
            asked.raise();
        }
        self.claims += 1;
        self.waiting = waiting.without(signal);
        true
    }

    /// What comes of the signal the member has claimed, if any. Another member may have changed
    /// the action since: what it is now counts.
    fn next_claimed(&mut self, key: Key) -> Option<Next> {
        let actions = self.actions;
        let m = self.find(key)?;
        let signal = m.claimed.take()?;
        let mask = m.mask;
        let next = match actions.effect(signal) {
            Effect::Handler { entry, restorer } => {
                m.mask = mask.with(signal);
                Some(Next::Handler {
                    signal,
                    entry,
                    restorer,
                    mask,
                })
            }
            Effect::Nothing => None,
            Effect::End => {
                self.end(S::by_signal(signal), Some(key));
                Some(Next::Leave)
            }
        };
        self.claims -= 1;
        next
    }

    /// The one place that clears what [`Self::ask_all`] sets.
    pub fn next_signal(&mut self, key: Key) -> Next {
        let next = self.look(key);
        if next == Next::Nothing
            && let Some(asked) = self.find(key).and_then(|m| m.asked.as_ref())
        {
            asked.clear();
        }
        next
    }

    fn look(&mut self, key: Key) -> Next {
        if self.must_leave(key) {
            return Next::Leave;
        }
        if self.claims != 0
            && let Some(next) = self.next_claimed(key)
        {
            return next;
        }
        if self.waiting.is_empty() {
            return Next::Nothing;
        }
        let (waiting, actions) = (self.waiting, self.actions);
        let Some(m) = self.find(key) else {
            return Next::Nothing;
        };
        let mask = m.mask;
        let next = waiting
            .iter()
            .filter(|&s| !mask.contains(s))
            .find_map(|signal| match actions.effect(signal) {
                Effect::Handler { entry, restorer } => Some(Next::Handler {
                    signal,
                    entry,
                    restorer,
                    mask,
                }),
                // Not among those that wait for a member that may take them (`look_again`).
                Effect::End | Effect::Nothing => None,
            });
        if let Some(Next::Handler { signal, .. }) = next {
            m.mask = mask.with(signal);
            self.waiting = waiting.without(signal);
        }
        next.unwrap_or(Next::Nothing)
    }

    /// The mask before.
    pub fn change_mask(&mut self, key: Key, change: Change) -> Set {
        let Some(m) = self.find(key) else {
            return Set::EMPTY;
        };
        let before = m.mask;
        m.mask = change.apply(before);
        if m.mask != before {
            self.look_again();
        }
        before
    }

    /// The action before; `None`, with nothing changed, for signal 9.
    pub fn set_action(&mut self, signal: Signal, action: Action) -> Option<Action> {
        let before = self.actions.set(signal, action)?;
        self.look_again();
        Some(before)
    }

    /// What a forked process takes over from the member `key` that made it.
    pub fn handed_down(&self, key: Key) -> (Actions, Set) {
        let member = self.list.iter().find(|m| m.key == key);
        (self.actions, member.map_or(Set::EMPTY, |m| m.mask))
    }

    /// Before the one member runs.
    pub fn take_over(&mut self, (actions, mask): (Actions, Set)) {
        self.actions = actions;
        for m in &mut self.list {
            m.mask = mask;
        }
        self.ask_all(); // tells nobody yet: the one member has not begun
    }

    /// Every member that runs: its key, its flag, and whether the table has something for it by
    /// the rules, written here apart from the code above.
    #[cfg(test)]
    pub fn asked(&self) -> impl Iterator<Item = (Key, &A, bool)> {
        self.list.iter().filter_map(|m| {
            let leaves = self.ending.is_some() || self.exec.is_some() && self.exec != Some(m.key);
            let takes = |s: &Signal| {
                let acts = self.actions.effect(*s) != Effect::Nothing;
                acts && !m.mask.contains(*s)
            };
            let signal = m.claimed.is_some() || self.waiting.iter().any(|s| takes(&s));
            Some((m.key, m.asked.as_ref()?, leaves || signal))
        })
    }

    #[cfg(test)]
    pub fn waiting(&self) -> Set {
        self.waiting
    }

    #[cfg(test)]
    pub fn futex_waiters(&self) -> usize {
        self.list.iter().filter(|m| m.futex.is_some()).count()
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
