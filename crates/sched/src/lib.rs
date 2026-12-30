//! Scheduler policy, independent of how threads are switched.
//!
//! * Threads are pinned to a CPU (migration is later work). Each CPU has two run queues per
//!   priority level (0 = highest) and an idle thread that runs only when nothing else can.
//! * Round robin within a priority level, preempted when the time slice (in timer ticks)
//!   runs out; a newly runnable thread of higher priority preempts at the next decision
//!   point.
//! * A thread that was woken runs before the busy ones of its level: it waits in the level's
//!   `woken` queue and may displace a busy thread, which then goes on first and with the rest of
//!   its slice. While it runs it is `boosted`, until it blocks, yields or uses up its slice, and is
//!   not displaced by the next woken one.
//! * Woken threads cannot starve busy ones: each tick a boosted thread runs while a busy one of
//!   its level waits costs the level one `credit`, each tick of a thread of the level that is not boosted gives
//!   one back, up to [`CREDIT`]. Without credit the busy ones go first. So beside busy threads the
//!   woken ones get at most about half of the ticks, and one that finds no credit waits for about
//!   one tick, not for a slice of every busy thread.
//! * Known limit: ticks are counted, not time. A thread that always sleeps just before a tick is
//!   not charged.
//! * `block_current` / `wake` cannot lose a wake-up: a `wake` that arrives while the target
//!   is still running (before it blocks) is remembered and makes its next `block_current`
//!   return immediately.
//!
//! Every operation is O(threads that exist) or better: a reaped thread leaves nothing behind.
//! Allocation happens only when a thread is added. The kernel holds one `Scheduler` behind a lock.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod watchdog;

use alloc::collections::VecDeque;
use alloc::vec::Vec;

pub type Tid = usize;
pub const PRIORITIES: usize = 4;
/// Ticks that woken threads may run in a row on a CPU while busy ones of their level wait.
pub const CREDIT: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Runnable,
    Running,
    Blocked,
    /// Blocked until the clock the scheduler is driven with (`tick`, `wake_due`) reaches this
    /// value.
    Sleeping {
        until: u64,
    },
    Exited,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    pub cpu: usize,
    pub priority: u8,
    pub idle: bool,
    pub state: State,
    /// A wake-up that arrived while the thread was not blocked.
    pub wake_pending: bool,
    /// Ticks left before a peer gets its turn. Refilled when the thread is woken or goes to the
    /// back of its queue, not when it is switched in.
    pub slice_left: u32,
    /// It was last picked from the `woken` queue and has not used up its slice since. Means
    /// something for the current thread only.
    pub boosted: bool,
    /// Ticks spent running.
    pub runtime: u64,
    /// Times it was switched in.
    pub switches: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    BadCpu,
    BadTid,
    BadPriority,
    NotCurrent,
    NoMemory,
}

#[cfg_attr(test, derive(Debug, Clone, PartialEq))]
struct Cpu {
    /// Per level, the threads that are ready and were not just woken.
    queues: [VecDeque<Tid>; PRIORITIES],
    /// Per level, the threads that were woken and have not used up a slice since.
    woken: [VecDeque<Tid>; PRIORITIES],
    /// Per level, how many ticks woken threads may still run while others wait: 0..=CREDIT. Not one
    /// for the CPU: a busy level would earn it, and the woken threads below would spend it.
    credit: [u32; PRIORITIES],
    current: Option<Tid>,
    idle: Option<Tid>,
}

#[cfg_attr(test, derive(Debug, Clone, PartialEq))]
struct Entry<C> {
    tid: Tid,
    thread: Thread,
    context: Option<C>,
}

/// `C` is what the kernel switches to: kept beside its thread, so that one search finds both.
#[cfg_attr(test, derive(Debug, Clone, PartialEq))]
pub struct Scheduler<C = ()> {
    /// Sorted by ID. IDs only grow, so a new thread goes to the end, or near it if its ID was
    /// claimed before.
    threads: Vec<Entry<C>>,
    /// The ID of the next thread.
    next: Tid,
    cpus: Vec<Cpu>,
    slice: u32,
}

/// The queued thread that is next on a CPU.
#[derive(Clone, Copy)]
struct Queued {
    level: usize,
    /// It is in the `woken` queue of the level.
    woken: bool,
    tid: Tid,
}

/// The counter value the CPU's timer must fire at next, or `None` for no timer at all.
///
/// While a thread runs, the scheduling tick is due at `tick_deadline` and a sleeper may be due
/// earlier, so the timer is armed for whichever comes first. While the CPU is `idle` there is
/// nothing to charge, so the tick is skipped and only a sleeper's deadline can need the timer
/// (`None` when there is none: any other interrupt wakes the CPU).
pub fn timer_target(idle: bool, tick_deadline: u64, next_wake: Option<u64>) -> Option<u64> {
    match (idle, next_wake) {
        (true, wake) => wake,
        (false, Some(wake)) => Some(wake.min(tick_deadline)),
        (false, None) => Some(tick_deadline),
    }
}

/// What the caller must do after `schedule`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    pub prev: Option<Tid>,
    pub next: Tid,
    /// `next` is the CPU's idle thread.
    pub idle: bool,
}

impl<C> Scheduler<C> {
    pub fn new(cpus: usize, slice_ticks: u32) -> Self {
        Self {
            threads: Vec::new(),
            next: 0,
            cpus: (0..cpus)
                .map(|_| Cpu {
                    queues: core::array::from_fn(|_| VecDeque::new()),
                    woken: core::array::from_fn(|_| VecDeque::new()),
                    credit: [CREDIT; PRIORITIES],
                    current: None,
                    idle: None,
                })
                .collect(),
            slice: slice_ticks.max(1),
        }
    }

    pub fn thread(&self, tid: Tid) -> Option<&Thread> {
        self.threads.get(self.index(tid)?).map(|e| &e.thread)
    }

    fn index(&self, tid: Tid) -> Option<usize> {
        self.threads.binary_search_by_key(&tid, |e| e.tid).ok()
    }

    pub fn threads(&self) -> impl Iterator<Item = (Tid, &Thread)> {
        self.threads.iter().map(|e| (e.tid, &e.thread))
    }

