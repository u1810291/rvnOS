//! Users and IDs (kernel/src/fstest/user.rs starts it, as user 0; keep the modes in sync). Every
//! mode exits with 0, or with the number of the first check that failed.
//!
//! ids THREADS MANY: every result of get_ids and set_ids; THREADS 0 leaves out what needs
//! threads, MANY 1 says that there is more than one CPU. again CALL: open, spawn or exec while
//! another thread changes the IDs. inherit: what descriptors do over set_ids, fork, spawn and exec, and close_from. drop FORM
//! ROUNDS: a child is made at the moment its parent gives up user 0, by fork or spawn. signal: who
//! may signal whom. limit THREADS: the processes and threads of one user. table: users fill the
//! table up to its reserve, and wait for signal 15 to leave it. same, inherited, kept and check are
//! the programs it starts.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use ulib::mem::Mapping;
use ulib::signal::{ALL, CHILD_EXIT, INTERRUPT, KILL, TERMINATE};
use ulib::{eprintln, println, signal as sig, sys, thread};

#[macro_use]
#[path = "../signals.rs"]
mod signals;
use signals::*;

ulib::entry!(main);

/// Addresses with nothing mapped, and of the kernel.
const UNMAPPED: u64 = ulib::fb::BASE;
const KERNEL: u64 = 0xffff_0000_0040_0000;
const ROOT: sys::Ids = [0; 20];
/// The IDs `ids` drops to: user, group and two further groups.
const DROPPED: sys::Ids = ids(1000, 1001, &[5, 6]);
const STACK: u64 = 64 << 10;
/// Processes and threads of one ordinary user (crates/proctable).
const USER_PROCESSES: u64 = 64;
const USER_THREADS: u64 = 256;
/// Table entries only user 0 may use beside the kernel.
const ROOT_ENTRIES: u64 = 16;

const fn ids(user: u32, group: u32, groups: &[u32]) -> sys::Ids {
    let mut ids = [0; 20];
    ids[0] = user;
    ids[1] = group;
    ids[2] = groups.len() as u32;
    let mut i = 0;
    while i < groups.len() {
        ids[4 + i] = groups[i];
        i += 1;
    }
    ids
}

fn main() -> i64 {
    let mut args = ulib::args().skip(1);
    let mode = args.next();
    match mode {
        Some(b"ids") => {
            let threads = args.next() != Some(b"0");
            MANY_CPUS.store(u32::from(args.next() == Some(b"1")), Ordering::Relaxed);
            all_of(&[bad_arguments, round_trip, no_way_back]).max(if threads {
                all_of(&[same_for_threads, one_copy])
            } else {
                0
            })
        }
        Some(b"again") => match args.next() {
            Some(b"open") => opens_again(),
            Some(b"spawn") => spawns_again(),
            Some(b"exec") => execs_again(),
            _ => 99,
        },
        Some(b"inherit") => inherit(),
        Some(b"drop") => {
            let form = args.next();
            let rounds = args.next().and_then(ulib::decimal).unwrap_or(0);
            dropping(form == Some(b"spawn"), rounds)
        }
        Some(b"signal") => signal(),
        Some(b"limit") => {
            let threads = args.next() != Some(b"0");
            let processes = all_of(&[processes_of_one, forking_at_once]);
            if processes == 0 && threads {
                threads_of_one()
            } else {
                processes
            }
        }
        Some(b"table") => table(),
        Some(b"same") => same(),
        Some(b"inherited") => inherited(),
        Some(b"kept") => kept(),
        Some(b"check") => check_spawned(),
        _ => 99,
    }
}

fn current() -> sys::Ids {
    let mut ids = [u32::MAX; 20];
    sys::get_ids(&mut ids);
    ids
}

