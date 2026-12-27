use super::*;

type T = Table<u32, i32, usize>;

fn drain(t: &mut T) -> Vec<u32> {
    core::iter::from_fn(|| t.collect()).collect()
}

fn add(t: &mut T, parent: Option<Pid>) -> Pid {
    t.insert(parent, 0).unwrap()
}

fn pids(t: &T) -> Vec<Pid> {
    t.iter().map(|(pid, _, _)| pid).collect()
}

#[test]
fn a_kernel_child_stays_until_reaped() {
    let mut t = T::new();
    let a = add(&mut t, None);
    assert!(t.reap(a).is_none(), "still running");
    assert_eq!(t.finish(a, 3), None);
    assert!(drain(&mut t).is_empty());
    assert_eq!(t.status(a), Some(Some(3)));
    assert_eq!(t.reap(a), Some((0, 3)));
    assert_eq!(t.status(a), None);
    assert!(t.is_empty());
}

#[test]
fn a_child_is_waited_for_once_and_only_by_its_parent() {
    let mut t = T::new();
    let (p, other) = (add(&mut t, None), add(&mut t, None));
    let c = add(&mut t, Some(p));
    assert_eq!(t.wait(p, None, None), Wait::Running);
    assert_eq!(t.wait(other, Some(c), Some(1)), Wait::NoChild);
    assert_eq!(t.wait(p, Some(other), None), Wait::NoChild);
    assert_eq!(t.wait(p, Some(p), None), Wait::NoChild);
    assert_eq!(t.waiter(other), None, "nothing to wait for");
    t.finish(c, 7);
    assert_eq!(t.wait(other, Some(c), None), Wait::NoChild);
    assert!(t.reap(c).is_none(), "not the kernel's child");
    assert!(t.remove_child(other, c).is_none());
    assert_eq!(t.wait(p, None, None), Wait::Finished(c, 7));
    assert_eq!(
        t.wait(p, Some(c), None),
        Wait::Finished(c, 7),
        "still there"
    );
    assert_eq!(t.remove_child(p, c), Some(0));
    assert_eq!(t.wait(p, None, None), Wait::NoChild);
    assert!(t.remove_child(p, c).is_none());
}

#[test]
fn a_registered_waiter_is_returned_when_a_child_finishes() {
    let mut t = T::new();
    let p = add(&mut t, None);
    let c = add(&mut t, Some(p));
    assert_eq!(t.wait(p, None, Some(9)), Wait::Running);
    assert_eq!(t.finish(c, 0), Some(9));
    assert_eq!(t.waiter(p), None, "woken once");
}

#[test]
fn a_waiter_for_one_child_woken_by_another_registers_again() {
    let mut t = T::new();
    let p = add(&mut t, None);
    let (x, y) = (add(&mut t, Some(p)), add(&mut t, Some(p)));
    assert_eq!(t.wait(p, Some(x), Some(9)), Wait::Running);
    assert_eq!(t.finish(y, 1), Some(9));
    assert_eq!(t.wait(p, Some(x), Some(9)), Wait::Running, "not y");
    assert_eq!(t.waiter(p), Some(9));
    assert_eq!(t.finish(x, 2), Some(9));
    assert_eq!(t.wait(p, Some(x), Some(9)), Wait::Finished(x, 2));
    assert_eq!(t.waiter(p), None);
}