    /// The bytes of heap that the list of threads and the queues have room in. It only grows, up to
    /// what the most threads at once needed: tests that look for lost memory count it as kept.
    pub fn kept_bytes(&self) -> usize {
        let queues = self
            .cpus
            .iter()
            .flat_map(|c| c.queues.iter().chain(&c.woken));
        self.threads.capacity() * size_of::<Entry<C>>()
            + queues
                .map(|q| q.capacity() * size_of::<Tid>())
                .sum::<usize>()
    }

    /// The ID the next [`Self::add`] will return (IDs are never reused).
    pub fn next_tid(&self) -> Tid {
        self.next
    }

    /// Threads held, exited ones not yet reaped included.
    pub fn count(&self) -> usize {
        self.threads.len()
    }

    /// An ID for a thread to be added later with [`Self::add_claimed`], or never.
    pub fn claim_tid(&mut self) -> Tid {
        let tid = self.next;
        self.next += 1;
        tid
    }

    pub fn current(&self, cpu: usize) -> Option<Tid> {
        self.cpus.get(cpu)?.current
    }

    fn cpu(&mut self, cpu: usize) -> Result<&mut Cpu, Error> {
        self.cpus.get_mut(cpu).ok_or(Error::BadCpu)
    }

    fn get(&mut self, tid: Tid) -> Result<&mut Thread, Error> {
        let at = self.index(tid).ok_or(Error::BadTid)?;
        let entry = self.threads.get_mut(at).ok_or(Error::BadTid)?;
        Ok(&mut entry.thread)
    }

    /// Gives a thread its context, which [`Self::reap`] returns.
    pub fn attach(&mut self, tid: Tid, context: C) -> Result<(), Error> {
        let at = self.index(tid).ok_or(Error::BadTid)?;
        let entry = self.threads.get_mut(at).ok_or(Error::BadTid)?;
        entry.context = Some(context);
        Ok(())
    }

    pub fn context(&self, tid: Tid) -> Option<&C> {
        self.threads.get(self.index(tid)?)?.context.as_ref()
    }

    /// Makes room for one more thread on `cpu` at `priority`, so that the following
    /// [`Self::add`] allocates nothing, and neither does any later wake-up or switch: both queues
    /// of the level can hold every thread that could be in them.
    pub fn reserve(&mut self, cpu: usize, priority: u8) -> Result<(), Error> {
        self.threads.try_reserve(1).map_err(|_| Error::NoMemory)?;
        let peers = self
            .threads()
            .filter(|(_, t)| t.cpu == cpu && t.priority == priority)
            .count();
        let level = usize::from(priority);
        let c = self.cpu(cpu)?;
        for queues in [&mut c.queues, &mut c.woken] {
            let queue = queues.get_mut(level).ok_or(Error::BadPriority)?;
            queue
                .try_reserve((peers + 1).saturating_sub(queue.len()))
                .map_err(|_| Error::NoMemory)?;
        }
        Ok(())
    }

    /// Adds a thread. `running` marks the context already executing on `cpu` (a boot or
    /// secondary-CPU context adopted as a thread); otherwise it is queued as runnable.
    /// An `idle` thread is never queued; it runs when the queues are empty.
    pub fn add(
        &mut self,
        cpu: usize,
        priority: u8,
        idle: bool,
        running: bool,
    ) -> Result<Tid, Error> {
        let tid = self.next;
        self.place(tid, cpu, priority, idle, running)?;
        self.next += 1;
        Ok(tid)
    }

    /// [`Self::add`] of a runnable thread with an ID from [`Self::claim_tid`].
    pub fn add_claimed(
        &mut self,
        tid: Tid,
        cpu: usize,
        priority: u8,
        idle: bool,
    ) -> Result<(), Error> {
        if tid >= self.next || self.index(tid).is_some() {
            return Err(Error::BadTid);
        }
        self.place(tid, cpu, priority, idle, false)
    }

    fn place(
        &mut self,
        tid: Tid,
        cpu: usize,
        priority: u8,
        idle: bool,
        running: bool,
    ) -> Result<(), Error> {
        if usize::from(priority) >= PRIORITIES {
            return Err(Error::BadPriority);
        }
        let slice = self.slice;
        let c = self.cpu(cpu)?;
        if running && c.current.is_some() {
            return Err(Error::NotCurrent);
        }
        if idle {
            c.idle = Some(tid);
        }
        if running {
            c.current = Some(tid);
        } else if !idle {
            c.queues[usize::from(priority)].push_back(tid);
        }
        let thread = Thread {
            cpu,
            priority,
            idle,
            state: if running {
                State::Running
            } else {
                State::Runnable
            },
            wake_pending: false,
            slice_left: slice,
            boosted: false,
            runtime: 0,
            switches: u64::from(running),
        };
        let at = self.threads.partition_point(|e| e.tid < tid);
        let entry = Entry {
            tid,
            thread,
            context: None,
        };
        self.threads.insert(at, entry);
        Ok(())
    }

    /// Of the highest level with a queued thread: the first woken one, or without credit the first
    /// of the others, if there is one.
    fn best_queued(&self, cpu: usize) -> Option<Queued> {
        let c = self.cpus.get(cpu)?;
        let mut levels = c.queues.iter().zip(&c.woken).zip(&c.credit).enumerate();
        levels.find_map(|(level, ((normal, woken), &credit))| {
            let first = |queue: &VecDeque<Tid>, woken| {
                queue.front().map(|&tid| Queued { level, woken, tid })
            };
            if credit > 0 {
                first(woken, true).or_else(|| first(normal, false))
            } else {
                first(normal, false).or_else(|| first(woken, true))
            }
        })
    }

    /// Makes runnable the sleepers on `cpu` whose deadline is `<= now`. `now` and the deadlines
    /// share one unit chosen by the caller (the kernel uses counter ticks).
    fn wake_sleepers(&mut self, cpu: usize, now: u64) {
        // By index and without a list: this runs in the timer interrupt.
        for at in 0..self.threads.len() {
            let Some(Entry { tid, thread: t, .. }) = self.threads.get(at) else {
                return;
            };
            let due = matches!(t.state, State::Sleeping { until } if until <= now);
            if t.cpu == cpu && due {
                let _ = self.make_runnable(*tid);
            }
        }
    }

