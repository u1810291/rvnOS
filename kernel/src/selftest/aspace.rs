//! One address space used from several CPUs at once: kernel threads run on it and reach it
//! through `copy_to_user` and `copy_from_user`, which fault as a program's own accesses do
//! (copy on write, and translation faults during break-before-make). The copies do
//! not promise to move a word at once, so one that another thread is writing may be read half
//! written.

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};

use kcore::mm::{
    AddressSpace, MAP_END, MAX_SHARED, STACK_PAGES, STACK_TOP, USER_BASE, UserMapError,
};
use kcore::sync::IrqCell;
use kcore::user::{copy_from_user, copy_to_user, load_u32, store_u32};
use mm::PAGE_SIZE;
use mm::paging::Attributes;
use mmio::dma::DmaAllocator;

use super::{Results, gone, stacks_released, wait_until};
use crate::sched::{self, PRIO_NORMAL};

/// How long the threads of each row run.
const RUN_MS: u64 = 1500;

pub(super) fn tests(r: &mut Results) {
    shared_release(r);
    if !sched::is_running() {
        r.skip("aspace-threads", "scheduler not running");
        return;
    }
    copies(r);
    cow(r);
    map(r);
    reuse(r);
}

static RELEASED: AtomicU64 = AtomicU64::new(0);

fn release(token: u64) {
    RELEASED.fetch_add(token, SeqCst);
}

/// Each shared mapping's release is called once, when the address space is dropped and not
/// before; there is a limit on how many.
fn shared_release(r: &mut Results) {
    let frames = crate::dma::Allocator::Direct.alloc(PAGE_SIZE as usize);
    RELEASED.store(0, SeqCst);
    let seen = AddressSpace::new().zip(frames.as_ref()).map(|(a, frames)| {
        let at = |i: usize| USER_BASE + i as u64 * PAGE_SIZE;
        let map = |i: usize| {
            let call = Some((release as fn(u64), 1 << (8 * i)));
            a.map_shared(at(i), frames.phys(), 1, Attributes::USER_DATA, call)
        };
        // A refused one calls nothing.
        let first = map(0);
        let again = map(0);
        let all = (1..MAX_SHARED).all(|i| map(i).is_ok());
        let over = map(MAX_SHARED);
        let before = RELEASED.load(SeqCst);
        drop(a);
        (first, again, all, over, before, RELEASED.load(SeqCst))
    });
    let every = (0..MAX_SHARED).map(|i| 1 << (8 * i)).sum::<u64>();
    r.check(
        "map-shared-release",
        seen == Some((
            Ok(()),
            Err(UserMapError::Conflict),
            true,
            Err(UserMapError::TooManyShared),
            0,
            every,
        )),
        format_args!(
            "(mapped, over it, up to the limit, past it, released before the drop, after) {seen:?}"
        ),
    );
}

static STOP: AtomicBool = AtomicBool::new(false);
/// Accesses that failed, and words that did not hold what they had to.
static FAILED: AtomicU64 = AtomicU64::new(0);
static WRONG: AtomicU64 = AtomicU64::new(0);
static ROUNDS: AtomicU64 = AtomicU64::new(0);

fn store(va: u64, value: u64) {
    if copy_to_user(va, &value.to_le_bytes()).is_err() {
        FAILED.fetch_add(1, SeqCst);
    }
}

fn load(va: u64) -> Option<u64> {
    let mut bytes = [0; 8];
    copy_from_user(&mut bytes, va).ok()?;
    Some(u64::from_le_bytes(bytes))
}

fn expect(va: u64, value: u64) {
    match load(va) {
        Some(got) if got == value => {}
        Some(_) => {
            WRONG.fetch_add(1, SeqCst);
        }
        None => {
            FAILED.fetch_add(1, SeqCst);
        }
    }
}

/// A thread's function and argument.
type Body = (fn(usize), usize);