fn bad_arguments() -> i64 {
    expect!(10, current(), ROOT);
    let Ok(page) = Mapping::new(4096) else {
        return 11;
    };
    // The record begins in the page and ends behind it.
    let crossing = page.address() + 4096 - 40;
    for address in [0, KERNEL, UNMAPPED, crossing] {
        expect!(12, sys::get_ids_raw(address), sys::EFAULT);
        expect!(13, sys::set_ids_raw(address), sys::EFAULT);
    }
    let mut too_many = ids(0, 0, &[]);
    too_many[2] = 17;
    let mut fourth = ROOT;
    fourth[3] = 1;
    let bad = [
        too_many,
        ids(u32::MAX, 0, &[]),
        ids(0, u32::MAX, &[]),
        ids(0, 0, &[1, u32::MAX]),
        fourth,
    ];
    for record in bad {
        expect!(14, sys::set_ids(&record), sys::EINVAL);
        expect!(15, current(), ROOT);
    }
    // A place beyond the number is not looked at.
    let mut beyond = ROOT;
    beyond[4] = u32::MAX;
    expect!(16, sys::set_ids(&beyond), 0);
    expect!(17, current(), ROOT);
    0
}

fn round_trip() -> i64 {
    let sixteen: [u32; 16] = core::array::from_fn(|i| 100 + i as u32);
    let full = ids(0, 7, &sixteen);
    expect!(20, sys::set_ids(&full), 0);
    expect!(21, current(), full);
    // User 0 changes as often as it likes.
    let other = ids(0, 3, &[9]);
    expect!(22, sys::set_ids(&other), 0);
    expect!(23, current(), other);
    expect!(24, sys::set_ids(&ROOT), 0);
    0
}

/// What an ordinary process, however it was made, can do about its IDs: nothing.
fn refused() -> i64 {
    expect!(30, current(), DROPPED);
    let records = [
        DROPPED,
        ROOT,
        ids(1000, 1001, &[5]),
        ids(1000, 1001, &[]),
        ids(1000, 0, &[5, 6]),
        ids(2000, 1001, &[5, 6]),
    ];
    for record in records {
        expect!(31, sys::set_ids(&record), sys::EPERM);
    }
    // Bad arguments are still told apart.
    expect!(32, sys::set_ids_raw(0), sys::EFAULT);
    expect!(33, sys::set_ids(&ids(u32::MAX, 0, &[])), sys::EINVAL);
    expect!(34, current(), DROPPED);
    0
}

static THREAD_CODE: AtomicU64 = AtomicU64::new(0);

extern "C" fn refused_in_thread(_: u64) -> ! {
    THREAD_CODE.store(refused() as u64, Ordering::Release);
    thread::exit()
}

/// Waits for a thread that runs `entry(arg)` and ends.
fn in_thread(entry: extern "C" fn(u64) -> !, arg: u64) -> bool {
    static ID: AtomicU32 = AtomicU32::new(0);
    let Ok(stack) = Mapping::new(STACK) else {
        return false;
    };
    let spawned = thread::spawn_joinable(entry, &stack, arg, &ID).is_ok();
    thread::join(&ID);
    stack.unmap();
    spawned
}

fn no_way_back() -> i64 {
    let child = in_child(|| {
        expect!(40, sys::set_ids(&DROPPED), 0);
        expect!(41, refused(), 0);
        expect!(42, in_child(refused), 0);
        let spawned = sys::spawn("/bin/user", b"/bin/user\0same\0");
        expect!(43, end_of(spawned), 0);
        let executed = in_child(|| {
            sys::exec("/bin/user", b"/bin/user\0same\0");
            44
        });
        expect!(45, executed, 0);
        THREAD_CODE.store(u64::MAX, Ordering::Release);
        // With `threads=1` there is none to ask.
        if in_thread(refused_in_thread, 0) {
            expect!(46, THREAD_CODE.load(Ordering::Acquire), 0);
        }
        40
    });
    expect!(47, child, 40);
    0
}

fn same() -> i64 {
    refused()
}

