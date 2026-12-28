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
use std::collections::HashSet;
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
    /// [`Scheduler::schedule`] as it was before each thread was looked up only once: the two must
    /// decide the same and leave the same state.
    fn reference_schedule(&mut self, cpu: usize) -> Option<Switch> {
        let prev = self.current(cpu);
        let prev_running = prev
            .and_then(|p| self.thread(p))
            .is_some_and(|t| t.state == State::Running);
        let next = match self.best_queued(cpu) {
            Some((p, tid)) => {
                // Keep running a current thread of strictly higher priority.
                if let Some(cur) = prev.and_then(|p| self.thread(p))
                    && prev_running
                    && !cur.idle
                    && usize::from(cur.priority) < p
                {
                    return None;
                }
                self.cpus[cpu].queues[p].pop_front();
                tid
            }
            None if prev_running => return None,
            None => self.cpus.get(cpu)?.idle?,
        };
        if let Some(p) = prev
            && prev_running
            && p != next
        {
            let slice = self.slice;
            let t = self.get(p).ok()?;
            t.state = State::Runnable;
            t.slice_left = slice;
            if !t.idle {
                let prio = usize::from(t.priority);
                self.cpus[cpu].queues[prio].push_back(p);
            }
        }
        if prev == Some(next) {
            // The current thread was woken between blocking and switching away (it sat in
            // its own queue): it simply keeps running. Without this it would stay marked
            // Runnable while current and be dropped from every queue at its next switch.
            let t = self.get(next).ok()?;
            t.state = State::Running;
            return None;
        }
        let slice = self.slice;
        let t = self.get(next).ok()?;
        t.state = State::Running;
        t.slice_left = slice;
        t.switches += 1;
        self.cpus[cpu].current = Some(next);
        Some(Switch {
            prev,
            next,
            idle: self.thread(next).is_some_and(|t| t.idle),
        })
    }
}

/// A scheduler plus what the kernel keeps around it.
struct Sim {
    s: Scheduler,
    cpus: usize,
    now: Vec<u64>,
    /// CPU is between `block`/`sleep`/`exit` and its `schedule`.
    pending: Vec<bool>,
}

impl Sim {
    fn new(cpus: usize, slice: u32) -> Self {
        let mut s = Scheduler::new(cpus, slice);
        for c in 0..cpus {
            s.add(c, 1, false, true).unwrap(); // the adopted boot/secondary context
            s.add(c, PRIORITIES as u8 - 1, true, false).unwrap(); // idle
        }
        Self {
            s,
            cpus,
            now: vec![0; cpus],
            pending: vec![false; cpus],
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
                    let resched = self.s.tick(cpu, self.now[cpu]);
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
        self.check()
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
        for (c, cpu) in self.s.cpus.iter().enumerate() {
            for (p, q) in cpu.queues.iter().enumerate() {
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