/// Starts `threads` threads on `aspace`, from the second CPU on, runs `meanwhile` on this one
/// for [`RUN_MS`], stops them and waits for them. `false` if one did not start or end.
fn run_threads(aspace: &Arc<AddressSpace>, threads: &[Body], mut meanwhile: impl FnMut()) -> bool {
    for count in [&FAILED, &WRONG, &ROUNDS] {
        count.store(0, SeqCst);
    }
    STOP.store(false, SeqCst);
    let cpus = crate::smp::cpus().len().max(1);
    let tids: Vec<_> = threads
        .iter()
        .enumerate()
        .filter_map(|(i, &(f, arg))| {
            let cpu = (1 + i) % cpus;
            let space = Some(aspace.clone());
            sched::spawn_with(cpu, PRIO_NORMAL, "aspace", f, arg, space)
        })
        .collect();
    let until = kcore::timer::counter() + kcore::timer::frequency() * RUN_MS / 1000;
    while kcore::timer::counter() < until {
        meanwhile();
    }
    STOP.store(true, SeqCst);
    let joined = wait_until(10_000, || gone(&tids)) && stacks_released();
    tids.len() == threads.len() && joined
}

/// Heap bytes, frames and ASIDs free.
fn resources() -> (u64, usize, usize) {
    stacks_released();
    sched::sleep_ms(20);
    let asids = core::iter::from_fn(AddressSpace::new)
        .collect::<Vec<_>>()
        .len();
    (kcore::mm::heap_stats().0, kcore::mm::frame_stats().0, asids)
}

/// Pages the copies of [`copier`] go to and from; the page after them is not mapped.
const COPY_PAGES: usize = 2;
const COPY_BYTES: usize = COPY_PAGES * PAGE_SIZE as usize;
/// What the bytes around a kernel buffer hold.
const GUARD: u8 = 0xee;

/// Copies that succeeded, and copies that met the unmapped page.
static COPIES: AtomicU64 = AtomicU64::new(0);
static FAULTS: AtomicU64 = AtomicU64::new(0);

fn pattern(seed: usize, i: usize) -> u8 {
    (seed * 31 + i * 7 + i / 251) as u8
}

fn wrong_if(wrong: bool) {
    if wrong {
        WRONG.fetch_add(1, SeqCst);
    }
}

/// Reads or writes whole words with single loads and stores, not with the copies under test.
fn user_words(memory: &mut [u8], from: usize, to: usize, write: bool) {
    let (from, to) = (from / 4 * 4, to.next_multiple_of(4).min(COPY_BYTES));
    for (i, word) in memory[from..to]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let at = USER_BASE + (from + 4 * i) as u64;
        let done = if write {
            store_u32(at, u32::from_le_bytes(*word))
        } else {
            load_u32(at).map(|value| *word = value.to_le_bytes())
        };
        if done.is_err() {
            FAILED.fetch_add(1, SeqCst);
        }
    }
}

/// One copy each way of `len` bytes, at user offset `user` and `kernel` bytes into a buffer.
/// `memory` is what user memory holds. A copy past the mapped pages must fail, and touch nothing
/// outside its range.
fn copy_both_ways(memory: &mut [u8], buffer: &mut [u8], user: usize, kernel: usize, len: usize) {
    let at = USER_BASE + user as u64;
    let mapped = len.min(COPY_BYTES - user);
    let faults = mapped < len;
    let (start, end) = (16 + kernel, 16 + kernel + len);

    let buffer = &mut buffer[..end + 16];
    buffer.fill(GUARD);
    let result = copy_from_user(&mut buffer[start..end], at);
    wrong_if(result.is_err() != faults);
    let copied = &buffer[start..start + mapped];
    let expected = &memory[user..user + mapped];
    wrong_if(if faults {
        copied
            .iter()
            .zip(expected)
            .any(|(&c, &e)| c != e && c != GUARD)
    } else {
        copied != expected
    });
    let outside = buffer[..start].iter().chain(&buffer[start + mapped..]);
    wrong_if(outside.into_iter().any(|&b| b != GUARD));

    let seed = COPIES.load(SeqCst) as usize + len;
    for (i, byte) in buffer[start..end].iter_mut().enumerate() {
        *byte = pattern(seed, i);
    }
    let result = copy_to_user(at, &buffer[start..end]);
    wrong_if(result.is_err() != faults);
    let (from, to) = (user.saturating_sub(16), (user + len + 16).min(COPY_BYTES));
    let mut seen = alloc::vec![0; COPY_BYTES];
    user_words(&mut seen, from, to, false);
    for i in from..to {
        let new = (user..user + mapped)
            .contains(&i)
            .then(|| pattern(seed, i - user));
        wrong_if(match new {
            Some(new) if faults => seen[i] != new && seen[i] != memory[i],
            Some(new) => seen[i] != new,
            None => seen[i] != memory[i],
        });
    }
    let (from, to) = (from / 4 * 4, to.next_multiple_of(4));
    memory[from..to].copy_from_slice(&seen[from..to]);
    let count = if faults { &FAULTS } else { &COPIES };
    count.fetch_add(2, SeqCst);
}

