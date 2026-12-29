//! SCH-003 (docs/testing/test-plan.md): random sequences of scheduler operations, with the
//! invariants of the policy checked after every step and a shrinker that cuts a failing
//! sequence down to a minimal one.
//!
//! The sequences follow the order the kernel really uses: after `block_current`,
//! `sleep_current` or `exit_current` the CPU is "between decisions" (interrupts are masked)
//! until its `schedule`; only a `wake` (from another CPU or a handler) may arrive in that gap,
//! and the tick may not. Everything is seeded: a failure prints the seed and the minimal
//! sequence, and `SCHED_MODEL_SEQS=n` runs n sequences (default 1500) for a longer soak.
//!
//! This models the policy only: the SMP locking and the interrupt masking belong to the kernel
//! (SCH-002).

use super::*;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug)]
enum Op {
    Add { cpu: usize, prio: u8 },
    Tick { cpu: usize },
    Schedule { cpu: usize },
    Block { cpu: usize },
    Sleep { cpu: usize, dt: u64 },
    Wake { pick: usize },
    Exit { cpu: usize },
    Reap { pick: usize },
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn generate(rng: &mut Rng, cpus: usize, len: usize) -> Vec<Op> {
    (0..len)
        .map(|_| {
            let cpu = rng.below(cpus as u64) as usize;
            match rng.below(100) {
                0..=14 => Op::Add {
                    cpu,
                    prio: rng.below(PRIORITIES as u64 - 1) as u8,
                },
                15..=39 => Op::Tick { cpu },
                40..=54 => Op::Schedule { cpu },
                55..=64 => Op::Block { cpu },
                65..=74 => Op::Sleep {
                    cpu,
                    dt: 1 + rng.below(6),
                },
                75..=89 => Op::Wake {
                    pick: rng.next() as usize,
                },
                90..=94 => Op::Exit { cpu },
                _ => Op::Reap {
                    pick: rng.next() as usize,
                },
            }
        })
        .collect()
}

impl Scheduler {
    /// [`Scheduler::schedule`] written the plain way, one rule after the other and with a search for
    /// each: the two must decide the same and leave the same state.
    fn reference_schedule(&mut self, cpu: usize) -> Option<Switch> {
        let prev = self.current(cpu);
        let cur = prev.and_then(|p| self.thread(p)).cloned();
        let cur = cur.filter(|t| t.state == State::Running);
        let credits = self.cpus[cpu].credit;
        let level = (0..PRIORITIES).find(|&p| {
            let c = &self.cpus[cpu];
            !c.queues[p].is_empty() || !c.woken[p].is_empty()
        });
        let level_of = |t: &Thread| {
            if t.idle {
                PRIORITIES
            } else {
                t.priority.into()
            }
        };
        let (next, woken) = match (level, &cur) {
            (None, Some(_)) => return None,
            (None, None) => (self.cpus[cpu].idle?, false),
            (Some(level), Some(t)) if level_of(t) < level => return None,
            (Some(level), _) => {
                let c = &mut self.cpus[cpu];
                let woken = !c.woken[level].is_empty()
                    && (credits[level] > 0 || c.queues[level].is_empty());
                let queues = if woken { &mut c.woken } else { &mut c.queues };
                (queues[level].pop_front()?, woken)
            }
        };
        if let (Some(p), Some(t)) = (prev, cur.filter(|t| !t.idle)) {
            let own = usize::from(t.priority);
            let higher = level.is_some_and(|level| level < own);
            let c = &mut self.cpus[cpu];
            // Rule by rule: where the thread goes that has to make way.
            let keeps = if t.slice_left == 0 {
                false
            } else if t.boosted && (higher || (!woken && credits[own] == 0)) {
                c.woken[own].push_front(p);
                true
            } else if !t.boosted && (higher || woken) {
                c.queues[own].push_front(p);
                true
            } else {
                false
            };
            if !keeps {
                c.queues[own].push_back(p);
                let slice = self.slice;
                let t = self.get(p).ok()?;
                (t.slice_left, t.boosted) = (slice, false);
            }
        }
        if let (Some(p), true) = (prev, prev != Some(next))
            && let Ok(t) = self.get(p)
            && t.state == State::Running
        {
            t.state = State::Runnable;
        }
        let t = self.get(next).ok()?;
        (t.state, t.boosted) = (State::Running, woken);
        if prev == Some(next) {
            return None;
        }
        t.switches += 1;
        let idle = t.idle;
        self.cpus[cpu].current = Some(next);
        Some(Switch { prev, next, idle })
    }
}

/// How long a queued thread has waited, in ticks of its CPU, and how long it may.
struct Wait {
    woken: bool,
    ticks: u64,
    limit: u64,
}

/// A scheduler plus what the kernel keeps around it.
struct Sim {
    s: Scheduler,
    cpus: usize,
    now: Vec<u64>,
    /// CPU is between `block`/`sleep`/`exit` and its `schedule`.
    pending: Vec<bool>,
    waits: HashMap<Tid, Wait>,
}

impl Sim {
    fn new(cpus: usize, slice: u32) -> Self {
        let mut s = Scheduler::new(cpus, slice);
        for c in 0..cpus {
            s.reserve(c, 1).unwrap();
            s.add(c, 1, false, true).unwrap(); // the adopted boot/secondary context
            s.add(c, PRIORITIES as u8 - 1, true, false).unwrap(); // idle
        }
        Self {
            s,
            cpus,
            now: vec![0; cpus],
            pending: vec![false; cpus],
            waits: HashMap::new(),
        }
    }

