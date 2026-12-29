//! Signals: single cases, then random interleavings against a plain model of the rules in
//! docs/design/threads-pipes-signals.md, P3.5.

use super::*;
use crate::tests::{begin_exec, insert};
use asked_tests::{Checked, Flag};
use signal::{Action, Change, Set, Signal};

use Signal::{ChildExit, Interrupt, Kill, Terminate};

type T = Checked<(), u32, usize, ()>;

/// The status of a process that a signal ended is this and the number.
const BY_SIGNAL: u32 = 1_000_000;

impl BySignal for u32 {
    fn by_signal(signal: Signal) -> Self {
        BY_SIGNAL + u32::from(signal.number())
    }
}

const HANDLER: Action = Action::Handler {
    entry: 0x1000,
    restorer: 0x2000,
};

fn only(signal: Signal) -> Set {
    Set::EMPTY.with(signal)
}

/// A child of `parent` with `n` threads that run, whose ids are `first`, `first + 1`, ...
fn process(t: &mut T, parent: Option<Pid>, first: usize, n: usize) -> (Pid, Vec<Key>) {
    let (pid, key) = insert(t, parent, (), ()).unwrap();
    let mut keys = vec![key];
    for _ in 1..n {
        keys.push(t.add(pid, key, (), 0, 64).unwrap());
    }
    for (i, &key) in keys.iter().enumerate() {
        assert_eq!(t.begin(key, first + i, Flag::default()), Some((pid, ())));
    }
    (pid, keys)
}

fn woken(t: &mut T) -> Vec<usize> {
    core::iter::from_fn(|| t.next_wake()).collect()
}

fn handler(signal: Signal, mask: Set) -> Next {
    Next::Handler {
        signal,
        entry: 0x1000,
        restorer: 0x2000,
        mask,
    }
}

#[test]
fn defaults() {
    for (signal, ends) in [
        (Interrupt, true),
        (Kill, true),
        (Terminate, true),
        (ChildExit, false),
    ] {
        let mut t = T::new();
        let (pid, keys) = process(&mut t, None, 0, 2);
        assert_eq!(t.send(pid, pid, Some(signal)), Ok(()));
        assert_eq!(woken(&mut t).len(), if ends { 2 } else { 0 });
        for &key in &keys {
            assert_eq!(
                t.next_signal(pid, key),
                if ends { Next::Leave } else { Next::Nothing }
            );
        }
        if ends {
            assert_eq!(t.leave(pid, keys[0], 0), Left::Others);
            assert_eq!(t.leave(pid, keys[1], 0), Left::Last(u32::by_signal(signal)));
        }
    }
}

#[test]
fn a_handled_signal_goes_to_one_thread_once() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 3);
    assert_eq!(t.set_action(pid, Interrupt, HANDLER), Some(Action::Default));
    t.change_mask(pid, keys[0], Change::Block(Set::ALL));
    for _ in 0..3 {
        assert_eq!(t.send(pid, pid, Some(Interrupt)), Ok(()));
    }
    assert_eq!(woken(&mut t), [1], "the first that does not block it");
    assert_eq!(t.next_signal(pid, keys[0]), Next::Nothing);
    // Whoever comes first takes it, also if it was not the one woken.
    assert_eq!(t.next_signal(pid, keys[2]), handler(Interrupt, Set::EMPTY));
    assert_eq!(t.next_signal(pid, keys[1]), Next::Nothing);
    // Inside its handler it waits, for another thread at once.
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert_eq!(t.next_signal(pid, keys[2]), Next::Nothing);
    assert_eq!(woken(&mut t), [1]);
    assert_eq!(t.next_signal(pid, keys[1]), handler(Interrupt, Set::EMPTY));
    // Now all block it. The return of a handler lets its thread take it again.
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert_eq!(woken(&mut t), []);
    let before = t.change_mask(pid, keys[2], Change::Replace(Set::EMPTY));
    assert_eq!(before, only(Interrupt));
    assert_eq!(woken(&mut t), [2]);
    assert_eq!(t.next_signal(pid, keys[2]), handler(Interrupt, Set::EMPTY));
}

#[test]
fn the_lowest_number_comes_first_and_each_round_blocks_one_more() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 1);
    let key = keys[0];
    let mut mask = Set::EMPTY;
    for signal in [ChildExit, Terminate, Interrupt] {
        t.set_action(pid, signal, HANDLER).unwrap();
        t.send(pid, pid, Some(signal)).unwrap();
    }
    for signal in [Interrupt, Terminate, ChildExit] {
        assert_eq!(t.next_signal(pid, key), handler(signal, mask));
        mask = mask.with(signal);
    }
    assert_eq!(t.next_signal(pid, key), Next::Nothing);
}

#[test]
fn a_blocked_signal_ends_the_process_once_a_thread_lets_it() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 2);
    for &key in &keys {
        t.change_mask(pid, key, Change::Block(Set::ALL));
    }
    t.send(pid, pid, Some(Terminate)).unwrap();
    assert_eq!(t.next_signal(pid, keys[0]), Next::Nothing);
    t.change_mask(pid, keys[1], Change::Unblock(only(Interrupt)));
    assert_eq!(t.next_signal(pid, keys[1]), Next::Nothing);
    t.change_mask(pid, keys[1], Change::Unblock(only(Terminate)));
    assert_eq!(woken(&mut t), [0, 1]);
    assert_eq!(t.next_signal(pid, keys[0]), Next::Leave);
}

#[test]
fn signal_9_is_neither_blocked_nor_handled() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 1);
    assert_eq!(t.set_action(pid, Kill, Action::Ignore), None);
    t.change_mask(pid, keys[0], Change::Block(Set::from_bits(u64::MAX)));
    t.send(pid, pid, Some(Kill)).unwrap();
    assert_eq!(t.next_signal(pid, keys[0]), Next::Leave);
    assert_eq!(t.leave(pid, keys[0], 0), Left::Last(BY_SIGNAL + 9));
}

#[test]
fn an_ignored_signal_is_dropped_when_sent_and_when_it_becomes_ignored() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 1);
    t.set_action(pid, Interrupt, Action::Ignore).unwrap();
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert_eq!(t.set_action(pid, Interrupt, HANDLER), Some(Action::Ignore));
    assert_eq!(t.next_signal(pid, keys[0]), Next::Nothing);
    t.change_mask(pid, keys[0], Change::Block(Set::ALL));
    t.set_action(pid, ChildExit, HANDLER).unwrap();
    for signal in [Interrupt, ChildExit] {
        t.send(pid, pid, Some(signal)).unwrap();
    }
    t.set_action(pid, Interrupt, Action::Ignore).unwrap();
    t.set_action(pid, ChildExit, Action::Default).unwrap();
    for signal in [Interrupt, ChildExit] {
        t.set_action(pid, signal, HANDLER).unwrap();
    }
    t.change_mask(pid, keys[0], Change::Unblock(Set::ALL));
    assert_eq!(t.next_signal(pid, keys[0]), Next::Nothing);
}

