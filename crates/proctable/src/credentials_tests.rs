//! The IDs of processes (docs/design/users-and-permissions.md, sections 1, 2 and 4).

use super::*;
use asked_tests::Flag;

type T = Table<(), i32, usize, (), Flag>;

/// Where a change of IDs comes among the two steps of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    BeforeTheLook,
    Between,
    After,
}

const WHEN: [When; 3] = [When::BeforeTheLook, When::Between, When::After];

fn ids(user: u32) -> Credentials {
    Credentials::new(user, user, &[]).unwrap()
}

/// A process the kernel starts for `user`, with the key of its first thread.
fn start(t: &mut T, user: u32) -> (Pid, Key) {
    t.insert_from_kernel(0, ids(user), (), ()).unwrap()
}

/// Another thread of `pid`.
fn thread(t: &mut T, pid: Pid, by: Key) -> Key {
    t.add(pid, by, (), 0, usize::MAX).unwrap()
}

fn user_of(t: &T, pid: Pid) -> u32 {
    t.credentials(pid).unwrap().0.user()
}

/// The thread `key` of `pid` gives up user 0.
fn drop_root(t: &mut T, pid: Pid, key: Key) {
    assert_eq!(t.set_credentials(pid, key, ids(1000)), Ok(()));
}

#[test]
fn a_spawn_is_wholly_before_a_change_or_starts_again() {
    for when in WHEN {
        let mut t = T::new();
        let (p, a) = start(&mut t, 0);
        let b = thread(&mut t, p, a);
        if when == When::BeforeTheLook {
            drop_root(&mut t, p, b);
        }
        let had = user_of(&t, p);
        let seen = t.credentials(p).unwrap().1;
        if when == When::Between {
            drop_root(&mut t, p, b);
        }
        let made = t.insert(p, seen, (), ());
        if when == When::Between {
            assert_eq!(made, Err((InsertError::Changed, (), ())));
            assert_eq!(t.len(), 1);
            continue;
        }
        let child = made.unwrap().0;
        assert_eq!(user_of(&t, child), had, "{when:?}");
        if when == When::After {
            drop_root(&mut t, p, b);
            assert_eq!(user_of(&t, child), 0, "it keeps what it got");
        }
    }
}

#[test]
fn a_fork_takes_the_ids_of_the_step_that_adds() {
    for before in [true, false] {
        let mut t = T::new();
        let (p, a) = start(&mut t, 0);
        if before {
            drop_root(&mut t, p, a);
        }
        let child = t.insert_forked(p, a, (), ()).unwrap().0;
        if !before {
            drop_root(&mut t, p, a);
        }
        assert_eq!(user_of(&t, child), if before { 1000 } else { 0 });
        let child_ids = t.credentials(child).unwrap().1;
        assert_eq!(child_ids, Changes(0), "its own count");
    }
}

#[test]
fn unchanged_says_whether_the_ids_changed_since_they_were_looked_at() {
    for when in WHEN {
        let mut t = T::new();
        let (p, a) = start(&mut t, 0);
        let b = thread(&mut t, p, a);
        if when == When::BeforeTheLook {
            drop_root(&mut t, p, b);
        }
        let seen = t.credentials(p).unwrap().1;
        if when == When::Between {
            drop_root(&mut t, p, b);
        }
        // Here the kernel adds the descriptor, or not.
        assert_eq!(t.unchanged(p, seen), when != When::Between, "{when:?}");
        if when == When::After {
            drop_root(&mut t, p, b);
            assert!(!t.unchanged(p, seen));
        }
    }
}