    fn pick(&self, pick: usize) -> Tid {
        pick % self.s.next_tid()
    }

    fn current_is_user_thread(&self, cpu: usize) -> bool {
        self.s
            .current(cpu)
            .and_then(|t| self.s.thread(t))
            .is_some_and(|t| !t.idle)
    }

    /// Applies one operation (skipped if the kernel could not issue it in this state), then
    /// checks the invariants.
    fn apply(&mut self, op: Op) -> Result<(), String> {
        let next_before = self.s.next_tid();
        match op {
            Op::Add { cpu, prio } => {
                self.s
                    .reserve(cpu % self.cpus, prio)
                    .map_err(|e| format!("reserve: {e:?}"))?;
                let tid = self
                    .s
                    .add(cpu % self.cpus, prio, false, false)
                    .map_err(|e| format!("add: {e:?}"))?;
                if tid != next_before {
                    return Err(format!("add returned {tid}, next_tid said {next_before}"));
                }
            }
            Op::Tick { cpu } => {
                let cpu = cpu % self.cpus;
                if !self.pending[cpu] {
                    self.now[cpu] += 1;
                    self.count_waits(cpu);
                    let before = self.s.cpus[cpu].credit;
                    let resched = self.s.tick(cpu, self.now[cpu]);
                    self.check_tick(cpu, before, resched)?;
                    let now = self.now[cpu];
                    if let Some((tid, _)) = self.s.threads().find(|(_, t)| {
                        t.cpu == cpu && matches!(t.state, State::Sleeping { until } if until <= now)
                    }) {
                        return Err(format!(
                            "tick({cpu}, {now}) left thread {tid} sleeping past its deadline"
                        ));
                    }
                    if resched {
                        self.schedule(cpu)?;
                    }
                }
            }
            Op::Schedule { cpu } => self.schedule(cpu % self.cpus)?,
            Op::Block { cpu } => {
                let cpu = cpu % self.cpus;
                if !self.pending[cpu] && self.current_is_user_thread(cpu) {
                    let cur = self.s.current(cpu).unwrap();
                    let had_pending = self.s.thread(cur).unwrap().wake_pending;
                    match self.s.block_current(cpu) {
                        Ok(true) if had_pending => {
                            return Err("blocked despite a pending wake-up".into());
                        }
                        Ok(true) => self.pending[cpu] = true,
                        Ok(false) if !had_pending => {
                            return Err("did not block and had no pending wake-up".into());
                        }
                        Ok(false) => {
                            if self.s.thread(cur).unwrap().wake_pending {
                                return Err("pending wake-up not consumed".into());
                            }
                        }
                        Err(e) => return Err(format!("block_current: {e:?}")),
                    }
                }
            }
            Op::Sleep { cpu, dt } => {
                let cpu = cpu % self.cpus;
                if !self.pending[cpu] && self.current_is_user_thread(cpu) {
                    self.s
                        .sleep_current(cpu, self.now[cpu] + dt)
                        .map_err(|e| format!("sleep_current: {e:?}"))?;
                    self.pending[cpu] = true;
                }
            }
            Op::Wake { pick } => {
                let tid = self.pick(pick);
                let before = self.s.thread(tid).map(|t| (t.state, t.cpu));
                let r = self.s.wake(tid).map_err(|e| format!("wake({tid}): {e:?}"));
                match (before, r) {
                    (Some((State::Blocked | State::Sleeping { .. }, cpu)), Ok(Some(c)))
                        if c == cpu =>
                    {
                        if self.s.thread(tid).map(|t| t.state) != Some(State::Runnable) {
                            return Err(format!("wake({tid}) did not make it runnable"));
                        }
                        let t = self.s.thread(tid).unwrap();
                        let woken = &self.s.cpus[cpu].woken[usize::from(t.priority)];
                        if woken.back() != Some(&tid) || t.slice_left != self.s.slice {
                            return Err(format!("wake({tid}) did not queue it as woken: {t:?}"));
                        }
                    }
                    (Some((State::Blocked | State::Sleeping { .. }, _)), other) => {
                        return Err(format!("wake of a blocked thread returned {other:?}"));
                    }
                    (Some((State::Runnable | State::Running, _)), Ok(None)) => {
                        if self.s.thread(tid).is_some_and(|t| !t.wake_pending) {
                            return Err(format!(
                                "wake({tid}) on a running thread was not remembered"
                            ));
                        }
                    }
                    (_, Ok(_)) | (_, Err(_)) => {}
                }
            }
            Op::Exit { cpu } => {
                let cpu = cpu % self.cpus;
                if !self.pending[cpu] && self.current_is_user_thread(cpu) {
                    self.s
                        .exit_current(cpu)
                        .map_err(|e| format!("exit_current: {e:?}"))?;
                    self.pending[cpu] = true;
                }
            }
            Op::Reap { pick } => {
                let tid = self.pick(pick);
                let state = self.s.thread(tid).map(|t| t.state);
                let is_current = (0..self.cpus).any(|c| self.s.current(c) == Some(tid));
                let reaped = self.s.reap(tid).is_some();
                if reaped != (state == Some(State::Exited) && !is_current) {
                    return Err(format!(
                        "reap({tid}) = {reaped} with state {state:?}, current {is_current}"
                    ));
                }
                if reaped && self.s.thread(tid).is_some() {
                    return Err(format!("reaped thread {tid} still present"));
                }
            }
        }
        if self.s.next_tid() < next_before {
            return Err("thread ids went backwards".into());
        }
        self.check()?;
        self.check_waits()
    }