    /// A timer event that is not a scheduling tick (a sleeper's deadline): wakes the sleepers
    /// on `cpu` that are due at `now` and returns whether a queued thread should displace the
    /// current one. Does not charge the running thread's time slice.
    pub fn wake_due(&mut self, cpu: usize, now: u64) -> bool {
        self.wake_sleepers(cpu, now);
        self.preempts_from_interrupt(cpu)
    }

    /// The earliest deadline among the sleepers on `cpu`: when the timer must fire next for
    /// them, if that is before the next tick.
    pub fn next_wake(&self, cpu: usize) -> Option<u64> {
        self.threads()
            .filter(|(_, t)| t.cpu == cpu)
            .filter_map(|(_, t)| match t.state {
                State::Sleeping { until } => Some(until),
                _ => None,
            })
            .min()
    }

    /// Timer tick on `cpu` at time `now`: charges the running thread, wakes sleepers whose time
    /// has come, and returns whether the CPU should reschedule.
    pub fn tick(&mut self, cpu: usize, now: u64) -> bool {
        self.wake_sleepers(cpu, now);
        let Some(cur) = self.current(cpu) else {
            return self.best_queued(cpu).is_some();
        };
        let Ok(t) = self.get(cur) else { return false };
        t.runtime += 1;
        let (prio, idle, boosted) = (usize::from(t.priority), t.idle, t.boosted);
        t.slice_left = t.slice_left.saturating_sub(1);
        let expired = t.slice_left == 0;
        if expired {
            // From now on a busy thread like any other, also if nothing else is ready.
            t.boosted = false;
        }
        let Ok(c) = self.cpu(cpu) else { return false };
        let busy_wait = c.queues.get(prio).is_some_and(|q| !q.is_empty());
        let Some(credit) = c.credit.get_mut(prio) else {
            return false;
        };
        if boosted {
            if busy_wait {
                *credit = credit.saturating_sub(1);
            }
        } else if !idle {
            *credit = (*credit + 1).min(CREDIT);
        }
        let spent = *credit == 0;
        match self.best_queued(cpu) {
            None => false,
            Some(_) if idle => true,
            Some(q) if q.level == prio => {
                // A boosted thread makes way for a busy one when the credit is gone, any other
                // thread for a woken one, now that there is credit.
                expired || if boosted { spent && !q.woken } else { q.woken }
            }
            Some(q) => q.level < prio,
        }
    }

    /// Whether a queued thread should displace the current one right away, asked in an interrupt
    /// after a wake-up: one of a higher priority, or a woken one of the same priority if there is
    /// credit and the current one was not itself woken.
    pub fn preempts_from_interrupt(&self, cpu: usize) -> bool {
        self.preempts(cpu, true)
    }

    /// [`Self::preempts_from_interrupt`] for a wake-up done by the current thread itself: only one
    /// of a higher priority displaces it. Otherwise a writer would be switched away at every small
    /// write to a pipe. A woken peer is next when the current thread blocks or yields, or at the
    /// next tick.
    pub fn preempts_waker(&self, cpu: usize) -> bool {
        self.preempts(cpu, false)
    }

    fn preempts(&self, cpu: usize, by_peer: bool) -> bool {
        let Some(best) = self.best_queued(cpu) else {
            return false;
        };
        let Some(cur) = self.current(cpu).and_then(|c| self.thread(c)) else {
            return true;
        };
        let prio = usize::from(cur.priority);
        let credit = self.cpus.get(cpu).and_then(|c| c.credit.get(prio));
        let credit = credit.is_some_and(|&credit| credit > 0);
        cur.idle
            || cur.state != State::Running
            || best.level < prio
            || (by_peer && best.level == prio && best.woken && credit && !cur.boosted)
    }

    /// Picks the next thread for `cpu`. A current thread that is still `Running` goes to the
    /// back of its level's normal queue with a new slice; if it was displaced before its slice was
    /// used up, to the front of the queue it came from with the rest of it. Returns `None` if the
    /// current thread should simply continue.
    pub fn schedule(&mut self, cpu: usize) -> Option<Switch> {
        self.schedule_context(cpu).map(|(switch, _)| switch)
    }

    /// [`Self::schedule`], with the context of the next thread.
    pub fn schedule_context(&mut self, cpu: usize) -> Option<(Switch, Option<&C>)> {
        let slice = self.slice;
        let best = self.best_queued(cpu);
        // Every switch comes through here: each of the two threads is looked up once. No position
        // changes meanwhile.
        let prev = self.current(cpu);
        let prev_at = prev.and_then(|p| self.index(p));
        let running = prev_at
            .and_then(|at| self.threads.get(at))
            .map(|e| &e.thread)
            .filter(|t| t.state == State::Running);
        let next = match (best, running) {
            // Keep running a current thread of strictly higher priority.
            (Some(q), Some(cur)) if !cur.idle && usize::from(cur.priority) < q.level => {
                return None;
            }
            (Some(q), _) => q.tid,
            (None, Some(_)) => return None,
            (None, None) => self.cpus.get(cpu)?.idle?,
        };
        let prev_running = running.is_some();
        let next_at = if prev == Some(next) {
            prev_at?
        } else {
            self.index(next)?
        };
        let c = self.cpus.get_mut(cpu)?;
        let from_woken = best.is_some_and(|q| q.woken);
        if let Some(q) = best {
            let queues = if q.woken { &mut c.woken } else { &mut c.queues };
            queues[q.level].pop_front();
        }
        if prev == Some(next) {
            // The current thread was woken between blocking and switching away (it sat in
            // its own queue): it simply keeps running. Without this it would stay marked
            // Runnable while current and be dropped from every queue at its next switch.
            let t = &mut self.threads.get_mut(next_at)?.thread;
            t.state = State::Running;
            t.boosted = from_woken;
            return None;
        }
        if prev_running && let Some(e) = prev_at.and_then(|at| self.threads.get_mut(at)) {
            let t = &mut e.thread;
            t.state = State::Runnable;
            let level = usize::from(t.priority);
            // By a higher priority; or, within the level, a busy thread by a woken one, or a woken
            // one that has used up the credit by a busy one. A thread that yields in such a moment
            // counts as displaced too: the other runs, and the rest of the slice is all it keeps.
            let displaced = best.is_some_and(|q| {
                q.level < level
                    || if t.boosted {
                        !q.woken && c.credit[level] == 0
                    } else {
                        q.woken
                    }
            });
            if t.idle {
                // Never queued.
            } else if displaced && t.slice_left > 0 {
                let queues = if t.boosted {
                    &mut c.woken
                } else {
                    &mut c.queues
                };
                queues[level].push_front(e.tid);
            } else {
                t.slice_left = slice;
                t.boosted = false;
                c.queues[level].push_back(e.tid);
            }
        }
        c.current = Some(next);
        let entry = self.threads.get_mut(next_at)?;
        let t = &mut entry.thread;
        t.state = State::Running;
        t.boosted = from_woken;
        t.switches += 1;
        let switch = Switch {
            prev,
            next,
            idle: t.idle,
        };
        Some((switch, entry.context.as_ref()))
    }