/// `fill` writes the pages; otherwise copies at every alignment of both sides, and at every
/// distance from the unmapped page. The first one writes two pages that `fork` shared.
fn copier(fill: usize) {
    let mut memory: Vec<u8> = (0..COPY_BYTES).map(|i| pattern(0, i)).collect();
    if fill == 1 {
        user_words(&mut memory, 0, COPY_BYTES, true);
        return;
    }
    let page = PAGE_SIZE as usize;
    let mut buffer = alloc::vec![0; COPY_BYTES + 64];
    copy_both_ways(&mut memory, &mut buffer, page / 2 + 3, 5, page);
    for user in 0..8 {
        for kernel in 0..8 {
            for len in (0..=64).chain([page - 1, page, page + 1]) {
                // The short ones cross into the second page.
                let at = if len <= 64 { page - 32 + user } else { user };
                copy_both_ways(&mut memory, &mut buffer, at, kernel, len);
            }
        }
    }
    for left in 0..=24 {
        for past in 1..=16 {
            copy_both_ways(
                &mut memory,
                &mut buffer,
                COPY_BYTES - left,
                past % 8,
                left + past,
            );
        }
    }
}

/// The copies to and from user memory move the right bytes and no others, also when they fault
/// in the middle.
fn copies(r: &mut Results) {
    for count in [&FAILED, &WRONG, &COPIES, &FAULTS] {
        count.store(0, SeqCst);
    }
    let run = || {
        let aspace = AddressSpace::new()?;
        aspace
            .map_zeroed(USER_BASE, COPY_PAGES, Attributes::USER_DATA)
            .ok()?;
        let on_thread = |fill| {
            let space = Some(aspace.clone());
            let tid = sched::spawn_with(0, PRIO_NORMAL, "copier", copier, fill, space)?;
            wait_until(60_000, || gone(&[tid])).then_some(())
        };
        on_thread(1)?;
        let child = aspace.fork().ok()?;
        on_thread(0)?;
        drop(child);
        Some(aspace.faults_resolved().0)
    };
    let written = run();
    let (failed, wrong) = (FAILED.load(SeqCst), WRONG.load(SeqCst));
    let (copies, faults) = (COPIES.load(SeqCst), FAULTS.load(SeqCst));
    r.check(
        "user-copy",
        written == Some(COPY_PAGES as _)
            && copies == 2 * (1 + 64 * 68)
            && faults == 2 * 25 * 16
            && failed == 0
            && wrong == 0,
        format_args!(
            "{copies} copies at every alignment, {faults} into an unmapped page: {wrong} wrong, {failed} word accesses failed; shared pages copied on write {written:?}"
        ),
    );
}

/// Pages the writers hammer, and pages after them that only make `fork`'s walk long: while it
/// goes on, translations from before it are still writable.
const HOT: usize = 16;
const COLD: usize = 256;
const WRITERS: usize = 3;

type Slots = [[AtomicU64; HOT]; WRITERS];
/// The value each writer last started to write to each page, and last saw written.
static STARTED: Slots = [const { [const { AtomicU64::new(0) }; HOT] }; WRITERS];
static COMPLETED: Slots = [const { [const { AtomicU64::new(0) }; HOT] }; WRITERS];

fn slot(writer: usize, page: usize) -> u64 {
    USER_BASE + page as u64 * PAGE_SIZE + writer as u64 * 8
}