#[test]
fn an_exec_is_begun_with_the_ids_it_looked_at() {
    for when in WHEN {
        let mut t = T::new();
        let (p, a) = start(&mut t, 0);
        let b = thread(&mut t, p, a);
        if when == When::BeforeTheLook {
            drop_root(&mut t, p, b);
        }
        let seen = t.credentials(p).unwrap().1;
        if when == When::Between {
            drop_root(&mut t, p, b);
        }
        let got = t.begin_exec(p, a, seen);
        if when == When::Between {
            assert_eq!(got, BeginExec::Changed);
            assert_eq!(t.set_credentials(p, b, ids(0)), Err(SetError::NotAllowed));
            assert!(!t.must_leave(p, b), "nothing was begun");
            continue;
        }
        assert_eq!(got, BeginExec::Begun, "{when:?}");
        // No thread can change them until the exec is over.
        let before = t.credentials(p);
        assert_eq!(t.set_credentials(p, b, ids(1001)), Err(SetError::Leaving));
        assert_eq!(t.credentials(p), before);
    }
}

#[test]
fn leaving_comes_before_changed() {
    let mut t = T::new();
    let (p, a) = start(&mut t, 0);
    let b = thread(&mut t, p, a);
    let seen = t.credentials(p).unwrap().1;
    drop_root(&mut t, p, a);
    t.end(p, 1, None);
    assert_eq!(t.begin_exec(p, b, seen), BeginExec::Leaving);
    assert_eq!(
        t.insert(p, seen, (), ()),
        Err((InsertError::ParentEnding, (), ()))
    );
}

#[test]
fn a_change_and_a_new_thread_an_end_and_a_signal_in_both_orders() {
    for first in [true, false] {
        // A thread.
        let mut t = T::new();
        let (p, a) = start(&mut t, 0);
        if first {
            drop_root(&mut t, p, a);
        }
        let b = thread(&mut t, p, a);
        if !first {
            drop_root(&mut t, p, a);
        }
        assert_eq!(t.set_credentials(p, b, ids(0)), Err(SetError::NotAllowed));

        // The end of the process.
        let mut t = T::new();
        let (p, a) = start(&mut t, 0);
        if first {
            drop_root(&mut t, p, a);
            t.end(p, 1, None);
        } else {
            t.end(p, 1, None);
            assert_eq!(t.set_credentials(p, a, ids(1000)), Err(SetError::Leaving));
        }
        assert_eq!(user_of(&t, p), if first { 1000 } else { 0 });

        // A signal to a process that gives up user 0: the new IDs count.
        let mut t = T::new();
        let (p, a) = start(&mut t, 0);
        let (sender, _) = start(&mut t, 1000);
        if first {
            drop_root(&mut t, p, a);
        }
        let want = if first {
            Ok(())
        } else {
            Err(SendError::NotAllowed)
        };
        assert_eq!(t.send(sender, p, None), want);
        // And by it.
        let (other, _) = start(&mut t, 1001);
        let want = if first {
            Err(SendError::NotAllowed)
        } else {
            Ok(())
        };
        assert_eq!(t.send(p, other, None), want);
    }
}

#[test]
fn only_user_0_changes_ids_and_leaving_is_said_first() {
    let mut t = T::new();
    let (p, a) = start(&mut t, 1000);
    let b = thread(&mut t, p, a);
    let before = t.credentials(p);
    for new in [ids(1000), ids(0), ids(1001)] {
        assert_eq!(t.set_credentials(p, a, new), Err(SetError::NotAllowed));
    }
    assert_eq!(t.credentials(p), before, "IDs and count");
    let seen = t.credentials(p).unwrap().1;
    assert_eq!(t.begin_exec(p, a, seen), BeginExec::Begun);
    assert_eq!(t.set_credentials(p, b, ids(1000)), Err(SetError::Leaving));
    assert_eq!(t.set_credentials(99, a, ids(1000)), Err(SetError::Leaving));
    let (root, c) = start(&mut t, 0);
    assert_eq!(t.set_credentials(root, c, Credentials::ROOT), Ok(()));
    assert_eq!(t.credentials(root), Some((Credentials::ROOT, Changes(1))));
}

/// Ends the only thread of `pid` and publishes that.
fn finish(t: &mut T, pid: Pid, key: Key) {
    assert_eq!(t.leave(pid, key, 0), Left::Last(0));
    assert!(t.finish(pid));
}

const REFUSED: Result<(Pid, Key), (InsertError, (), ())> = Err((InsertError::UserLimit, (), ()));