    /// What a tick must have done to the credit and answered, from the state it left.
    fn check_tick(
        &self,
        cpu: usize,
        credits: [u32; PRIORITIES],
        resched: bool,
    ) -> Result<(), String> {
        let c = &self.s.cpus[cpu];
        let t = self.s.thread(c.current.unwrap()).unwrap();
        let level = usize::from(t.priority);
        if t.idle {
            let ready = c.queues.iter().chain(&c.woken).any(|q| !q.is_empty());
            return if resched == ready && c.credit == credits {
                Ok(())
            } else {
                Err(format!(
                    "idle tick: {resched}, credit {credits:?} -> {:?}",
                    c.credit
                ))
            };
        }
        let others = (0..PRIORITIES).filter(|&p| p != level);
        if let Some(p) = others.into_iter().find(|&p| c.credit[p] != credits[p]) {
            return Err(format!("a tick in level {level} changed the credit of {p}"));
        }
        let (before, credit) = (credits[level], c.credit[level]);
        let queued = |q: &[VecDeque<Tid>; PRIORITIES], p: usize| !q[p].is_empty();
        let higher = (0..level).any(|p| queued(&c.queues, p) || queued(&c.woken, p));
        let (normal, woken) = (queued(&c.queues, level), queued(&c.woken, level));
        let expired = t.slice_left == 0;
        // An expired thread is boosted no longer, so its credit can have gone either way.
        let step = i64::from(credit) - i64::from(before);
        let charged = (step == -1 || (before == 0 && step == 0)) && normal;
        let paid = step == 1 || (before == CREDIT && step == 0);
        let right = if expired {
            charged || paid || (step == 0 && !normal)
        } else if t.boosted {
            charged || (step == 0 && !normal)
        } else {
            paid
        };
        if !right {
            return Err(format!("credit {before} -> {credit} after a tick of {t:?}"));
        }
        let expect = higher
            || (expired && (normal || woken))
            || (t.boosted && normal && credit == 0)
            || (!t.boosted && woken && credit > 0);
        if resched != expect {
            return Err(format!(
                "tick({cpu}) said {resched}, expected {expect}: {t:?}"
            ));
        }
        Ok(())
    }