/// Writes rising values to its own word of every hot page. A write that was lost shows as an
/// old value, right after it or before the next one. The last writer sleeps between rounds, so
/// that it comes back with no translation of its own while the others have theirs.
fn writer(me: usize) {
    let mut value = 0;
    while !STOP.load(SeqCst) {
        value += 1;
        for page in 0..HOT {
            let va = slot(me, page);
            expect(va, value - 1);
            STARTED[me][page].store(value, SeqCst);
            store(va, value);
            expect(va, value);
            COMPLETED[me][page].store(value, SeqCst);
        }
        ROUNDS.fetch_add(1, SeqCst);
        if me == WRITERS - 1 {
            sched::sleep_ms(1);
        }
    }
}

fn snapshot(slots: &Slots) -> [[u64; HOT]; WRITERS] {
    core::array::from_fn(|w| core::array::from_fn(|p| slots[w][p].load(SeqCst)))
}

fn read_slots(child: &AddressSpace) -> Option<[[u64; HOT]; WRITERS]> {
    let mut seen = [[0; HOT]; WRITERS];
    for (w, row) in seen.iter_mut().enumerate() {
        for (p, value) in row.iter_mut().enumerate() {
            let mut bytes = [0; 8];
            child.read(slot(w, p), &mut bytes).ok()?;
            *value = u64::from_le_bytes(bytes);
        }
    }
    Some(seen)
}

/// Whether a child may hold `seen` where the writer had completed `before` when the `fork`
/// began and started `after` when it returned: `before`, or a later value, of which only the
/// low bytes need have arrived over the one before it.
fn possible(seen: u64, before: u64, after: u64) -> bool {
    seen == before
        || (before + 1..=after).any(|v| {
            (1..=8).any(|bytes| {
                let low = u64::MAX >> (64 - 8 * bytes);
                seen == (v & low | (v - 1) & !low)
            })
        })
}

/// Writers on three CPUs and `fork` on a fourth: no write is lost, and a child holds what was
/// written when `fork` returned, neither less than was complete before it nor anything later.
fn cow(r: &mut Results) {
    let run = || {
        for slots in [&STARTED, &COMPLETED] {
            slots.iter().flatten().for_each(|s| s.store(0, SeqCst));
        }
        let aspace = AddressSpace::new()?;
        aspace
            .map_zeroed(USER_BASE, HOT + COLD, Attributes::USER_DATA)
            .ok()?;
        let (mut forks, mut refused, mut changed, mut impossible) = (0, 0, 0, 0);
        let threads: [Body; WRITERS] = core::array::from_fn(|w| (writer as _, w));
        let joined = run_threads(&aspace, &threads, || {
            let before = snapshot(&COMPLETED);
            let Ok(child) = aspace.fork() else {
                refused += 1;
                return;
            };
            let after = snapshot(&STARTED);
            let first = read_slots(&child);
            sched::sleep_ms(1);
            let second = read_slots(&child);
            forks += 1;
            changed += u64::from(first != second || first.is_none());
            if let Some(seen) = first {
                let limits = before.iter().flatten().zip(after.iter().flatten());
                let held = seen.into_iter().flatten().zip(limits);
                impossible += held.filter(|&(c, (&b, &a))| !possible(c, b, a)).count();
            }
        });
        let faults = aspace.faults_resolved();
        Some((joined, forks, refused, changed, impossible, faults))
    };
    let _ = run(); // warm-up: what grows once has grown
    let before = resources();
    let seen = run();
    let after = resources();
    let (failed, wrong) = (FAILED.load(SeqCst), WRONG.load(SeqCst));
    let rounds = ROUNDS.load(SeqCst);
    r.check(
        "aspace-cow-threads",
        matches!(seen, Some((true, forks, 0, 0, 0, (writes, _))) if forks > 20 && writes > 100)
            && failed == 0
            && wrong == 0
            && before == after,
        format_args!(
            "{rounds} rounds of {WRITERS} writers over {HOT} pages: {failed} accesses failed, {wrong} values lost; (joined, forks, refused, children changed after fork, child words from neither before nor during it, (write, translation) faults resolved) {seen:?}; (heap, frames, ASIDs) free {before:?} -> {after:?}"
        ),
    );
}