static CHANGED: AtomicU32 = AtomicU32::new(0);
static STARTED: AtomicU32 = AtomicU32::new(0);
static SEEN_OLD: AtomicU32 = AtomicU32::new(0);

extern "C" fn watches(_: u64) -> ! {
    STARTED.fetch_add(1, Ordering::Release);
    while CHANGED.load(Ordering::Acquire) == 0 {
        sys::yield_now();
    }
    if current() != DROPPED {
        SEEN_OLD.fetch_add(1, Ordering::Release);
    }
    thread::exit()
}

fn same_for_threads() -> i64 {
    for _ in 0..20 {
        let child = in_child(|| {
            static IDS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
            let stacks: [Result<Mapping, i64>; 3] = core::array::from_fn(|_| Mapping::new(STACK));
            for (stack, id) in stacks.iter().zip(&IDS) {
                let Ok(stack) = stack else { return 50 };
                expect!(
                    51,
                    thread::spawn_joinable(watches, stack, 0, id).is_ok(),
                    true
                );
            }
            while STARTED.load(Ordering::Acquire) < 3 {
                sys::yield_now();
            }
            expect!(52, sys::set_ids(&DROPPED), 0);
            CHANGED.store(1, Ordering::Release);
            IDS.iter().for_each(thread::join);
            expect!(53, SEEN_OLD.load(Ordering::Acquire), 0);
            50
        });
        expect!(54, child, 50);
    }
    0
}

/// The record that `one_copy` passes while a thread writes it.
static RECORD: [AtomicU32; 20] = [const { AtomicU32::new(0) }; 20];
static STOP: AtomicU32 = AtomicU32::new(0);
static MANY_CPUS: AtomicU32 = AtomicU32::new(0);

extern "C" fn flips(_: u64) -> ! {
    while STOP.load(Ordering::Relaxed) == 0 {
        for group in [u32::MAX, 5] {
            RECORD[4].store(group, Ordering::Relaxed);
        }
    }
    thread::exit()
}

fn one_copy() -> i64 {
    static ID: AtomicU32 = AtomicU32::new(0);
    for (word, value) in RECORD.iter().zip(ids(0, 0, &[5])) {
        word.store(value, Ordering::Relaxed);
    }
    let Ok(stack) = Mapping::new(STACK) else {
        return 60;
    };
    expect!(
        61,
        thread::spawn_joinable(flips, &stack, 0, &ID).is_ok(),
        true
    );
    // With one CPU the other thread may always be stopped at the same place.
    let both = MANY_CPUS.load(Ordering::Relaxed) == 1;
    let end = sys::clock_ticks() + 5 * sys::clock_frequency();
    let (mut calls, mut set, mut refused, mut bad) = (0u64, 0u64, 0u64, 0u64);
    while calls < 5000 || (both && (set == 0 || refused == 0) && sys::clock_ticks() < end) {
        let result = sys::set_ids_raw(RECORD.as_ptr() as u64);
        calls += 1;
        set += u64::from(result == 0);
        refused += u64::from(result == sys::EINVAL);
        if (result != 0 && result != sys::EINVAL) || current()[4] == u32::MAX {
            bad += 1;
        }
    }
    STOP.store(1, Ordering::Relaxed);
    thread::join(&ID);
    stack.unmap();
    println!("user: one copy: {calls} calls, {set} set the IDs, {refused} refused");
    expect!(62, bad, 0);
    expect!(64, !both || (set > 0 && refused > 0), true);
    expect!(63, sys::set_ids(&ROOT), 0);
    0
}

/// Changes of IDs that [`changes`] makes: a bounded number, or a call that starts again after each
/// would never finish.
const CHANGES: u32 = 20;
static CHANGING: AtomicU32 = AtomicU32::new(0);
static ALL_CHANGED: AtomicU32 = AtomicU32::new(0);

