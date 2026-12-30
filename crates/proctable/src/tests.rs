use super::*;
use asked_tests::Flag;

type T = Table<u32, i32, usize, (), Flag>;

impl BySignal for i32 {
    fn by_signal(signal: Signal) -> Self {
        -i32::from(signal.number())
    }
}

/// The IDs of `pid` as a call would remember them now.
pub(crate) fn seen<P, S, T, M, A>(t: &Table<P, S, T, M, A>, pid: Pid) -> Changes
where
    S: Copy + BySignal,
    T: Copy,
    A: Asked,
{
    t.credentials(pid).map_or(Changes(0), |ids| ids.1)
}

/// A child of `parent` with the parent's IDs as they are, or one of the kernel as user 0.
pub(crate) fn insert<P, S, T, M, A>(
    t: &mut Table<P, S, T, M, A>,
    parent: Option<Pid>,
    payload: P,
    start: M,
) -> Result<(Pid, Key), (InsertError, P, M)>
where
    S: Copy + BySignal,
    T: Copy,
    A: Asked,
{
    match parent {
        None => t.insert_from_kernel(0, Credentials::ROOT, payload, start),
        Some(parent) => {
            let now = seen(t, parent);
            t.insert(parent, now, payload, start)
        }
    }
}

/// [`Table::begin_exec`] with the IDs as they are: whether it has begun.
pub(crate) fn begin_exec<P, S, T, M, A>(t: &mut Table<P, S, T, M, A>, pid: Pid, key: Key) -> bool
where
    S: Copy + BySignal,
    T: Copy,
    A: Asked,
{
    let now = seen(t, pid);
    t.begin_exec(pid, key, now) == BeginExec::Begun
}

fn drain(t: &mut T) -> Vec<u32> {
    core::iter::from_fn(|| t.collect()).collect()
}

/// A process whose one thread runs, with the pid for its id.
fn add(t: &mut T, parent: Option<Pid>) -> Pid {
    let (pid, key) = insert(t, parent, 0, ()).unwrap();
    assert_eq!(t.begin(key, pid as usize, Flag::default()), Some((pid, ())));
    pid
}

/// Ends `pid` as its threads do. Returns who was woken by it.
fn finish(t: &mut T, pid: Pid, status: i32) -> Vec<usize> {
    let keys = t.entry(pid).map_or(Vec::new(), |e| e.members.keys());
    t.end(pid, status, keys.first().copied());
    for key in keys {
        t.leave(pid, key, status);
    }
    t.finish(pid);
    core::iter::from_fn(|| t.next_wake()).collect()
}

/// [`Table::wait`] by the only thread of `pid`.
fn wait(t: &mut T, pid: Pid, which: Option<Pid>, sleep: bool) -> Wait<i32> {
    let key = t.entry(pid).and_then(|e| e.members.keys().first().copied());
    t.wait(pid, key.unwrap_or(0), which, sleep)
}

fn pids(t: &T) -> Vec<Pid> {
    t.iter().map(|(pid, _, _)| pid).collect()
}

#[test]
fn a_kernel_child_stays_until_reaped() {
    let mut t = T::new();
    let a = add(&mut t, None);
    assert!(t.reap(a).is_none(), "still running");
    assert!(finish(&mut t, a, 3).is_empty());
    assert!(drain(&mut t).is_empty());
    assert_eq!(t.status(a), Some(Some(3)));
    assert_eq!(t.reap(a), Some((0, 3)));
    assert_eq!(t.status(a), None);
    assert!(t.is_empty());
}

#[test]
fn a_watcher_is_woken_once_when_the_process_finishes() {
    let mut t = T::new();
    let (a, b) = (add(&mut t, None), add(&mut t, None));
    assert_eq!(t.watch(a, 100), Watch::Watching);
    assert_eq!(t.watch(a, 100), Watch::Watching, "looks again");
    assert_eq!(t.next_wake(), None, "still running");
    assert!(finish(&mut t, b, 1).is_empty(), "not the one watched");
    // Asked to die is not finished.
    t.end(a, 3, None);
    assert_eq!(
        core::iter::from_fn(|| t.next_wake()).collect::<Vec<_>>(),
        [a as usize],
        "its thread, not the watcher"
    );
    assert_eq!(finish(&mut t, a, 4), [100]);
    assert_eq!(t.next_wake(), None, "once");
    assert_eq!(t.watch(a, 100), Watch::Finished(3));
    assert_eq!(t.reap(a), Some((0, 3)));
    assert_eq!(t.watch(a, 100), Watch::Gone);
}