    /// Blocks the current thread of `cpu`, unless a wake-up is already pending (then it
    /// consumes it and returns `false`: do not switch away).
    pub fn block_current(&mut self, cpu: usize) -> Result<bool, Error> {
        let cur = self.current(cpu).ok_or(Error::NotCurrent)?;
        let t = self.get(cur)?;
        if t.idle {
            return Err(Error::NotCurrent);
        }
        if t.wake_pending {
            t.wake_pending = false;
            return Ok(false);
        }
        t.state = State::Blocked;
        Ok(true)
    }

    /// [`Self::block_current`] with a deadline: the thread wakes on [`Self::wake`] or at tick
    /// `until`, whichever comes first. A pending wake-up is consumed (returns `false`).
    pub fn block_current_until(&mut self, cpu: usize, until: u64) -> Result<bool, Error> {
        if !self.block_current(cpu)? {
            return Ok(false);
        }
        self.sleep_current(cpu, until)?;
        Ok(true)
    }

    /// Puts the current thread of `cpu` to sleep until tick `until`.
    pub fn sleep_current(&mut self, cpu: usize, until: u64) -> Result<(), Error> {
        let cur = self.current(cpu).ok_or(Error::NotCurrent)?;
        let t = self.get(cur)?;
        if t.idle {
            return Err(Error::NotCurrent);
        }
        t.state = State::Sleeping { until };
        Ok(())
    }

    /// After a wake-up: ahead of the threads of its level that are only busy, with a full slice.
    fn make_runnable(&mut self, tid: Tid) -> Result<usize, Error> {
        let slice = self.slice;
        let t = self.get(tid)?;
        t.state = State::Runnable;
        t.slice_left = slice;
        let (cpu, prio) = (t.cpu, usize::from(t.priority));
        self.cpu(cpu)?.woken[prio].push_back(tid);
        Ok(cpu)
    }

    /// Wakes `tid`. Returns the CPU whose run queue gained a thread (the caller should poke
    /// it), or `None` if the thread was not blocked (the wake-up is then remembered).
    pub fn wake(&mut self, tid: Tid) -> Result<Option<usize>, Error> {
        let t = self.get(tid)?;
        match t.state {
            State::Blocked | State::Sleeping { .. } => self.make_runnable(tid).map(Some),
            State::Exited => Ok(None),
            State::Runnable | State::Running => {
                t.wake_pending = true;
                Ok(None)
            }
        }
    }

    /// Marks the current thread of `cpu` exited; the caller must switch away and never
    /// return. The entry is removed by [`Self::reap`].
    pub fn exit_current(&mut self, cpu: usize) -> Result<Tid, Error> {
        let cur = self.current(cpu).ok_or(Error::NotCurrent)?;
        let t = self.get(cur)?;
        if t.idle {
            return Err(Error::NotCurrent);
        }
        t.state = State::Exited;
        Ok(cur)
    }

    /// Removes an exited thread that is no longer current anywhere, and returns its context, if
    /// it was given one, for the caller to drop outside the lock. `None` if it must stay.
    pub fn reap(&mut self, tid: Tid) -> Option<Option<C>> {
        let exited = self.thread(tid).is_some_and(|t| t.state == State::Exited);
        let current = self.cpus.iter().any(|c| c.current == Some(tid));
        match self.index(tid) {
            Some(at) if exited && !current => Some(self.threads.remove(at).context),
            _ => None,
        }
    }
}