#[test]
fn another_thread_is_woken_when_the_chosen_one_goes_or_blocks_the_signal() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 4);
    t.set_action(pid, Interrupt, HANDLER).unwrap();
    // Not begun, and first in the list once the others have gone.
    let new = t.add(pid, keys[0], (), 0, 64).unwrap();
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert_eq!(woken(&mut t), [0]);
    t.change_mask(pid, keys[0], Change::Block(Set::ALL));
    assert_eq!(woken(&mut t), [1]);
    t.change_mask(pid, keys[2], Change::Block(Set::ALL));
    t.change_mask(pid, keys[3], Change::Block(Set::ALL));
    woken(&mut t);
    assert_eq!(t.leave(pid, keys[1], 0), Left::Others);
    assert_eq!(woken(&mut t), [], "the new one looks for itself");
    assert_eq!(t.cancel(pid, new), Some(()));
    t.change_mask(pid, keys[3], Change::Replace(Set::EMPTY));
    assert_eq!(woken(&mut t), [3]);
    // The chosen one had not begun, and never will.
    let new = t.add(pid, keys[3], (), 0, 64).unwrap();
    t.change_mask(pid, keys[3], Change::Block(Set::ALL));
    assert_eq!(woken(&mut t), []);
    t.change_mask(pid, keys[3], Change::Replace(Set::EMPTY));
    woken(&mut t);
    assert_eq!(t.cancel(pid, new), Some(()));
    assert_eq!(woken(&mut t), [3]);
}

#[test]
fn only_the_same_user_and_user_0_may_send_one() {
    let mut t = T::new();
    let (root, _) = process(&mut t, None, 0, 1);
    let user = |t: &mut T, user, thread| {
        let ids = Credentials::new(user, user, &[]).unwrap();
        let (pid, key) = t.insert_from_kernel(0, ids, (), ()).unwrap();
        t.begin(key, thread, Flag::default()).unwrap();
        (pid, key)
    };
    let (a, _) = user(&mut t, 1000, 1);
    let (b, b_keys) = process(&mut t, Some(a), 2, 1);
    let (other, other_key) = user(&mut t, 1001, 3);
    for (from, to, result) in [
        (a, a, Ok(())),
        (a, b, Ok(())),
        (b, a, Ok(())),
        (root, a, Ok(())),
        (root, other, Ok(())),
        (a, root, Err(SendError::NotAllowed)),
        (a, other, Err(SendError::NotAllowed)),
        (other, b, Err(SendError::NotAllowed)),
        (a, 99, Err(SendError::NoProcess)),
        (a, 0, Err(SendError::NoProcess)),
        (a, u64::MAX, Err(SendError::NoProcess)),
    ] {
        assert_eq!(t.send(from, to, None), result, "{from} {to}");
    }
    // Only asked.
    assert_eq!(t.next_signal(other, other_key), Next::Nothing);
    // A finished one is there until it is waited for, and keeps its user.
    assert_eq!(t.leave(b, b_keys[0], 5), Left::Last(5));
    assert_eq!(t.send(a, b, Some(Terminate)), Ok(()), "not published yet");
    assert!(t.finish(b));
    assert_eq!(t.send(a, b, Some(Kill)), Ok(()));
    assert_eq!(t.status(b), Some(Some(5)));
    assert_eq!(t.send(other, b, Some(Kill)), Err(SendError::NotAllowed));
    assert_eq!(t.send(other, other, Some(Kill)), Ok(()));
}

#[test]
fn what_a_new_process_and_a_new_thread_take_over() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 2);
    t.set_action(pid, Interrupt, HANDLER).unwrap();
    t.set_action(pid, Terminate, Action::Ignore).unwrap();
    t.change_mask(pid, keys[1], Change::Block(only(Interrupt)));
    t.change_mask(pid, keys[0], Change::Block(only(Interrupt).with(ChildExit)));
    t.send(pid, pid, Some(Interrupt)).unwrap();

    let (forked, key) = t.insert_forked(pid, keys[1], (), ()).unwrap();
    t.begin(key, 7, Flag::default());
    assert_eq!(
        t.change_mask(forked, key, Change::Unblock(Set::ALL)),
        only(Interrupt)
    );
    assert_eq!(t.next_signal(forked, key), Next::Nothing, "nothing waits");
    t.send(pid, forked, Some(Terminate)).unwrap();
    t.send(pid, forked, Some(Interrupt)).unwrap();
    assert_eq!(t.next_signal(forked, key), handler(Interrupt, Set::EMPTY));
    // The actions are its own from then on.
    t.set_action(forked, Terminate, HANDLER).unwrap();
    assert_eq!(
        t.set_action(pid, Terminate, Action::Ignore),
        Some(Action::Ignore)
    );

    let (spawned, key) = insert(&mut t, Some(pid), (), ()).unwrap();
    t.begin(key, 8, Flag::default());
    assert_eq!(
        t.change_mask(spawned, key, Change::Block(Set::EMPTY)),
        Set::EMPTY
    );
    assert_eq!(
        t.set_action(spawned, Terminate, HANDLER),
        Some(Action::Default)
    );

    let thread = t.add(pid, keys[0], (), 0, 64).unwrap();
    let mask = t.change_mask(pid, thread, Change::Block(Set::EMPTY));
    assert_eq!(mask, only(Interrupt).with(ChildExit));
}

#[test]
fn exec_forgets_handlers_and_keeps_the_mask_and_what_waits() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 2);
    t.set_action(pid, Interrupt, HANDLER).unwrap();
    t.set_action(pid, ChildExit, HANDLER).unwrap();
    t.set_action(pid, Terminate, Action::Ignore).unwrap();
    t.change_mask(pid, keys[0], Change::Block(Set::ALL));
    assert!(begin_exec(&mut t, pid, keys[0]));
    woken(&mut t);
    // The other one could take them, but it must leave.
    t.send(pid, pid, Some(Interrupt)).unwrap();
    t.send(pid, pid, Some(ChildExit)).unwrap();
    assert_eq!(woken(&mut t), []);
    assert_eq!(t.next_signal(pid, keys[1]), Next::Leave);
    assert_eq!(t.leave(pid, keys[1], 0), Left::Exec);
    assert_eq!(t.poll_exec(pid, keys[0]), Exec::Alone);
    assert_eq!(t.next_signal(pid, keys[0]), Next::Nothing);
    assert_eq!(t.entry(pid).unwrap().members.waiting(), only(Interrupt));
    assert_eq!(t.set_action(pid, Terminate, HANDLER), Some(Action::Ignore));
    t.change_mask(pid, keys[0], Change::Replace(Set::EMPTY));
    assert_eq!(t.next_signal(pid, keys[0]), Next::Leave);
    assert_eq!(t.leave(pid, keys[0], 0), Left::Last(BY_SIGNAL + 2));

    // A handler that is gone by the time the signal could be taken.
    let (pid, keys) = process(&mut t, None, 2, 1);
    t.set_action(pid, Terminate, HANDLER).unwrap();
    t.send(pid, pid, Some(Terminate)).unwrap();
    assert!(begin_exec(&mut t, pid, keys[0]));
    assert_eq!(t.poll_exec(pid, keys[0]), Exec::Alone);
    assert_eq!(t.next_signal(pid, keys[0]), Next::Leave);
}