#[test]
fn a_finish_before_or_after_the_watch_wakes_nobody() {
    let mut t = T::new();
    let (a, b) = (add(&mut t, None), add(&mut t, None));
    assert!(finish(&mut t, a, 1).is_empty());
    assert_eq!(t.watch(a, 100), Watch::Finished(1));
    assert_eq!(t.next_wake(), None, "it knows already");
    // The wait ran out of time.
    assert_eq!(t.watch(b, 100), Watch::Watching);
    t.unwatch(b, 100);
    assert!(finish(&mut t, b, 2).is_empty());
    // Finished, then seen by the watcher before the wake-ups are drained.
    let c = add(&mut t, None);
    assert_eq!(t.watch(c, 100), Watch::Watching);
    let key = t.entry(c).unwrap().members.keys()[0];
    assert_eq!(t.leave(c, key, 5), Left::Last(5));
    assert!(t.finish(c));
    assert_eq!(t.watch(c, 100), Watch::Finished(5));
    assert_eq!(t.next_wake(), None);
}

#[test]
fn only_one_thread_watches_and_only_a_child_of_the_kernel() {
    let mut t = T::new();
    let a = add(&mut t, None);
    let child = add(&mut t, Some(a));
    assert_eq!(t.watch(child, 100), Watch::Untold);
    assert_eq!(t.watch(a, 100), Watch::Watching);
    assert_eq!(t.watch(a, 101), Watch::Untold);
    t.unwatch(a, 101);
    assert_eq!(finish(&mut t, a, 0), [100], "not undone by another thread");
}

#[test]
fn a_child_is_waited_for_once_and_only_by_its_parent() {
    let mut t = T::new();
    let (p, other) = (add(&mut t, None), add(&mut t, None));
    let c = add(&mut t, Some(p));
    assert_eq!(wait(&mut t, p, None, false), Wait::Running);
    assert_eq!(wait(&mut t, other, Some(c), true), Wait::NoChild);
    assert_eq!(wait(&mut t, p, Some(other), false), Wait::NoChild);
    assert_eq!(wait(&mut t, p, Some(p), false), Wait::NoChild);
    assert!(!t.is_waiting(other), "nothing to wait for");
    finish(&mut t, c, 7);
    assert_eq!(wait(&mut t, other, Some(c), false), Wait::NoChild);
    assert!(t.reap(c).is_none(), "not the kernel's child");
    assert!(t.remove_child(other, c).is_none());
    assert_eq!(wait(&mut t, p, None, false), Wait::Finished(c, 7));
    assert_eq!(
        wait(&mut t, p, Some(c), false),
        Wait::Running,
        "taken: not found twice"
    );
    t.give_back(other, c);
    assert_eq!(wait(&mut t, p, None, false), Wait::Running, "not theirs");
    t.give_back(p, c);
    assert_eq!(wait(&mut t, p, Some(c), false), Wait::Finished(c, 7));
    assert_eq!(t.remove_child(p, c), Some(0));
    assert_eq!(wait(&mut t, p, None, false), Wait::NoChild);
    assert!(t.remove_child(p, c).is_none());
}

#[test]
fn a_registered_waiter_is_returned_when_a_child_finishes() {
    let mut t = T::new();
    let p = add(&mut t, None);
    let c = add(&mut t, Some(p));
    assert_eq!(wait(&mut t, p, None, true), Wait::Running);
    assert_eq!(finish(&mut t, c, 0), [p as usize]);
    assert!(!t.is_waiting(p), "woken once");
}

#[test]
fn a_waiter_for_one_child_woken_by_another_registers_again() {
    let mut t = T::new();
    let p = add(&mut t, None);
    let (x, y) = (add(&mut t, Some(p)), add(&mut t, Some(p)));
    assert_eq!(wait(&mut t, p, Some(x), true), Wait::Running);
    assert_eq!(finish(&mut t, y, 1), [p as usize]);
    assert_eq!(wait(&mut t, p, Some(x), true), Wait::Running, "not y");
    assert!(t.is_waiting(p));
    assert_eq!(finish(&mut t, x, 2), [p as usize]);
    assert_eq!(wait(&mut t, p, Some(x), true), Wait::Finished(x, 2));
    assert!(!t.is_waiting(p));
}