const MAPPERS: usize = 2;
/// Pages of the long-lived ranges below and above the window.
const LONG: usize = 8;
const ADDRESS: u64 = (1 << 40) - 1;
const OWNER: u64 = 1 << 60;
const TOUCHER: u64 = 2 << 60;

/// The ranges the mappers hold now, and the last one each has made (which may be gone).
static LIVE: IrqCell<[Option<(u64, u64)>; MAPPERS]> = IrqCell::new([None; MAPPERS]);
static PUBLISHED: [AtomicU64; MAPPERS] = [const { AtomicU64::new(0) }; MAPPERS];
static OVERLAPS: AtomicU64 = AtomicU64::new(0);
static MAPS: AtomicU64 = AtomicU64::new(0);
/// The most pages of one mapping.
const MOST: u64 = 48;

/// A word the mappers or the toucher may have left at `va`, perhaps half written: each byte of
/// its address bits is nothing or that of `va`. A translation that outlived its page would show
/// another's.
fn own_word(va: u64, value: u64) {
    let bytes = va.to_le_bytes();
    let ours = (value & ADDRESS).to_le_bytes();
    if ours.iter().zip(bytes).any(|(&b, own)| b != 0 && b != own) {
        WRONG.fetch_add(1, SeqCst);
    }
}

/// Maps, writes, checks and unmaps. Of each page it writes the first word; the second is the
/// toucher's.
fn mapper(me: usize) {
    let Some(aspace) = kcore::thread::current().and_then(|t| t.address_space()) else {
        return;
    };
    let mut round = me as u64;
    while !STOP.load(SeqCst) {
        round += 1;
        let pages = 1 + round * 7 % MOST;
        let len = pages * PAGE_SIZE;
        let Ok(va) = aspace.map(len) else {
            FAILED.fetch_add(1, SeqCst);
            continue;
        };
        let overlap = LIVE.with(|live| {
            let overlap = live
                .iter()
                .flatten()
                .any(|&(s, l)| va < s + l + PAGE_SIZE && s < va + len + PAGE_SIZE);
            live[me] = Some((va, len));
            overlap
        });
        OVERLAPS.fetch_add(u64::from(overlap), SeqCst);
        PUBLISHED[me].store(va, SeqCst);
        let each = || (0..pages).map(|p| va + p * PAGE_SIZE);
        let value = |at: u64| at | (round & 0xfffff) << 40 | OWNER;
        for at in each() {
            expect(at, 0);
            store(at, value(at));
        }
        if round.is_multiple_of(4) {
            sched::yield_now();
        }
        for at in each() {
            expect(at, value(at));
            match load(at + 8) {
                Some(word) => own_word(at + 8, word),
                None => {
                    FAILED.fetch_add(1, SeqCst);
                }
            }
        }
        // The pages on both sides stay unmapped while this range is there.
        for at in [va - PAGE_SIZE, va + len] {
            if load(at).is_some() {
                WRONG.fetch_add(1, SeqCst);
            }
        }
        LIVE.with(|live| live[me] = None);
        // Whole, or a page from the middle first.
        let hole = va + pages / 2 * PAGE_SIZE;
        let done = if round.is_multiple_of(3) && pages > 2 {
            aspace
                .unmap(hole, PAGE_SIZE)
                .and_then(|()| aspace.unmap(va, hole - va))
                .and_then(|()| aspace.unmap(hole + PAGE_SIZE, va + len - hole - PAGE_SIZE))
        } else {
            aspace.unmap(va, len)
        };
        if done.is_err() {
            FAILED.fetch_add(1, SeqCst);
        }
        MAPS.fetch_add(1, SeqCst);
    }
}

fn long_page(i: usize) -> u64 {
    let above = STACK_TOP - STACK_PAGES as u64 * PAGE_SIZE;
    match i.checked_sub(LONG) {
        None => USER_BASE + i as u64 * PAGE_SIZE,
        Some(i) => above + i as u64 * PAGE_SIZE,
    }
}

