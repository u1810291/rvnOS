//! Graph engine, independent of where devices come from.

use alloc::vec;
use alloc::vec::Vec;

pub type NodeId = usize;

/// What a probe function reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeError {
    /// The device or slot is not present (e.g. an empty virtio-mmio slot). Not an error for
    /// the system, but nothing can depend on it.
    Absent,
    Failed(&'static str),
    /// The probe gave up waiting for hardware.
    TimedOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pending,
    /// Bound before the graph ran (boot console, PSCI); dependents may use it.
    Early,
    Bound,
    Absent,
    Failed(&'static str),
    TimedOut,
    /// A supplier is not ready; `blocked_by` is the first such supplier.
    Skipped {
        blocked_by: NodeId,
    },
    /// In, or downstream of, a dependency cycle: never probed.
    Cycle,
    /// Was bound, then removed on request; can be bound again.
    Removed,
}

impl Outcome {
    pub fn is_ready(&self) -> bool {
        matches!(self, Outcome::Early | Outcome::Bound)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Outcome::Pending => "pending",
            Outcome::Early => "early",
            Outcome::Bound => "bound",
            Outcome::Absent => "absent",
            Outcome::Failed(_) => "FAILED",
            Outcome::TimedOut => "TIMEOUT",
            Outcome::Skipped { .. } => "SKIPPED",
            Outcome::Cycle => "CYCLE",
            Outcome::Removed => "removed",
        }
    }
}

/// Why a device cannot be removed now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoveError {
    /// Not bound by the graph (never bound, already removed, or bound before the graph ran).
    NotBound,
    /// `by` is bound and was probed on top of this device: remove it first.
    InUse { by: NodeId },
}

/// Why a device cannot be bound again now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebindError {
    AlreadyBound,
    /// Never probed: in a dependency cycle, or the graph has not run.
    NotProbeable,
    /// A required supplier is not bound: bind it first.
    SupplierNotReady {
        supplier: NodeId,
    },
}

#[derive(Debug, Clone)]
pub struct Entry<T> {
    pub payload: T,
    /// Required suppliers, deduplicated, in discovery order. All must be ready.
    pub deps: Vec<NodeId>,
    /// Optional suppliers: probed first when possible, never required. An optional edge on
    /// a dependency cycle is relaxed (dropped) to break the cycle.
    pub optional: Vec<NodeId>,
    /// Optional suppliers dropped to break a cycle.
    pub relaxed: Vec<NodeId>,
    /// Longest supplier chain below this node (0 = no suppliers); `None` for cycle nodes.
    pub wave: Option<usize>,
    pub outcome: Outcome,
    /// Counter values around the probe call.
    pub start: u64,
    pub end: u64,
    /// The probe returned after its budget expired.
    pub over_budget: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    pub nodes: usize,
    pub waves: usize,
    pub early: usize,
    pub bound: usize,
    pub absent: usize,
    pub failed: usize,
    pub timed_out: usize,
    pub skipped: usize,
    pub cycle: usize,
    pub removed: usize,
    pub over_budget: usize,
    /// Optional edges dropped to break cycles.
    pub relaxed: usize,
}

impl Summary {
    /// Nothing failed, timed out, was skipped or stuck in a cycle.
    pub fn healthy(&self) -> bool {
        self.failed + self.timed_out + self.skipped + self.cycle == 0
    }
}

#[derive(Debug, Clone, Default)]
pub struct Graph<T> {
    entries: Vec<Entry<T>>,
}