/// Changes to the same IDs, each of which makes a call that is under way start again. It sleeps
/// between them: with one CPU, waking is what lets it run in the middle of the call.
extern "C" fn changes(_: u64) -> ! {
    CHANGING.store(1, Ordering::Release);
    for _ in 0..CHANGES {
        sys::sleep_ms(1);
        sys::set_ids(&ROOT);
    }
    ALL_CHANGED.store(1, Ordering::Release);
    thread::exit()
}

/// Makes `call` again and again for as long as another thread changes the IDs.
fn while_changing(mut call: impl FnMut() -> i64) -> i64 {
    static ID: AtomicU32 = AtomicU32::new(0);
    let Ok(stack) = Mapping::new(STACK) else {
        return 70;
    };
    expect!(
        71,
        thread::spawn_joinable(changes, &stack, 0, &ID).is_ok(),
        true
    );
    while CHANGING.load(Ordering::Acquire) == 0 {
        sys::yield_now();
    }
    let code = loop {
        let code = call();
        if code != 0 || ALL_CHANGED.load(Ordering::Acquire) == 1 {
            break code;
        }
    };
    thread::join(&ID);
    stack.unmap();
    code
}

fn opens_again() -> i64 {
    while_changing(|| {
        let fd = sys::open("/hello.txt");
        expect!(72, fd, 3);
        sys::close(fd as u64);
        0
    })
}

fn spawns_again() -> i64 {
    while_changing(|| {
        let spawned = sys::spawn("/bin/user", b"/bin/user\0check\0");
        expect!(73, end_of(spawned), 0);
        0
    })
}

fn execs_again() -> i64 {
    for _ in 0..5 {
        let executed = in_child(|| {
            let Ok(stack) = Mapping::new(STACK) else {
                return 74;
            };
            expect!(75, thread::spawn(changes, &stack, 0).is_ok(), true);
            while CHANGING.load(Ordering::Acquire) == 0 {
                sys::yield_now();
            }
            sys::exec("/bin/user", b"/bin/user\0check\0");
            76
        });
        expect!(77, executed, 0);
    }
    0
}

/// The offset of descriptor `fd`, or the errno.
fn offset(fd: u64) -> i64 {
    sys::lseek(fd, 0, sys::SEEK_CUR)
}

fn read_one(fd: u64) -> i64 {
    let mut byte = [0];
    sys::read(fd, &mut byte)
}

/// Descriptors 0 (a file) and 3 (another open file) through every way on.
fn inherit() -> i64 {
    let first = sys::open("/hello.txt");
    expect!(100, first, 3);
    expect!(101, sys::dup(3, 0), 0);
    expect!(102, sys::close(3), 0);
    expect!(103, sys::open("/hello.txt"), 3);
    let child = in_child(|| {
        expect!(104, sys::set_ids(&DROPPED), 0);
        // All are kept, with their offsets.
        expect!(105, (read_one(0), read_one(3)), (1, 1));
        expect!(106, sys::write_to(1, b""), 0);
        expect!(107, sys::write_to(2, b""), 0);
        // A forked child shares them.
        let forked = in_child(|| {
            expect!(108, (read_one(0), read_one(3)), (1, 1));
            108
        });
        expect!(109, forked, 108);
        expect!(110, (offset(0), offset(3)), (2, 2));
        // A spawned one gets 0 to 2 and no other.
        let spawned = sys::spawn("/bin/user", b"/bin/user\0inherited\0");
        expect!(111, end_of(spawned), 0);
        expect!(112, (offset(0), offset(3)), (3, 2));
        // A new program keeps them all.
        sys::exec("/bin/user", b"/bin/user\0kept\0");
        113
    });
    expect!(114, child, 114);
    // The offsets are those of the open files, which this process shares.
    expect!(115, (offset(0), offset(3)), (4, 3));
    expect!(116, sys::dup(3, 63), 63);
    expect!(117, sys::dup(3, 4), 4);
    sys::close_from(3);
    for fd in [3, 4, 63] {
        expect!(118, offset(fd), sys::EBADF);
    }
    expect!(119, offset(0), 4);
    expect!(120, (sys::write_to(1, b""), sys::write_to(2, b"")), (0, 0));
    0
}

