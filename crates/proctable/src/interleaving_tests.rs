//! Random interleavings of what the threads of several processes, the kernel and the wakers do,
//! each step as the kernel makes it: one call of the table, then things outside its lock.

use super::*;
use crate::tests::{begin_exec, insert};
use asked_tests::{Checked, Flag};

const LIMIT: usize = 5;
const PROCESSES: usize = 12;
/// Futex addresses. Every process uses the same ones.
const ADDRESSES: u64 = 2;

type T = Checked<(), u32, usize, ()>;

#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    /// Made, and has not run yet.
    New,
    /// In the program: it passes the check on its next way there.
    User,
    /// In a system call that does not sleep, and has not looked whether to leave.
    Kernel,
    /// Told to sleep in `wait` for this child or any, and not asleep yet.
    WaitSoon(Option<Pid>),
    WaitAsleep(Option<Pid>),
    /// Reports this child.
    Taken(Pid),
    /// Has looked at the IDs to spawn a child, and has not added it. With the model's count of
    /// changes then.
    Spawns(Changes, u32),
    /// Has looked at the IDs for an `exec`, and has not begun it.
    Execs(Changes, u32),
    ExecSoon,
    ExecAsleep,
    /// Has entered the queue of this futex address, and has not compared the word.
    FutexEntered(u64),
    /// Told to sleep there, and not asleep yet.
    FutexSoon(u64),
    FutexAsleep(u64),
    /// Has left as the last one, and has not published that.
    Last,
    Gone,
}

struct Thread {
    pid: Pid,
    key: Key,
    at: At,
    /// A wake-up that came while it was awake.
    token: bool,
    /// Its place among all that ever entered a futex queue.
    entered: u64,
    /// A waker has counted it, and it has not returned yet.
    chosen: bool,
}

struct Process {
    pid: Pid,
    first_cause: Option<u32>,
    published: Option<u32>,
    kernels: bool,
    /// What the model says its IDs are, and how often they changed.
    ids: Credentials,
    changes: u32,
}

struct World {
    t: T,
    /// The index is the thread's id.
    threads: Vec<Thread>,
    processes: Vec<Process>,
    seed: u64,
    cause: u32,
    /// Children reported, each once.
    reported: Vec<Pid>,
    execs: usize,
    given_back: usize,
    /// The last place in a futex queue given out.
    entered: u64,
    /// Threads chosen by a futex waker, and those of them that returned "woken".
    chosen: usize,
    woken: usize,
    /// Those of them that found another value, or ran out of time, after they were chosen.
    late: usize,
    /// Children and `exec`s refused because the IDs had changed, changes made, and changes
    /// refused to an ordinary process.
    stale_spawns: usize,
    stale_execs: usize,
    changed: usize,
    refused_changes: usize,
    /// No process is started any more.
    closing: bool,
}