#[test]
fn a_call_ends_only_for_the_thread_that_has_claimed_the_signal() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 3);
    t.set_action(pid, Interrupt, HANDLER).unwrap();
    t.set_action(pid, Terminate, HANDLER).unwrap();
    assert!(!t.interrupted(pid, keys[0]));
    t.change_mask(pid, keys[0], Change::Block(only(Interrupt)));
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert!(!t.interrupted(pid, keys[0]), "it blocks the signal");
    assert!(t.interrupted(pid, keys[1]));
    assert!(t.interrupted(pid, keys[1]), "still");
    assert!(!t.interrupted(pid, keys[2]), "one signal ends one call");
    assert_eq!(t.next_signal(pid, keys[2]), Next::Nothing);
    // A second one is for the thread that will not block it in a moment.
    woken(&mut t);
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert_eq!(woken(&mut t), [2]);
    // The one it claimed comes first, whatever its number.
    assert!(t.interrupted(pid, keys[2]));
    assert_eq!(t.next_signal(pid, keys[1]), handler(Interrupt, Set::EMPTY));
    assert_eq!(t.next_signal(pid, keys[1]), Next::Nothing);
    t.send(pid, pid, Some(Terminate)).unwrap();
    assert!(t.interrupted(pid, keys[0]));
    t.change_mask(pid, keys[0], Change::Replace(Set::EMPTY));
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert_eq!(t.next_signal(pid, keys[0]), handler(Terminate, Set::EMPTY));
    let both = only(Terminate);
    assert_eq!(t.next_signal(pid, keys[0]), handler(Interrupt, both));
    assert!(t.entry(pid).unwrap().members.waiting().is_empty());
    // Ignored ones never wait, and one whose default ends the process does so at once.
    t.set_action(pid, Terminate, Action::Default).unwrap();
    t.change_mask(pid, keys[1], Change::Replace(Set::EMPTY));
    t.send(pid, pid, Some(ChildExit)).unwrap();
    assert!(!t.interrupted(pid, keys[1]));
    t.send(pid, pid, Some(Terminate)).unwrap();
    assert!(t.interrupted(pid, keys[1]), "it must leave");
}

#[test]
fn a_claimed_signal_whose_action_changes() {
    for (action, next) in [
        (Action::Ignore, Next::Nothing),
        (Action::Default, Next::Leave),
        (HANDLER, handler(Interrupt, Set::EMPTY)),
    ] {
        let mut t = T::new();
        let (pid, keys) = process(&mut t, None, 0, 2);
        t.set_action(pid, Interrupt, HANDLER).unwrap();
        t.send(pid, pid, Some(Interrupt)).unwrap();
        assert!(t.interrupted(pid, keys[0]));
        woken(&mut t);
        t.set_action(pid, Interrupt, action).unwrap();
        assert_eq!(t.next_signal(pid, keys[0]), next);
        if next == Next::Leave {
            assert_eq!(woken(&mut t), [1], "the caller knows");
            assert_eq!(t.next_signal(pid, keys[1]), Next::Leave);
            t.leave(pid, keys[1], 0);
            assert_eq!(t.leave(pid, keys[0], 0), Left::Last(BY_SIGNAL + 2));
        } else {
            assert_eq!(t.next_signal(pid, keys[0]), Next::Nothing);
            assert!(!t.interrupted(pid, keys[0]));
        }
    }
}

#[test]
fn a_claimed_signal_goes_back_if_its_thread_leaves() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 3);
    t.set_action(pid, Interrupt, HANDLER).unwrap();
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert!(t.interrupted(pid, keys[0]));
    woken(&mut t);
    assert_eq!(t.leave(pid, keys[0], 0), Left::Others);
    let next = woken(&mut t)[0];
    assert!(t.interrupted(pid, keys[next]));
    // Driven out by `exec`: the new program gets it, and has no handler.
    let other = keys[3 - next];
    assert!(begin_exec(&mut t, pid, other));
    assert_eq!(t.next_signal(pid, keys[next]), Next::Leave);
    assert_eq!(t.leave(pid, keys[next], 0), Left::Exec);
    assert_eq!(t.entry(pid).unwrap().members.waiting(), only(Interrupt));
    assert_eq!(t.poll_exec(pid, other), Exec::Alone);
    assert_eq!(t.next_signal(pid, other), Next::Leave);
    assert_eq!(t.leave(pid, other, 0), Left::Last(BY_SIGNAL + 2));
}

#[test]
fn an_ended_child_is_told_with_its_status_there_and_found_first() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 1);
    let key = keys[0];
    let child = |t: &mut T| {
        let (child, keys) = process(t, Some(pid), 9, 1);
        (child, keys[0])
    };
    let end = |t: &mut T, (child, key): (Pid, Key)| {
        t.leave(child, key, 5);
        assert!(t.finish(child));
    };
    // At the default it interrupts nothing.
    let a = child(&mut t);
    assert_eq!(t.wait(pid, key, None, true), Wait::Running);
    end(&mut t, a);
    assert_eq!(woken(&mut t), [0]);
    assert!(!t.interrupted(pid, key));
    assert_eq!(t.wait(pid, key, None, true), Wait::Finished(a.0, 5));
    t.remove_child(pid, a.0);
    // With a handler: the child comes first, and the handler still runs.
    t.set_action(pid, ChildExit, HANDLER).unwrap();
    let (a, b) = (child(&mut t), child(&mut t));
    end(&mut t, a);
    assert_eq!(t.wait(pid, key, Some(b.0), false), Wait::Running);
    assert_eq!(t.wait(pid, key, None, true), Wait::Finished(a.0, 5));
    assert_eq!(t.wait(pid, key, None, true), Wait::Interrupted);
    assert!(!t.is_waiting(pid), "it does not sleep");
    assert_eq!(t.next_signal(pid, key), handler(ChildExit, Set::EMPTY));
    t.remove_child(pid, a.0);
    assert_eq!(t.wait(pid, key, None, true), Wait::Running);
    // Nobody is told of an orphan.
    assert_eq!(t.leave(pid, key, 0), Left::Last(0));
    assert!(t.finish(pid));
    end(&mut t, b);
}