fn inherited() -> i64 {
    expect!(130, current(), DROPPED);
    expect!(131, read_one(0), 1);
    expect!(132, offset(3), sys::EBADF);
    0
}

fn kept() -> i64 {
    expect!(140, current(), DROPPED);
    expect!(141, (offset(0), offset(3)), (3, 2));
    expect!(142, (read_one(0), read_one(3)), (1, 1));
    114
}

/// What a child of the dropping process must not find as an ordinary user.
const WORD: u64 = 0x5ec2_e7da_7a5e_c2e7;
static SECRET: AtomicU64 = AtomicU64::new(0);
static READY: AtomicU32 = AtomicU32::new(0);
static GO: AtomicU32 = AtomicU32::new(0);
static GONE: AtomicU32 = AtomicU32::new(0);
static SPAWNS: AtomicU32 = AtomicU32::new(0);
/// How long thread A waits, in ticks of the counter.
static DELAY: AtomicU64 = AtomicU64::new(0);

/// A forked child: 0 as user 0, 1 as an ordinary user that finds nothing, 2 if it finds the word
/// and 3 the descriptor.
fn check_forked() -> i64 {
    if current()[0] == 0 {
        0
    } else if SECRET.load(Ordering::Relaxed) != 0 {
        2
    } else if offset(3) >= 0 {
        3
    } else {
        1
    }
}

/// The same for a spawned one, whose descriptor 0 is a file only while it is the secret.
fn check_spawned() -> i64 {
    if current()[0] == 0 {
        0
    } else if offset(0) >= 0 {
        3
    } else {
        1
    }
}

fn spin_for(ticks: u64) {
    let from = sys::clock_ticks();
    while sys::clock_ticks() - from < ticks {
        core::hint::spin_loop();
    }
}

/// Thread A: wipes the secrets and then gives up user 0.
extern "C" fn drops(_: u64) -> ! {
    READY.store(1, Ordering::Release);
    while GO.load(Ordering::Acquire) == 0 {
        core::hint::spin_loop();
    }
    spin_for(DELAY.load(Ordering::Relaxed));
    if SPAWNS.load(Ordering::Relaxed) == 0 {
        SECRET.store(0, Ordering::SeqCst);
        sys::close(3);
    } else {
        sys::dup(1, 0);
    }
    become_user(1000);
    GONE.store(1, Ordering::Release);
    thread::exit()
}

/// One process of user 0 with a secret, whose thread A drops it while this one, B, makes
/// children. 10, and 1 if a child was of user 0, and 2 if one was not; 20 and what a child found
/// that must not. A waits `share` thousandths of the length of a fork or a spawn: of `spawn` ticks,
/// or of a fork of this very process, which is far from that of its parent.
fn drop_round(spawn: Option<u64>, share: u64) -> i64 {
    let spawns = spawn.is_some();
    SPAWNS.store(u32::from(spawns), Ordering::Relaxed);
    expect!(150, sys::open("/hello.txt"), 3);
    if spawns {
        expect!(151, sys::dup(3, 0), 0);
        expect!(152, sys::close(3), 0);
    } else {
        SECRET.store(WORD, Ordering::Relaxed);
    }
    let Ok(stack) = Mapping::new(STACK) else {
        return 153;
    };
    let length = spawn.unwrap_or_else(|| {
        let from = sys::clock_ticks();
        let child = sys::fork();
        if child == 0 {
            sys::exit(0);
        }
        let ticks = sys::clock_ticks() - from;
        end_of(child);
        ticks
    });
    DELAY.store(length * share / 1000, Ordering::Relaxed);
    expect!(154, thread::spawn(drops, &stack, 0).is_ok(), true);
    while READY.load(Ordering::Acquire) == 0 {
        sys::yield_now();
    }
    GO.store(1, Ordering::Release);
    let mut seen = 0;
    loop {
        // One more child once it is done.
        let last = GONE.load(Ordering::Acquire) == 1;
        let found = if spawns {
            end_of(sys::spawn("/bin/user", b"/bin/user\0check\0"))
        } else {
            in_child(check_forked)
        };
        match found {
            0 => seen |= 1,
            1 => seen |= 2,
            found => return 20 + found,
        }
        if last {
            return 10 + seen;
        }
    }
}