#[test]
fn a_parent_that_finishes_takes_its_finished_children_and_orphans_the_rest() {
    let mut t = T::new();
    let p = add(&mut t, None);
    let (done, running) = (add(&mut t, Some(p)), add(&mut t, Some(p)));
    let grandchild = add(&mut t, Some(running));
    finish(&mut t, done, 1);
    assert_eq!(wait(&mut t, p, Some(running), true), Wait::Running);
    assert!(finish(&mut t, p, 0).is_empty());
    assert_eq!(t.status(done), None, "invisible before it is collected");
    assert_eq!(drain(&mut t).len(), 1);
    assert_eq!(pids(&t), [p, running, grandchild]);
    assert!(!t.is_waiting(p));
    // The orphan goes when it ends, and takes no one to wake with it.
    assert!(finish(&mut t, running, 2).is_empty());
    assert_eq!(drain(&mut t).len(), 1);
    assert_eq!(pids(&t), [p, grandchild]);
    finish(&mut t, grandchild, 3);
    drain(&mut t);
    assert_eq!(pids(&t), [p]);
}

#[test]
fn the_child_finishing_first_or_last_leaves_nothing() {
    for child_first in [true, false] {
        let mut t = T::new();
        let p = add(&mut t, None);
        let c = add(&mut t, Some(p));
        let order = if child_first { [c, p] } else { [p, c] };
        for pid in order {
            assert!(finish(&mut t, pid, 0).is_empty());
            drain(&mut t);
        }
        assert_eq!(pids(&t), [p], "child first {child_first}");
        t.reap(p).unwrap();
        assert!(t.is_empty());
    }
}

#[test]
fn a_finished_process_cannot_finish_or_be_killed_again() {
    let mut t = T::new();
    let a = add(&mut t, None);
    assert_eq!(t.end(a, 1, None), Some(true));
    assert_eq!(t.end(a, 5, None), Some(false));
    assert!(t.must_leave(a, 1));
    assert!(!t.finish(a), "its thread has not left");
    finish(&mut t, a, 1);
    finish(&mut t, a, 2);
    assert_eq!(t.status(a), Some(Some(1)));
    assert_eq!(t.end(a, 3, None), None);
    assert!(!t.finish(a));
}

#[test]
fn a_full_table_refuses_and_pids_are_not_reused() {
    let mut t = T::new();
    let first = add(&mut t, None);
    for _ in 1..MAX_ENTRIES - KERNEL_ENTRIES {
        add(&mut t, Some(first));
    }
    // A process gets no more; the kernel does.
    assert_eq!(t.may_insert(Some(first)), Err(InsertError::Full));
    assert_eq!(t.may_insert(None), Ok(()));
    assert_eq!(
        insert(&mut t, Some(first), 41, ()),
        Err((InsertError::Full, 41, ()))
    );
    for _ in 0..KERNEL_ENTRIES {
        add(&mut t, None);
    }
    assert_eq!(t.may_insert(None), Err(InsertError::Full));
    assert_eq!(
        insert(&mut t, None, 42, ()),
        Err((InsertError::Full, 42, ()))
    );
    // A finished one still takes its place until removed.
    finish(&mut t, 2, 0);
    assert_eq!(t.may_insert(None), Err(InsertError::Full));
    assert_eq!(wait(&mut t, first, Some(2), false), Wait::Finished(2, 0));
    t.remove_child(first, 2).unwrap();
    assert_eq!(add(&mut t, None), MAX_ENTRIES as Pid + 1);
}

/// The same rules, written the obvious way.
#[derive(Default)]
struct Model {
    last: Pid,
    /// (pid, parent: `None` kernel, `Some(None)` nobody; status, first cause of its end)
    live: Vec<(Pid, Option<Option<Pid>>, Option<i32>, Option<i32>)>,
}

impl Model {
    fn finish(&mut self, pid: Pid, status: i32) {
        let Some(at) = self.live.iter().position(|e| e.0 == pid && e.2.is_none()) else {
            return;
        };
        self.live[at].2 = Some(*self.live[at].3.get_or_insert(status));
        self.live
            .retain(|e| !(e.1 == Some(Some(pid)) && e.2.is_some()));
        for e in &mut self.live {
            if e.1 == Some(Some(pid)) {
                e.1 = Some(None);
            }
        }
        self.live.retain(|e| !(e.0 == pid && e.1 == Some(None)));
    }
}