#[test]
fn a_chosen_futex_waiter_is_not_interrupted() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 0, 1);
    let key = keys[0];
    t.set_action(pid, Interrupt, HANDLER).unwrap();
    assert!(t.futex_enter(pid, key, 64));
    assert_eq!(t.futex_state(pid, key), Futex::Waiting);
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert_eq!(t.futex_wake(pid, 64, 1), 1);
    assert_eq!(t.futex_state(pid, key), Futex::Chosen);
    assert_eq!(t.next_signal(pid, key), handler(Interrupt, Set::EMPTY));
    t.change_mask(pid, key, Change::Replace(Set::EMPTY));
    assert!(t.futex_enter(pid, key, 64));
    t.send(pid, pid, Some(Interrupt)).unwrap();
    assert_eq!(t.futex_state(pid, key), Futex::Interrupted);
    // Until it is off the queue it may still be chosen, and must say so.
    assert_eq!(t.futex_wake(pid, 64, 1), 1);
    assert!(t.futex_cancel(pid, key));
    assert_eq!(t.next_signal(pid, key), handler(Interrupt, Set::EMPTY));
}

/// A process of `job` with one thread, and a child, a grandchild and an orphan of its own.
fn family(t: &mut T, job: Job, first: usize) -> [(Pid, Key); 4] {
    let (pid, key) = t
        .insert_from_kernel(job, Credentials::ROOT, (), ())
        .unwrap();
    assert_eq!(t.begin(key, first, Flag::default()), Some((pid, ())));
    let (child, child_keys) = process(t, Some(pid), first + 1, 1);
    let (grandchild, keys) = process(t, Some(child), first + 2, 1);
    let (leaves, leaves_keys) = process(t, Some(pid), first + 3, 1);
    let (orphan, orphan_key) = t.insert_forked(leaves, leaves_keys[0], (), ()).unwrap();
    assert_eq!(
        t.begin(orphan_key, first + 4, Flag::default()),
        Some((orphan, ()))
    );
    assert_eq!(t.leave(leaves, leaves_keys[0], 0), Left::Last(0));
    assert!(t.finish(leaves));
    woken(t);
    [
        (pid, key),
        (child, child_keys[0]),
        (grandchild, keys[0]),
        (orphan, orphan_key),
    ]
}

fn ending(t: &T, pid: Pid) -> Option<u32> {
    t.entry(pid).unwrap().members.ending()
}

#[test]
fn a_job_is_signalled_with_all_its_descendants_and_nobody_else() {
    for signal in [Kill, Interrupt] {
        let mut t = T::new();
        let first = family(&mut t, 1, 10);
        let same = family(&mut t, 1, 20);
        let other = family(&mut t, 2, 30);
        let none = family(&mut t, 0, 40);
        assert_eq!(t.signal_job(0, signal), 0, "job 0 is none");
        assert_eq!(t.signal_job(3, signal), 0);
        // exec keeps the job.
        let (pid, key) = first[0];
        assert!(begin_exec(&mut t, pid, key));
        assert_eq!(t.poll_exec(pid, key), Exec::Alone);
        woken(&mut t);
        assert_eq!(t.signal_job(1, signal), 8);
        for (pid, key) in first.into_iter().chain(same) {
            assert_eq!(ending(&t, pid), Some(u32::by_signal(signal)));
            assert_eq!(t.next_signal(pid, key), Next::Leave);
            // The call it was in goes on for a while, and may be `fork` or `spawn`.
            let refused = Err((InsertError::ParentEnding, (), ()));
            assert_eq!(t.insert_forked(pid, key, (), ()), refused);
            assert_eq!(insert(&mut t, Some(pid), (), ()), refused);
        }
        let mut flagged = woken(&mut t);
        flagged.sort_unstable();
        assert_eq!(flagged, [10, 11, 12, 14, 20, 21, 22, 24]);
        for (pid, key) in other.into_iter().chain(none) {
            assert_eq!(ending(&t, pid), None);
            assert_eq!(t.next_signal(pid, key), Next::Nothing);
        }
    }
}

#[test]
fn a_job_that_handles_or_ignores_a_signal_goes_on() {
    let mut t = T::new();
    let [(handles, key), (ignores, other_key), (default, _), _] = family(&mut t, 7, 10);
    t.set_action(handles, Interrupt, HANDLER);
    t.set_action(ignores, Interrupt, Action::Ignore);
    assert_eq!(t.signal_job(7, Interrupt), 4);
    assert_eq!(ending(&t, default), Some(u32::by_signal(Interrupt)));
    // The handler has not run yet: a child made now comes after the signal and does not get it.
    let (child, child_key) = t.insert_forked(handles, key, (), ()).unwrap();
    t.begin(child_key, 50, Flag::default());
    assert_eq!(t.next_signal(child, child_key), Next::Nothing);
    assert_eq!(t.next_signal(handles, key), handler(Interrupt, Set::EMPTY));
    assert_eq!(t.next_signal(ignores, other_key), Next::Nothing);
    // Nothing keeps signal 9 out. The two that are ending count, as they still run.
    assert_eq!(t.signal_job(7, Kill), 5);
    for pid in [handles, ignores, child] {
        assert_eq!(ending(&t, pid), Some(u32::by_signal(Kill)));
    }
}

#[test]
fn a_process_that_is_ending_gets_no_child_whatever_ends_it() {
    let mut t = T::new();
    let (pid, keys) = process(&mut t, None, 1, 2);
    t.end(pid, 5, Some(keys[0])); // `exit` in the first thread, `fork` in the second
    let refused = Err((InsertError::ParentEnding, (), ()));
    assert_eq!(t.insert_forked(pid, keys[1], (), ()), refused);
    let before = t.len();
    for &key in &keys {
        t.leave(pid, key, 0);
    }
    assert_eq!(insert(&mut t, Some(pid), (), ()), refused);
    assert!(t.finish(pid));
    assert_eq!(insert(&mut t, Some(pid), (), ()), refused);
    assert_eq!(
        insert(&mut t, Some(pid + 1), (), ()),
        refused,
        "no such parent"
    );
    assert_eq!(t.len(), before, "nothing was added");
}

#[test]
fn the_kernel_signals_any_process() {
    let mut t = T::new();
    let [_, (child, _), _, (orphan, _)] = family(&mut t, 0, 10);
    for pid in [child, orphan] {
        assert!(t.send_from_kernel(pid, Terminate));
        assert_eq!(ending(&t, pid), Some(u32::by_signal(Terminate)));
    }
    assert!(!t.send_from_kernel(1 << 40, Kill));
}

/// A call that sleeps.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Call {
    /// It asks only whether it is interrupted, as a pipe or `sleep_ms` does.
    Sleep,
    Wait,
    Futex,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    New,
    User,
    /// On its way to EL0.
    Kernel,
    /// About to look whether it has anything to sleep for.
    Looks(Call),
    /// It has looked, and is about to sleep.
    SleepSoon(Call),
    Asleep(Call),
    /// In `fork` or, if not, in `spawn`, which take long before they add the child.
    Forks(bool),
    /// Interrupted, and still on the queue of the futex.
    GivesUp,
    ExecSoon,
    ExecAsleep,
    Last,
    Gone,
}