/// The median length of a few spawns, in ticks: until the call returns.
fn spawn_length() -> u64 {
    let mut times = [0; 16];
    for time in &mut times {
        let from = sys::clock_ticks();
        let child = sys::spawn("/bin/user", b"/bin/user\0check\0");
        *time = sys::clock_ticks() - from;
        end_of(child);
    }
    times.sort_unstable();
    times[times.len() / 2]
}

fn dropping(spawns: bool, rounds: u64) -> i64 {
    let form = if spawns { "spawn" } else { "fork" };
    // The range of the delays for `spawn`, which is steered: the length in a round can be several
    // times what it is when measured here.
    let measured = if spawns { spawn_length() } else { 0 };
    let mut length = measured;
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let started = sys::clock_ticks();
    let (mut roots, mut users, mut both) = (0, 0, 0);
    for round in 0..rounds {
        // A bit past the end, so that some rounds are sure to drop after it.
        let share = random.below(1250);
        let code = in_child(|| drop_round(spawns.then_some(length), share));
        if !(10..=13).contains(&code) {
            eprintln!(
                "user: drop {form}: round {round} of {rounds} after {} ms, delay {share}/1000: {code} (22 the word, 23 the descriptor)",
                ms_since(started)
            );
            return 160;
        }
        let seen = code - 10;
        roots += u64::from(seen & 1 != 0);
        users += u64::from(seen & 2 != 0);
        both += u64::from(seen == 3);
        // Towards a drop that comes after the child was made in a quarter of the rounds.
        length = if seen & 1 != 0 {
            length - length * 3 / 64
        } else {
            (length + length / 64 + 1).min(measured * 16)
        };
    }
    println!(
        "user: drop {form}: {rounds} rounds in {} ms; rounds with a child of user 0: {roots}, of user 1000: {users}, with both: {both}",
        ms_since(started)
    );
    expect!(161, roots > 0 && users > 0, true);
    0
}

/// A child that does `first` and then lives until `release` is closed everywhere.
fn holds(hold: u32, release: u32, first: impl FnOnce() -> i64) -> i64 {
    let child = sys::fork();
    if child == 0 {
        sys::close(release.into());
        let code = first();
        number_from(hold);
        sys::exit(code);
    }
    child
}