/// Keeps using the long-lived pages, where no access may fail, and reads and writes where the
/// mappers have just been: that succeeds or fails, and never reaches another's memory.
fn toucher(_: usize) {
    let mut value = 0;
    let mut round = 0u64;
    while !STOP.load(SeqCst) {
        value += 1;
        for i in 0..2 * LONG {
            expect(long_page(i), value - 1);
            store(long_page(i), value);
        }
        for _ in 0..64 {
            round += 1;
            let va = PUBLISHED[round as usize % MAPPERS].load(SeqCst);
            if va == 0 {
                continue;
            }
            let at = va + round / 2 % MOST * PAGE_SIZE;
            // Above the window the long-lived pages begin, whose words name no address.
            if at >= MAP_END {
                continue;
            }
            if let Some(word) = load(at) {
                own_word(at, word);
            }
            let _ = copy_to_user(at + 8, &((at + 8) | TOUCHER).to_le_bytes());
            if let Some(word) = load(at + 8) {
                own_word(at + 8, word);
            }
        }
        ROUNDS.fetch_add(1, SeqCst);
    }
}

/// `map` and `unmap` on two CPUs, long-lived pages in use on a third, `fork` on a fourth.
fn map(r: &mut Results) {
    let run = || {
        LIVE.with(|live| *live = [None; MAPPERS]);
        PUBLISHED.iter().for_each(|p| p.store(0, SeqCst));
        OVERLAPS.store(0, SeqCst);
        MAPS.store(0, SeqCst);
        let aspace = AddressSpace::new()?;
        for i in [0, LONG] {
            aspace
                .map_zeroed(long_page(i), LONG, Attributes::USER_DATA)
                .ok()?;
        }
        let threads: [Body; MAPPERS + 1] = [(mapper, 0), (mapper, 1), (toucher, 0)];
        let (mut forks, mut refused) = (0, 0);
        let joined = run_threads(&aspace, &threads, || {
            match aspace.fork() {
                Ok(child) => drop(child),
                Err(_) => refused += 1,
            }
            forks += 1;
            sched::sleep_ms(1);
        });
        let left = aspace.mapped_pages();
        let faults = aspace.faults_resolved();
        Some((joined, forks, refused, left, faults))
    };
    let _ = run(); // warm-up
    let before = resources();
    let seen = run();
    let after = resources();
    let (failed, wrong) = (FAILED.load(SeqCst), WRONG.load(SeqCst));
    let (maps, overlaps) = (MAPS.load(SeqCst), OVERLAPS.load(SeqCst));
    let rounds = ROUNDS.load(SeqCst);
    r.check(
        "aspace-map-threads",
        matches!(seen, Some((true, forks, 0, left, _)) if forks > 20 && left == 2 * LONG)
            && maps > 50
            && rounds > 20
            && overlaps == 0
            && failed == 0
            && wrong == 0
            && before == after,
        format_args!(
            "{maps} mappings made and unmapped, {rounds} rounds of the long-lived pages: {failed} calls or accesses failed, {wrong} wrong words, {overlaps} overlaps; (joined, forks, refused, pages left, (write, translation) faults resolved) {seen:?}; (heap, frames, ASIDs) free {before:?} -> {after:?}"
        ),
    );
}

/// Pages of one mapping of `aspace-unmap-reuse`: one batch of `unmap`.
const BATCH_PAGES: u64 = 16;
/// Frames left free for it: one mapping and little more, so that the next one is made of what
/// has only just been unmapped. (The frame allocator goes round all free memory before it gives
/// a frame out again.) The page tables are there already.
const FREE_FRAMES: usize = 20;

static PASSES: AtomicU64 = AtomicU64::new(0);

/// The first word of each page is its mapping's owner's, the second the reader's.
fn check_pages(va: u64) {
    for page in 0..BATCH_PAGES {
        let at = va + page * PAGE_SIZE;
        expect(at, at | OWNER);
        match load(at + 8) {
            Some(word) => own_word(at + 8, word),
            None => {
                FAILED.fetch_add(1, SeqCst);
            }
        }
    }
}