struct Thread {
    pid: Pid,
    key: Key,
    at: At,
    token: bool,
    mask: Set,
    /// The masks to go back to, of the handlers it is in.
    handlers: Vec<Set>,
    claimed: Option<Signal>,
    /// Its place among those that wait at the futex, until a waker chooses it.
    entered: Option<usize>,
}

/// What the table should hold for a process.
struct Process {
    pid: Pid,
    parent: Option<Pid>,
    actions: [Action; 3],
    waiting: Set,
    ending: Option<u32>,
    exec: Option<Key>,
    published: bool,
    /// Its parent has waited for it.
    removed: bool,
    job: Job,
    user: u32,
    kernels: bool,
}

impl Process {
    fn action(&mut self, signal: Signal) -> &mut Action {
        let at = Signal::CATCHABLE.iter().position(|&s| s == signal);
        &mut self.actions[at.unwrap()]
    }

    /// 0 for nothing, 1 for the end, 2 for a handler.
    fn effect(&mut self, signal: Signal) -> u8 {
        match *self.action(signal) {
            Action::Handler { .. } => 2,
            Action::Default if signal != ChildExit => 1,
            _ => 0,
        }
    }
}

#[derive(Default)]
struct Seen {
    sent: usize,
    taken: usize,
    nested: usize,
    ended: usize,
    execs: usize,
    refused: usize,
    by_a_mask: usize,
    claimed: usize,
    /// What became of the claimed ones.
    claims_taken: usize,
    claims_dropped: usize,
    claims_ended: usize,
    put_back: usize,
    left_last: usize,
    still_claimed: usize,
    /// Sent once more while a thread had claimed it.
    again: usize,
    children: usize,
    woken: usize,
    /// Signals to a job, how many processes they reached whose parent is another or has ended, and
    /// children refused to a process that is ending.
    jobs: usize,
    descendants: usize,
    orphans: usize,
    refused_children: usize,
}

struct World {
    t: T,
    threads: Vec<Thread>,
    processes: Vec<Process>,
    seed: u64,
    cause: u32,
    /// The last number of a job, and whether signal 9 was sent to that job.
    last_job: Job,
    job_ended: bool,
    seen: Seen,
}