fn signal() -> i64 {
    let (Ok((hold, release)), Ok((ready, told))) = (sys::pipe(), sys::pipe()) else {
        return 170;
    };
    let me = sys::getpid();
    let of = |user: u32| {
        holds(hold, release, || {
            let dropped = if user == 0 { 0 } else { become_user(user) };
            number_to(told, 1);
            i64::from(dropped != 0)
        })
    };
    let (mine, theirs, root) = (of(1000), of(2000), of(0));
    for _ in 0..3 {
        expect!(171, number_from(ready), 1);
    }
    let sender = in_child(|| {
        sys::close(release.into());
        expect!(172, become_user(1000), 0);
        let own = sys::getpid();
        expect!(173, sys::kill(own, 0), 0);
        // To itself, also a signal: it is blocked, and stays waiting.
        sig::block(ALL);
        expect!(174, sys::kill(own, INTERRUPT), 0);
        expect!(175, sys::kill(mine as u64, 0), 0);
        for other in [theirs as u64, root as u64, me] {
            for number in [0, INTERRUPT, KILL, CHILD_EXIT] {
                expect!(176, sys::kill(other, number), sys::EPERM);
            }
        }
        expect!(177, sys::kill(999_999, 0), sys::ESRCH);
        0
    });
    expect!(178, sender, 0);
    // User 0 may signal all.
    for pid in [mine, theirs, root] {
        expect!(179, sys::kill(pid as u64, 0), 0);
    }
    // The IDs count that the sender has now.
    let changed = in_child(|| {
        sys::close(release.into());
        expect!(180, sys::kill(mine as u64, 0), 0);
        expect!(181, sys::kill(theirs as u64, 0), 0);
        expect!(182, become_user(2000), 0);
        expect!(183, sys::kill(mine as u64, KILL), sys::EPERM);
        expect!(184, sys::kill(theirs as u64, TERMINATE), 0);
        0
    });
    expect!(185, changed, 0);
    expect!(186, end_of(theirs), 1015);
    // A parent that gave up user 0 cannot signal the child it made before, but waits for it.
    let parent = in_child(|| {
        sys::close(release.into());
        let Ok((hold, release)) = sys::pipe() else {
            return 187;
        };
        let child = holds(hold, release, || 7);
        expect!(188, become_user(1000), 0);
        for number in [0, KILL] {
            expect!(189, sys::kill(child as u64, number), sys::EPERM);
        }
        sys::close(release.into());
        expect!(190, end_of(child), 7);
        0
    });
    expect!(191, parent, 0);
    sys::close(release.into());
    expect!(192, (end_of(mine), end_of(root)), (0, 0));
    0
}

/// Forks children that live until `release` is closed, the first `ending` of which end at once
/// instead and are not waited for, until refused. How many, and the errno.
fn fork_until_refused(hold: u32, release: u32, ending: u64) -> (u64, i64) {
    let mut made = 0;
    loop {
        let child = sys::fork();
        if child == 0 {
            if made >= ending {
                sys::close(release.into());
                number_from(hold);
            }
            sys::exit(0);
        }
        if child < 0 {
            return (made, child);
        }
        made += 1;
    }
}

fn wait_all() {
    while sys::wait(sys::ANY).is_ok() {}
}

fn processes_of_one() -> i64 {
    let child = in_child(|| {
        expect!(200, become_user(1000), 0);
        let Ok((hold, release)) = sys::pipe() else {
            return 201;
        };
        // With itself 64, finished ones that nobody has waited for included.
        let made = fork_until_refused(hold, release, 20);
        expect!(202, made, (USER_PROCESSES - 1, sys::EAGAIN));
        let spawned = sys::spawn("/bin/user", b"/bin/user\0check\0");
        expect!(203, spawned, sys::EAGAIN);
        // The first 20 end by themselves: room again after a wait.
        expect!(204, sys::wait(sys::ANY).is_ok(), true);
        let again = sys::spawn("/bin/user", b"/bin/user\0check\0");
        expect!(205, again > 0, true);
        expect!(206, sys::fork(), sys::EAGAIN);
        sys::close(release.into());
        wait_all();
        sys::close(hold.into());
        0
    });
    expect!(207, child, 0);
    0
}

fn forking_at_once() -> i64 {
    let child = in_child(|| {
        expect!(210, become_user(1000), 0);
        let (Ok((hold, release)), Ok((go, start)), Ok((count, counted))) =
            (sys::pipe(), sys::pipe(), sys::pipe())
        else {
            return 211;
        };
        for _ in 0..4 {
            let worker = sys::fork();
            if worker == 0 {
                sys::close(release.into());
                sys::close(start.into());
                // All start as the parent closes the pipe.
                number_from(go);
                let (ours, kept) = match sys::pipe() {
                    Ok(pipe) => pipe,
                    Err(_) => sys::exit(212),
                };
                let (made, refused) = fork_until_refused(ours, kept, 0);
                // Never 0, which reads as the end of the pipe.
                number_to(
                    counted,
                    if refused == sys::EAGAIN {
                        made + 1
                    } else {
                        1000
                    },
                );
                // Until all have counted: an entry that leaves would make room.
                number_from(hold);
                sys::close(kept.into());
                wait_all();
                sys::exit(0);
            }
            expect!(213, worker > 0, true);
        }
        sys::close(start.into());
        let made: u64 = (0..4).map(|_| number_from(count) - 1).sum();
        // This process, four workers and their children.
        expect!(214, 5 + made, USER_PROCESSES);
        sys::close(release.into());
        wait_all();
        0
    });
    expect!(215, child, 0);
    0
}