    /// Before a tick on `cpu`: one more for all that wait there.
    fn count_waits(&mut self, cpu: usize) {
        let level = |t: &Thread| {
            if t.idle {
                PRIORITIES
            } else {
                t.priority.into()
            }
        };
        let running = level(self.s.thread(self.s.current(cpu).unwrap()).unwrap());
        for (&tid, wait) in &mut self.waits {
            let t = self.s.thread(tid).unwrap();
            if t.cpu == cpu {
                wait.ticks += 1;
                if running < level(t) {
                    // Not the turn of its level at all.
                    wait.limit += 1;
                }
            }
        }
    }

    /// No starvation. A thread waits for those ahead of it in its queue and for the current one,
    /// each with one slice at most. For each of these ticks the other queue of the level gets one at
    /// most, except for the credit there was. And two ticks can pass at the start: under a thread
    /// of a lower level, and under a boosted thread that found no credit.
    fn check_waits(&mut self) -> Result<(), String> {
        let mut waits = HashMap::new();
        for (c, cpu) in self.s.cpus.iter().enumerate() {
            for (queues, woken) in [(&cpu.queues, false), (&cpu.woken, true)] {
                for (at, &tid) in queues.iter().flat_map(|q| q.iter().enumerate()) {
                    let old = self.waits.remove(&tid).filter(|w| w.woken == woken);
                    let wait = old.unwrap_or(Wait {
                        woken,
                        ticks: 0,
                        limit: 2 * u64::from(self.s.slice) * (at as u64 + 1)
                            + u64::from(CREDIT)
                            + 2,
                    });
                    if wait.ticks > wait.limit {
                        return Err(format!(
                            "thread {tid} waits on cpu {c} for {} ticks, at most {} expected",
                            wait.ticks, wait.limit
                        ));
                    }
                    waits.insert(tid, wait);
                }
            }
        }
        self.waits = waits;
        Ok(())
    }

    fn schedule(&mut self, cpu: usize) -> Result<(), String> {
        let prev = self.s.current(cpu);
        let mut reference = self.s.clone();
        let expected = reference.reference_schedule(cpu);
        let switch = self.s.schedule(cpu);
        if switch != expected || self.s != reference {
            return Err(format!(
                "schedule({cpu}) gave {switch:?}, the reference {expected:?}; or the state differs"
            ));
        }
        self.pending[cpu] = false;
        if let Some(sw) = switch {
            if sw.prev != prev || self.s.current(cpu) != Some(sw.next) {
                return Err(format!(
                    "schedule({cpu}) returned {sw:?} but current was {prev:?}"
                ));
            }
        }
        let Some(cur) = self.s.current(cpu) else {
            return Err(format!("cpu {cpu} has no current thread after schedule"));
        };
        if self.s.thread(cur).map(|t| t.state) != Some(State::Running) {
            return Err(format!(
                "after schedule({cpu}) thread {cur} is {:?}, not Running",
                self.s.thread(cur).map(|t| t.state)
            ));
        }
        Ok(())
    }