#[test]
fn a_parent_that_finishes_takes_its_finished_children_and_orphans_the_rest() {
    let mut t = T::new();
    let p = add(&mut t, None);
    let (done, running) = (add(&mut t, Some(p)), add(&mut t, Some(p)));
    let grandchild = add(&mut t, Some(running));
    t.finish(done, 1);
    assert_eq!(t.wait(p, Some(running), Some(5)), Wait::Running);
    assert_eq!(t.finish(p, 0), None);
    assert_eq!(t.status(done), None, "invisible before it is collected");
    assert_eq!(drain(&mut t).len(), 1);
    assert_eq!(pids(&t), [p, running, grandchild]);
    assert_eq!(t.waiter(p), None);
    // The orphan goes when it ends, and takes no one to wake with it.
    assert_eq!(t.finish(running, 2), None);
    assert_eq!(drain(&mut t).len(), 1);
    assert_eq!(pids(&t), [p, grandchild]);
    t.finish(grandchild, 3);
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
            assert_eq!(t.finish(pid, 0), None);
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
    assert!(t.kill(a).is_some());
    assert!(t.killed(a));
    t.finish(a, 1);
    t.finish(a, 2);
    assert_eq!(t.status(a), Some(Some(1)));
    assert!(t.kill(a).is_none());
}

#[test]
fn a_full_table_refuses_and_pids_are_not_reused() {
    let mut t = T::new();
    let first = add(&mut t, None);
    for _ in 1..MAX_ENTRIES - KERNEL_ENTRIES {
        add(&mut t, Some(first));
    }
    // A process gets no more; the kernel does.
    assert!(t.is_full(Some(first)) && !t.is_full(None));
    assert_eq!(t.insert(Some(first), 41), Err((InsertError::Full, 41)));
    for _ in 0..KERNEL_ENTRIES {
        add(&mut t, None);
    }
    assert!(t.is_full(None));
    assert_eq!(t.insert(None, 42), Err((InsertError::Full, 42)));
    // A finished one still takes its place until removed.
    t.finish(2, 0);
    assert!(t.is_full(None));
    t.remove_child(first, 2).unwrap();
    assert_eq!(add(&mut t, None), MAX_ENTRIES as Pid + 1);
}

/// The same rules, written the obvious way.
#[derive(Default)]
struct Model {
    last: Pid,
    /// (pid, parent: `None` kernel, `Some(None)` nobody; status, killed)
    live: Vec<(Pid, Option<Option<Pid>>, Option<i32>, bool)>,
}

impl Model {
    fn finish(&mut self, pid: Pid, status: i32) {
        let Some(at) = self.live.iter().position(|e| e.0 == pid && e.2.is_none()) else {
            return;
        };
        self.live[at].2 = Some(status);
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
                let got = t.insert(parent, 0);
                let limit = MAX_ENTRIES - parent.map_or(0, |_| KERNEL_ENTRIES);
                if m.live.len() >= limit {
                    assert_eq!(got, Err((InsertError::Full, 0)), "step {step}");
                } else {
                    m.last += 1;
                    assert_eq!(got, Ok(m.last), "step {step}");
                    m.live.push((m.last, parent.map(Some), None, false));
                }
            }
            2 | 3 => {
                t.finish(a, step);
                m.finish(a, step);
                drain(&mut t);
            }
            4 => {
                let which = (random(2) == 0).then_some(b);
                let mine = |e: &&(Pid, Option<Option<Pid>>, Option<i32>, bool)| {
                    e.1 == Some(Some(a)) && which.is_none_or(|w| w == e.0)
                };
                let want = match m.live.iter().filter(mine).find(|e| e.2.is_some()) {
                    Some(e) => Wait::Finished(e.0, e.2.unwrap()),
                    None if m.live.iter().any(|e| mine(&e)) => Wait::Running,
                    None => Wait::NoChild,
                };
                assert_eq!(t.wait(a, which, Some(1)), want, "step {step}");
                if let Wait::Finished(child, _) = want {
                    assert!(t.remove_child(a, child).is_some());
                    m.live.retain(|e| e.0 != child);
                }
            }
            5 => {
                let want = m.live.iter_mut().find(|e| e.0 == a && e.2.is_none());
                assert_eq!(t.kill(a).is_some(), want.is_some(), "step {step}");
                if let Some(e) = want {
                    e.3 = true;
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
            assert_eq!(t.killed(e.0), e.3, "step {step}");
        }
    }
}