#[test]
fn a_user_has_64_processes_the_finished_ones_included() {
    let mut t = T::new();
    let (p, _) = start(&mut t, 1000);
    let seen = t.credentials(p).unwrap().1;
    let (child, child_key) = t.insert(p, seen, (), ()).unwrap();
    let grandchild = t.insert_forked(child, child_key, (), ()).unwrap();
    for _ in 3..USER_PROCESSES {
        assert_eq!(t.may_insert(Some(p)), Ok(()));
        t.insert(p, seen, (), ()).unwrap();
    }
    assert_eq!(t.may_insert(Some(p)), Err(InsertError::UserLimit));
    assert_eq!(t.insert(p, seen, (), ()), REFUSED);
    // A finished one counts.
    finish(&mut t, child, child_key);
    assert_eq!(t.insert(p, seen, (), ()), REFUSED);
    // A dead one does not: it has nobody who could ask for it.
    finish(&mut t, grandchild.0, grandchild.1);
    assert_eq!(t.len(), USER_PROCESSES, "not collected");
    let made = t.insert(p, seen, (), ()).unwrap();
    assert_eq!(t.insert(p, seen, (), ()), REFUSED);
    // The kernel is not refused, and what it starts counts.
    start(&mut t, 1000);
    assert_eq!(t.may_insert(None), Ok(()));
    // Room again after a wait, once below the limit.
    assert!(t.remove(made.0).is_some());
    assert_eq!(t.insert(p, seen, (), ()), REFUSED);
    let key = t.entry(p).unwrap().members.keys()[0];
    assert_eq!(t.wait(p, key, Some(child), false), Wait::Finished(child, 0));
    assert!(t.remove_child(p, child).is_some());
    t.insert(p, seen, (), ()).unwrap();
}

#[test]
fn a_user_has_256_threads_over_all_its_processes() {
    let mut t = T::new();
    let processes: Vec<(Pid, Key)> = (0..4).map(|_| start(&mut t, 1000)).collect();
    for i in 4..USER_THREADS {
        let (pid, key) = processes[i % 4];
        thread(&mut t, pid, key);
    }
    let (p, a) = processes[0];
    assert_eq!(
        t.add(p, a, (), 0, usize::MAX),
        Err((AddError::UserLimit, ()))
    );
    // The limit of the process is said first.
    assert_eq!(t.add(p, a, (), 0, 1), Err((AddError::Limit, ())));
    // A new process brings a thread.
    assert_eq!(t.may_insert(Some(p)), Err(InsertError::UserLimit));
    assert_eq!(t.insert_forked(p, a, (), ()), REFUSED);
    // The kernel is not refused; another user and user 0 are not concerned.
    start(&mut t, 1000);
    let (q, b) = start(&mut t, 1001);
    thread(&mut t, q, b);
    let (r, c) = start(&mut t, 0);
    for _ in 0..=USER_THREADS {
        thread(&mut t, r, c);
    }
    // 257 now: one has to leave before there is room for one, then another.
    let (pid, key) = processes[1];
    let more = thread_keys(&t, pid);
    t.leave(pid, more[1], 0);
    assert_eq!(
        t.add(pid, key, (), 0, usize::MAX),
        Err((AddError::UserLimit, ()))
    );
    t.leave(pid, more[2], 0);
    thread(&mut t, pid, key);
    // A process that is ending says so.
    t.end(p, 1, None);
    assert_eq!(t.add(p, a, (), 0, usize::MAX), Err((AddError::Leaving, ())));
}

fn thread_keys(t: &T, pid: Pid) -> Vec<Key> {
    t.entry(pid).unwrap().members.keys()
}