#[cfg(test)]
mod model_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// One CPU with an adopted running boot thread (tid 0) and an idle thread (tid 1).
    fn one_cpu(slice: u32) -> Scheduler {
        let mut s = Scheduler::new(1, slice);
        assert_eq!(s.add(0, 1, false, true), Ok(0));
        assert_eq!(s.add(0, PRIORITIES as u8 - 1, true, false), Ok(1));
        s
    }

    #[test]
    fn round_robin_within_a_priority() {
        let mut s = one_cpu(1);
        let a = s.add(0, 1, false, false).unwrap();
        let b = s.add(0, 1, false, false).unwrap();
        let mut order = Vec::new();
        for _ in 0..6 {
            let sw = s.schedule(0).unwrap();
            order.push(sw.next);
        }
        assert_eq!(order, [a, b, 0, a, b, 0]);
    }

    #[test]
    fn slice_expiry_and_priority_drive_tick_decisions() {
        let mut s = one_cpu(2);
        assert!(!s.tick(0, 1), "alone: keep running");
        let low = s.add(0, 2, false, false).unwrap();
        assert!(
            !s.tick(0, 2),
            "lower priority waits even after the slice ends"
        );
        let peer = s.add(0, 1, false, false).unwrap();
        assert!(
            s.tick(0, 3),
            "slice already used up and a same-priority peer is now queued"
        );
        assert_eq!(
            s.schedule(0),
            Some(Switch {
                prev: Some(0),
                next: peer,
                idle: false
            })
        );
        assert!(!s.tick(0, 4), "peer's fresh slice of 2 not yet used up");
        assert!(s.tick(0, 5), "peer's slice expired, boot thread queued");
        assert_eq!(
            s.schedule(0),
            Some(Switch {
                prev: Some(peer),
                next: 0,
                idle: false
            })
        );
        let high = s.add(0, 0, false, false).unwrap();
        assert!(s.tick(0, 6), "higher priority preempts immediately");
        assert_eq!(s.schedule(0).unwrap().next, high);
        let _ = low;
    }

    #[test]
    fn idle_runs_only_when_nothing_else_can() {
        let mut s = one_cpu(1);
        assert_eq!(s.block_current(0), Ok(true));
        assert_eq!(
            s.schedule(0),
            Some(Switch {
                prev: Some(0),
                next: 1,
                idle: true
            })
        );
        assert_eq!(s.wake(0), Ok(Some(0)));
        assert!(
            s.preempts_from_interrupt(0),
            "idle yields to a woken thread"
        );
        assert_eq!(
            s.schedule(0),
            Some(Switch {
                prev: Some(1),
                next: 0,
                idle: false
            })
        );
        assert_eq!(s.schedule(0), None, "no one else runnable: keep running");
    }

    #[test]
    fn wake_before_block_is_not_lost() {
        let mut s = one_cpu(1);
        assert_eq!(s.wake(0), Ok(None), "target still running: remembered");
        assert_eq!(
            s.block_current(0),
            Ok(false),
            "block consumes the pending wake"
        );
        assert_eq!(s.thread(0).unwrap().state, State::Running);
        assert_eq!(
            s.block_current(0),
            Ok(true),
            "no wake pending: really blocks"
        );
    }

    #[test]
    fn wake_between_block_and_switch_keeps_the_thread_scheduled() {
        // CPU 0 runs the boot thread (0) and a peer (2); thread 0 blocks, and before its
        // CPU reschedules, another CPU wakes it.
        let mut s = one_cpu(1);
        let peer = s.add(0, 1, false, false).unwrap();
        assert_eq!(s.schedule(0).unwrap().next, peer);
        assert_eq!(s.schedule(0).unwrap().next, 0);
        assert_eq!(s.block_current(0), Ok(true));
        assert_eq!(s.wake(0), Ok(Some(0)), "blocked: queued again");
        // Without credit the peer goes first, so thread 0 switches away while queued...
        s.cpus[0].credit[1] = 0;
        assert_eq!(
            s.schedule(0),
            Some(Switch {
                prev: Some(0),
                next: peer,
                idle: false
            })
        );
        // ...and runs again on the next rotation instead of being lost.
        assert_eq!(
            s.schedule(0),
            Some(Switch {
                prev: Some(peer),
                next: 0,
                idle: false
            })
        );
        assert_eq!(s.thread(0).unwrap().state, State::Running);

        // Same race with credit: the woken thread is next and just keeps running.
        s.cpus[0].credit[1] = 1;
        assert_eq!(s.block_current(0), Ok(true));
        assert_eq!(s.wake(0), Ok(Some(0)));
        assert_eq!(s.cpus[0].queues[1], [peer]);
        assert_eq!(s.schedule(0), None);
        assert!(s.cpus[0].woken[1].is_empty() && s.thread(0).unwrap().boosted);
        assert_eq!(
            s.thread(0).unwrap().state,
            State::Running,
            "must not stay Runnable"
        );
        assert_eq!(s.block_current(0), Ok(true), "and can block again normally");
    }

    #[test]
    fn sleepers_wake_on_their_tick() {
        let mut s = one_cpu(1);
        s.sleep_current(0, 10).unwrap();
        assert_eq!(s.schedule(0).unwrap().next, 1);
        assert!(!s.tick(0, 9));
        assert!(s.tick(0, 10), "sleeper became runnable; idle must yield");
        assert_eq!(s.schedule(0).unwrap().next, 0);
    }

    #[test]
    fn timed_block_ends_on_wake_or_deadline() {
        let mut s = one_cpu(1);
        s.wake(0).unwrap(); // a wake-up that arrives before the block is not lost
        assert_eq!(s.block_current_until(0, 10), Ok(false));
        assert_eq!(s.block_current_until(0, 10), Ok(true));
        assert_eq!(s.schedule(0).unwrap().next, 1);
        assert_eq!(s.wake(0), Ok(Some(0)), "woken before the deadline");
        assert_eq!(s.schedule(0).unwrap().next, 0);
        assert_eq!(s.block_current_until(0, 20), Ok(true));
        assert_eq!(s.schedule(0).unwrap().next, 1);
        assert!(s.tick(0, 20), "deadline reached without a wake-up");
        assert_eq!(s.schedule(0).unwrap().next, 0);
    }

    #[test]
    fn claimed_ids_are_added_in_any_order() {
        let mut s = one_cpu(1);
        let (a, b) = (s.claim_tid(), s.claim_tid());
        let c = s.add(0, 1, false, false).unwrap();
        assert_eq!((a, b, c), (2, 3, 4));
        assert_eq!(s.add_claimed(5, 0, 1, false), Err(Error::BadTid));
        assert_eq!(s.add_claimed(b, 0, 1, false), Ok(()));
        assert_eq!(s.add_claimed(b, 0, 1, false), Err(Error::BadTid));
        assert_eq!(s.add_claimed(a, 0, 1, false), Ok(()));
        assert!(s.threads().map(|(tid, _)| tid).eq(0..5));
        assert_eq!(s.count(), 5);
        assert_eq!(s.schedule(0).unwrap().next, c);
        assert_eq!(s.wake(a), Ok(None));
    }

    #[test]
    fn a_context_stays_with_its_thread_and_leaves_with_it() {
        let mut s: Scheduler<&str> = Scheduler::new(1, 1);
        assert_eq!(s.add(0, 1, false, true), Ok(0));
        let late = s.claim_tid();
        let a = s.add(0, 1, false, false).unwrap();
        assert_eq!(s.attach(late, "late"), Err(Error::BadTid), "not added yet");
        s.attach(a, "a").unwrap();
        // Goes in before `a`, which moves.
        s.add_claimed(late, 0, 1, false).unwrap();
        assert_eq!((s.context(a), s.context(late)), (Some(&"a"), None));
        s.attach(late, "late").unwrap();
        let (switch, context) = s.schedule_context(0).unwrap();
        assert_eq!((switch.next, context), (a, Some(&"a")));
        s.exit_current(0).unwrap();
        assert_eq!(s.reap(a), None, "still current");
        assert_eq!(s.context(a), Some(&"a"));
        s.schedule(0).unwrap();
        assert_eq!(s.reap(a), Some(Some("a")));
        assert_eq!((s.context(a), s.context(late)), (None, Some(&"late")));
    }

    #[test]
    fn exit_and_reap() {
        let mut s = one_cpu(1);
        let t = s.add(0, 1, false, false).unwrap();
        assert_eq!(s.schedule(0).unwrap().next, t);
        assert_eq!(s.exit_current(0), Ok(t));
        assert!(s.reap(t).is_none(), "still current");
        assert_eq!(
            s.schedule(0),
            Some(Switch {
                prev: Some(t),
                next: 0,
                idle: false
            })
        );
        assert!(s.reap(t).is_some());
        assert!(s.thread(t).is_none());
        assert_eq!(s.wake(t), Err(Error::BadTid));
    }

    #[test]
    fn a_reaped_thread_leaves_nothing_behind() {
        let mut s = one_cpu(1);
        let stays = s.add(0, 1, false, false).unwrap();
        for i in 0..10_000 {
            s.reserve(0, 0).unwrap();
            let t = s.add(0, 0, false, false).unwrap();
            assert_eq!(t, stays + 1 + i, "IDs are never reused");
            assert_eq!(s.schedule(0).map(|sw| sw.next), Some(t));
            s.exit_current(0).unwrap();
            assert!(s.reap(t).is_none(), "still current");
            assert!(s.schedule(0).is_some());
            assert!(s.reap(t).is_some());
            assert_eq!(s.wake(t), Err(Error::BadTid));
        }
        assert_eq!(s.threads().count(), 3);
        assert!(s.threads.capacity() <= 8, "{}", s.threads.capacity());
        assert!(s.thread(stays).is_some());
    }

    #[test]
    fn waking_every_thread_needs_no_memory_after_reserve() {
        let mut s = one_cpu(1);
        let mut tids = Vec::new();
        for _ in 0..100 {
            s.reserve(0, 0).unwrap();
            let t = s.add(0, 0, false, false).unwrap();
            // Asleep, so the queue is empty again when the next one reserves.
            assert_eq!(s.schedule(0).map(|sw| sw.next), Some(t));
            assert_eq!(s.block_current(0), Ok(true));
            s.schedule(0).unwrap();
            tids.push(t);
        }
        let room = |s: &Scheduler| {
            let c = &s.cpus[0];
            (c.queues[0].capacity(), c.woken[0].capacity())
        };
        let before = room(&s);
        assert!(before.0 >= tids.len() && before.1 >= tids.len());
        for &t in &tids {
            s.wake(t).unwrap();
        }
        assert_eq!(s.cpus[0].woken[0].len(), tids.len());
        assert_eq!(room(&s), before);
        // Displaced to the front of both queues, and each in turn through the back of the other.
        for now in 1..=1000 {
            if s.tick(0, now) {
                s.schedule(0);
            }
            if now % 7 == 0 {
                let cur = s.current(0).unwrap();
                s.block_current(0).unwrap();
                s.schedule(0);
                s.wake(cur).unwrap();
            }
            assert_eq!(room(&s), before);
        }
        assert!(
            s.cpus[0].woken[0].len() < tids.len() / 2,
            "most are busy now"
        );
    }

    #[test]
    fn next_tid_predicts_add_and_ids_are_not_reused() {
        let mut s = one_cpu(1);
        let predicted = s.next_tid();
        let t = s.add(0, 1, false, false).unwrap();
        assert_eq!(t, predicted);
        s.schedule(0);
        s.exit_current(0).unwrap();
        s.schedule(0);
        assert!(s.reap(t).is_some());
        assert_eq!(s.next_tid(), t + 1);
    }

    #[test]
    fn idle_cannot_block_or_exit() {
        let mut s = one_cpu(1);
        s.block_current(0).unwrap();
        s.schedule(0).unwrap();
        assert_eq!(s.block_current(0), Err(Error::NotCurrent));
        assert_eq!(s.exit_current(0), Err(Error::NotCurrent));
    }

    #[test]
    fn fairness_simulation() {
        // 4 CPU-bound threads plus the boot thread sharing one CPU for 1000 ticks.
        let mut s = one_cpu(1);
        let workers: Vec<Tid> = (0..4).map(|_| s.add(0, 1, false, false).unwrap()).collect();
        for now in 1..=1000 {
            if s.tick(0, now) {
                s.schedule(0);
            }
        }
        let shares: Vec<u64> = workers
            .iter()
            .map(|&w| s.thread(w).unwrap().runtime)
            .collect();
        let (min, max) = (shares.iter().min().unwrap(), shares.iter().max().unwrap());
        assert!(max - min <= 1, "{shares:?}");
        assert_eq!(
            s.thread(0).unwrap().runtime + shares.iter().sum::<u64>(),
            1000
        );
    }

    /// Blocks the current thread and wakes it after the switch; the thread that runs then.
    fn doze(s: &mut Scheduler) -> Tid {
        let cur = s.current(0).unwrap();
        assert_eq!(s.block_current(0), Ok(true));
        let next = s.schedule(0).unwrap().next;
        assert_eq!(s.wake(cur), Ok(Some(0)));
        next
    }

    #[test]
    fn a_woken_thread_goes_first_and_the_displaced_one_keeps_its_turn() {
        let mut s = one_cpu(3);
        let a = s.add(0, 1, false, false).unwrap();
        let b = s.add(0, 1, false, false).unwrap();
        // The boot thread is woken while `a` runs, in the first tick of its slice.
        assert_eq!(doze(&mut s), a);
        assert!(s.preempts_from_interrupt(0), "displaces a busy peer");
        assert!(!s.preempts_waker(0), "but not the thread that woke it");
        assert!(s.tick(0, 1), "which it displaces at the next tick");
        assert_eq!(s.schedule(0).unwrap().next, 0);
        assert!(s.thread(0).unwrap().boosted);
        assert_eq!(s.cpus[0].queues[1], [a, b], "in front, not at the back");
        assert_eq!(s.thread(a).unwrap().slice_left, 2);
        assert_eq!(doze(&mut s), a, "goes on");
        assert_eq!(s.thread(a).unwrap().slice_left, 2, "with what it had left");
        assert!(!s.thread(a).unwrap().boosted);
        // At the end of its slice it goes to the back like any other.
        s.schedule(0).unwrap();
        assert_eq!(doze(&mut s), a);
        s.get(a).unwrap().slice_left = 1;
        assert!(s.tick(0, 2));
        assert_eq!(s.schedule(0).unwrap().next, 0);
        assert_eq!(s.cpus[0].queues[1], [b, a]);
        assert_eq!(s.thread(a).unwrap().slice_left, 3);
    }

    #[test]
    fn woken_threads_run_in_the_order_they_were_woken() {
        let mut s = one_cpu(2);
        let [a, b, busy] = core::array::from_fn(|_| s.add(0, 1, false, false).unwrap());
        assert_eq!(doze(&mut s), a);
        assert_eq!(doze(&mut s), 0, "woken: before the others");
        // `a` was woken while the boot thread runs, which was woken itself.
        assert!(!s.preempts_from_interrupt(0));
        assert_eq!(doze(&mut s), a);
        assert_eq!(s.cpus[0].woken[1], [0]);
        assert_eq!(s.cpus[0].queues[1], [b, busy]);
        // One that yields was woken no longer, and goes behind the busy ones.
        assert_eq!(s.schedule(0).unwrap().next, 0);
        assert_eq!(s.cpus[0].queues[1], [b, busy, a]);
        assert!(!s.thread(a).unwrap().boosted);
        assert_eq!(s.schedule(0).unwrap().next, b);
    }

    #[test]
    fn a_boosted_thread_makes_way_when_the_credit_is_gone_and_comes_back_after_a_tick() {
        let mut s = one_cpu(5);
        let a = s.add(0, 1, false, false).unwrap();
        let b = s.add(0, 1, false, false).unwrap();
        assert_eq!(doze(&mut s), a);
        s.schedule(0).unwrap();
        assert_eq!((s.current(0), s.cpus[0].credit[1]), (Some(0), CREDIT));
        assert!(!s.tick(0, 1), "one tick of two");
        assert!(s.tick(0, 2), "the credit is gone");
        assert_eq!(s.schedule(0).unwrap().next, a);
        assert_eq!(s.cpus[0].woken[1], [0], "still ahead of the busy ones");
        assert_eq!(s.thread(0).unwrap().slice_left, 3);
        assert!(!s.preempts_from_interrupt(0), "not before the next tick");
        assert!(s.tick(0, 3), "which gives credit again");
        assert_eq!(s.schedule(0).unwrap().next, 0);
        assert_eq!(s.cpus[0].queues[1], [a, b]);
        // Its slice is used up in the end: a busy thread like the others.
        let mut now = 3;
        while s.cpus[0].queues[1].back() != Some(&0) {
            now += 1;
            assert!(now < 12, "still boosted");
            if s.tick(0, now) {
                s.schedule(0);
            }
        }
        assert_eq!(s.thread(0).unwrap().slice_left, 5);
        assert!(s.cpus[0].woken[1].is_empty());
    }

    #[test]
    fn a_boosted_thread_alone_is_not_charged_and_is_busy_after_its_slice() {
        let mut s = one_cpu(2);
        assert_eq!(s.block_current(0), Ok(true));
        s.schedule(0).unwrap();
        s.wake(0).unwrap();
        s.schedule(0).unwrap();
        assert!(!s.tick(0, 1));
        assert!(s.thread(0).unwrap().boosted);
        assert!(!s.tick(0, 2));
        assert!(!s.thread(0).unwrap().boosted, "used up its slice");
        assert_eq!(s.cpus[0].credit[1], CREDIT);
        // So one that is woken now displaces it.
        s.sleep_current(0, 3).unwrap();
        s.schedule(0).unwrap();
        let a = s.add(0, 1, false, false).unwrap();
        s.schedule(0).unwrap();
        assert_eq!(s.current(0), Some(a));
        assert!(s.wake_due(0, 3));
    }

    #[test]
    fn a_higher_priority_displaces_at_once_and_the_displaced_one_keeps_its_place() {
        let mut s = one_cpu(3);
        let a = s.add(0, 1, false, false).unwrap();
        let high = s.add(0, 0, false, false).unwrap();
        assert_eq!(s.schedule(0).unwrap().next, high);
        assert_eq!(s.cpus[0].queues[1], [0, a], "in front");
        assert_eq!(s.block_current(0), Ok(true));
        assert_eq!(s.schedule(0).unwrap().next, 0);
        s.wake(high).unwrap();
        assert!(s.preempts_waker(0) && s.preempts_from_interrupt(0));
        // Also a boosted one, which stays ahead of the busy ones; and without credit.
        s.schedule(0).unwrap();
        s.block_current(0).unwrap();
        assert_eq!(s.schedule(0).unwrap().next, 0);
        assert_eq!(doze(&mut s), a);
        assert_eq!(s.schedule(0).unwrap().next, 0);
        s.cpus[0].credit[1] = 0;
        s.wake(high).unwrap();
        assert!(s.preempts_waker(0) && s.preempts_from_interrupt(0));
        assert_eq!(s.schedule(0).unwrap().next, high);
        assert_eq!(s.cpus[0].woken[1], [0]);
        // A woken thread of a lower priority displaces nobody.
        let low = s.add(0, 2, false, false).unwrap();
        s.cpus[0].credit[1] = CREDIT;
        s.block_current(0).unwrap();
        s.cpus[0].woken[1].clear();
        s.cpus[0].queues[1].clear();
        assert_eq!(s.schedule(0).unwrap().next, low);
        s.block_current(0).unwrap();
        s.schedule(0).unwrap();
        s.wake(high).unwrap();
        s.schedule(0).unwrap();
        s.wake(low).unwrap();
        assert!(!s.preempts_from_interrupt(0) && !s.tick(0, 1));
    }

    #[test]
    fn a_busy_thread_of_a_higher_priority_earns_no_credit_for_the_levels_below() {
        let mut s = one_cpu(9);
        s.add(0, 0, false, false).unwrap();
        s.schedule(0).unwrap();
        s.cpus[0].credit[1] = 0;
        for now in 1..5 {
            s.tick(0, now);
        }
        assert_eq!(s.cpus[0].credit[1], 0);
    }

    #[test]
    fn two_threads_that_wake_each_other_leave_the_busy_ones_half_of_the_ticks() {
        for slice in 1..=3 {
            // The pair is the boot thread and the first of the others.
            let mut s = one_cpu(slice);
            let other = s.add(0, 1, false, false).unwrap();
            s.block_current(0).unwrap();
            s.schedule(0).unwrap();
            let busy: Vec<Tid> = (0..4).map(|_| s.add(0, 1, false, false).unwrap()).collect();
            for now in 1..=8000 {
                // Many hand-offs per tick, as long as one of the pair runs.
                for _ in 0..5 {
                    let cur = s.current(0).unwrap();
                    if cur == 0 || cur == other {
                        let peer = if cur == 0 { other } else { 0 };
                        assert!(s.wake(peer).is_ok() && !s.preempts_waker(0));
                        if s.block_current(0) == Ok(true) {
                            s.schedule(0);
                        }
                    }
                }
                if s.tick(0, now) {
                    s.schedule(0);
                }
            }
            // Half of the ticks for four threads. With a slice of one tick each tick makes the one
            // of the pair that runs a busy thread, the fifth.
            let share = if slice == 1 { 8000 / 5 } else { 8000 / 2 / 4 };
            for t in busy {
                let ran = s.thread(t).unwrap().runtime;
                assert!(ran.abs_diff(share) <= 5, "slice {slice}: {ran} of {share}");
            }
        }
    }

    #[test]
    fn a_sleeper_beside_busy_threads_never_waits_longer_than_a_tick() {
        let mut s = one_cpu(2);
        for _ in 0..8 {
            s.add(0, 1, false, false).unwrap();
        }
        // The boot thread runs for a tick and sleeps for one, again and again.
        let (mut due, mut worst, mut rounds) = (0, 0, 0);
        let mut started = true;
        for now in 1..=1000 {
            if s.tick(0, now) {
                s.schedule(0);
            }
            if s.current(0) != Some(0) {
                continue;
            }
            if started {
                due = now + 1;
                s.sleep_current(0, due).unwrap();
                s.schedule(0).unwrap();
                rounds += 1;
            } else {
                worst = worst.max(now - due);
            }
            started = !started;
        }
        assert!(worst <= 1, "{worst}");
        assert!(rounds >= 330, "{rounds}: at least a third of the ticks");
    }

    #[test]
    fn per_cpu_queues_are_independent() {
        let mut s: Scheduler = Scheduler::new(2, 1);
        s.add(0, 1, true, true).unwrap();
        s.add(1, 1, true, true).unwrap();
        let t = s.add(1, 1, false, false).unwrap();
        assert_eq!(s.schedule(0), None, "cpu0 has nothing queued");
        assert_eq!(s.schedule(1).unwrap().next, t);
        assert_eq!(s.add(2, 1, false, false), Err(Error::BadCpu));
        assert_eq!(s.add(0, 9, false, false), Err(Error::BadPriority));
    }

    #[test]
    fn timer_target_is_the_earlier_of_tick_and_sleeper_while_running() {
        assert_eq!(timer_target(false, 100, None), Some(100));
        assert_eq!(timer_target(false, 100, Some(40)), Some(40));
        assert_eq!(timer_target(false, 100, Some(250)), Some(100));
        assert_eq!(timer_target(false, 100, Some(100)), Some(100));
    }

    #[test]
    fn timer_target_skips_the_tick_while_idle() {
        // No sleeper: no timer at all. A sleeper: exactly its deadline, never the tick.
        assert_eq!(timer_target(true, 100, None), None);
        assert_eq!(timer_target(true, 100, Some(250)), Some(250));
        assert_eq!(timer_target(true, 100, Some(40)), Some(40));
    }

    #[test]
    fn wake_due_wakes_only_due_sleepers_and_does_not_charge() {
        let mut s = one_cpu(2);
        let a = s.add(0, 1, false, false).unwrap();
        let b = s.add(0, 1, false, false).unwrap();
        // The boot thread (tid 0) runs; a and b sleep to different deadlines.
        s.schedule(0); // a runs
        assert_eq!(s.current(0), Some(a));
        s.sleep_current(0, 100).unwrap();
        s.schedule(0); // b runs
        s.sleep_current(0, 200).unwrap();
        s.schedule(0); // the boot thread runs again
        let cur = s.current(0).unwrap();
        let runtime = s.thread(cur).unwrap().runtime;
        assert!(!s.wake_due(0, 99), "nothing due yet");
        assert_eq!(s.thread(a).unwrap().state, State::Sleeping { until: 100 });
        assert!(s.wake_due(0, 100), "a due: it goes before a busy peer");
        assert_eq!(s.thread(a).unwrap().state, State::Runnable);
        assert_eq!(s.thread(b).unwrap().state, State::Sleeping { until: 200 });
        assert_eq!(
            s.thread(cur).unwrap().runtime,
            runtime,
            "a wake-up is not a tick"
        );
    }

    #[test]
    fn next_wake_is_the_earliest_deadline_on_that_cpu() {
        let mut s = one_cpu(2);
        assert_eq!(s.next_wake(0), None);
        let a = s.add(0, 1, false, false).unwrap();
        let b = s.add(0, 1, false, false).unwrap();
        s.schedule(0);
        s.sleep_current(0, 300).unwrap();
        s.schedule(0);
        s.sleep_current(0, 150).unwrap();
        assert_eq!(s.next_wake(0), Some(150));
        s.wake_due(0, 150);
        assert_eq!(s.thread(b).unwrap().state, State::Runnable);
        assert_eq!(s.next_wake(0), Some(300));
        s.wake_due(0, 300);
        assert_eq!(s.next_wake(0), None);
        let _ = a;
    }

    #[test]
    fn wake_due_asks_for_a_switch_when_the_cpu_is_idle() {
        let mut s = one_cpu(2);
        let a = s.add(0, 1, false, false).unwrap();
        s.schedule(0);
        assert_eq!(s.current(0), Some(a));
        s.sleep_current(0, 10).unwrap();
        s.schedule(0); // boot thread
        s.block_current(0).unwrap();
        s.schedule(0); // idle thread
        assert!(s.thread(s.current(0).unwrap()).unwrap().idle);
        assert!(
            s.wake_due(0, 10),
            "the idle CPU must switch to the woken thread"
        );
    }
}