/// Maps, writes, checks and unmaps; `publish` also shows the range to the reader and waits
/// until it has been over it, so that its CPU has the translations.
fn remapper(publish: usize) {
    let Some(aspace) = kcore::thread::current().and_then(|t| t.address_space()) else {
        return;
    };
    while !STOP.load(SeqCst) {
        let Ok(va) = aspace.map(BATCH_PAGES * PAGE_SIZE) else {
            continue; // the other one has the frames
        };
        for page in 0..BATCH_PAGES {
            let at = va + page * PAGE_SIZE;
            expect(at, 0);
            store(at, at | OWNER);
        }
        if publish != 0 {
            PUBLISHED[0].store(va, SeqCst);
            let passes = PASSES.load(SeqCst);
            while PASSES.load(SeqCst) < passes + 2 && !STOP.load(SeqCst) {
                core::hint::spin_loop();
            }
        }
        check_pages(va);
        if aspace.unmap(va, BATCH_PAGES * PAGE_SIZE).is_err() {
            FAILED.fetch_add(1, SeqCst);
        }
        MAPS.fetch_add(1, SeqCst);
    }
}

/// Reads and writes the published range over and over, while it is unmapped too.
fn reader(_: usize) {
    while !STOP.load(SeqCst) {
        let va = PUBLISHED[0].load(SeqCst);
        if va != 0 {
            for page in 0..BATCH_PAGES {
                let at = va + page * PAGE_SIZE;
                if let Some(word) = load(at) {
                    own_word(at, word);
                }
                let _ = copy_to_user(at + 8, &((at + 8) | TOUCHER).to_le_bytes());
            }
            PASSES.fetch_add(1, SeqCst);
        }
    }
}

/// Every frame but [`FREE_FRAMES`].
fn hog() -> Vec<kcore::mm::OwnedFrames> {
    let mut held = Vec::new();
    let mut chunk = 256;
    loop {
        // Read once: other CPUs allocate and free meanwhile.
        let spare = kcore::mm::frame_stats().0.saturating_sub(FREE_FRAMES);
        let want = chunk.min(spare);
        if want == 0 {
            break;
        }
        match kcore::mm::alloc_frames(want, 1) {
            Some(frames) => held.push(frames),
            None => chunk = want / 2,
        }
    }
    held
}

/// A frame freed by `unmap` is used again only when no CPU has its old translation: with next
/// to no other memory, the next mapping gets it at once, while a third CPU keeps reading and
/// writing the old addresses.
fn reuse(r: &mut Results) {
    let run = || {
        PUBLISHED[0].store(0, SeqCst);
        PASSES.store(0, SeqCst);
        MAPS.store(0, SeqCst);
        let aspace = AddressSpace::new()?;
        // Both mappings' page tables, before memory is short.
        let ranges = [(); 2].map(|()| aspace.map(BATCH_PAGES * PAGE_SIZE));
        for va in ranges.into_iter().flatten() {
            aspace.unmap(va, BATCH_PAGES * PAGE_SIZE).ok()?;
        }
        let threads: [Body; 3] = [(remapper, 1), (reader, 0), (remapper, 0)];
        let mut held = Vec::new();
        let joined = run_threads(&aspace, &threads, || {
            if held.is_empty() {
                held = hog();
            }
            sched::sleep_ms(1);
        });
        drop(held);
        Some((joined, aspace.mapped_pages()))
    };
    let _ = run(); // warm-up
    let before = resources();
    let seen = run();
    let after = resources();
    let (failed, wrong) = (FAILED.load(SeqCst), WRONG.load(SeqCst));
    let (maps, passes) = (MAPS.load(SeqCst), PASSES.load(SeqCst));
    // On one CPU the threads take turns by the time slice: few rounds, and no other CPU's
    // translations to get wrong.
    let enough = if crate::smp::ready_count() > 1 { 50 } else { 0 };
    r.check(
        "aspace-unmap-reuse",
        seen == Some((true, 0))
            && maps > enough
            && passes > 50
            && failed == 0
            && wrong == 0
            && before == after,
        format_args!(
            "{maps} mappings of {BATCH_PAGES} pages with {FREE_FRAMES} frames free, read and written by another CPU in {passes} passes: {failed} calls failed, {wrong} words of another mapping; (joined, pages left) {seen:?}; (heap, frames, ASIDs) free {before:?} -> {after:?}"
        ),
    );
}