impl World {
    fn random(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % n as u64) as usize
    }

    fn signal(&mut self) -> Signal {
        Signal::CATCHABLE[self.random(3)]
    }

    fn set(&mut self) -> Set {
        // Bits that are no signal are left out.
        Set::from_bits(self.random(1 << 20) as u64)
    }

    fn process(&mut self, pid: Pid) -> &mut Process {
        self.processes.iter_mut().find(|p| p.pid == pid).unwrap()
    }

    fn new_thread(&mut self, pid: Pid, key: Key, mask: Set) {
        self.threads.push(Thread {
            pid,
            key,
            at: At::New,
            token: false,
            mask,
            handlers: Vec::new(),
            claimed: None,
            entered: None,
        });
    }

    fn start(&mut self, parent: Option<Pid>, forker: Option<usize>) {
        let ending = parent.is_some_and(|p| self.process(p).ending.is_some());
        if self.t.len() >= 6 && !ending {
            return;
        }
        let mut actions = [Action::Default; 3];
        let mut mask = Set::EMPTY;
        let mut job = 0;
        let mut user = 0;
        let made = match forker {
            Some(tid) => {
                let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
                mask = self.threads[tid].mask;
                actions = self.process(pid).actions;
                self.t.insert_forked(pid, key, (), ())
            }
            None if parent.is_some() => insert(&mut self.t, parent, (), ()),
            None => {
                // Of no job, the first one of a job, or one more, as the shell starts them.
                match self.random(4) {
                    0 => {}
                    1 if self.last_job != 0 && !self.job_ended => job = self.last_job,
                    _ => {
                        self.last_job += 1;
                        self.job_ended = false;
                        job = self.last_job;
                    }
                }
                user = [0, 0, 1000, 1001][self.random(4)];
                let ids = Credentials::new(user, user, &[]).unwrap();
                self.t.insert_from_kernel(job, ids, (), ())
            }
        };
        if let Some(parent) = parent {
            job = self.process(parent).job;
            user = self.process(parent).user;
            if ending {
                self.seen.refused_children += 1;
                assert_eq!(made, Err((InsertError::ParentEnding, (), ())));
                return;
            }
        }
        let (pid, key) = made.unwrap();
        self.processes.push(Process {
            pid,
            parent: parent.filter(|&p| self.t.status(p) == Some(None)),
            actions,
            waiting: Set::EMPTY,
            ending: None,
            exec: None,
            published: false,
            removed: false,
            job,
            user,
            kernels: parent.is_none(),
        });
        self.new_thread(pid, key, mask);
    }

    /// The threads that may take `signal` by the rules.
    fn takers(&self, p: &Process, signal: Signal) -> Vec<usize> {
        let may = |t: &Thread| {
            t.pid == p.pid
                && !matches!(t.at, At::Gone | At::Last)
                && !t.mask.contains(signal)
                && t.claimed != Some(signal)
                && p.exec.is_none_or(|k| k == t.key)
        };
        (0..self.threads.len())
            .filter(|&i| may(&self.threads[i]))
            .collect()
    }

    /// Follows a change of process `pid` in the model and compares.
    fn settle(&mut self, pid: Pid) {
        for signal in Signal::CATCHABLE {
            let p = self.process(pid);
            if p.ending.is_some() || !p.waiting.contains(signal) {
                continue;
            }
            match p.effect(signal) {
                0 => p.waiting = p.waiting.without(signal),
                1 => {
                    let p = self.processes.iter().find(|p| p.pid == pid).unwrap();
                    if !self.takers(p, signal).is_empty() {
                        self.process(pid).ending = Some(u32::by_signal(signal));
                        self.seen.ended += 1;
                    }
                }
                _ => {}
            }
        }
        let p = self.processes.iter().find(|p| p.pid == pid).unwrap();
        if p.published {
            return;
        }
        let members = &self.t.entry(pid).unwrap().members;
        assert_eq!(members.ending(), p.ending);
        if p.ending.is_none() {
            assert_eq!(members.waiting(), p.waiting);
        }
    }

    fn must_leave(&self, tid: usize) -> bool {
        let t = &self.threads[tid];
        let p = self.processes.iter().find(|p| p.pid == t.pid).unwrap();
        p.ending.is_some() || p.exec.is_some_and(|k| k != t.key)
    }

    /// The rule: the process itself, its own user, or user 0.
    fn may_send(&self, from: Pid, pid: Pid) -> bool {
        let user = |pid| self.processes.iter().find(|p| p.pid == pid).unwrap().user;
        from == pid || user(from) == 0 || user(from) == user(pid)
    }

    fn send(&mut self, from: Pid, pid: Pid, signal: Option<Signal>) {
        let known = self.t.status(pid).is_some();
        let result = self.t.send(from, pid, signal);
        if !known {
            assert_eq!(result, Err(SendError::NoProcess));
            return;
        }
        if !self.may_send(from, pid) {
            self.seen.refused += 1;
            assert_eq!(result, Err(SendError::NotAllowed));
            return;
        }
        assert_eq!(result, Ok(()));
        if let Some(signal) = signal {
            self.reached(pid, signal);
        }
    }

    /// Signals the last job; signal 9 only now and then.
    fn signal_job(&mut self) {
        let job = self.last_job;
        let signal = match self.random(3) {
            0 => Kill,
            _ => self.signal(),
        };
        let of_job = |p: &&Process| job != 0 && p.job == job && !p.published;
        let members = self.processes.iter().filter(of_job);
        let orphan = |p: &&Process| !p.kernels && p.parent.is_none();
        self.seen.jobs += 1;
        self.seen.descendants += members.clone().filter(|p| p.parent.is_some()).count();
        self.seen.orphans += members.clone().filter(orphan).count();
        let members: Vec<Pid> = members.map(|p| p.pid).collect();
        assert_eq!(self.t.signal_job(job, signal), members.len());
        for pid in members {
            self.reached(pid, signal);
        }
        self.job_ended |= job != 0 && signal == Kill;
    }

    /// `signal` was sent to `pid`.
    fn reached(&mut self, pid: Pid, signal: Signal) {
        let p = self.process(pid);
        if p.published || p.ending.is_some() {
            return;
        }
        if signal == Kill {
            p.ending = Some(BY_SIGNAL + 9);
        } else {
            self.sent(pid, signal);
        }
        self.settle(pid);
    }

    /// `signal` waits at `pid` now.
    fn sent(&mut self, pid: Pid, signal: Signal) {
        let p = self.process(pid);
        let again = p.waiting.contains(signal);
        p.waiting = p.waiting.with(signal);
        self.seen.sent += usize::from(!again);
        let claims = |t: &Thread| t.pid == pid && t.claimed == Some(signal);
        self.seen.again += usize::from(self.threads.iter().any(claims));
    }

    fn wake_one(&mut self) -> bool {
        let Some(tid) = self.t.next_wake() else {
            return false;
        };
        let t = &mut self.threads[tid];
        t.at = match t.at {
            // The interrupt that `rouse` sends.
            At::User => At::Kernel,
            At::Asleep(call) => At::Looks(call),
            // Awake now, and it looks again before it sleeps.
            At::ExecAsleep => {
                t.token = true;
                At::ExecSoon
            }
            other => {
                t.token = !matches!(other, At::Gone | At::Last);
                other
            }
        };
        true
    }

    fn could_take(&self, tid: usize) -> bool {
        let t = &self.threads[tid];
        let p = self.processes.iter().find(|p| p.pid == t.pid).unwrap();
        p.waiting.iter().any(|s| !t.mask.contains(s))
    }

    /// Whether a call of the thread that would sleep now is to end instead. In the model it has
    /// claimed the signal then.
    fn interrupted(&mut self, tid: usize) -> bool {
        let (pid, mask) = (self.threads[tid].pid, self.threads[tid].mask);
        if self.must_leave(tid) || self.threads[tid].claimed.is_some() {
            return true;
        }
        let p = self.process(pid);
        let mut free = p.waiting.iter().filter(|&s| !mask.contains(s));
        let Some(signal) = free.next() else {
            return false;
        };
        assert_eq!(p.effect(signal), 2, "the others do not wait");
        p.waiting = p.waiting.without(signal);
        self.threads[tid].claimed = Some(signal);
        self.seen.claimed += 1;
        true
    }

    /// A call looks for what it waits for, and only then whether it is interrupted.
    fn look_in_call(&mut self, tid: usize, call: Call) {
        let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
        let leaving = self.must_leave(tid);
        self.threads[tid].at = match call {
            Call::Sleep => {
                let ends = self.t.interrupted(pid, key);
                assert_eq!(ends, self.interrupted(tid));
                if ends {
                    At::Kernel
                } else {
                    At::SleepSoon(call)
                }
            }
            Call::Futex => {
                let state = self.t.futex_state(pid, key);
                let want = if self.threads[tid].entered.is_none() {
                    Futex::Chosen
                } else if leaving {
                    Futex::Leaving
                } else if self.interrupted(tid) {
                    Futex::Interrupted
                } else {
                    Futex::Waiting
                };
                assert_eq!(state, want);
                match state {
                    Futex::Chosen => At::Kernel,
                    Futex::Waiting => At::SleepSoon(call),
                    _ => At::GivesUp,
                }
            }
            Call::Wait => {
                let found = self.t.wait(pid, key, None, true);
                let children = |p: &&Process| p.parent == Some(pid) && !p.removed;
                let mut children = self.processes.iter().filter(children);
                let some = children.clone().next().is_some();
                let finished = children.any(|p| p.published);
                match found {
                    Wait::Finished(child, status) => {
                        assert!(finished && !leaving);
                        assert!(self.t.remove_child(pid, child).is_some());
                        let child = self.process(child);
                        assert_eq!(child.ending, Some(status));
                        child.removed = true;
                        self.seen.children += 1;
                        At::Kernel
                    }
                    Wait::Leaving => {
                        assert!(leaving);
                        At::Kernel
                    }
                    Wait::NoChild => {
                        assert!(!some && !leaving);
                        At::Kernel
                    }
                    found => {
                        assert!(some && !finished && !leaving);
                        let ends = self.interrupted(tid);
                        assert_eq!(found == Wait::Interrupted, ends);
                        if ends {
                            At::Kernel
                        } else {
                            At::SleepSoon(call)
                        }
                    }
                }
            }
        };
        self.settle(pid);
    }

    /// Wakes those that wait at the futex, the first ones first.
    fn wake_futex(&mut self, pid: Pid, count: usize) {
        let mut waiting: Vec<(usize, usize)> = (0..self.threads.len())
            .filter(|&i| self.threads[i].pid == pid)
            .filter_map(|i| Some((self.threads[i].entered?, i)))
            .collect();
        waiting.sort_unstable();
        waiting.truncate(count);
        assert_eq!(self.t.futex_wake(pid, 64, count), waiting.len());
        for (_, i) in waiting {
            self.threads[i].entered = None;
        }
    }

    /// The step on the way to EL0 for a thread that has claimed `signal`; whether that was all.
    fn look_claimed(&mut self, tid: usize, signal: Signal, next: Next) -> bool {
        let pid = self.threads[tid].pid;
        self.threads[tid].claimed = None;
        match self.process(pid).effect(signal) {
            0 => {
                self.seen.claims_dropped += 1;
                return false;
            }
            1 => {
                assert_eq!(next, Next::Leave);
                self.process(pid).ending = Some(u32::by_signal(signal));
                self.seen.claims_ended += 1;
                self.leave(tid);
            }
            _ => {
                let t = &mut self.threads[tid];
                let mask = t.mask;
                t.handlers.push(mask);
                t.mask = mask.with(signal);
                self.seen.claims_taken += 1;
                self.seen.taken += 1;
                let Action::Handler { entry, restorer } = *self.process(pid).action(signal) else {
                    unreachable!()
                };
                let want = Next::Handler {
                    signal,
                    entry,
                    restorer,
                    mask,
                };
                assert_eq!(next, want, "the claimed one comes first");
                self.settle(pid);
            }
        }
        true
    }

    /// The table's one step on the way to EL0.
    fn look(&mut self, tid: usize) {
        let (pid, key, mask) = {
            let t = &self.threads[tid];
            (t.pid, t.key, t.mask)
        };
        let leaving = self.must_leave(tid);
        let next = self.t.next_signal(pid, key);
        if let Some(signal) = self.threads[tid].claimed.filter(|_| !leaving)
            && self.look_claimed(tid, signal, next)
        {
            return;
        }
        assert_eq!(next == Next::Leave, leaving, "whether to leave comes first");
        let first = self
            .process(pid)
            .waiting
            .iter()
            .find(|&s| !mask.contains(s));
        match next {
            Next::Leave => self.leave(tid),
            Next::Nothing => {
                assert_eq!(first, None, "a signal is left behind");
                self.threads[tid].at = At::User;
            }
            Next::Handler {
                signal,
                entry,
                restorer,
                mask: before,
            } => {
                assert_eq!(Some(signal), first, "taken twice, blocked or out of order");
                assert_eq!(before, mask);
                let p = self.process(pid);
                assert_eq!(*p.action(signal), Action::Handler { entry, restorer });
                p.waiting = p.waiting.without(signal);
                let t = &mut self.threads[tid];
                t.handlers.push(mask);
                t.mask = mask.with(signal);
                self.seen.nested += usize::from(t.handlers.len() > 1);
                self.seen.taken += 1;
                self.settle(pid);
            }
        }
    }

    fn change_mask(&mut self, tid: usize, change: Change) {
        let (pid, key, mask) = {
            let t = &self.threads[tid];
            (t.pid, t.key, t.mask)
        };
        let before = self.could_take(tid);
        assert_eq!(self.t.change_mask(pid, key, change), mask);
        self.threads[tid].mask = change.apply(mask);
        self.seen.by_a_mask += usize::from(!before && self.could_take(tid));
        self.settle(pid);
    }

    fn leave(&mut self, tid: usize) {
        let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
        self.cause += 1;
        let otherwise = self.cause;
        assert_eq!(self.threads[tid].entered, None, "still on a queue");
        let claimed = self.threads[tid].claimed.take();
        self.threads[tid].at = match self.t.leave(pid, key, otherwise) {
            Left::Last(status) => {
                self.seen.left_last += usize::from(claimed.is_some());
                assert_eq!(status, *self.process(pid).ending.get_or_insert(otherwise));
                At::Last
            }
            _ => {
                if let Some(signal) = claimed {
                    self.seen.put_back += 1;
                    let p = self.process(pid);
                    p.waiting = p.waiting.with(signal);
                }
                At::Gone
            }
        };
        self.settle(pid);
    }

    fn look_exec(&mut self, tid: usize) {
        let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
        self.threads[tid].at = match self.t.poll_exec(pid, key) {
            Exec::Wait => At::ExecSoon,
            Exec::Ended => At::Kernel,
            Exec::Alone => {
                self.seen.execs += 1;
                self.threads[tid].handlers.clear();
                let p = self.process(pid);
                p.exec = None;
                p.actions = p.actions.map(|a| match a {
                    Action::Ignore => a,
                    _ => Action::Default,
                });
                At::Kernel
            }
        };
        self.settle(pid);
    }

    fn step(&mut self, tid: usize) {
        let (pid, key, at) = {
            let t = &self.threads[tid];
            (t.pid, t.key, t.at)
        };
        match at {
            At::New => {
                assert_eq!(self.t.begin(key, tid, Flag::default()), Some((pid, ())));
                self.threads[tid].at = At::Kernel;
            }
            // Others get their turn between a claim and the way to EL0: that is what matters here.
            At::Kernel if self.threads[tid].claimed.is_some() && self.random(8) != 0 => {}
            At::Kernel => self.look(tid),
            At::User => self.call(tid),
            At::Looks(call) => self.look_in_call(tid, call),
            At::Forks(_) if self.random(4) != 0 => {}
            At::Forks(fork) => {
                self.start(Some(pid), fork.then_some(tid));
                self.threads[tid].at = At::Kernel;
            }
            At::SleepSoon(call) => {
                self.threads[tid].at = if core::mem::take(&mut self.threads[tid].token) {
                    At::Looks(call)
                } else {
                    At::Asleep(call)
                }
            }
            At::GivesUp => {
                let chosen = self.threads[tid].entered.take().is_none();
                assert_eq!(self.t.futex_cancel(pid, key), chosen);
                self.seen.woken += usize::from(chosen);
                self.threads[tid].at = At::Kernel;
            }
            At::ExecSoon => {
                if core::mem::take(&mut self.threads[tid].token) {
                    self.look_exec(tid);
                } else {
                    self.threads[tid].at = At::ExecAsleep;
                }
            }
            At::Last => {
                assert!(self.t.finish(pid));
                self.process(pid).published = true;
                let parent = self.process(pid).parent;
                if let Some(parent) = parent.filter(|&p| self.process(p).ending.is_none()) {
                    self.sent(parent, ChildExit);
                    self.settle(parent);
                }
                for p in &mut self.processes {
                    p.parent = p.parent.filter(|&parent| parent != pid);
                }
                while self.t.collect().is_some() {}
                self.threads[tid].at = At::Gone;
            }
            // Its time is over.
            At::Asleep(Call::Sleep) if self.random(4) == 0 => self.threads[tid].at = At::Kernel,
            At::Asleep(Call::Futex) if self.random(4) == 0 => self.threads[tid].at = At::GivesUp,
            At::Asleep(_) | At::ExecAsleep | At::Gone => {}
        }
    }

    fn set_action(&mut self, pid: Pid, signal: Signal, which: usize) {
        let action = match which {
            0 => Action::Default,
            1 => Action::Ignore,
            n => Action::Handler {
                entry: n as u64,
                restorer: 4,
            },
        };
        let before = *self.process(pid).action(signal);
        assert_eq!(self.t.set_action(pid, signal, action), Some(before));
        *self.process(pid).action(signal) = action;
        self.settle(pid);
    }

    fn call(&mut self, tid: usize) {
        let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
        self.threads[tid].at = At::Kernel;
        // Most programs begin by setting handlers: otherwise the first signals end them all.
        for signal in Signal::CATCHABLE {
            if *self.process(pid).action(signal) == Action::Default && self.random(3) != 0 {
                self.set_action(pid, signal, 2);
                return;
            }
        }
        match self.random(48) {
            0..=9 => {
                let known: Vec<Pid> = self.processes.iter().map(|p| p.pid).collect();
                let recent = known.len().min(8);
                let to = match self.random(3) {
                    0 => known[known.len() - 1 - self.random(recent)],
                    _ => pid,
                };
                let signal = self.signal();
                let signal = match self.random(100) {
                    0 => Some(Kill),
                    1 | 2 => None,
                    _ => Some(signal),
                };
                self.send(pid, to, signal);
            }
            10..=15 => {
                let set = self.set();
                let change = match self.random(3) {
                    0 => Change::Block(set),
                    1 => Change::Unblock(set),
                    _ => Change::Replace(set),
                };
                self.change_mask(tid, change);
            }
            16..=20 => {
                let signal = self.signal();
                let which = self.random(12);
                self.set_action(pid, signal, which);
            }
            // A handler returns, to the mask before it or one of the program's making.
            21..=27 => {
                if let Some(mask) = self.threads[tid].handlers.pop() {
                    let mask = if self.random(8) == 0 {
                        self.set()
                    } else {
                        mask
                    };
                    self.change_mask(tid, Change::Replace(mask));
                }
            }
            28..=31 | 40..=43 => {
                let call = [Call::Sleep, Call::Wait, Call::Futex][self.random(3)];
                if call == Call::Futex {
                    assert_eq!(self.t.futex_enter(pid, key, 64), !self.must_leave(tid));
                    if self.must_leave(tid) {
                        return;
                    }
                    self.cause += 1;
                    self.threads[tid].entered = Some(self.cause as usize);
                }
                self.threads[tid].at = At::Looks(call);
            }
            44 | 45 => {
                let count = 1 + self.random(2);
                self.wake_futex(pid, count);
            }
            32..=34 => {
                let mask = self.threads[tid].mask;
                if let Ok(new) = self.t.add(pid, key, (), 0, 5) {
                    if self.random(6) == 0 {
                        // Meanwhile it could be the one chosen for a signal.
                        self.send(pid, pid, Some(Interrupt));
                        assert_eq!(self.t.cancel(pid, new), Some(()));
                        // The model has not known it: a signal it alone could have taken.
                        self.settle(pid);
                    } else {
                        self.new_thread(pid, new, mask);
                    }
                }
            }
            35 if self.random(3) == 0 => self.leave(tid),
            36 | 37 => self.threads[tid].at = At::Forks(true),
            38 => self.threads[tid].at = At::Forks(false),
            _ if self.random(3) != 0 => {}
            _ => {
                if begin_exec(&mut self.t, pid, key) {
                    self.process(pid).exec = Some(key);
                    self.look_exec(tid);
                }
            }
        }
    }

    /// With all wake-ups delivered: whoever could take a waiting signal, some such thread is about
    /// to look.
    fn check(&mut self) {
        while self.wake_one() {}
        for e in &self.t.entries {
            let ended = e.job == self.last_job && self.job_ended;
            assert!(!ended || e.members.ending().is_some(), "{} escaped", e.pid);
        }
        for p in &self.processes {
            if p.ending.is_some() || p.published {
                continue;
            }
            for signal in p.waiting.iter() {
                let takers = self.takers(p, signal);
                let looks = |&i: &usize| !matches!(self.threads[i].at, At::User | At::Asleep(_));
                assert!(
                    takers.is_empty() || takers.iter().any(looks),
                    "{signal:?} waits and {takers:?} sleep on"
                );
            }
        }
        for (tid, t) in self.threads.iter().enumerate() {
            if matches!(t.at, At::User | At::Asleep(_) | At::ExecAsleep) {
                assert!(!self.must_leave(tid), "{tid} was not told to leave");
                assert_eq!(t.claimed, None, "{tid} keeps a signal");
            }
            match t.at {
                At::Asleep(Call::Futex) => assert!(t.entered.is_some(), "{tid} was chosen"),
                At::Asleep(Call::Wait) => assert!(
                    !self
                        .processes
                        .iter()
                        .any(|p| p.parent == Some(t.pid) && p.published && !p.removed),
                    "{tid} sleeps beside a finished child"
                ),
                _ => {}
            }
        }
    }
}