impl World {
    fn random(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % n as u64) as usize
    }

    fn process(&mut self, pid: Pid) -> &mut Process {
        self.processes.iter_mut().find(|p| p.pid == pid).unwrap()
    }

    /// User 0 or one of two ordinary users, with groups of any kind.
    fn random_ids(&mut self) -> Credentials {
        let user = [0, 0, 1000, 1001][self.random(4)];
        let groups = [self.random(3) as u32, self.random(3) as u32];
        let n = self.random(3);
        Credentials::new(user, self.random(3) as u32, &groups[..n]).unwrap()
    }

    /// The kernel starts a process.
    fn start(&mut self) {
        if self.closing || self.t.len() >= PROCESSES {
            return;
        }
        let ids = self.random_ids();
        let (pid, key) = self.t.insert_from_kernel(0, ids, (), ()).unwrap();
        self.add_process(pid, key, ids, true);
    }

    /// A thread of `pid` adds a child: it forks (`looked` is `None`), or spawns, having looked
    /// at the IDs before.
    fn add_child(&mut self, pid: Pid, key: Key, looked: Option<(Changes, u32)>) {
        if self.closing || self.t.len() >= PROCESSES {
            return;
        }
        let p = self.process(pid);
        let (ending, changes, ids) = (p.first_cause.is_some(), p.changes, p.ids);
        let made = match looked {
            Some((seen, _)) => self.t.insert(pid, seen, (), ()),
            None => self.t.insert_forked(pid, key, (), ()),
        };
        if ending {
            assert_eq!(made, Err((InsertError::ParentEnding, (), ())));
        } else if looked.is_some_and(|(_, then)| then != changes) {
            assert_eq!(made, Err((InsertError::Changed, (), ())));
            self.stale_spawns += 1;
        } else {
            let (child, child_key) = made.unwrap();
            assert_eq!(
                self.t.credentials(child).unwrap().0,
                ids,
                "not the parent's IDs"
            );
            self.add_process(child, child_key, ids, false);
        }
    }

    fn add_process(&mut self, pid: Pid, key: Key, ids: Credentials, kernels: bool) {
        self.processes.push(Process {
            pid,
            first_cause: None,
            published: None,
            kernels,
            ids,
            changes: 0,
        });
        self.new_thread(pid, key);
    }

    fn set_credentials(&mut self, pid: Pid, key: Key) {
        let new = self.random_ids();
        let leaving = self.t.must_leave(pid, key);
        let result = self.t.set_credentials(pid, key, new);
        let p = self.process(pid);
        if leaving {
            assert_eq!(result, Err(SetError::Leaving));
        } else if !p.ids.is_root() {
            assert_eq!(result, Err(SetError::NotAllowed));
            self.refused_changes += 1;
        } else {
            assert_eq!(result, Ok(()));
            p.ids = new;
            p.changes += 1;
            self.changed += 1;
        }
    }

    /// The IDs of every process are the model's. (Too few processes for the limits of a user:
    /// `credentials_tests` has those.)
    fn check_ids(&self) {
        for e in &self.t.entries {
            let p = self.processes.iter().find(|p| p.pid == e.pid).unwrap();
            assert_eq!(e.credentials, p.ids, "pid {}", e.pid);
            assert_eq!(e.changes.0, u64::from(p.changes), "pid {}", e.pid);
        }
    }

    fn new_thread(&mut self, pid: Pid, key: Key) {
        self.threads.push(Thread {
            pid,
            key,
            at: At::New,
            token: false,
            entered: 0,
            chosen: false,
        });
    }

    /// `end` with a cause of its own.
    fn end(&mut self, pid: Pid, by: Option<Key>) {
        self.cause += 1;
        let cause = self.cause;
        let first = self.t.end(pid, cause, by);
        let p = self.process(pid);
        let expected = p.published.is_none().then_some(p.first_cause.is_none());
        // A published process may be gone from the table, or be another thing's child.
        assert_eq!(first, expected);
        if first == Some(true) {
            p.first_cause = Some(cause);
        }
    }

    fn wake_one(&mut self) -> bool {
        let Some(tid) = self.t.next_wake() else {
            return false;
        };
        let thread = &mut self.threads[tid];
        match thread.at {
            At::WaitAsleep(which) => thread.at = At::WaitSoon(which),
            At::ExecAsleep => thread.at = At::ExecSoon,
            At::FutexAsleep(at) => thread.at = At::FutexSoon(at),
            At::Gone | At::Last => {}
            _ => thread.token = true,
        }
        // Awake now, but it has to look again before it may sleep: as `Kernel` for `wait`.
        if let At::WaitSoon(which) = thread.at {
            self.look(tid, which);
        } else if thread.at == At::ExecSoon {
            self.look_exec(tid);
        } else if let At::FutexSoon(at) = thread.at {
            self.look_futex(tid, at);
        }
        true
    }

    /// The thread stops waiting at a futex: whether it returns "woken".
    fn cancel_futex(&mut self, tid: usize) -> bool {
        let thread = &mut self.threads[tid];
        let chosen = self.t.futex_cancel(thread.pid, thread.key);
        assert_eq!(chosen, thread.chosen, "a wake lost or made up");
        thread.at = At::Kernel;
        thread.chosen = false;
        self.woken += usize::from(chosen);
        chosen
    }

    fn look_futex(&mut self, tid: usize, at: u64) {
        let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
        match self.t.futex_state(pid, key) {
            Futex::Chosen => assert!(self.cancel_futex(tid)),
            Futex::Leaving => {
                assert!(self.t.must_leave(pid, key));
                assert!(!self.cancel_futex(tid));
            }
            Futex::Waiting => {
                assert!(!self.t.must_leave(pid, key) && !self.threads[tid].chosen);
                self.threads[tid].at = At::FutexSoon(at);
            }
            Futex::Interrupted => panic!("there are no signals here"),
        }
    }

    /// A program wakes up to `count` threads that wait at `at`: those that entered first, and no
    /// others.
    fn wake_futex(&mut self, pid: Pid, at: u64, count: usize) {
        let mut waiting: Vec<(u64, usize)> = Vec::new();
        for (tid, t) in self.threads.iter().enumerate() {
            let there = [At::FutexEntered(at), At::FutexSoon(at), At::FutexAsleep(at)];
            if t.pid == pid && there.contains(&t.at) && !t.chosen {
                waiting.push((t.entered, tid));
            }
        }
        waiting.sort_unstable();
        waiting.truncate(count);
        assert_eq!(self.t.futex_wake(pid, at, count), waiting.len());
        self.chosen += waiting.len();
        for (_, tid) in waiting {
            self.threads[tid].chosen = true;
            let key = self.threads[tid].key;
            assert_eq!(self.t.futex_state(pid, key), Futex::Chosen);
        }
    }

    fn look(&mut self, tid: usize, which: Option<Pid>) {
        let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
        let leaving = self.t.must_leave(pid, key);
        let sleep = self.random(4) != 0;
        let found = self.t.wait(pid, key, which, sleep);
        assert_eq!(leaving, found == Wait::Leaving);
        self.threads[tid].at = match found {
            Wait::Finished(child, status) => {
                assert_eq!(self.process(child).published, Some(status));
                At::Taken(child)
            }
            Wait::Running if sleep => At::WaitSoon(which),
            _ => At::Kernel,
        };
    }

    fn look_exec(&mut self, tid: usize) {
        let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
        self.threads[tid].at = match self.t.poll_exec(pid, key) {
            Exec::Wait => At::ExecSoon,
            Exec::Ended => At::Kernel,
            Exec::Alone => {
                let others = self
                    .threads
                    .iter()
                    .filter(|t| t.pid == pid && !matches!(t.at, At::Gone | At::Last));
                assert_eq!(others.count(), 1, "exec went on beside others");
                self.execs += 1;
                At::Kernel
            }
        };
    }

    fn leave(&mut self, tid: usize) {
        let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
        self.cause += 1;
        let otherwise = self.cause;
        self.threads[tid].at = match self.t.leave(pid, key, otherwise) {
            Left::Last(status) => {
                let first = *self.process(pid).first_cause.get_or_insert(otherwise);
                assert_eq!(status, first, "not the first cause");
                At::Last
            }
            _ => At::Gone,
        };
    }

    /// One step of a thread that is awake.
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
            // The way back to the program.
            At::Kernel => {
                let leaves = self.t.must_leave(pid, key);
                let next = self.t.next_signal(pid, key);
                assert_eq!(next, if leaves { Next::Leave } else { Next::Nothing });
                if leaves {
                    self.leave(tid);
                } else {
                    self.threads[tid].at = At::User;
                }
            }
            At::User => self.call(tid),
            At::WaitSoon(which) => {
                if core::mem::take(&mut self.threads[tid].token) {
                    self.look(tid, which);
                } else {
                    self.threads[tid].at = At::WaitAsleep(which);
                }
            }
            At::Spawns(seen, then) => {
                self.threads[tid].at = At::Kernel;
                self.add_child(pid, key, Some((seen, then)));
            }
            At::Execs(seen, then) => {
                self.threads[tid].at = At::Kernel;
                let leaving = self.t.must_leave(pid, key);
                let stale = self.process(pid).changes != then;
                let got = self.t.begin_exec(pid, key, seen);
                if leaving {
                    assert_eq!(got, BeginExec::Leaving);
                } else if stale {
                    assert_eq!(got, BeginExec::Changed);
                    self.stale_execs += 1;
                } else {
                    assert_eq!(got, BeginExec::Begun);
                    self.look_exec(tid);
                }
            }
            At::ExecSoon => {
                if core::mem::take(&mut self.threads[tid].token) {
                    self.look_exec(tid);
                } else {
                    self.threads[tid].at = At::ExecAsleep;
                }
            }
            At::Taken(child) => {
                if self.random(4) == 0 {
                    self.t.give_back(pid, child);
                    self.given_back += 1;
                } else {
                    assert!(self.t.remove_child(pid, child).is_some());
                    assert!(!self.reported.contains(&child), "reported twice");
                    self.reported.push(child);
                }
                self.threads[tid].at = At::Kernel;
            }
            At::Last => {
                assert!(self.t.finish(pid));
                assert!(!self.t.finish(pid), "published twice");
                let p = self.process(pid);
                assert!(p.published.is_none());
                p.published = p.first_cause;
                while self.t.collect().is_some() {}
                self.threads[tid].at = At::Gone;
            }
            At::FutexEntered(at) => match self.random(4) {
                0 => self.late += usize::from(self.cancel_futex(tid)), // another value
                _ => self.look_futex(tid, at),
            },
            At::FutexSoon(at) => {
                if core::mem::take(&mut self.threads[tid].token) {
                    self.look_futex(tid, at);
                } else {
                    self.threads[tid].at = At::FutexAsleep(at);
                }
            }
            At::FutexAsleep(_) => {
                if self.random(8) == 0 {
                    self.late += usize::from(self.cancel_futex(tid)); // out of time
                }
            }
            At::WaitAsleep(_) | At::ExecAsleep | At::Gone => {}
        }
    }

    /// A program makes a system call.
    fn call(&mut self, tid: usize) {
        let (pid, key) = (self.threads[tid].pid, self.threads[tid].key);
        self.threads[tid].at = At::Kernel;
        match self.random(32) {
            0..=3 => {
                let others = self.t.members(pid);
                match self.t.add(pid, key, (), 4, LIMIT) {
                    Ok(key) if self.random(8) == 0 => {
                        assert!(self.t.cancel(pid, key).is_some());
                    }
                    Ok(key) => self.new_thread(pid, key),
                    Err((AddError::Limit, ())) => assert_eq!(others, LIMIT),
                    Err((why, ())) => {
                        assert_eq!(why, AddError::Leaving);
                        assert!(self.t.must_leave(pid, key));
                    }
                }
            }
            4..=6 => match self.random(3) {
                0 => self.add_child(pid, key, None),
                _ => {
                    let seen = self.t.credentials(pid).unwrap().1;
                    let then = self.process(pid).changes;
                    self.threads[tid].at = At::Spawns(seen, then);
                }
            },
            7..=11 => {
                let children: Vec<Pid> = self
                    .t
                    .entries
                    .iter()
                    .filter(|e| e.parent == Parent::Process(pid))
                    .map(|e| e.pid)
                    .collect();
                let which = (!children.is_empty() && self.random(2) == 0)
                    .then(|| children[self.random(children.len())]);
                self.look(tid, which);
            }
            12 => {
                let seen = self.t.credentials(pid).unwrap().1;
                let then = self.process(pid).changes;
                self.threads[tid].at = At::Execs(seen, then);
            }
            24..=31 => self.set_credentials(pid, key),
            13 | 14 => self.leave(tid),
            16..=19 => {
                let at = 4 * (1 + self.random(ADDRESSES as usize) as u64);
                let leaving = self.t.must_leave(pid, key);
                assert_eq!(self.t.futex_enter(pid, key, at), !leaving);
                if !leaving {
                    self.entered += 1;
                    self.threads[tid].entered = self.entered;
                    self.threads[tid].at = At::FutexEntered(at);
                }
            }
            20..=23 => {
                let at = 4 * (1 + self.random(ADDRESSES as usize) as u64);
                let count = self.random(4);
                self.wake_futex(pid, at, count);
            }
            _ => {
                self.end(pid, Some(key));
                self.leave(tid);
            }
        }
    }

    fn reap(&mut self) {
        for p in self.processes.iter().filter(|p| p.kernels) {
            if let Some((_, status)) = self.t.reap(p.pid) {
                assert_eq!(p.published, Some(status));
            }
        }
    }

    /// With all flags drained and nobody about to do anything, whoever sleeps has a reason to.
    fn check_sleepers(&mut self) {
        while self.wake_one() {}
        for (tid, thread) in self.threads.iter().enumerate() {
            let which = match thread.at {
                At::WaitAsleep(which) => which,
                At::ExecAsleep => {
                    assert!(!thread.token);
                    assert!(
                        !self.t.must_leave(thread.pid, thread.key),
                        "{tid} sleeps on"
                    );
                    assert!(self.t.members(thread.pid) > 1, "{tid} waits for nobody");
                    continue;
                }
                At::FutexAsleep(_) => {
                    assert!(!thread.token && !thread.chosen, "{tid} sleeps on");
                    assert!(
                        !self.t.must_leave(thread.pid, thread.key),
                        "{tid} sleeps on"
                    );
                    continue;
                }
                _ => continue,
            };
            assert!(
                !self.t.must_leave(thread.pid, thread.key),
                "{tid} sleeps on"
            );
            let mut mine = self.t.entries.iter().filter(|e| {
                e.parent == Parent::Process(thread.pid) && which.is_none_or(|w| w == e.pid)
            });
            assert!(mine.clone().next().is_some(), "{tid} has no child");
            assert!(
                mine.all(|e| e.taken || e.state == State::Running),
                "{tid} was not told of a finished child"
            );
        }
    }
}