#[test]
fn random_sequences_match_a_naive_model() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut t = T::new();
    let mut m = Model::default();
    for step in 0..200_000 {
        // Some pid, live or not; 0 never exists.
        let some = |m: &Model, r: u64| {
            if m.live.is_empty() || r % 8 == 0 {
                r % (m.last + 2)
            } else {
                m.live[(r / 8) as usize % m.live.len()].0
            }
        };
        let a = some(&m, random(1 << 20));
        let b = some(&m, random(1 << 20));
        match random(8) {
            0 | 1 => {
                let parent = m
                    .live
                    .iter()
                    .find(|e| e.0 == a && e.2.is_none())
                    .map(|e| e.0);
                let ending = m.live.iter().any(|e| Some(e.0) == parent && e.3.is_some());
                let got = insert(&mut t, parent, 0, ()).map(|(pid, _)| pid);
                let limit = MAX_ENTRIES - parent.map_or(0, |_| KERNEL_ENTRIES);
                if ending {
                    assert_eq!(got, Err((InsertError::ParentEnding, 0, ())), "step {step}");
                } else if m.live.len() >= limit {
                    assert_eq!(got, Err((InsertError::Full, 0, ())), "step {step}");
                } else {
                    m.last += 1;
                    assert_eq!(got, Ok(m.last), "step {step}");
                    m.live.push((m.last, parent.map(Some), None, None));
                }
            }
            2 | 3 => {
                finish(&mut t, a, step);
                m.finish(a, step);
                drain(&mut t);
            }
            4 => {
                let which = (random(2) == 0).then_some(b);
                let mine = |e: &&(Pid, Option<Option<Pid>>, Option<i32>, Option<i32>)| {
                    e.1 == Some(Some(a)) && which.is_none_or(|w| w == e.0)
                };
                let want = match m.live.iter().filter(mine).find(|e| e.2.is_some()) {
                    _ if m.live.iter().any(|e| e.0 == a && e.3.is_some()) => Wait::Leaving,
                    Some(e) => Wait::Finished(e.0, e.2.unwrap()),
                    None if m.live.iter().any(|e| mine(&e)) => Wait::Running,
                    None if m.live.iter().any(|e| e.0 == a) => Wait::NoChild,
                    // Not a process: it has nobody who could ask.
                    None => Wait::Leaving,
                };
                assert_eq!(wait(&mut t, a, which, true), want, "step {step}");
                if let Wait::Finished(child, _) = want {
                    assert!(t.remove_child(a, child).is_some());
                    m.live.retain(|e| e.0 != child);
                }
            }
            5 => {
                let want = m.live.iter_mut().find(|e| e.0 == a && e.2.is_none());
                let first = want.as_ref().map(|e| e.3.is_none());
                assert_eq!(t.end(a, step, None), first, "step {step}");
                if let Some(e) = want {
                    e.3.get_or_insert(step);
                }
            }
            _ => {
                let want = m
                    .live
                    .iter()
                    .find(|e| e.0 == a && e.1.is_none())
                    .and_then(|e| e.2);
                assert_eq!(t.reap(a).map(|r| r.1), want, "step {step}");
                if want.is_some() {
                    m.live.retain(|e| e.0 != a);
                }
            }
        }
        // No finished orphan stays, and the counts match.
        assert_eq!(t.len(), m.live.len(), "step {step}");
        assert!(
            t.entries
                .iter()
                .all(|e| !(e.parent == Parent::Nobody && e.state != State::Running)),
            "step {step}"
        );
        for (e, got) in m.live.iter().zip(t.iter()) {
            assert_eq!((e.0, e.2), (got.0, got.1), "step {step}");
            let ending = t.entry(e.0).and_then(|e| e.members.ending());
            assert_eq!(ending, e.3, "step {step}");
        }
    }
}

/// One thread waits for any child while another makes one, whose thread is then refused.
#[test]
fn a_child_that_never_started_does_not_leave_a_thread_waiting() {
    let mut t = T::new();
    let p = add(&mut t, None);
    let (child, _) = insert(&mut t, Some(p), 7, ()).unwrap();
    assert_eq!(wait(&mut t, p, None, true), Wait::Running);
    assert_eq!(t.next_wake(), None);
    assert_eq!(t.remove(child), Some(7));
    assert_eq!(t.next_wake(), Some(p as usize));
    assert_eq!(wait(&mut t, p, None, true), Wait::NoChild);
}