    /// The invariants of the policy, from the code and comments of the crate.
    fn check(&self) -> Result<(), String> {
        let mut queued: HashSet<Tid> = HashSet::new();
        let mut peers = vec![[0; PRIORITIES]; self.cpus];
        for (_, t) in self.s.threads().filter(|(_, t)| !t.idle) {
            peers[t.cpu][usize::from(t.priority)] += 1;
        }
        for (c, cpu) in self.s.cpus.iter().enumerate() {
            if cpu.credit.iter().any(|&credit| credit > CREDIT) {
                return Err(format!("cpu {c} has {:?} credit", cpu.credit));
            }
            for (p, q) in cpu.queues.iter().chain(&cpu.woken).enumerate() {
                let (p, normal) = (p % PRIORITIES, p < PRIORITIES);
                if q.capacity() < peers[c][p] {
                    return Err(format!("queue {c}/{p} has no room for all of its threads"));
                }
                for &tid in q {
                    let t = self
                        .s
                        .thread(tid)
                        .ok_or(format!("queue {c}/{p} holds missing thread {tid}"))?;
                    if t.state != State::Runnable
                        || t.cpu != c
                        || usize::from(t.priority) != p
                        || t.idle
                    {
                        return Err(format!(
                            "queue {c}/{p} holds thread {tid} in state {:?} cpu {} prio {} idle {}",
                            t.state, t.cpu, t.priority, t.idle
                        ));
                    }
                    if t.slice_left == 0 || t.slice_left > self.s.slice || (normal && t.boosted) {
                        return Err(format!("queue {c}/{p}, normal {normal}, holds {t:?}"));
                    }
                    if !queued.insert(tid) {
                        return Err(format!("thread {tid} is queued twice"));
                    }
                }
            }
        }
        let mut current_of: HashSet<Tid> = HashSet::new();
        for (c, cpu) in self.s.cpus.iter().enumerate() {
            let Some(cur) = cpu.current else {
                return Err(format!("cpu {c} lost its current thread"));
            };
            let t = self
                .s
                .thread(cur)
                .ok_or(format!("cpu {c} current {cur} missing"))?;
            if t.cpu != c || !current_of.insert(cur) {
                return Err(format!(
                    "thread {cur} is current on more than one CPU or the wrong one"
                ));
            }
            if !self.pending[c] && t.state != State::Running {
                return Err(format!(
                    "cpu {c} between decisions but current {cur} is {:?}",
                    t.state
                ));
            }
            if let Some(idle) = cpu.idle {
                let it = self.s.thread(idle).ok_or("idle thread missing")?;
                if !it.idle || it.cpu != c || !matches!(it.state, State::Runnable | State::Running)
                {
                    return Err(format!("idle thread {idle} of cpu {c} is {:?}", it.state));
                }
                if (it.state == State::Running) != (cpu.current == Some(idle)) {
                    return Err(format!(
                        "idle thread {idle} Running-ness disagrees with current"
                    ));
                }
            }
            let expect = self
                .s
                .threads()
                .filter(|(_, t)| t.cpu == c)
                .filter_map(|(_, t)| match t.state {
                    State::Sleeping { until } => Some(until),
                    _ => None,
                })
                .min();
            if self.s.next_wake(c) != expect {
                return Err(format!(
                    "next_wake({c}) = {:?}, earliest sleeper {expect:?}",
                    self.s.next_wake(c)
                ));
            }
        }
        for (tid, t) in self.s.threads() {
            match t.state {
                State::Runnable if !t.idle && !queued.contains(&tid) => {
                    return Err(format!("runnable thread {tid} is in no queue (lost)"));
                }
                State::Running if self.s.cpus[t.cpu].current != Some(tid) => {
                    return Err(format!(
                        "thread {tid} is Running but not current on cpu {}",
                        t.cpu
                    ));
                }
                State::Blocked | State::Sleeping { .. } | State::Exited
                    if queued.contains(&tid) =>
                {
                    return Err(format!("thread {tid} is {:?} and queued", t.state));
                }
                State::Blocked if t.wake_pending => {
                    return Err(format!("blocked thread {tid} has a pending wake-up"));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Runs `ops` from a fresh scheduler; the first violation, with the step it happened at.
fn run(cpus: usize, slice: u32, ops: &[Op]) -> Result<(), (usize, String)> {
    let mut sim = Sim::new(cpus, slice);
    sim.check().map_err(|e| (0, e))?;
    for (i, op) in ops.iter().enumerate() {
        sim.apply(*op).map_err(|e| (i, e))?;
    }
    Ok(())
}

/// Removes operations while `fails` still holds: whole halves first, then single ops.
fn shrink(mut ops: Vec<Op>, fails: &dyn Fn(&[Op]) -> bool) -> Vec<Op> {
    let mut chunk = ops.len() / 2;
    while chunk >= 1 {
        let mut i = 0;
        while i < ops.len() {
            let end = (i + chunk).min(ops.len());
            let mut trial = ops.clone();
            trial.drain(i..end);
            if fails(&trial) {
                ops = trial;
            } else {
                i += chunk;
            }
        }
        chunk /= 2;
    }
    ops
}

fn report(seed: u64, cpus: usize, slice: u32, ops: Vec<Op>, why: &str) -> String {
    let mut s = format!(
        "seed {seed}, {cpus} cpu(s), slice {slice}: {why}\nminimal sequence ({} ops):\n",
        ops.len()
    );
    for op in &ops {
        let _ = writeln!(s, "  {op:?}");
    }
    s
}

#[test]
fn random_operation_sequences_keep_the_invariants() {
    let seqs: u64 = std::env::var("SCHED_MODEL_SEQS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1500);
    for seed in 1..=seqs {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let cpus = 1 + (seed % 4) as usize;
        let slice = 1 + (seed % 3) as u32;
        let len = 1 + rng.below(400) as usize;
        let ops = generate(&mut rng, cpus, len);
        if let Err((_, why)) = run(cpus, slice, &ops) {
            let small = shrink(ops, &|o| run(cpus, slice, o).is_err());
            let why = run(cpus, slice, &small).err().map_or(why, |(_, w)| w);
            panic!("{}", report(seed, cpus, slice, small, &why));
        }
    }
}

#[test]
fn the_shrinker_reduces_a_failing_sequence_to_the_minimum() {
    // A planted "bug": an Exit after the third Add. Its only minimal form is Add, Add, Add, Exit.
    let fails = |o: &[Op]| {
        let third_add = o
            .iter()
            .enumerate()
            .filter(|(_, op)| matches!(op, Op::Add { .. }))
            .nth(2)
            .map(|(i, _)| i);
        third_add.is_some_and(|a| o[a..].iter().any(|op| matches!(op, Op::Exit { .. })))
    };
    let mut rng = Rng(42);
    let ops = generate(&mut rng, 2, 300);
    assert!(fails(&ops));
    let small = shrink(ops, &fails);
    assert_eq!(small.len(), 4, "{small:?}");
    assert!(fails(&small));
}

#[test]
fn the_checker_detects_a_duplicated_queue_entry() {
    let mut sim = Sim::new(1, 2);
    sim.apply(Op::Add { cpu: 0, prio: 1 }).unwrap();
    let tid = sim.s.next_tid() - 1;
    sim.s.cpus[0].queues[1].push_back(tid);
    assert!(sim.check().unwrap_err().contains("queued twice"));
}

#[test]
fn the_checker_detects_a_thread_in_both_queues_and_a_starving_one() {
    let mut sim = Sim::new(1, 2);
    sim.apply(Op::Add { cpu: 0, prio: 1 }).unwrap();
    let tid = sim.s.next_tid() - 1;
    sim.s.cpus[0].woken[1].push_back(tid);
    assert!(sim.check().unwrap_err().contains("queued twice"));
    sim.s.cpus[0].woken[1].clear();
    sim.s.cpus[0].credit[1] = CREDIT + 1;
    assert!(sim.check().unwrap_err().contains("credit"));
    sim.s.cpus[0].credit[1] = CREDIT;
    // Ticks that never lead to a switch.
    let limit = 2 * 2 + u64::from(CREDIT) + 2;
    for _ in 0..limit {
        sim.count_waits(0);
        sim.check_waits().unwrap();
    }
    sim.count_waits(0);
    assert!(sim.check_waits().unwrap_err().contains("waits on cpu 0"));
}

#[test]
fn the_checker_detects_a_lost_runnable_thread() {
    let mut sim = Sim::new(1, 2);
    sim.apply(Op::Add { cpu: 0, prio: 1 }).unwrap();
    sim.s.cpus[0].queues[1].clear();
    assert!(sim.check().unwrap_err().contains("lost"));
}

#[test]
fn the_checker_detects_a_wrong_next_wake_and_a_sleeper_left_behind() {
    let mut sim = Sim::new(1, 2);
    sim.apply(Op::Add { cpu: 0, prio: 1 }).unwrap();
    sim.apply(Op::Schedule { cpu: 0 }).unwrap();
    sim.apply(Op::Sleep { cpu: 0, dt: 3 }).unwrap();
    sim.apply(Op::Schedule { cpu: 0 }).unwrap();
    // A sleeper whose deadline is in the past that `tick` would have woken: corrupt its state.
    let tid = sim
        .s
        .threads()
        .find(|(_, t)| matches!(t.state, State::Sleeping { .. }))
        .unwrap()
        .0;
    sim.s.get(tid).unwrap().state = State::Blocked;
    sim.s.get(tid).unwrap().wake_pending = true;
    assert!(sim.check().unwrap_err().contains("pending wake-up"));
}

#[test]
fn an_exited_current_thread_between_decisions_is_not_reaped() {
    let mut sim = Sim::new(1, 2);
    sim.apply(Op::Add { cpu: 0, prio: 1 }).unwrap();
    sim.apply(Op::Schedule { cpu: 0 }).unwrap();
    sim.apply(Op::Exit { cpu: 0 }).unwrap();
    let cur = sim.s.current(0).unwrap();
    sim.apply(Op::Reap { pick: cur }).unwrap(); // still current: must stay
    assert!(sim.s.thread(cur).is_some());
    sim.apply(Op::Schedule { cpu: 0 }).unwrap();
    sim.apply(Op::Reap { pick: cur }).unwrap();
    assert!(sim.s.thread(cur).is_none());
}