impl<T> Graph<T> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn add(&mut self, payload: T) -> NodeId {
        self.entries.push(Entry {
            payload,
            deps: Vec::new(),
            optional: Vec::new(),
            relaxed: Vec::new(),
            wave: None,
            outcome: Outcome::Pending,
            start: 0,
            end: 0,
            over_budget: false,
        });
        self.entries.len() - 1
    }

    /// `consumer` needs `supplier` probed first. Self-edges and duplicates are ignored.
    pub fn depend(&mut self, consumer: NodeId, supplier: NodeId) {
        let deps = &mut self.entries[consumer].deps;
        if consumer != supplier && !deps.contains(&supplier) {
            deps.push(supplier);
        }
    }

    /// `consumer` would like `supplier` first but can probe without it.
    pub fn depend_optional(&mut self, consumer: NodeId, supplier: NodeId) {
        let e = &mut self.entries[consumer];
        if consumer != supplier && !e.deps.contains(&supplier) && !e.optional.contains(&supplier) {
            e.optional.push(supplier);
        }
    }

    /// Marks a device as already bound (it is never probed).
    pub fn mark_early(&mut self, id: NodeId) {
        self.entries[id].outcome = Outcome::Early;
    }

    /// The same graph (nodes, ids, edges and outcomes) with each payload replaced by `f` of it.
    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> Graph<U> {
        let entries = self.entries.into_iter().map(|e| Entry {
            payload: f(e.payload),
            deps: e.deps,
            optional: e.optional,
            relaxed: e.relaxed,
            wave: e.wave,
            outcome: e.outcome,
            start: e.start,
            end: e.end,
            over_budget: e.over_budget,
        });
        Graph {
            entries: entries.collect(),
        }
    }

    pub fn entries(&self) -> &[Entry<T>] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Assigns waves (Kahn's algorithm over required + optional edges). If some nodes are
    /// unreachable (a cycle), optional edges between unreachable nodes are relaxed and the
    /// waves recomputed; nodes still unreachable are marked [`Outcome::Cycle`].
    /// Returns the number of waves.
    pub fn compute_waves(&mut self) -> usize {
        if !self.assign_waves() {
            let stuck: Vec<bool> = self.entries.iter().map(|e| e.wave.is_none()).collect();
            for e in &mut self.entries {
                let (keep, drop): (Vec<NodeId>, Vec<NodeId>) =
                    e.optional.iter().partition(|&&s| !stuck[s]);
                if !drop.is_empty() && e.wave.is_none() {
                    e.optional = keep;
                    e.relaxed.extend(drop);
                }
            }
            self.assign_waves();
        }
        for e in &mut self.entries {
            if e.wave.is_none() && e.outcome == Outcome::Pending {
                e.outcome = Outcome::Cycle;
            }
        }
        self.entries
            .iter()
            .filter_map(|e| e.wave)
            .max()
            .map_or(0, |w| w + 1)
    }

    /// One Kahn pass; returns whether every node got a wave.
    fn assign_waves(&mut self) -> bool {
        let n = self.entries.len();
        let mut dependents: Vec<Vec<NodeId>> = (0..n).map(|_| Vec::new()).collect();
        let mut remaining: Vec<usize> = vec![0; n];
        for (id, e) in self.entries.iter().enumerate() {
            for &d in e.deps.iter().chain(&e.optional) {
                dependents[d].push(id);
                remaining[id] += 1;
            }
        }
        let mut queue: Vec<NodeId> = (0..n).filter(|&i| remaining[i] == 0).collect();
        let mut head = 0;
        for e in &mut self.entries {
            e.wave = None;
        }
        while let Some(&id) = queue.get(head) {
            head += 1;
            let e = &self.entries[id];
            let wave = e
                .deps
                .iter()
                .chain(&e.optional)
                .filter_map(|&d| self.entries[d].wave)
                .max()
                .map_or(0, |w| w + 1);
            self.entries[id].wave = Some(wave);
            for &c in &dependents[id] {
                remaining[c] -= 1;
                if remaining[c] == 0 {
                    queue.push(c);
                }
            }
        }
        head == n
    }

    /// Probes every pending node in (wave, insertion) order. `probe(id, payload, deadline)`
    /// gets the counter value at which its `budget` expires. A probe cannot be preempted on
    /// one CPU, so a driver must honour the deadline in its own polling; a late return is
    /// recorded as `over_budget`. Returns the summary.
    ///
    /// Nodes found by probing (e.g. on an enumerable bus) may be added afterwards, depending on
    /// old or new nodes, and `run` called again: only pending nodes are probed, earlier nodes
    /// keep their outcomes, timings, waves and relaxed edges, and the waves and the summary
    /// cover all nodes.
    pub fn run(
        &mut self,
        budget: u64,
        now: impl Fn() -> u64,
        mut probe: impl FnMut(NodeId, &T, u64) -> Result<(), ProbeError>,
    ) -> Summary {
        self.compute_waves();
        let mut order: Vec<NodeId> = (0..self.entries.len())
            .filter(|&i| self.entries[i].wave.is_some())
            .collect();
        order.sort_by_key(|&i| (self.entries[i].wave, i));
        for id in order {
            if self.entries[id].outcome != Outcome::Pending {
                continue;
            }
            if let Some(&blocker) = self.entries[id]
                .deps
                .iter()
                .find(|&&d| !self.entries[d].outcome.is_ready())
            {
                self.entries[id].outcome = Outcome::Skipped {
                    blocked_by: blocker,
                };
                continue;
            }
            let start = now();
            let result = probe(id, &self.entries[id].payload, start.saturating_add(budget));
            let end = now();
            self.record(id, start, end, budget, result);
        }
        self.summary()
    }

    /// Records the result of probing `id` between counter values `start` and `end`.
    pub fn record(
        &mut self,
        id: NodeId,
        start: u64,
        end: u64,
        budget: u64,
        result: Result<(), ProbeError>,
    ) {
        let e = &mut self.entries[id];
        e.start = start;
        e.end = end;
        e.over_budget = end.saturating_sub(start) > budget;
        e.outcome = match result {
            Ok(()) => Outcome::Bound,
            Err(ProbeError::Absent) => Outcome::Absent,
            Err(ProbeError::Failed(why)) => Outcome::Failed(why),
            Err(ProbeError::TimedOut) => Outcome::TimedOut,
        };
    }

    /// Whether `id` may be removed: bound, and no bound device was probed on top of it. An
    /// optional supplier counts as used too: the consumer was probed after it and may hold it.
    pub fn check_remove(&self, id: NodeId) -> Result<(), RemoveError> {
        if self.entries[id].outcome != Outcome::Bound {
            return Err(RemoveError::NotBound);
        }
        match self.entries.iter().position(|e| {
            e.outcome.is_ready() && (e.deps.contains(&id) || e.optional.contains(&id))
        }) {
            Some(by) => Err(RemoveError::InUse { by }),
            None => Ok(()),
        }
    }

    /// The bound nodes in the order to shut them down: the reverse of (wave, insertion) order,
    /// so a consumer comes before every supplier it was probed on top of. Early nodes (console,
    /// PSCI) stay up, and nodes that failed, were removed or never probed have nothing to stop.
    pub fn shutdown_order(&self) -> Vec<NodeId> {
        let mut order: Vec<NodeId> = (0..self.entries.len())
            .filter(|&i| self.entries[i].outcome == Outcome::Bound)
            .collect();
        order.sort_by_key(|&i| (self.entries[i].wave, i));
        order.reverse();
        order
    }

    /// Records that the driver of `id` let go of it (after [`Self::check_remove`]).
    pub fn mark_removed(&mut self, id: NodeId) {
        self.entries[id].outcome = Outcome::Removed;
    }

    /// Whether `id` may be probed (again): not bound, and every required supplier ready.
    pub fn check_rebind(&self, id: NodeId) -> Result<(), RebindError> {
        let e = &self.entries[id];
        match e.outcome {
            Outcome::Early | Outcome::Bound => return Err(RebindError::AlreadyBound),
            Outcome::Pending | Outcome::Cycle => return Err(RebindError::NotProbeable),
            _ => {}
        }
        match e
            .deps
            .iter()
            .find(|&&d| !self.entries[d].outcome.is_ready())
        {
            Some(&supplier) => Err(RebindError::SupplierNotReady { supplier }),
            None => Ok(()),
        }
    }

    pub fn summary(&self) -> Summary {
        let mut s = Summary {
            nodes: self.entries.len(),
            ..Summary::default()
        };
        s.waves = self
            .entries
            .iter()
            .filter_map(|e| e.wave)
            .max()
            .map_or(0, |w| w + 1);
        for e in &self.entries {
            match e.outcome {
                Outcome::Early => s.early += 1,
                Outcome::Bound => s.bound += 1,
                Outcome::Absent => s.absent += 1,
                Outcome::Failed(_) => s.failed += 1,
                Outcome::TimedOut => s.timed_out += 1,
                Outcome::Skipped { .. } => s.skipped += 1,
                Outcome::Cycle => s.cycle += 1,
                Outcome::Removed => s.removed += 1,
                Outcome::Pending => {}
            }
            s.over_budget += usize::from(e.over_budget);
            s.relaxed += e.relaxed.len();
        }
        s
    }
}