extern "C" fn sleeps(_: u64) -> ! {
    static NEVER: AtomicU32 = AtomicU32::new(0);
    loop {
        sys::futex_wait(&NEVER, 0, sys::FOREVER);
    }
}

/// Makes threads until refused: how many, and the errno. All on one small stack each.
fn threads_until_refused() -> (u64, i64) {
    let mut made = 0;
    loop {
        let stack = match Mapping::new(16 << 10) {
            Ok(stack) => stack,
            Err(errno) => return (made, errno),
        };
        if let Err(errno) = thread::spawn(sleeps, &stack, 0) {
            return (made, errno);
        }
        made += 1;
    }
}

fn threads_of_one() -> i64 {
    let child = in_child(|| {
        expect!(220, become_user(1000), 0);
        let (Ok((hold, release)), Ok((count, counted))) = (sys::pipe(), sys::pipe()) else {
            return 221;
        };
        // This thread, then each process with its first one.
        let mut total = 1;
        let mut processes = 0;
        while total < USER_THREADS && processes < 8 {
            let holder = holds(hold, release, || {
                let (made, refused) = threads_until_refused();
                number_to(
                    counted,
                    if refused == sys::EAGAIN {
                        made + 1
                    } else {
                        1000
                    },
                );
                0
            });
            expect!(222, holder > 0, true);
            // Its threads, the first included.
            total += number_from(count);
            processes += 1;
        }
        expect!(223, total, USER_THREADS);
        expect!(224, threads_until_refused(), (0, sys::EAGAIN));
        expect!(225, sys::fork(), sys::EAGAIN);
        sys::close(release.into());
        wait_all();
        0
    });
    expect!(226, child, 0);
    0
}

static TERMINATED: AtomicU32 = AtomicU32::new(0);

extern "C" fn terminated(_: u64, _: u64) {
    TERMINATED.store(1, Ordering::Release);
}

/// Four users fill the table: user 0 has its 16 entries left. Says `full` then, and waits for
/// signal 15, which the kernel sends once it has started a program of its own.
fn table() -> i64 {
    let (Ok((hold, release)), Ok((count, counted))) = (sys::pipe(), sys::pipe()) else {
        return 230;
    };
    sig::handle(TERMINATE, terminated);
    let mut users = [0; 4];
    for (user, made) in (1001..).zip(&mut users) {
        let leader = holds(hold, release, || {
            expect!(231, become_user(user), 0);
            let (ours, refused) = fork_until_refused(hold, release, 0);
            number_to(
                counted,
                if refused == sys::EAGAIN {
                    ours + 1
                } else {
                    1000
                },
            );
            0
        });
        expect!(232, leader > 0, true);
        // Its processes, itself included.
        *made = number_from(count);
    }
    // Three have their 64, the last what the table has left for ordinary users.
    expect!(233, &users[..3], &[USER_PROCESSES; 3][..]);
    expect!(234, users[3] > 0 && users[3] < USER_PROCESSES, true);
    let roots = fork_until_refused(hold, release, 0);
    expect!(235, roots, (ROOT_ENTRIES, sys::EAGAIN));
    println!("user: full, users {users:?}, user 0 {}", roots.0);
    while TERMINATED.load(Ordering::Acquire) == 0 {
        sys::sleep_ms(1);
    }
    sys::close(release.into());
    wait_all();
    0
}