#[test]
fn the_last_entries_are_for_user_0_and_then_the_kernel() {
    let mut t = T::new();
    let (root, c) = start(&mut t, 0);
    let users: Vec<(Pid, Key)> = (1000..1004).map(|u| start(&mut t, u)).collect();
    let ordinary = MAX_ENTRIES - KERNEL_ENTRIES - ROOT_ENTRIES;
    for i in t.len()..ordinary {
        let (pid, key) = users[i % 4];
        t.insert_forked(pid, key, (), ()).unwrap();
    }
    let (p, a) = users[0];
    let full = Err((InsertError::Full, (), ()));
    assert_eq!(t.may_insert(Some(p)), Err(InsertError::Full));
    assert_eq!(t.insert_forked(p, a, (), ()), full);
    while t.len() < MAX_ENTRIES - KERNEL_ENTRIES {
        t.insert_forked(root, c, (), ()).unwrap();
    }
    assert_eq!(t.may_insert(Some(root)), Err(InsertError::Full));
    assert_eq!(t.insert_forked(root, c, (), ()), full);
    while t.len() < MAX_ENTRIES {
        assert_eq!(t.may_insert(None), Ok(()));
        start(&mut t, 1000);
    }
    assert_eq!(t.may_insert(None), Err(InsertError::Full));
    assert_eq!(t.insert_from_kernel(0, Credentials::ROOT, (), ()), full);
}

#[test]
fn user_0_has_no_limit_of_a_user() {
    let mut t = T::new();
    let (root, c) = start(&mut t, 0);
    for _ in 0..2 * USER_PROCESSES {
        t.insert_forked(root, c, (), ()).unwrap();
    }
    for _ in 0..USER_THREADS {
        thread(&mut t, root, c);
    }
    assert_eq!(t.may_insert(Some(root)), Ok(()));
}

#[test]
fn two_users_are_counted_apart_and_a_change_is_not_refused_by_a_limit() {
    let mut t = T::new();
    let (p, a) = start(&mut t, 1000);
    let (q, b) = start(&mut t, 1001);
    let (root, c) = start(&mut t, 0);
    for _ in 1..USER_PROCESSES {
        t.insert_forked(p, a, (), ()).unwrap();
    }
    assert_eq!(t.insert_forked(p, a, (), ()), REFUSED);
    for _ in 1..USER_PROCESSES {
        t.insert_forked(q, b, (), ()).unwrap();
    }
    assert_eq!(t.insert_forked(q, b, (), ()), REFUSED);
    assert_eq!(t.set_credentials(root, c, ids(1000)), Ok(()));
    assert_eq!(t.may_insert(Some(root)), Err(InsertError::UserLimit));
    assert_eq!(t.insert_forked(root, c, (), ()), REFUSED);
    assert_eq!(t.insert_forked(p, a, (), ()), REFUSED);
}

#[test]
fn a_signal_to_a_user_reaches_its_running_processes_and_nobody_else() {
    let mut t = T::new();
    let (a, a_key) = start(&mut t, 1000);
    let (child, child_key) = t.insert_forked(a, a_key, (), ()).unwrap();
    let (done, done_key) = t.insert_forked(a, a_key, (), ()).unwrap();
    finish(&mut t, done, done_key);
    // One whose parent has ended, and which nobody waits for.
    let (parent, parent_key) = start(&mut t, 1000);
    let (orphan, orphan_key) = t.insert_forked(parent, parent_key, (), ()).unwrap();
    finish(&mut t, parent, parent_key);
    let (other, _) = start(&mut t, 1001);
    let (root, _) = start(&mut t, 0);
    assert_eq!(t.signal_user(1002, Signal::Kill), 0);
    assert_eq!(t.signal_user(1000, Signal::Kill), 3);
    for (pid, key) in [(a, a_key), (child, child_key), (orphan, orphan_key)] {
        assert!(t.must_leave(pid, key));
    }
    assert_eq!(
        t.insert_forked(a, a_key, (), ()),
        Err((InsertError::ParentEnding, (), ()))
    );
    for pid in [other, root] {
        assert_eq!(t.entry(pid).unwrap().members.ending(), None);
    }
    assert_eq!(t.status(done), Some(Some(0)));
}

#[test]
fn what_the_ids_add_to_an_entry() {
    assert_eq!(size_of::<(Credentials, Changes)>(), 88);
    assert_eq!(size_of::<Credentials>(), 76);
}