fn run(seed: u64) -> Seen {
    let mut w = World {
        t: T::new(),
        threads: Vec::new(),
        processes: Vec::new(),
        seed,
        cause: 0,
        last_job: 0,
        job_ended: false,
        seen: Seen::default(),
    };
    for step in 0..4000 {
        match w.random(32) {
            0 if w.t.is_empty() || w.random(4) == 0 => w.start(None, None),
            0 => {}
            1 if w.random(16) == 0 => w.signal_job(),
            1..=6 => {
                w.wake_one();
            }
            7 => {
                let pids: Vec<Pid> = w.processes.iter().map(|p| p.pid).collect();
                for pid in pids {
                    w.t.reap(pid);
                }
            }
            _ => {
                let live: Vec<usize> = (0..w.threads.len())
                    .filter(|&i| w.threads[i].at != At::Gone)
                    .collect();
                if !live.is_empty() {
                    let tid = live[w.random(live.len())];
                    w.step(tid);
                }
            }
        }
        if step % 8 == 0 {
            w.check();
        }
    }
    w.t.check();
    assert!(w.t.clear.get() > 1000, "the flags are hardly ever clear");
    w.seen.still_claimed = w.threads.iter().filter(|t| t.claimed.is_some()).count();
    w.seen
}

#[test]
fn random_interleavings_give_each_signal_to_one_thread_that_wants_it() {
    let mut sum = [0; 20];
    for seed in 1..400u64 {
        let s = run(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let seen = [
            s.sent,
            s.taken,
            s.nested,
            s.ended,
            s.execs,
            s.refused,
            s.by_a_mask,
            s.claimed,
            s.claims_taken,
            s.claims_dropped,
            s.claims_ended,
            s.put_back,
            s.left_last,
            s.again,
            s.children,
            s.woken,
            s.jobs,
            s.descendants,
            s.orphans,
            s.refused_children,
        ];
        assert!(s.taken <= s.sent + s.put_back);
        // None is lost: the rest is still claimed as the run stops.
        let done = s.claims_taken + s.claims_dropped + s.claims_ended + s.put_back + s.left_last;
        assert_eq!(done + s.still_claimed, s.claimed);
        for (sum, n) in sum.iter_mut().zip(seen) {
            *sum += n;
        }
    }
    let least = [
        8000, 6000, 2000, 50, 300, 2000, 1000, 1000, 800, 10, 1, 100, 5, 200, 200, 100, 1000, 300,
        40, 50,
    ];
    assert!(sum.iter().zip(least).all(|(&n, l)| n > l), "{sum:?}");
}