fn run(seed: u64) -> [usize; 10] {
    let mut w = World {
        t: T::new(),
        threads: Vec::new(),
        processes: Vec::new(),
        seed,
        cause: 0,
        reported: Vec::new(),
        execs: 0,
        given_back: 0,
        entered: 0,
        chosen: 0,
        woken: 0,
        late: 0,
        closing: false,
        stale_spawns: 0,
        stale_execs: 0,
        changed: 0,
        refused_changes: 0,
    };
    for step in 0..3000 {
        match w.random(64) {
            0 | 1 => w.start(),
            2 => {
                let pids: Vec<Pid> = w.t.iter().map(|(pid, _, _)| pid).collect();
                if !pids.is_empty() {
                    let pid = pids[w.random(pids.len())];
                    w.end(pid, None); // a kill
                }
            }
            3 => w.reap(),
            4..=15 => {
                w.wake_one();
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
        w.check_ids();
        if step % 16 == 0 {
            w.check_sleepers();
        }
    }
    assert!(w.t.clear.get() > 1000, "the flags are hardly ever clear");
    // Everything is killed: all must go, by the wake-ups alone.
    w.closing = true;
    let pids: Vec<Pid> = w.processes.iter().map(|p| p.pid).collect();
    for pid in pids {
        if w.t.status(pid) == Some(None) {
            w.end(pid, None);
        }
    }
    for _ in 0..50 {
        while w.wake_one() {}
        for tid in 0..w.threads.len() {
            w.step(tid);
        }
    }
    w.reap();
    assert!(w.threads.iter().all(|t| t.at == At::Gone), "a thread stays");
    assert!(w.t.is_empty(), "an entry stays");
    for p in &w.processes {
        assert!(p.published.is_some() && p.published == p.first_cause);
    }
    assert_eq!(w.chosen, w.woken, "a futex wake was lost");
    [
        w.reported.len(),
        w.execs,
        w.given_back,
        w.entered as usize,
        w.woken,
        w.late,
        w.stale_spawns,
        w.stale_execs,
        w.changed,
        w.refused_changes,
    ]
}

#[test]
fn random_interleavings_end_every_process_once() {
    let mut seen = [0; 10];
    for seed in 1..80u64 {
        for (sum, n) in seen
            .iter_mut()
            .zip(run(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)))
        {
            *sum += n;
        }
    }
    let least = [500, 500, 100, 5000, 300, 15, 5, 5, 500, 2000];
    assert!(seen.iter().zip(least).all(|(&n, l)| n > l), "{seen:?}");
}

/// A process with `n` threads that run; their ids are 0, 1, ...
fn process(n: usize) -> (T, Pid, Vec<Key>) {
    let mut t = T::new();
    let (pid, first) = insert(&mut t, None, (), ()).unwrap();
    let mut keys = vec![first];
    for i in 1..n {
        keys.push(t.add(pid, first, (), 4 * i as u64, 64).unwrap());
    }
    for (i, &key) in keys.iter().enumerate() {
        assert_eq!(t.begin(key, i, Flag::default()), Some((pid, ())));
    }
    (t, pid, keys)
}

fn woken(t: &mut T) -> Vec<usize> {
    core::iter::from_fn(|| t.next_wake()).collect()
}

#[test]
fn the_first_cause_wins_and_the_last_thread_gets_it() {
    let (mut t, pid, keys) = process(3);
    assert_eq!(t.end(pid, 7, Some(keys[1])), Some(true));
    assert_eq!(woken(&mut t), [0, 2]);
    assert_eq!(t.end(pid, 8, Some(keys[0])), Some(false));
    assert_eq!(t.add(pid, keys[0], (), 0, 64), Err((AddError::Leaving, ())));
    assert!(!begin_exec(&mut t, pid, keys[2]));
    assert_eq!(t.leave(pid, keys[1], 0), Left::Others);
    assert_eq!(t.leave(pid, keys[0], 0), Left::Others);
    assert!(!t.finish(pid));
    assert_eq!(t.leave(pid, keys[2], 0), Left::Last(7));
    // Too late: the last one has the status already.
    assert_eq!(t.end(pid, 9, None), Some(false));
    assert!(t.finish(pid));
    assert_eq!(t.reap(pid), Some(((), 7)));
}

#[test]
fn the_end_of_the_last_thread_is_an_end_without_a_cause() {
    let (mut t, pid, keys) = process(2);
    assert_eq!(t.tid_address(pid, keys[1]), 4);
    assert_eq!(t.leave(pid, keys[0], 5), Left::Others);
    assert!(!t.must_leave(pid, keys[1]));
    assert_eq!(t.leave(pid, keys[1], 5), Left::Last(5));
    assert!(t.finish(pid));
}

#[test]
fn exec_waits_for_the_others_and_a_second_one_loses() {
    let (mut t, pid, keys) = process(3);
    assert!(begin_exec(&mut t, pid, keys[1]));
    assert!(!begin_exec(&mut t, pid, keys[2]));
    assert_eq!(woken(&mut t), [0, 2]);
    assert_eq!(t.add(pid, keys[0], (), 0, 64), Err((AddError::Leaving, ())));
    assert!(t.must_leave(pid, keys[0]) && !t.must_leave(pid, keys[1]));
    assert_eq!(t.poll_exec(pid, keys[1]), Exec::Wait);
    assert_eq!(t.leave(pid, keys[0], 0), Left::Others);
    assert_eq!(t.leave(pid, keys[2], 0), Left::Exec);
    assert_eq!(woken(&mut t), [1]);
    assert_eq!(t.poll_exec(pid, keys[1]), Exec::Alone);
    assert_eq!(t.tid_address(pid, keys[1]), 0, "forgotten");
    // It goes on as an ordinary process.
    assert!(t.add(pid, keys[0], (), 0, 64).is_ok());
}

#[test]
fn a_kill_beats_an_exec_that_waits() {
    let (mut t, pid, keys) = process(2);
    assert!(begin_exec(&mut t, pid, keys[0]));
    t.end(pid, 9, None);
    assert_eq!(woken(&mut t), [0, 1]);
    assert_eq!(t.poll_exec(pid, keys[0]), Exec::Ended);
    assert_eq!(t.leave(pid, keys[0], 0), Left::Others);
    assert_eq!(t.leave(pid, keys[1], 0), Left::Last(9));
}

#[test]
fn a_thread_that_has_not_run_looks_for_itself() {
    let (mut t, pid, keys) = process(1);
    let key = t.add(pid, keys[0], (), 0, 64).unwrap();
    t.end(pid, 9, None);
    assert_eq!(woken(&mut t), [0]);
    assert_eq!(t.begin(key, 1, Flag::default()), Some((pid, ())));
    assert!(t.must_leave(pid, key));
    assert!(t.begin(key, 1, Flag::default()).is_none(), "begun already");
}

#[test]
fn a_taken_child_is_found_by_one_and_both_outcomes_wake_the_others() {
    let (mut t, pid, keys) = process(3);
    let (child, only) = insert(&mut t, Some(pid), (), ()).unwrap();
    for &key in &keys {
        assert_eq!(t.wait(pid, key, None, true), Wait::Running);
    }
    assert_eq!(t.leave(child, only, 3), Left::Last(3));
    assert!(t.finish(child));
    assert_eq!(woken(&mut t), [0, 1, 2]);
    assert!(!t.is_waiting(pid));
    assert_eq!(t.wait(pid, keys[0], None, true), Wait::Finished(child, 3));
    assert_eq!(t.wait(pid, keys[1], Some(child), true), Wait::Running);
    assert_eq!(t.wait(pid, keys[2], None, false), Wait::Running);
    t.give_back(pid, child);
    assert_eq!(woken(&mut t), [1], "only who sleeps");
    assert_eq!(t.wait(pid, keys[1], None, true), Wait::Finished(child, 3));
    assert_eq!(t.wait(pid, keys[0], None, true), Wait::Running);
    assert_eq!(t.remove_child(pid, child), Some(()));
    assert_eq!(woken(&mut t), [0]);
    assert_eq!(t.wait(pid, keys[0], None, true), Wait::NoChild);
}

#[test]
fn the_limit_counts_members_until_they_leave() {
    let (mut t, pid, keys) = process(4);
    assert_eq!(t.add(pid, keys[0], (), 0, 4), Err((AddError::Limit, ())));
    assert_eq!(t.leave(pid, keys[3], 0), Left::Others);
    let key = t.add(pid, keys[0], (), 0, 4).unwrap();
    assert!(t.cancel(pid, key).is_some());
    assert_eq!(t.members(pid), 3);
}

#[test]
fn a_futex_wakes_the_longest_waiting_at_that_address_only() {
    let (mut t, pid, keys) = process(6);
    let (other, only) = insert(&mut t, None, (), ()).unwrap();
    assert_eq!(t.begin(only, 9, Flag::default()), Some((other, ())));
    assert!(t.futex_enter(other, only, 8));
    // Not in the order of the list.
    for i in [3, 1, 4, 0] {
        assert!(t.futex_enter(pid, keys[i], 8));
    }
    assert!(t.futex_enter(pid, keys[2], 12));
    assert_eq!(t.futex_wake(pid, 8, 0), 0);
    assert_eq!(t.futex_wake(pid, 16, 9), 0);
    assert_eq!(woken(&mut t), []);
    assert_eq!(t.futex_wake(pid, 8, 2), 2);
    assert_eq!(woken(&mut t), [1, 3]);
    assert_eq!(t.futex_state(pid, keys[3]), Futex::Chosen);
    assert_eq!(t.futex_state(pid, keys[4]), Futex::Waiting);
    // One that comes back is last in the order, whatever its place in the list.
    assert!(t.futex_enter(pid, keys[1], 8));
    assert_eq!(t.leave(pid, keys[5], 0), Left::Others);
    assert_eq!(t.futex_wake(pid, 8, 1), 1);
    assert_eq!(woken(&mut t), [4]);
    assert_eq!(t.futex_wake(pid, 8, usize::MAX), 2);
    assert_eq!(woken(&mut t), [0, 1]);
    assert_eq!(t.futex_wake(pid, 8, usize::MAX), 0);
    assert_eq!(t.futex_state(pid, keys[2]), Futex::Waiting);
    assert_eq!(t.futex_state(other, only), Futex::Waiting);
}

#[test]
fn a_futex_waiter_that_gives_up_knows_whether_it_was_chosen() {
    let (mut t, pid, keys) = process(2);
    assert!(t.futex_enter(pid, keys[0], 8));
    assert!(!t.futex_cancel(pid, keys[0]));
    assert_eq!(t.futex_wake(pid, 8, 1), 0, "it waits no more");
    assert!(t.futex_enter(pid, keys[0], 8));
    assert_eq!(t.futex_wake(pid, 8, 1), 1);
    assert!(t.futex_cancel(pid, keys[0]));
    // `wait` has a flag of its own.
    let (_, _) = insert(&mut t, Some(pid), (), ()).unwrap();
    assert!(t.futex_enter(pid, keys[0], 8));
    assert_eq!(t.wait(pid, keys[1], None, true), Wait::Running);
    woken(&mut t);
    assert_eq!(t.futex_wake(pid, 8, 9), 1);
    assert!(t.is_waiting(pid));
}

#[test]
fn a_futex_waiter_is_told_to_leave_and_leaves_no_record() {
    let (mut t, pid, keys) = process(3);
    assert!(t.futex_enter(pid, keys[0], 8));
    assert!(t.futex_enter(pid, keys[1], 8));
    assert_eq!(t.futex_wake(pid, 8, 1), 1);
    woken(&mut t);
    assert!(begin_exec(&mut t, pid, keys[2]));
    assert_eq!(woken(&mut t), [0, 1]);
    assert_eq!(t.futex_state(pid, keys[0]), Futex::Chosen);
    assert_eq!(t.futex_state(pid, keys[1]), Futex::Leaving);
    assert!(!t.futex_enter(pid, keys[0], 8));
    // One leaves without giving up its place first.
    assert_eq!(t.leave(pid, keys[1], 0), Left::Others);
    assert_eq!(t.leave(pid, keys[0], 0), Left::Exec);
    assert_eq!(t.poll_exec(pid, keys[2]), Exec::Alone);
    assert_eq!(t.entry(pid).unwrap().members.futex_waiters(), 0);
    assert_eq!(t.futex_wake(pid, 8, 9), 0);
    t.end(pid, 9, None);
    assert!(!t.futex_enter(pid, keys[2], 8));
}
