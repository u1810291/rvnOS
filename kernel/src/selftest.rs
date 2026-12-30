//! Boot self-tests (`selftest` on the command line). Output lines `TEST <name>: PASS|FAIL`.

mod aspace;
mod lock;

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use fdt::Fdt;
use kcore::boot::BootInfo;
use kcore::exception::{EC_DABT_CURRENT, Esr, TrapFrame};
use kcore::resources::{ClaimError, claim_mmio};
use kcore::sync::IrqCell;

// Touched only by the boot CPU and its synchronous exceptions: plain loads and stores.
static BRK_HITS: AtomicU32 = AtomicU32::new(0);
/// Address a self-test expects a data abort on (0 = none expected).
static EXPECTED_FAULT: AtomicU64 = AtomicU64::new(0);
/// ESR of the last expected data abort.
static FAULT_ESR: AtomicU64 = AtomicU64::new(0);

/// Synchronous exception hook: skips the self-test breakpoint and expected probe faults,
/// rejects everything else.
pub fn sync_hook(frame: &mut TrapFrame) -> bool {
    let esr = Esr(frame.esr);
    if esr.brk_immediate() == Some(kcore::cpu::SELFTEST_BRK_IMM) {
        frame.elr += 4;
        BRK_HITS.fetch_add(1, Ordering::Relaxed); // self-tests run after the MMU is on
        return true;
    }
    let expected = EXPECTED_FAULT.load(Ordering::Relaxed);
    if expected != 0 && esr.class() == EC_DABT_CURRENT && frame.far == expected {
        EXPECTED_FAULT.store(0, Ordering::Relaxed);
        FAULT_ESR.store(frame.esr, Ordering::Relaxed);
        frame.elr += 4;
        return true;
    }
    false
}

/// The count of checks, shared with `crate::fstest`.
#[derive(Default)]
pub(crate) struct Results {
    pub(crate) passed: u32,
    pub(crate) total: u32,
}

impl Results {
    pub(crate) fn skip(&self, name: &str, why: &str) {
        kprintln!("TEST {name}: SKIP ({why})");
    }

    pub(crate) fn check(&mut self, name: &str, ok: bool, detail: core::fmt::Arguments<'_>) {
        self.total += 1;
        if ok {
            self.passed += 1;
        }
        kprintln!(
            "TEST {name}: {} ({detail})",
            if ok { "PASS" } else { "FAIL" }
        );
    }
}

pub fn run(fdt: &Fdt, info: Option<&BootInfo>, slow: bool) -> bool {
    let mut r = Results {
        passed: 0,
        total: 0,
    };

    let first_ram = fdt.memory().next();
    r.check(
        "dt-memory",
        first_ram.is_some(),
        format_args!("{} region(s)", fdt.memory().count()),
    );

    let console = fdt.stdout().and_then(|(n, _)| n.mmio_region(0));
    let again = console.map(|c| claim_mmio(c.base, c.size).err());
    r.check(
        "mmio-exclusive",
        again == Some(Some(ClaimError::AlreadyClaimed)),
        format_args!("second console claim -> {again:?}"),
    );
    let ram_claim = first_ram.map(|m| claim_mmio(m.base, 0x1000).err());
    r.check(
        "mmio-not-ram",
        ram_claim == Some(Some(ClaimError::OverlapsRam)),
        format_args!("claim in RAM -> {ram_claim:?}"),
    );

    let before = BRK_HITS.load(Ordering::Relaxed);
    kcore::cpu::selftest_breakpoint();
    let hits = BRK_HITS.load(Ordering::Relaxed) - before;
    r.check(
        "exception-brk",
        hits == 1,
        format_args!("{hits} BRK exception(s) taken and returned"),
    );

    if crate::tick::running() {
        timer_test(&mut r);
    } else {
        r.check("timer-irq", false, format_args!("no timer bound"));
    }
    devgraph_test(&mut r);
    rtc_tests(&mut r, slow);
    mmu_tests(&mut r, console.map(|c| c.base));
    frame_test(&mut r, info);
    heap_test(&mut r);
    error_tests(&mut r);
    map_shared_test(&mut r);
    alloc_failure_tests(&mut r);
    try_arc_test(&mut r);
    smp_tests(&mut r);
    sched_tests(&mut r, slow);
    lock::tests(&mut r);
    kstack_tests(&mut r);
    idle_wakeup_test(&mut r);
    watchdog_tests(&mut r);
    user_tests(&mut r);
    aspace::tests(&mut r);
    device_tests(&mut r);
    driver_lifecycle_tests(&mut r);
    pci_graph_test(&mut r);

    kprintln!("selftest: {}/{} passed", r.passed, r.total);
    r.passed == r.total
}

fn timer_test(r: &mut Results) {
    const TICKS: u64 = 20;
    let period = crate::tick::period();
    let freq = crate::tick::frequency();
    // Start just after a tick. One that is overdue at the start would count at once and leave the
    // next where it was due, so that the ticks take up to a period less than they should.
    let before = crate::tick::ticks();
    let late = kcore::timer::counter() + 5 * period + freq;
    while crate::tick::ticks() == before && kcore::timer::counter() < late {
        kcore::cpu::wait_for_interrupt();
    }
    // Sample the tick count and the counter together: with preemption, a tick (or a whole
    // time slice) could otherwise fall between the two reads and skew the measurement.
    let (start_ticks, start) =
        kcore::irq::without_interrupts(|| (crate::tick::ticks(), kcore::timer::counter()));
    let give_up = start + 5 * TICKS * period + freq;
    while crate::tick::ticks() < start_ticks + TICKS && kcore::timer::counter() < give_up {
        kcore::cpu::wait_for_interrupt();
    }
    let (end_ticks, end) =
        kcore::irq::without_interrupts(|| (crate::tick::ticks(), kcore::timer::counter()));
    let elapsed = end - start;
    let got = end_ticks - start_ticks;
    // The tick before the start may have been handled late, by less than a period, and the next
    // is due as if it had not: hence TICKS - 1, and a quarter period for the latency of one that
    // fires during the start sample.
    let floor = (TICKS - 1) * period - period / 4;
    let ok = got >= TICKS && elapsed >= floor && elapsed <= 3 * TICKS * period;
    r.check(
        "timer-irq",
        ok,
        format_args!(
            "{got} ticks in {} us, expected ~{} us; late {}, unhandled IRQs {}",
            kcore::timer::ticks_to_us(elapsed, freq),
            kcore::timer::ticks_to_us(TICKS * period, freq),
            crate::tick::late_ticks(),
            crate::interrupts::unhandled_count()
        ),
    );
}

static DATA_PROBE: AtomicU32 = AtomicU32::new(0);

fn mmu_tests(r: &mut Results, console: Option<u64>) {
    let text = run as fn(&Fdt, Option<&BootInfo>, bool) -> bool as usize as u64;
    let data = &DATA_PROBE as *const AtomicU32 as u64;
    let stack_var = 0u64;
    let stack = &stack_var as *const u64 as u64;

    let text_pa = kcore::mm::translate(text);
    r.check(
        "mmu-linear-map",
        kcore::mm::is_enabled()
            && text >= mm::paging::UPPER_BASE
            && text_pa == Some(kcore::mm::virt_to_phys(text))
            && kcore::mm::translate(stack) == Some(kcore::mm::virt_to_phys(stack)),
        format_args!(
            "MMU {}, kernel at the high half: text {text:#x} -> {text_pa:x?}",
            if kcore::mm::is_enabled() { "on" } else { "off" }
        ),
    );
    // Hardware checks of the permissions (AT S1E1R / S1E1W), not of our own bookkeeping.
    let text_w = kcore::mm::is_writable(text);
    let data_w = kcore::mm::is_writable(data);
    let stack_w = kcore::mm::is_writable(stack);
    r.check(
        "w^x",
        !text_w && data_w && stack_w,
        format_args!("text writable {text_w}, data writable {data_w}, stack writable {stack_w}"),
    );
    let device = console.map(|c| kcore::mm::translate(kcore::mm::phys_to_virt(c)) == Some(c));
    r.check(
        "mmio-mapped",
        device == Some(true),
        format_args!("console registers translate: {device:?}"),
    );

    // Page 0 is never RAM or a claimed device on QEMU virt (flash) and is not claimed on GS101.
    let va = 0x1000;
    EXPECTED_FAULT.store(va, Ordering::Relaxed);
    let probe = kcore::mm::probe_unmapped(va);
    let missed = EXPECTED_FAULT.swap(0, Ordering::Relaxed) != 0;
    let esr = Esr(FAULT_ESR.load(Ordering::Relaxed));
    let dfsc = esr.iss() & 0x3f;
    // DFSC 0b0001LL = translation fault at level LL.
    let translation_fault = (0x04..=0x07).contains(&dfsc);
    r.check(
        "unmapped-fault",
        probe.is_ok() && !missed && translation_fault,
        format_args!(
            "load from {va:#x}: {probe:?}, DFSC {dfsc:#04x} (translation fault, level {})",
            dfsc & 3
        ),
    );
}

fn frame_test(r: &mut Results, info: Option<&BootInfo>) {
    const N: usize = 10_000;
    let (free_before, total) = kcore::mm::frame_stats();
    let mut frames = Vec::with_capacity(N);
    for _ in 0..N {
        match kcore::mm::alloc_frames(1, 1) {
            Some(f) => frames.push(f),
            None => break,
        }
    }
    // Fill each frame with a pattern derived from its address, then verify all of them:
    // aliasing between frames, or with memory the kernel uses, would corrupt the patterns.
    for f in &mut frames {
        let tag = f.phys();
        for (i, chunk) in f
            .as_bytes_mut()
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .enumerate()
        {
            *chunk = (tag ^ i as u64).to_le_bytes();
        }
    }
    let intact = frames.iter().all(|f| {
        let words = f.as_bytes().as_chunks::<8>().0;
        words
            .iter()
            .enumerate()
            .all(|(i, c)| u64::from_le_bytes(*c) == f.phys() ^ i as u64)
    });
    let kernel_owned = |pa: u64| {
        info.is_some_and(|b| {
            (b.load_base..b.load_base + b.image_size).contains(&pa)
                || (b.dtb_phys..b.dtb_phys + 0x10_0000).contains(&pa)
        })
    };
    let no_kernel_overlap = frames.iter().all(|f| !kernel_owned(f.phys()));
    let mut addrs: Vec<u64> = frames.iter().map(|f| f.phys()).collect();
    addrs.sort_unstable();
    addrs.dedup();
    let unique = addrs.len() == frames.len();
    let got = frames.len();
    drop(frames);
    let (free_after, _) = kcore::mm::frame_stats();
    r.check(
        "frames",
        got == N && intact && no_kernel_overlap && unique && free_after == free_before,
        format_args!(
            "{got} frames written+verified {intact}, unique {unique}, clear of image/DTB {no_kernel_overlap}; free {free_before} -> {free_after} of {total}"
        ),
    );

    let big = kcore::mm::alloc_frames(64, 64);
    let aligned = big.as_ref().map(|f| f.phys() % (64 * 4096) == 0);
    r.check(
        "frames-contiguous",
        aligned == Some(true),
        format_args!(
            "64 pages aligned to 256 KiB: {:x?}",
            big.as_ref().map(|f| f.phys())
        ),
    );
}

fn heap_test(r: &mut Results) {
    let (free_before, size) = kcore::mm::heap_stats();
    let ok = {
        let mut v: Vec<u64> = Vec::new();
        for i in 0..50_000u64 {
            v.push(i * 3);
        }
        let mut map = BTreeMap::new();
        for i in 0..5_000u32 {
            map.insert(i.wrapping_mul(2_654_435_761), i);
        }
        let boxed: Box<[u8; 4096]> = Box::new([0xa5; 4096]);
        v.iter().enumerate().all(|(i, &x)| x == i as u64 * 3)
            && map.len() == 5_000
            && map.values().map(|&x| u64::from(x)).sum::<u64>() == 4_999 * 5_000 / 2
            && boxed.iter().all(|&b| b == 0xa5)
    };
    let (free_after, _) = kcore::mm::heap_stats();
    r.check(
        "heap",
        ok && free_after == free_before,
        format_args!(
            "Vec 50k, BTreeMap 5k, Box 4 KiB; free {free_before} -> {free_after} of {size} bytes"
        ),
    );
}

/// REL-003 for the one system call that allocates (`read_input`): the first, second, ... last
/// heap allocation of the call fails in turn. Each must end in `ENOMEM` with the queued events
/// still queued, and the heap must end where it began (docs/design/overflow-and-allocation-failure.md).
fn alloc_failure_tests(r: &mut Results) {
    use crate::process::{sys, take_input};
    const EVENTS: usize = 8;
    if !crate::inputs::is_present() {
        r.skip("alloc-failure-input", "no input device");
        return;
    }
    let drain = || while crate::inputs::queued() > 0 && take_input(32, || true).is_ok() {};
    drain();
    let (free_before, size) = kcore::mm::heap_stats();

    // The call without a failure: how many allocations does it make?
    crate::inputs::test_enqueue(EVENTS);
    kcore::mm::inject_arm(u64::MAX);
    let clean = take_input(EVENTS as u64, || true);
    let (allocations, _) = kcore::mm::inject_disarm();
    let clean_ok = matches!(&clean, Ok((n, bytes)) if *n == EVENTS && bytes.len() == EVENTS * 16);
    drop(clean);

    let mut wrong = Vec::new();
    for nth in 1..=allocations {
        crate::inputs::test_enqueue(EVENTS);
        kcore::mm::inject_arm(nth);
        let result = take_input(EVENTS as u64, || true);
        let (_, fired) = kcore::mm::inject_disarm();
        let queued = crate::inputs::queued();
        if !(fired && matches!(result, Err(e) if e == sys::ENOMEM) && queued == EVENTS) {
            wrong.push((nth, fired, result.map(|(n, _)| n), queued));
        }
        drain();
    }
    let (free_after, _) = kcore::mm::heap_stats();
    r.check(
        "alloc-failure-input",
        clean_ok && allocations > 0 && wrong.is_empty() && free_after == free_before,
        format_args!(
            "{allocations} allocations in read_input; each failed in turn gives ENOMEM and keeps the {EVENTS} queued events; \
             heap free {free_before} -> {free_after} of {size}; unexpected (nth, fired, result, queued): {wrong:?}"
        ),
    );
}

/// The counted pointer of user pages (`kcore::try_arc`): one drop of the value, by the last
/// holder; mutable access only to a sole holder; no memory hands the value back.
fn try_arc_test(r: &mut Results) {
    use core::sync::atomic::AtomicUsize;
    use kcore::try_arc::TryArc;

    static DROPS: AtomicUsize = AtomicUsize::new(0);
    struct Value(u64);
    impl Drop for Value {
        fn drop(&mut self) {
            DROPS.fetch_add(1, Ordering::Relaxed);
        }
    }

    let (free_before, _) = kcore::mm::heap_stats();
    let mut steps = Vec::new();
    if let Ok(mut first) = TryArc::try_new(Value(1)) {
        steps.push(TryArc::get_mut(&mut first).is_some());
        let mut second = first.clone();
        steps.push(TryArc::get_mut(&mut first).is_none() && TryArc::get_mut(&mut second).is_none());
        steps.push(second.0 == 1);
        drop(first);
        steps.push(DROPS.load(Ordering::Relaxed) == 0);
        if let Some(value) = TryArc::get_mut(&mut second) {
            value.0 = 2;
        }
        steps.push(second.0 == 2);
        drop(second);
        steps.push(DROPS.load(Ordering::Relaxed) == 1);
    }

    kcore::mm::inject_arm(1);
    let refused = TryArc::try_new(Value(3));
    let (_, fired) = kcore::mm::inject_disarm();
    steps.push(fired && matches!(&refused, Err(value) if value.0 == 3));
    drop(refused);
    steps.push(DROPS.load(Ordering::Relaxed) == 2);
    let after_drops = steps.iter().filter(|&&ok| ok).count();
    drop(steps);
    let (free_after, _) = kcore::mm::heap_stats();
    r.check(
        "try-arc",
        after_drops == 8 && free_after == free_before,
        format_args!(
            "{after_drops} of 8 steps: clone, drop, get_mut and a refused allocation; heap free {free_before} -> {free_after}"
        ),
    );
}

fn devgraph_test(r: &mut Results) {
    let Some((s, fault)) = crate::devices::summary() else {
        r.check("devgraph", false, format_args!("graph did not run"));
        return;
    };
    // With fault injection the injected node and its dependents are expected casualties;
    // what must still hold is: no cycles, no real failures, and the rest bound.
    let ok = s.cycle == 0 && s.failed == 0 && s.bound > 0 && (fault.is_some() || s.healthy());
    r.check(
        "devgraph",
        ok,
        format_args!(
            "{} nodes, {} waves, {} bound, {} absent, {} timed out, {} skipped{}",
            s.nodes,
            s.waves,
            s.bound,
            s.absent,
            s.timed_out,
            s.skipped,
            if fault.is_some() {
                " (fault injection on)"
            } else {
                ""
            }
        ),
    );
}

fn rtc_tests(r: &mut Results, slow: bool) {
    let Some(now) = crate::rtc::now() else {
        r.skip("rtc", "no RTC bound");
        return;
    };
    // QEMU seeds the PL031 from the host clock: anything before 2020 means a bad read.
    r.check(
        "rtc",
        now > 1_577_836_800,
        format_args!("{}", pl031::DateTime::from_unix(u64::from(now))),
    );
    if !slow {
        r.skip("rtc-alarm-irq", "needs selftest.slow (waits ~2 s)");
        return;
    }
    // End-to-end SPI path: PL031 match interrupt (an SPI) → GIC distributor routing → handler.
    let before = crate::rtc::alarms();
    let freq = kcore::timer::frequency();
    let start = kcore::timer::counter();
    let target = crate::rtc::alarm_in(2);
    while crate::rtc::alarms() == before && kcore::timer::counter() - start < 5 * freq {
        kcore::cpu::wait_for_interrupt();
    }
    let waited = kcore::timer::ticks_to_us(kcore::timer::counter() - start, freq);
    let fired = crate::rtc::alarms() > before;
    r.check(
        "rtc-alarm-irq",
        fired && (900_000..=3_500_000).contains(&waited),
        format_args!("alarm for {target:?} fired {fired} after {waited} us (expected 1-2 s)"),
    );
}

/// Runs for a while, so that a release can arrive in the middle.
struct SlowIrq {
    started: AtomicU32,
    finished: AtomicU32,
}

const SLOW_SGI: u32 = 6;
static SLOW: kcore::sync::IrqCell<Option<alloc::sync::Arc<SlowIrq>>> =
    kcore::sync::IrqCell::new(None);

impl crate::interrupts::IrqHandler for SlowIrq {
    fn handle(&self) {
        self.started.store(1, Ordering::Release);
        let end = kcore::timer::counter() + kcore::timer::frequency() / 20;
        while kcore::timer::counter() < end {
            core::hint::spin_loop();
        }
        self.finished.store(1, Ordering::Release);
    }
}

/// Registers the slow handler on this CPU and interrupts it.
fn slow_irq_thread(_: usize) {
    use crate::interrupts;
    if let Some(handler) = SLOW.with(|s| s.clone()) {
        let ok = interrupts::register_shared(SLOW_SGI, gic_v3::Trigger::Edge, handler).is_ok();
        if ok {
            interrupts::send_sgi(SLOW_SGI, kcore::cpu::affinity());
        }
    }
}

/// `release` returns only once a handler running on another CPU has finished and its reference
/// is gone: that is what makes it safe to tear the device down next.
fn irq_release_test(r: &mut Results) {
    let me = kcore::cpu::id();
    let Some(other) = (0..kcore::smp::MAX_CPUS).find(|&c| c != me && kcore::smp::is_online(c))
    else {
        r.skip("irq-release", "one CPU");
        return;
    };
    let handler = alloc::sync::Arc::new(SlowIrq {
        started: AtomicU32::new(0),
        finished: AtomicU32::new(0),
    });
    SLOW.with(|s| *s = Some(handler.clone()));
    let thread = sched::spawn(other, PRIO_NORMAL, "slow-irq", slow_irq_thread, 0);
    let started =
        thread.is_some() && wait_until(1000, || handler.started.load(Ordering::Acquire) == 1);
    let running = handler.finished.load(Ordering::Acquire) == 0;
    let released = crate::interrupts::release(SLOW_SGI);
    let finished = handler.finished.load(Ordering::Acquire) == 1;
    drop(SLOW.with(|s| s.take()));
    let left = alloc::sync::Arc::strong_count(&handler);
    // The next test counts heap bytes: this thread must have given its own back.
    let _ = wait_until(3000, || thread.is_none_or(|t| gone(&[t]))) && stacks_released();
    r.check(
        "irq-release",
        started && running && released.is_ok() && finished && left == 1,
        format_args!(
            "handler running on CPU {other} (started {started}, unfinished {running}) when CPU {me} released its line: {released:?}, finished on return {finished}, {left} reference(s) left"
        ),
    );
}

/// The `Driver` lifecycle (D2.4) on real devices: a removed device gives up its registers, its
/// interrupt line and its service, and comes back working; the graph keeps suppliers bound
/// while they are in use.
fn driver_lifecycle_tests(r: &mut Results) {
    use crate::devices::{self, LifecycleError};
    use devgraph::{RebindError, RemoveError};
    const CYCLES: usize = 4;

    let rtc = devices::path_of("pl031-rtc").filter(|_| crate::rtc::now().is_some());
    let Some(rtc) = rtc else {
        r.skip("driver-rebind", "no RTC bound");
        r.skip("driver-suppliers", "no RTC bound");
        return;
    };
    let before = crate::rtc::now();
    let mut result = Ok(());
    let (mut hidden, mut alarms) = (0, 0);
    let mut heap = [0; CYCLES];
    for free in &mut heap {
        result = result.and_then(|()| devices::unbind(&rtc));
        hidden += usize::from(crate::rtc::now().is_none());
        result = result.and_then(|()| devices::bind(&rtc));
        alarms += usize::from(alarm_arrives());
        *free = kcore::mm::heap_stats().0;
    }
    let twice = devices::bind(&rtc);
    let after = crate::rtc::now();
    // The first cycle may still grow a collection; from then on nothing may be lost.
    let leaked = heap[0] as i64 - heap[CYCLES - 1] as i64;
    r.check(
        "driver-rebind",
        result.is_ok()
            && hidden == CYCLES
            && alarms == CYCLES
            && twice == Err(LifecycleError::Rebind(RebindError::AlreadyBound))
            && after >= before
            && leaked == 0,
        format_args!(
            "{rtc}: {CYCLES} unbind/bind cycles {result:?}, clock gone {hidden} times, alarm interrupt after {alarms} rebinds, second bind {twice:?}, heap lost {leaked} bytes"
        ),
    );

    let (Some(gpio), Some(keys)) = (
        devices::path_of("pl061-gpio"),
        devices::path_of("gpio-keys"),
    ) else {
        r.skip("driver-suppliers", "no GPIO keys");
        return;
    };
    let at_start = devices::summary();
    let in_use = devices::unbind(&gpio);
    if in_use == Err(LifecycleError::Remove(RemoveError::NotBound)) {
        r.skip("driver-suppliers", "the GPIO controller is not bound");
        return;
    }
    let removed = devices::unbind(&keys).and_then(|()| devices::unbind(&gpio));
    let again = devices::unbind(&gpio);
    let early = devices::bind(&keys);
    let bound = devices::bind(&gpio).and_then(|()| devices::bind(&keys));
    let fixed = devices::path_of("gic-v3").map(|p| devices::unbind(&p));
    let unknown = devices::unbind("/no-such-node");
    // As before, whatever else is wrong with the machine.
    let restored = devices::summary() == at_start;
    r.check(
        "driver-suppliers",
        matches!(
            in_use,
            Err(LifecycleError::Remove(RemoveError::InUse { .. }))
        ) && removed.is_ok()
            && again == Err(LifecycleError::Remove(RemoveError::NotBound))
            && matches!(
                early,
                Err(LifecycleError::Rebind(RebindError::SupplierNotReady { .. }))
            )
            && bound.is_ok()
            && fixed == Some(Err(LifecycleError::Fixed))
            && unknown == Err(LifecycleError::NoDevice)
            && restored,
        format_args!(
            "{gpio} while {keys} is bound: {in_use:?}; both removed {removed:?}, again {again:?}; keys first {early:?}; both bound {bound:?}; GIC {fixed:?}; unknown {unknown:?}; graph as before {restored}"
        ),
    );
}

/// PCI functions are devices of the graph (D2.6), found by their own path, and removable
/// (D2.7): the disk's goes away and comes back in the same window space. Its host bridge stays.
fn pci_graph_test(r: &mut Results) {
    use crate::devices::{self, LifecycleError};
    use devgraph::{RebindError, RemoveError};

    let (Some(bridge), Some(path)) = (devices::path_of("pci-host"), crate::block::path()) else {
        r.skip("pci-graph", "no PCI host bridge or no disk");
        return;
    };
    if !path.starts_with(&alloc::format!("{bridge}/")) {
        r.skip("pci-graph", "the primary disk is not a PCI function");
        return;
    }
    let used = crate::pci::window_used();
    let removed = devices::unbind(&path);
    let again = devices::unbind(&path);
    let bound = devices::bind(&path);
    let twice = devices::bind(&path);
    let mut sector = [0u8; crate::block::SECTOR_SIZE];
    let read = crate::block::read(0, &mut sector);
    let host = devices::unbind(&bridge);
    let used_after = crate::pci::window_used();
    r.check(
        "pci-graph",
        removed.is_ok()
            && again == Err(LifecycleError::Remove(RemoveError::NotBound))
            && bound.is_ok()
            && twice == Err(LifecycleError::Rebind(RebindError::AlreadyBound))
            && read.is_ok()
            && host == Err(LifecycleError::Fixed)
            && used_after == used,
        format_args!(
            "{path}: unbind {removed:?}, again {again:?}; bind {bound:?}, again {twice:?}; read {read:?}; {bridge} unbind {host:?}; window bytes used {used} -> {used_after}"
        ),
    );
}

/// Whether an alarm for the current second interrupts. The second may end between reading the
/// clock and setting the match, which then never happens: try again.
fn alarm_arrives() -> bool {
    let before = crate::rtc::alarms();
    (0..5).any(|_| {
        crate::rtc::alarm_in(0).is_some() && wait_until(100, || crate::rtc::alarms() > before)
    })
}

/// Checks run on each CPU in its own context; returns a bitmask of failures.
fn percpu_checks() -> u64 {
    let mut fail = 0;
    let me = kcore::cpu::id();
    if crate::smp::cpus().get(me).map(|d| d.affinity) != Some(kcore::cpu::affinity()) {
        fail |= 1 << 0; // TPIDR_EL1 id does not match this CPU's MPIDR
    }
    if !kcore::mm::is_enabled() {
        fail |= 1 << 1;
    }
    let text = percpu_checks as fn() -> u64 as usize as u64;
    if kcore::mm::translate(text) != Some(kcore::mm::virt_to_phys(text))
        || kcore::mm::is_writable(text)
    {
        fail |= 1 << 2; // linear map / W^X as seen by this CPU's MMU
    }
    let before = BRK_HITS.load(Ordering::Relaxed);
    kcore::cpu::selftest_breakpoint();
    if BRK_HITS.load(Ordering::Relaxed) != before + 1 {
        fail |= 1 << 3;
    }
    let freq = kcore::timer::frequency();
    let (t, start) = (crate::tick::ticks(), kcore::timer::counter());
    while crate::tick::ticks() < t + 3 && kcore::timer::counter() - start < freq / 5 {
        kcore::cpu::wait_for_interrupt();
    }
    if crate::tick::ticks() < t + 3 {
        fail |= 1 << 4; // this CPU's banked timer PPI is not ticking
    }
    let v: Vec<u64> = (0..1000).collect();
    if v.iter().sum::<u64>() != 499_500 {
        fail |= 1 << 5;
    }
    fail
}

static CONTENDED: kcore::sync::IrqCell<u64> = kcore::sync::IrqCell::new(0);
const LOCK_ROUNDS: u64 = 20_000;

fn contend() -> u64 {
    for _ in 0..LOCK_ROUNDS {
        CONTENDED.with(|c| *c += 1);
    }
    0
}

static RACY: AtomicU64 = AtomicU64::new(0);

/// Unsynchronised read-modify-write (separate load and store): lost updates are the
/// observable proof that CPUs really ran at the same time, which is what gives the
/// spinlock test its meaning.
fn race() -> u64 {
    for _ in 0..LOCK_ROUNDS {
        let v = RACY.load(Ordering::Relaxed);
        RACY.store(v + 1, Ordering::Relaxed);
    }
    0
}

fn heap_stress() -> u64 {
    let me = kcore::cpu::id() as u64;
    let mut fail = 0;
    for i in 0..300u64 {
        let n = 1 + (i * 7) % 64;
        let v: Vec<u64> = (0..n).map(|x| x ^ (me << 32)).collect();
        let b = Box::new([me as u8; 64]);
        if v.iter()
            .enumerate()
            .any(|(x, &y)| y != x as u64 ^ (me << 32))
            || b.iter().any(|&x| x != me as u8)
        {
            fail += 1;
        }
    }
    fail
}

/// Runs `f` on every ready CPU at once (secondaries through the mailbox, then here) and
/// returns the summed results, or `None` if a CPU did not finish in time.
fn on_all_cpus(f: fn() -> u64, timeout_ms: u64) -> Option<u64> {
    let tickets: Vec<(usize, u64)> = (1..crate::smp::cpus().len())
        .filter_map(|c| crate::smp::call_async(c, f).map(|t| (c, t)))
        .collect();
    let mut total = f();
    for (cpu, ticket) in tickets {
        total += crate::smp::wait(cpu, ticket, timeout_ms)?;
    }
    Some(total)
}

/// The soft watchdog (F4): armed, and every online CPU's heartbeat advances. Prints what the run
/// measured, which is what the limit is chosen from (docs/design/soft-watchdog.md).
fn watchdog_tests(r: &mut Results) {
    let n = crate::smp::cpus().len().clamp(1, kcore::smp::MAX_CPUS);
    if crate::watchdog::is_armed() {
        let before: Vec<u64> = (0..n).map(crate::watchdog::last_beat).collect();
        sched::sleep_ms(50); // five ticks
        let stuck: Vec<usize> = (0..n)
            .filter(|&c| {
                kcore::smp::is_online(c)
                    && crate::watchdog::last_beat(c) <= before[c]
                    // Tickless idle stops the tick on purpose (watchdog::set_idle).
                    && !crate::watchdog::is_idle(c)
            })
            .collect();
        r.check(
            "watchdog-heartbeat",
            stuck.is_empty(),
            format_args!(
                "limit {} ms, {n} CPUs, CPUs neither beating nor idle: {stuck:?}",
                crate::watchdog::limit_ms()
            ),
        );
    } else {
        r.skip("watchdog", "off");
    }
    let (gaps, wait) = crate::watchdog::measured();
    kprintln!(
        "watchdog: longest gap between timer interrupts so far, per CPU (us): {:?}; longest lock wait {wait} us",
        &gaps[..n]
    );
}

/// R8 (docs/design/typed-errors.md): recoverable failures come back as typed errors, the caller sees
/// which one, and a failed attempt gives back everything it took.
fn error_tests(r: &mut Results) {
    use alloc::string::ToString;
    use kcore::mm::{AddressSpace, USER_BASE, UserMapError};
    use mm::PAGE_SIZE;
    use mm::paging::Attributes;
    if !sched::is_running() {
        r.skip("typed-errors", "scheduler not running");
        return;
    }
    stacks_released();
    let (frames_before, _) = kcore::mm::frame_stats();
    // Not an ELF: the spawn fails with its own variant and starts nothing.
    let not_elf = process::spawn("garbage", b"not an ELF", 0, 0, 0);
    let attrs = Attributes::USER_DATA;
    let mapped = AddressSpace::new().map(|a| {
        let page = |va| a.map_zeroed(va, 1, attrs);
        (
            page(USER_BASE + 1),                        // not page aligned
            a.map_zeroed(USER_BASE, usize::MAX, attrs), // length overflows
            page(USER_BASE),                            // fine
            page(USER_BASE),                            // already mapped
            a.write(USER_BASE + 16 * PAGE_SIZE, &[1]),  // nothing mapped there
        )
    });
    let (frames_after, _) = kcore::mm::frame_stats();
    let ok = not_elf == Err(process::SpawnError::NotElf)
        && mapped
            == Some((
                Err(UserMapError::BadRange),
                Err(UserMapError::TooLarge),
                Ok(()),
                Err(UserMapError::Conflict),
                Err(UserMapError::Unmapped),
            ))
        && frames_after == frames_before
        // The reports people grep keep their text.
        && process::SpawnError::NotElf.to_string() == "not a loadable AArch64 ELF"
        && UserMapError::BadRange.to_string()
            == "not a page-aligned user range with user attributes";
    r.check(
        "typed-errors",
        ok,
        format_args!(
            "spawn(garbage) = {not_elf:?}; user mapping errors {mapped:?}; free frames {frames_before} -> {frames_after}"
        ),
    );
}

/// A shared mapping is all or nothing: one that runs into a mapped page leaves no part of
/// itself behind.
fn map_shared_test(r: &mut Results) {
    use kcore::mm::{AddressSpace, USER_BASE, UserMapError};
    use mm::PAGE_SIZE;
    use mm::paging::Attributes;
    use mmio::dma::DmaAllocator;
    const PAGES: usize = 16;
    const MIDDLE: u64 = USER_BASE + 8 * PAGE_SIZE;
    const ELSEWHERE: u64 = USER_BASE + 0x100_0000;
    const MARK: u8 = 0xa7;
    let (frames_before, _) = kcore::mm::frame_stats();
    let attrs = Attributes::USER_DATA;
    // Frames the kernel owns, to share. Declared first: freed after the address space.
    let shared = crate::dma::Allocator::Direct.alloc(PAGES * PAGE_SIZE as usize);
    let seen = AddressSpace::new().zip(shared.as_ref()).map(|(a, shared)| {
        let phys = shared.phys();
        let mapped = a.map_zeroed(MIDDLE, 1, attrs);
        let written = a.write(MIDDLE, &[MARK]);
        let page = a.translate(MIDDLE);
        let refused = a.map_shared(USER_BASE, phys, PAGES, attrs, None);
        let others = (0..PAGES as u64)
            .map(|i| USER_BASE + i * PAGE_SIZE)
            .filter(|&va| va != MIDDLE && a.translate(va).is_some())
            .count();
        let intact = a.translate(MIDDLE) == page && a.mapped_pages() == 1;
        let elsewhere = a.map_shared(ELSEWHERE, phys, PAGES, attrs, None);
        let there = a.translate(ELSEWHERE) == Some((phys, attrs));
        (mapped, written, refused, others, intact, elsewhere, there)
    });
    drop(shared);
    let (frames_after, _) = kcore::mm::frame_stats();
    r.check(
        "map-shared-conflict",
        seen == Some((
            Ok(()),
            Ok(()),
            Err(UserMapError::Conflict),
            0,
            true,
            Ok(()),
            true,
        )) && frames_after == frames_before,
        format_args!(
            "(page mapped, written, shared over it, other pages translated, page intact, shared elsewhere, translated) {seen:?}; free frames {frames_before} -> {frames_after}"
        ),
    );
}

fn smp_tests(r: &mut Results) {
    let n = crate::smp::cpus().len();
    if n < 2 {
        r.skip("smp", "one CPU");
        return;
    }
    let ready = crate::smp::ready_count();
    r.check(
        "smp-online",
        ready == n,
        format_args!("{ready}/{n} CPUs ready"),
    );

    let mut failures = Vec::new();
    for cpu in 0..n {
        let result = if cpu == 0 {
            Some(percpu_checks())
        } else {
            crate::smp::call(cpu, percpu_checks, 1000)
        };
        if result != Some(0) {
            failures.push((cpu, result));
        }
    }
    r.check(
        "smp-percpu",
        failures.is_empty(),
        format_args!("MMU/W^X/exception/local timer/heap on each of {n} CPUs; failures (cpu, mask): {failures:?}"),
    );

    let freq = kcore::timer::frequency();
    let ns = |t: u64| t * 1_000_000_000 / freq;
    let mut worst = 0;
    let mut medians = Vec::new();
    let mut ok = true;
    for cpu in 1..n {
        match crate::smp::ping(cpu, 200) {
            Some(mut s) => {
                s.sort_unstable();
                medians.push(ns(s[s.len() / 2]));
                worst = worst.max(ns(s[s.len() - 1]));
            }
            None => ok = false,
        }
    }
    r.check(
        "smp-ipi",
        ok,
        format_args!("200 round trips per CPU; median ns per CPU {medians:?}, worst {worst} ns"),
    );

    // Each call finds the CPU at another point on its way to sleep after the last one: a call
    // that arrives between its look at the mailbox and its WFI must still wake it.
    const CALLS: u64 = 20_000;
    let mut answered = Vec::new();
    for cpu in 1..n {
        let count = (0..CALLS)
            .take_while(|i| {
                let until = kcore::timer::counter() + i * 7 % 400;
                while kcore::timer::counter() < until {
                    core::hint::spin_loop();
                }
                crate::smp::call(cpu, || 0, 1000).is_some()
            })
            .count();
        answered.push(count as u64);
    }
    r.check(
        "smp-call",
        answered.iter().all(|&a| a == CALLS),
        format_args!("{CALLS} calls to each idle CPU; answered before the first loss {answered:?}"),
    );

    CONTENDED.with(|c| *c = 0);
    let t0 = kcore::timer::counter();
    let done = on_all_cpus(contend, 10_000);
    let elapsed = kcore::timer::counter() - t0;
    let total = CONTENDED.with(|c| *c);
    let expected = LOCK_ROUNDS * n as u64;
    r.check(
        "smp-spinlock",
        done.is_some() && total == expected,
        format_args!(
            "{n} CPUs x {LOCK_ROUNDS} increments = {total} (expected {expected}); {} ns per contended lock/unlock",
            ns(elapsed) / expected.max(1)
        ),
    );

    RACY.store(0, Ordering::Relaxed);
    if on_all_cpus(race, 10_000).is_some() {
        let got = RACY.load(Ordering::Relaxed);
        kprintln!(
            "INFO smp-race: {} of {expected} unsynchronised increments lost ({})",
            expected - got,
            if got < expected {
                "CPUs ran concurrently"
            } else {
                "no overlap observed"
            }
        );
    }

    let (free_before, _) = kcore::mm::heap_stats();
    let bad = on_all_cpus(heap_stress, 10_000);
    let (free_after, _) = kcore::mm::heap_stats();
    r.check(
        "smp-heap",
        bad == Some(0) && free_after == free_before,
        format_args!(
            "{n} CPUs x 300 alloc/verify/free; corrupt {bad:?}; free {free_before} -> {free_after}"
        ),
    );
}

// ---- K5: scheduler ----

use crate::sched::{self, PRIO_HIGH, PRIO_LOW, PRIO_NORMAL};
use core::sync::atomic::AtomicUsize;

static STOP: AtomicBool = AtomicBool::new(false);
static YIELDS: AtomicU64 = AtomicU64::new(0);
static HIGH_RAN_AT: AtomicU64 = AtomicU64::new(0);
static TURN: AtomicUsize = AtomicUsize::new(2);
static PEERS: [AtomicUsize; 2] = [const { AtomicUsize::new(usize::MAX) }; 2];
static PP_ROUNDS: AtomicU64 = AtomicU64::new(0);
static PP_DONE: AtomicUsize = AtomicUsize::new(0);
static WAKE_N: AtomicUsize = AtomicUsize::new(0);
static WAKE_ORDER: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
static WAKE_US: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// Sleeps `ms` and records when it woke (position, length, time slept).
fn sleeper(ms: usize) {
    let t0 = kcore::timer::counter();
    sched::sleep_ms(ms as u64);
    let took = kcore::timer::ticks_to_us(kcore::timer::counter() - t0, kcore::timer::frequency());
    let i = WAKE_N.fetch_add(1, Ordering::SeqCst);
    if i < 3 {
        WAKE_ORDER[i].store(ms, Ordering::SeqCst);
        WAKE_US[i].store(took, Ordering::SeqCst);
    }
}

use core::sync::atomic::AtomicBool;

fn yielder(rounds: usize) {
    for _ in 0..rounds {
        YIELDS.fetch_add(1, Ordering::Relaxed);
        sched::yield_now();
    }
}

fn spinner(_: usize) {
    while !STOP.load(Ordering::Relaxed) {
        core::hint::spin_loop();
    }
}

fn mark_first_run(_: usize) {
    HIGH_RAN_AT.store(kcore::timer::counter(), Ordering::Release);
}

fn pingpong(side: usize) {
    let rounds = PP_ROUNDS.load(Ordering::Acquire);
    for _ in 0..rounds {
        while TURN.load(Ordering::Acquire) != side {
            sched::park();
        }
        TURN.store(1 - side, Ordering::Release);
        sched::unpark(PEERS[1 - side].load(Ordering::Acquire));
    }
    PP_DONE.fetch_add(1, Ordering::AcqRel);
}

/// [`pingpong`] until [`STOP`].
fn pingpong_on(side: usize) {
    while !STOP.load(Ordering::Acquire) {
        if TURN.load(Ordering::Acquire) != side {
            sched::park();
            continue;
        }
        TURN.store(1 - side, Ordering::Release);
        sched::unpark(PEERS[1 - side].load(Ordering::Acquire));
    }
    sched::unpark(PEERS[1 - side].load(Ordering::Acquire));
}

const NAPS: usize = 21;
static NAP_LATE_US: [AtomicU64; NAPS] = [const { AtomicU64::new(0) }; NAPS];
static NAPS_DONE: AtomicUsize = AtomicUsize::new(0);

/// Sleeps `ms` again and again and records how late it ran each time.
fn napper(ms: usize) {
    let freq = kcore::timer::frequency();
    for late in &NAP_LATE_US {
        let due = sched::deadline_in(ms as u64);
        sched::sleep_ms(ms as u64);
        let over = kcore::timer::counter().saturating_sub(due);
        late.store(kcore::timer::ticks_to_us(over, freq), Ordering::Relaxed);
        NAPS_DONE.fetch_add(1, Ordering::Release);
    }
}

/// Threads that were woken, beside busy ones of the same priority on `cpu`. Returns the threads
/// it made.
fn sched_wake_tests(r: &mut Results, cpu: usize) -> Vec<usize> {
    let spin = |n: usize| -> Vec<usize> {
        STOP.store(false, Ordering::Release);
        (0..n)
            .filter_map(|_| sched::spawn(cpu, PRIO_NORMAL, "spinner", spinner, 0))
            .collect()
    };

    // In turn with the busy ones it would be 6 slices of 20 ms late. The median counts: the host
    // may stop the machine for a while.
    let mut tids = spin(6);
    NAPS_DONE.store(0, Ordering::Release);
    let nap = sched::spawn(cpu, PRIO_NORMAL, "napper", napper, 7);
    let done = wait_until(20_000, || NAPS_DONE.load(Ordering::Acquire) == NAPS);
    STOP.store(true, Ordering::Release);
    let mut late: Vec<u64> = NAP_LATE_US
        .iter()
        .map(|l| l.load(Ordering::Relaxed))
        .collect();
    late.sort_unstable();
    let (median, worst) = (late[NAPS / 2], late[NAPS - 1]);
    r.check(
        "sched-wake-first",
        tids.len() == 6 && nap.is_some() && done && median < 40_000,
        format_args!(
            "{NAPS} sleeps of 7 ms beside 6 busy threads on cpu{cpu}: late by {median} us (median), {worst} us at worst"
        ),
    );
    tids.extend(nap);
    wait_until(2000, || gone(&tids));

    // Two threads of which one is always just woken leave the busy ones about half of the ticks.
    let busy = spin(3);
    TURN.store(2, Ordering::Release);
    let pair: Vec<usize> = (0..2)
        .filter_map(|side| sched::spawn(cpu, PRIO_NORMAL, "pair", pingpong_on, side))
        .collect();
    let (mut spun, mut woken) = (Vec::new(), 0);
    if let [a, b] = pair[..] {
        PEERS[0].store(a, Ordering::Release);
        PEERS[1].store(b, Ordering::Release);
        TURN.store(0, Ordering::Release);
        sched::unpark(a);
        sched::sleep_ms(1000);
        let ran = |&t: &usize| sched::thread(t).map_or(0, |i| i.runtime);
        spun = busy.iter().map(ran).collect();
        woken = pair.iter().map(ran).sum();
    }
    STOP.store(true, Ordering::Release);
    for &t in &pair {
        sched::unpark(t);
    }
    let total: u64 = spun.iter().sum();
    let all = (total + woken).max(1);
    r.check(
        "sched-wake-fair",
        spun.len() == 3
            && all >= 50
            && total * 100 >= all * 35
            && spun.iter().all(|&s| s * 3 * 2 >= total)
            && woken * 100 >= all * 10,
        format_args!(
            "3 busy threads beside two that wake each other on cpu{cpu} for 1 s: {spun:?} ticks, the two {woken}: {}% for the busy ones",
            total * 100 / all
        ),
    );
    tids.extend(busy);
    tids.extend(pair);
    tids
}

/// Waits (sleeping, so other threads on this CPU run) until `done()` or `timeout_ms`.
pub(crate) fn wait_until(timeout_ms: u64, done: impl Fn() -> bool) -> bool {
    let freq = kcore::timer::frequency();
    let start = kcore::timer::counter();
    while !done() {
        if kcore::timer::counter() - start > timeout_ms * freq / 1000 {
            return false;
        }
        sched::sleep_ms(1);
    }
    true
}

/// Waits until every thread that is gone has really given back its kernel stack: the live
/// guarded stacks equal those of the threads that still exist. The scheduler forgets a thread
/// before the CPU that ran it has dropped the stack, and dropping it broadcasts a TLB
/// invalidation, which is slow under load. So "the thread is gone" is not "its frames are back":
/// a test that counts frames must wait for this first, or it samples a stack in flight.
pub(crate) fn stacks_released() -> bool {
    wait_until(3000, || {
        let want = sched::threads()
            .iter()
            // One that has exited is still listed until its stack goes: it must go first.
            .filter(|t| t.state != sched::State::Exited)
            .filter(|t| sched::stack_info(t.tid).is_some_and(|s| s.guard.is_some()))
            .count();
        kcore::mm::kstack::stats().0 == want
    })
}

/// `tid:name:state` of every thread, for failure messages.
fn thread_names() -> alloc::string::String {
    use core::fmt::Write as _;
    let mut out = alloc::string::String::new();
    for t in sched::threads() {
        let _ = write!(out, "[{}:{}:{:?}]", t.tid, t.name, t.state);
    }
    out
}

fn gone(tids: &[usize]) -> bool {
    tids.iter().all(|&t| sched::thread(t).is_none())
}

static GATE: AtomicBool = AtomicBool::new(false);
static STALE_VA: AtomicU64 = AtomicU64::new(0);

fn gated(_: usize) {
    while !GATE.load(Ordering::Acquire) {
        sched::yield_now();
    }
}

fn nothing(_: usize) {}

/// Whether a read of `va` on this CPU takes a translation fault (the sync hook skips the load).
fn faults_at(va: u64) -> bool {
    EXPECTED_FAULT.store(va, Ordering::Relaxed);
    let probe = kcore::mm::probe_unmapped(va);
    let missed = EXPECTED_FAULT.swap(0, Ordering::Relaxed) != 0;
    let dfsc = Esr(FAULT_ESR.load(Ordering::Relaxed)).iss() & 0x3f;
    probe.is_ok() && !missed && (0x04..=0x07).contains(&dfsc)
}

/// 1 when this CPU takes a translation fault reading the old stack's address (so no stale TLB
/// entry or mapping is left behind on it).
fn stale_stack_faults() -> u64 {
    u64::from(faults_at(STALE_VA.load(Ordering::Relaxed)))
}

/// F3: kernel stacks have an unmapped guard below them, the guard and the stack are removed on
/// every CPU when the thread is reaped, and creating and exiting threads leaks nothing.
fn kstack_tests(r: &mut Results) {
    use kcore::mm::kstack;
    if !sched::is_running() {
        r.skip("kstack", "scheduler not running");
        return;
    }
    let guarded = kstack::is_guarded();
    let cpus = crate::smp::cpus().len().max(1);
    let other = if cpus > 1 { 1 } else { 0 };
    let baseline = sched::threads().len();

    // Layout: the stack is mapped, the range below it is not, and a read there faults.
    GATE.store(false, Ordering::Release);
    let tid = sched::spawn(other, PRIO_NORMAL, "kstack", gated, 0);
    let info = tid.and_then(sched::stack_info);
    let layout_ok = info.is_some_and(|i| {
        let mapped =
            kcore::mm::translate(i.bottom).is_some() && kcore::mm::translate(i.top - 8).is_some();
        let sized = i.top - i.bottom == 8 * 4096;
        let guard_ok = match i.guard {
            Some((lo, hi)) => {
                guarded
                    && hi == i.bottom
                    && hi - lo == 8 * 4096
                    && (lo..hi)
                        .step_by(4096)
                        .all(|p| kcore::mm::translate(p).is_none() && faults_at(p))
                    && faults_at(i.bottom - 8)
            }
            None => !guarded,
        };
        mapped && sized && guard_ok
    });
    r.check(
        "kstack-guard",
        layout_ok,
        format_args!(
            "stack {:x?}, {}",
            info.map(|i| (i.bottom, i.top)),
            if guarded {
                "guard below it unmapped, read faults"
            } else {
                "kstack=linear: no guard"
            }
        ),
    );

    // Reaping: the thread exits, its stack disappears from the CPU that ran it and from this one.
    STALE_VA.store(info.map_or(0, |i| i.top - 4096), Ordering::Release);
    GATE.store(true, Ordering::Release);
    // The scheduler forgets the thread before the CPU that ran it lets go of its stack, so wait
    // for the stack itself to disappear from the page tables before probing the CPUs.
    let gone = wait_until(2000, || {
        sched::threads().len() == baseline
            && (!guarded || kcore::mm::translate(STALE_VA.load(Ordering::Relaxed)).is_none())
    });
    let here = stale_stack_faults() == 1;
    let there = if other == 0 {
        true
    } else {
        crate::smp::call(other, stale_stack_faults, 1000) == Some(1)
    };
    r.check(
        "kstack-unmap",
        !guarded || (gone && here && there),
        format_args!(
            "exited stack read faults on this CPU: {here}, on cpu{other}: {there}; thread gone: {gone}"
        ),
    );

    // Churn: 1,000 threads created and exited, in batches, leave frames, slots and tables as
    // they were after a first batch has built the stack region's page tables.
    const BATCH: usize = 50;
    let run_batches = |n: usize| {
        for _ in 0..n {
            for _ in 0..BATCH {
                sched::spawn(other, PRIO_NORMAL, "churn", nothing, 0);
            }
            wait_until(3000, || sched::threads().len() == baseline);
        }
    };
    run_batches(1);
    stacks_released();
    let (free0, _) = kcore::mm::frame_stats();
    let (live0, tables0) = kstack::stats();
    let t0 = kcore::timer::counter();
    run_batches(1000 / BATCH);
    let per_thread_us =
        kcore::timer::ticks_to_us(kcore::timer::counter() - t0, kcore::timer::frequency()) / 1000;
    stacks_released();
    let back = wait_until(3000, || kcore::mm::frame_stats().0 == free0);
    let (free1, _) = kcore::mm::frame_stats();
    let (live1, tables1) = kstack::stats();
    r.check(
        "kstack-churn",
        back && free1 == free0 && live1 == live0 && tables1 == tables0,
        format_args!(
            "1000 threads ({per_thread_us} us each to create, run and reap): free frames {free0} -> {free1}, live guarded stacks {live0} -> {live1}, stack-region tables {tables0} -> {tables1}"
        ),
    );
}

/// ENR-001: timer interrupts per CPU while the whole system is idle (the boot thread sleeps,
/// so every CPU runs its idle thread). Reports the count; the pass limit is set by the mode.
fn idle_wakeup_test(r: &mut Results) {
    if !sched::is_running() || !crate::tick::running() {
        r.skip("idle-wakeups", "scheduler or timer not running");
        return;
    }
    const WINDOW_MS: u64 = 500;
    let cpus = crate::smp::cpus().len().max(1);
    let before: Vec<u64> = (0..cpus).map(crate::tick::fires_on).collect();
    let t0 = kcore::timer::counter();
    sched::sleep_ms(WINDOW_MS);
    let elapsed = kcore::timer::counter() - t0;
    let fires: Vec<u64> = (0..cpus)
        .map(|c| crate::tick::fires_on(c) - before[c])
        .collect();
    let us = kcore::timer::ticks_to_us(elapsed, kcore::timer::frequency());
    // Tickless: the only timer interrupt allowed is the boot thread's own sleep deadline (CPU 0),
    // plus a little slack for a tick that was already armed when a CPU went idle. With
    // `tick=periodic` the row only reports the baseline (about HZ per second per CPU).
    const TICKLESS_LIMIT: u64 = 3;
    let ok =
        elapsed > 0 && (!crate::tick::tickless() || fires.iter().all(|&f| f <= TICKLESS_LIMIT));
    r.check(
        "idle-wakeups",
        ok,
        format_args!(
            "timer interrupts per CPU in {us} us idle: {fires:?} ({})",
            if crate::tick::tickless() {
                "tickless"
            } else {
                "periodic"
            }
        ),
    );
}

fn sched_tests(r: &mut Results, slow: bool) {
    if !sched::is_running() {
        r.skip("sched", "scheduler not running");
        return;
    }
    let freq = kcore::timer::frequency();
    let us = |t: u64| kcore::timer::ticks_to_us(t, freq);
    let cpus = crate::smp::cpus().len().max(1);
    let other = if cpus > 1 { 1 } else { 0 };
    let baseline = sched::threads().len();
    stacks_released();
    let (frames_before, _) = kcore::mm::frame_stats();
    let live_before = kcore::mm::kstack::stats().0;
    let names_before = thread_names();

    // Context switch: the boot thread and one worker yield to each other on this CPU.
    const ROUNDS: usize = 10_000;
    YIELDS.store(0, Ordering::Relaxed);
    let me = kcore::cpu::id();
    let t0 = kcore::timer::counter();
    let worker = sched::spawn(me, PRIO_NORMAL, "yielder", yielder, ROUNDS);
    for _ in 0..ROUNDS {
        sched::yield_now();
    }
    let elapsed = kcore::timer::counter() - t0;
    let ok =
        worker.is_some() && wait_until(2000, || YIELDS.load(Ordering::Relaxed) == ROUNDS as u64);
    r.check(
        "sched-switch",
        ok,
        format_args!(
            "{} yield round trips; {} ns per switch (scheduler + context switch)",
            ROUNDS,
            us(elapsed) * 1000 / (2 * ROUNDS as u64)
        ),
    );

    // Preemption and fairness: 4 threads that never yield share one CPU by timer slices.
    STOP.store(false, Ordering::Relaxed);
    let spinners: Vec<usize> = (0..4)
        .filter_map(|_| sched::spawn(other, PRIO_NORMAL, "spinner", spinner, 0))
        .collect();
    sched::sleep_ms(1000);
    let stats: Vec<(u64, u64)> = spinners
        .iter()
        .filter_map(|&t| sched::thread(t).map(|i| (i.runtime, i.switches)))
        .collect();
    STOP.store(true, Ordering::Relaxed);
    let total: u64 = stats.iter().map(|s| s.0).sum();
    let mean = total / stats.len().max(1) as u64;
    let fair = stats.len() == 4
        && stats
            .iter()
            .all(|&(rt, sw)| sw >= 5 && rt * 10 >= mean * 7 && rt * 10 <= mean * 13)
        && total >= 80;
    r.check(
        "sched-preempt",
        fair,
        format_args!(
            "4 non-yielding threads on cpu{other} for 1 s: (runtime ticks, switches-in) {stats:?}"
        ),
    );

    // Sleep: never shorter than requested (the deadline is an absolute counter value); the
    // upper bound is loose because QEMU host jitter is not under our control (the strict check
    // is the deterministic sleep-sweep row of scripts/test-qemu.sh).
    let t0 = kcore::timer::counter();
    sched::sleep_ms(50);
    let slept = us(kcore::timer::counter() - t0);
    r.check(
        "sched-sleep",
        (50_000..=80_000).contains(&slept),
        format_args!("sleep_ms(50) took {slept} us"),
    );

    // Sub-tick sleeps are not rounded up to a 10 ms tick: the median of five 1 ms sleeps is
    // below 5 ms (the tick-counted implementation gave 10-20 ms), and none is short. A zero
    // sleep only yields.
    let mut shorts = [0u64; 5];
    for s in &mut shorts {
        let t0 = kcore::timer::counter();
        sched::sleep_ms(1);
        *s = us(kcore::timer::counter() - t0);
    }
    shorts.sort_unstable();
    let mut zeros = [0u64; 5];
    for z in &mut zeros {
        let t0 = kcore::timer::counter();
        sched::sleep_ms(0);
        *z = us(kcore::timer::counter() - t0);
    }
    zeros.sort_unstable();
    r.check(
        "sched-sleep-subtick",
        shorts[0] >= 1_000 && shorts[2] < 5_000 && zeros[0] < 1_000,
        format_args!("sleep_ms(1) x5: {shorts:?} us; sleep_ms(0) x5: {zeros:?} us"),
    );

    // Deadline order: sleepers pinned to one CPU wake in deadline order, none early.
    WAKE_N.store(0, Ordering::SeqCst);
    let sleepers: Vec<_> = [30usize, 10, 20]
        .into_iter()
        .filter_map(|ms| sched::spawn(other, PRIO_NORMAL, "sleeper", sleeper, ms))
        .collect();
    let finished = wait_until(2_000, || WAKE_N.load(Ordering::SeqCst) == 3);
    let order: Vec<usize> = WAKE_ORDER
        .iter()
        .map(|o| o.load(Ordering::SeqCst))
        .collect();
    let elapsed: Vec<u64> = WAKE_US.iter().map(|o| o.load(Ordering::SeqCst)).collect();
    let none_early = order
        .iter()
        .zip(&elapsed)
        .all(|(&ms, &took)| took >= ms as u64 * 1_000);
    r.check(
        "sched-sleep-order",
        sleepers.len() == 3 && finished && order == [10, 20, 30] && none_early,
        format_args!("sleepers of 30/10/20 ms woke as {order:?} after {elapsed:?} us"),
    );

    // Priority: a high-priority thread spawned onto a CPU busy with a low-priority spinner
    // runs at once (IPI + preemption), not at the next slice boundary.
    STOP.store(false, Ordering::Relaxed);
    let low = sched::spawn(other, PRIO_LOW, "low", spinner, 0);
    sched::sleep_ms(30);
    HIGH_RAN_AT.store(0, Ordering::Release);
    let spawned_at = kcore::timer::counter();
    let high = sched::spawn(other, PRIO_HIGH, "high", mark_first_run, 0);
    let ran = wait_until(1000, || HIGH_RAN_AT.load(Ordering::Acquire) != 0);
    let latency = us(HIGH_RAN_AT
        .load(Ordering::Acquire)
        .saturating_sub(spawned_at));
    STOP.store(true, Ordering::Relaxed);
    r.check(
        "sched-priority",
        low.is_some() && high.is_some() && ran && latency < 5_000,
        format_args!("high-priority thread first ran {latency} us after spawn on busy cpu{other}"),
    );

    // Lost wake-ups: two threads hand a token back and forth with park/unpark.
    let rounds: u64 = if slow { 1_000_000 } else { 10_000 };
    let b_cpu = if cpus > 2 { 2 } else { 0 };
    PP_ROUNDS.store(rounds, Ordering::Release);
    PP_DONE.store(0, Ordering::Release);
    TURN.store(2, Ordering::Release);
    let a = sched::spawn(other, PRIO_NORMAL, "ping", pingpong, 0);
    let b = sched::spawn(b_cpu, PRIO_NORMAL, "pong", pingpong, 1);
    let t0 = kcore::timer::counter();
    let done = match (a, b) {
        (Some(a), Some(b)) => {
            PEERS[0].store(a, Ordering::Release);
            PEERS[1].store(b, Ordering::Release);
            TURN.store(0, Ordering::Release);
            sched::unpark(a);
            wait_until(if slow { 600_000 } else { 20_000 }, || {
                PP_DONE.load(Ordering::Acquire) == 2
            })
        }
        _ => false,
    };
    let took = us(kcore::timer::counter() - t0).max(1);
    r.check(
        "sched-wakeup",
        done,
        format_args!(
            "{rounds} park/unpark hand-offs cpu{other} <-> cpu{b_cpu}: {} ({} per second)",
            if done {
                "none lost"
            } else {
                "STALLED (lost wake-up or deadlock)"
            },
            rounds * 1_000_000 / took
        ),
    );

    let mut tids = sched_wake_tests(r, other);

    // Everything spawned above has exited and been reaped; stacks are back.
    tids.extend(spinners);
    tids.extend([worker, low, high, a, b].into_iter().flatten());
    let reaped = wait_until(2000, || gone(&tids));
    stacks_released();
    let (frames_after, _) = kcore::mm::frame_stats();
    let live_after = kcore::mm::kstack::stats().0;
    r.check(
        "sched-reap",
        reaped && sched::threads().len() == baseline && frames_after == frames_before,
        format_args!(
            "{} threads reaped; threads {} -> {}; free frames {frames_before} -> {frames_after}; live guarded stacks {live_before} -> {live_after}; threads before {names_before}, after {}",
            tids.len(),
            baseline,
            sched::threads().len(),
            thread_names()
        ),
    );
}

// ---- K6: user space ----

use crate::process::{self, Status};

/// Kernel memory a user process tries to overwrite (it must stay intact).
static KERNEL_CANARY: AtomicU64 = AtomicU64::new(0x5afe_5afe_5afe_5afe);

const EC_DABT_LOWER: u8 = 0x24;
const EC_SYSREG_TRAP: u8 = 0x18;

// Modes of user/init (keep in sync with user/init/src/main.rs).
const HELLO: u64 = 0;
const FAULT_UNMAPPED: u64 = 1;
const FAULT_KERNEL_WRITE: u64 = 2;
const SYSCALL_KERNEL_POINTER: u64 = 3;
const ISOLATION: u64 = 4;
const SPIN: u64 = 5;
const PRIVILEGED_INSTRUCTION: u64 = 6;
const SLEEP: u64 = 7;
const FP_STATE: u64 = 9;
const PAN: u64 = 10;
const FB_HOLD: u64 = 11;
const FB_CONTEND: u64 = 12;
const SYS_SWEEP: u64 = 16; // SYS-001; keep in sync with user/init
const NOOP: u64 = 18; // BENCH_NOOP of user/init
const REGS_SPIN: u64 = 17; // SCH-001; keep in sync with user/init
const FB_MARKER: u32 = 0x0012_3456; // keep in sync with user/init

fn run_user(name: &'static str, cpu: usize, mode: u64, aux: u64) -> Option<Status> {
    let pid = process::spawn(name, process::INIT_ELF, cpu, mode, aux).ok()?;
    process::wait_reap(pid, 5000)
}

fn user_tests(r: &mut Results) {
    if !sched::is_running() {
        r.skip("user", "scheduler not running");
        return;
    }
    let cpus = crate::smp::cpus().len().max(1);
    let other = if cpus > 1 { 1 } else { 0 };
    stacks_released();
    let (frames_before, _) = kcore::mm::frame_stats();

    let pid = process::spawn("hello", process::INIT_ELF, other, HELLO, 0);
    let status = pid.ok().and_then(|p| process::wait(p, 5000));
    let written = pid.map_or(0, process::bytes_written);
    pid.map(process::reap).ok();
    r.check(
        "user-hello",
        status == Some(Status::Exited(0)) && written > 0,
        format_args!("EL0 program printed {written} bytes via write(), exit status {status:?}"),
    );

    // The end of a process wakes who waits for it, on its own CPU and on another. A wake-up that
    // is lost shows as a wait of a second, the bound in `process::wait`.
    let mut longest = 0;
    let ended = (0..40).all(|i| {
        let start = kcore::timer::counter();
        let status = run_user("noop", if i % 2 == 0 { other } else { 0 }, NOOP, 0);
        longest = longest.max(kcore::timer::counter() - start);
        status == Some(Status::Exited(0))
    });
    let longest = longest * 1000 / kcore::timer::frequency().max(1);
    r.check(
        "user-wait-woken",
        ended && longest < 900,
        format_args!("40 processes that end at once, waited for: longest {longest} ms"),
    );

    // A process that keeps sleeping while the others fault: it must be unaffected.
    let survivor = process::spawn("survivor", process::INIT_ELF, other, SLEEP, 0).ok();

    let a = process::spawn("iso-a", process::INIT_ELF, other, ISOLATION, 0).ok();
    let b = process::spawn("iso-b", process::INIT_ELF, other, ISOLATION, 0).ok();
    let (sa, sb) = (
        a.and_then(|p| process::wait_reap(p, 5000)),
        b.and_then(|p| process::wait_reap(p, 5000)),
    );
    r.check(
        "user-isolation",
        sa == Some(Status::Exited(0)) && sb == Some(Status::Exited(0)),
        format_args!(
            "two processes, same virtual address, 200 yields each on cpu{other}: {sa:?} / {sb:?}"
        ),
    );

    // FP/SIMD state is per thread (K9): two processes load different values into all 32
    // vector registers and FPCR, yield to each other 200 times and check nothing changed.
    let a = process::spawn("fp-a", process::INIT_ELF, other, FP_STATE, 0).ok();
    let b = process::spawn("fp-b", process::INIT_ELF, other, FP_STATE, 0).ok();
    let (sa, sb) = (
        a.and_then(|p| process::wait_reap(p, 5000)),
        b.and_then(|p| process::wait_reap(p, 5000)),
    );
    r.check(
        "user-fp-state",
        sa == Some(Status::Exited(0)) && sb == Some(Status::Exited(0)),
        format_args!(
            "q0-q31 and FPCR kept across 200 yields between two processes: {sa:?} / {sb:?}"
        ),
    );

    // PAN (K9): an ordinary privileged load from a user page must fault; the same load from
    // kernel memory must not (control: the probe really reads).
    if kcore::cpu::has_pan() {
        process::PAN_PROBE_ENABLED.store(true, core::sync::atomic::Ordering::Relaxed);
        let kernel_addr = run_user as *const () as usize as u64;
        let s = run_user("pan", other, PAN, kernel_addr);
        process::PAN_PROBE_ENABLED.store(false, core::sync::atomic::Ordering::Relaxed);
        r.check(
            "user-pan",
            s == Some(Status::Exited(0)) && kcore::cpu::pan_active(),
            format_args!(
                "privileged read of a user page faults, of kernel memory succeeds: {s:?}; PAN set on this CPU: {}",
                kcore::cpu::pan_active()
            ),
        );
    } else {
        r.skip("user-pan", "CPU has no FEAT_PAN");
    }

    // Compositor (K9): one process owns the mapped framebuffer, draws into it directly and
    // flushes; a second process is refused; the kernel sees the first one's pixel; the
    // framebuffer is free again after the owner exits.
    if crate::displays::size().is_some() {
        let owner = process::spawn("compositor", process::INIT_ELF, other, FB_HOLD, 0).ok();
        for _ in 0..200 {
            if process::framebuffer_owner().is_some() {
                break;
            }
            sched::sleep_ms(10);
        }
        let owned = owner.is_some() && process::framebuffer_owner() == owner;
        let contender = run_user("contender", other, FB_CONTEND, 0);
        let hold = owner.and_then(|p| process::wait_reap(p, 5000));
        let marker = crate::displays::pixel(3, 2);
        let freed = process::framebuffer_owner().is_none();
        let again = run_user("compositor2", other, FB_HOLD, 0);
        r.check(
            "user-compositor",
            owned
                && contender == Some(Status::Exited(0))
                && hold == Some(Status::Exited(0))
                && marker == Some(FB_MARKER)
                && freed
                && again == Some(Status::Exited(0)),
            format_args!(
                "owner holds the mapped framebuffer {owned}; second process refused {contender:?}; pixel drawn by user space {marker:x?}; released on exit {freed}; next owner {again:?}"
            ),
        );
    } else {
        r.skip("user-compositor", "no display");
    }

    // K9: a user address space contains nothing of the kernel. Its root has no entry outside
    // the user range, and a user load from the kernel's own physical address (which the old
    // identity map made reachable at EL1) takes a translation fault in that space.
    let outside = kcore::mm::AddressSpace::new().map(|a| a.entries_outside_user());
    let kernel_pa = kcore::mm::virt_to_phys(user_tests as *const () as usize as u64);
    let s = run_user("fault-kernel-pa", other, FAULT_UNMAPPED, kernel_pa);
    r.check(
        "user-no-kernel-map",
        outside == Some(0) && matches!(s, Some(Status::Killed { class: 36, .. })),
        format_args!(
            "user root entries outside the user range: {outside:?}; load from kernel PA {kernel_pa:#x}: {s:?}"
        ),
    );

    let unmapped = kcore::mm::USER_BASE + 0x4000_0000;
    let s = run_user("fault-unmapped", other, FAULT_UNMAPPED, unmapped);
    r.check(
        "user-fault-unmapped",
        matches!(s, Some(Status::Killed { class: EC_DABT_LOWER, far, .. }) if far == unmapped),
        format_args!("load from unmapped {unmapped:#x}: {s:?}"),
    );

    let canary = &KERNEL_CANARY as *const AtomicU64 as u64;
    let s = run_user("fault-kwrite", other, FAULT_KERNEL_WRITE, canary);
    let intact = KERNEL_CANARY.load(Ordering::Relaxed) == 0x5afe_5afe_5afe_5afe;
    r.check(
        "user-fault-kernel-write",
        matches!(s, Some(Status::Killed { class: EC_DABT_LOWER, far, .. }) if far == canary)
            && intact,
        format_args!("store to kernel {canary:#x}: {s:?}; kernel value intact {intact}"),
    );

    let s = run_user("efault", other, SYSCALL_KERNEL_POINTER, canary);
    r.check(
        "user-efault",
        s == Some(Status::Exited(0)),
        format_args!("write() given a kernel pointer returned EFAULT (exit {s:?})"),
    );

    let s = run_user("privileged", other, PRIVILEGED_INSTRUCTION, 0);
    r.check(
        "user-privileged",
        matches!(
            s,
            Some(Status::Killed {
                class: EC_SYSREG_TRAP,
                ..
            })
        ),
        format_args!("MSR DAIFSet at EL0: {s:?}"),
    );

    // A process that never enters the kernel is still preempted (IRQ from EL0) and can be
    // killed: the kill lands on its next return to EL0.
    let spinner = process::spawn("spin", process::INIT_ELF, other, SPIN, 0).ok();
    sched::sleep_ms(50);
    let running = spinner.and_then(process::status) == Some(Status::Running);
    let killed = spinner.is_some_and(process::kill);
    let s = spinner.and_then(|p| process::wait_reap(p, 2000));
    r.check(
        "user-preempt-kill",
        running
            && killed
            && matches!(
                s,
                Some(Status::Killed {
                    reason: "killed",
                    ..
                })
            ),
        format_args!("spinning EL0 process ran 50 ms alongside others, then kill(): {s:?}"),
    );

    let s = survivor.and_then(|p| process::wait_reap(p, 5000));
    r.check(
        "user-survivor",
        s == Some(Status::Exited(0)),
        format_args!("process sleeping through the faults above finished normally: {s:?}"),
    );

    // SYS-001: every undefined syscall number answers ENOSYS, every defined one stays inside its
    // documented results for hostile arguments, no register but x0 changes, the self-test-only
    // probe stays refused, and the kernel is intact afterwards (same free frames, no orphans).
    let frames_pre_sweep = kcore::mm::frame_stats().0;
    let sweep = process::spawn("sys-sweep", process::INIT_ELF, other, SYS_SWEEP, 0)
        .ok()
        .map(|p| (p, process::wait(p, 120_000)));
    let (sweep_status, sweep_bytes) =
        sweep.map_or((None, 0), |(p, s)| (s, process::bytes_written(p)));
    if let Some((p, _)) = sweep {
        process::reap(p);
    }
    let settled = wait_until(3000, || kcore::mm::frame_stats().0 == frames_pre_sweep);
    r.check(
        "user-syscall-sweep",
        sweep_status == Some(Status::Exited(0)) && settled,
        format_args!(
            "hostile-argument sweep of every syscall number: {sweep_status:?} ({sweep_bytes} bytes printed); free frames back to {frames_pre_sweep}: {settled}"
        ),
    );

    // SCH-001: four processes share one CPU and each re-verifies its own pattern in every
    // general, vector, flag and FPCR register it can hold, with no system call, so every
    // switch between them is a timer preemption at an arbitrary instruction. None may see a
    // change. The run lasts 2 s: at a 2-tick (20 ms) slice that is about 100 slices, so at
    // least half of that, and some for each process, proves the switches really happened.
    let spinners: Vec<_> = ["regs-a", "regs-b", "regs-c", "regs-d"]
        .into_iter()
        .filter_map(|n| process::spawn(n, process::INIT_ELF, other, REGS_SPIN, 0).ok())
        .collect();
    sched::sleep_ms(2000);
    let switches: Vec<u64> = sched::threads()
        .into_iter()
        .filter(|t| t.name.as_str().starts_with("regs-"))
        .map(|t| t.switches)
        .collect();
    for p in &spinners {
        process::kill(*p);
    }
    let ends: Vec<_> = spinners
        .iter()
        .map(|p| process::wait_reap(*p, 5000))
        .collect();
    let killed = ends.iter().all(|s| {
        matches!(
            s,
            Some(Status::Killed {
                reason: "killed",
                ..
            })
        )
    });
    let total: u64 = switches.iter().sum();
    r.check(
        "user-preempt-registers",
        spinners.len() == 4
            && killed
            && switches.len() == 4
            && total >= 50
            && switches.iter().all(|&s| s >= 5),
        format_args!(
            "4 processes verifying x0-x23, q0-q28, NZCV, FPCR for 2 s: {total} switch-ins {switches:?}, ends {ends:?}"
        ),
    );

    // Every address space (pages, tables, root, ASID) and kernel stack is returned.
    let back = wait_until(3000, || kcore::mm::frame_stats().0 == frames_before);
    let (frames_after, _) = kcore::mm::frame_stats();
    let orphans = sched::orphan_names();
    r.check(
        "user-cleanup",
        back && orphans == 0,
        format_args!(
            "free frames {frames_before} -> {frames_after} after 9 processes; {orphans} names without a thread"
        ),
    );
}

/// Byte `j` of sector `sector` on the disk tools/make-test-disk.py writes.
fn disk_pattern(sector: u64, j: usize) -> u8 {
    (sector as usize * 7 + j) as u8
}

/// What `virtio-blk-write` stores in the last sector (scripts/test-qemu.sh checks the image).
pub const DISK_WRITE_TAG: &[u8] = b"K7 virtio-blk write test";

fn device_tests(r: &mut Results) {
    match crate::block::capacity() {
        Some(capacity) if capacity >= 2 => block_tests(r, capacity),
        Some(_) => r.check(
            "virtio-blk",
            false,
            format_args!("disk smaller than 2 sectors"),
        ),
        None => r.skip("virtio-blk", "no virtio disk"),
    }
    match crate::displays::size() {
        Some((w, h)) => {
            display_test(r, w, h);
            multi_display_test(r);
            display_rebind_test(r);
            display_unbind_busy_test(r);
            display_unbind_mapped_test(r);
            display_unbind_refused_test(r);
            display_probe_undo_test(r);
        }
        None => r.skip("virtio-gpu", "no virtio GPU"),
    }
    match crate::inputs::stats() {
        Some((posted, _, dropped)) => r.check(
            "virtio-input",
            posted > 0 && dropped == 0,
            format_args!("{posted} event buffers posted, {dropped} events dropped"),
        ),
        None => r.skip("virtio-input", "no virtio input device"),
    }
    if crate::inputs::is_present() {
        if sched::is_running() {
            input_rebind_test(r);
            input_unbind_reader_test(r);
            input_reader_race_test(r);
            input_two_readers_test(r);
            multi_input_test(r);
            input_unbind_refused_test(r);
            input_probe_undo_test(r);
        } else {
            r.skip("input-rebind", "scheduler not running");
        }
    }
    iommu_tests(r);
    irq_context_test(r);
    irq_release_test(r);
}

/// Empties the input queue.
fn drain_input() {
    let mut events = Vec::new();
    while crate::inputs::queued() > 0 && crate::inputs::read(&mut events, 32, || true).is_ok() {
        events.clear();
    }
}

/// Whether there is an input device and a queued event is read back.
fn input_reads() -> bool {
    drain_input();
    crate::inputs::test_enqueue(1);
    crate::inputs::is_present() && read_input_once() == 1
}

/// A read that has not returned.
const READ_PENDING: usize = usize::MAX;
const READ_NO_DEVICE: usize = usize::MAX - 1;
const READ_NO_MEMORY: usize = usize::MAX - 2;
/// Never for a thread of the kernel.
const READ_INTERRUPTED: usize = usize::MAX - 3;
const READ_NOT_ALLOWED: usize = usize::MAX - 4;
/// What the readers' reads returned: an event count or one of the above.
static READS: [AtomicUsize; 2] = [const { AtomicUsize::new(READ_PENDING) }; 2];

/// One [`crate::inputs::read`], as a value of [`READS`].
fn read_input_once() -> usize {
    use crate::inputs::ReadError;
    let mut events = Vec::new();
    match crate::inputs::read(&mut events, 8, || true) {
        Ok(n) => n,
        Err(ReadError::NoDevice) => READ_NO_DEVICE,
        Err(ReadError::NoMemory) => READ_NO_MEMORY,
        Err(ReadError::Interrupted) => READ_INTERRUPTED,
        Err(ReadError::NotAllowed) => READ_NOT_ALLOWED,
    }
}

fn input_reader(slot: usize) {
    READS[slot].store(read_input_once(), Ordering::Release);
}

/// A thread on another CPU that reads once and reports in `READS[slot]`.
fn spawn_reader(slot: usize) -> Option<sched::Tid> {
    READS[slot].store(READ_PENDING, Ordering::Release);
    spawn_elsewhere(slot, "input-reader", input_reader, slot)
}

/// Whether reader `tid` really sleeps in its read: registered, blocked and not returned.
fn reader_asleep(tid: Option<sched::Tid>) -> bool {
    wait_until(2000, || {
        tid.is_some_and(|tid| {
            crate::inputs::waiting_reader() == Some(tid)
                && sched::thread(tid).is_some_and(|t| t.state == ::sched::State::Blocked)
        })
    })
}

/// What reader `slot` got, waiting a bounded time for it.
fn read_returned(slot: usize) -> Option<usize> {
    wait_until(1000, || READS[slot].load(Ordering::Acquire) != READ_PENDING)
        .then(|| READS[slot].load(Ordering::Acquire))
}

/// Ends readers that are still there, waking one that would sleep for good.
fn end_readers(tids: &[Option<sched::Tid>]) -> bool {
    let tids: Vec<_> = tids.iter().flatten().copied().collect();
    let ended = wait_until(200, || gone(&tids)) || {
        for &tid in &tids {
            sched::unpark(tid);
        }
        wait_until(2000, || gone(&tids))
    };
    ended && stacks_released()
}

/// Removing an input device's driver gives back everything it took (D2.7), and the event queue
/// is not allocated again.
fn input_rebind_test(r: &mut Results) {
    let devices = crate::inputs::paths().len();
    let posted = crate::inputs::stats().map(|s| s.0);
    drain_input();
    // Events left queued across the bindings, which must not grow the queue.
    crate::inputs::test_enqueue(4);
    let capacity = crate::inputs::queue_capacity();
    let queued = crate::inputs::queued();
    let RebindCycles {
        result,
        good,
        heap_lost,
        frames_lost,
        tables_grown,
        window: (window, window_after),
    } = rebind_cycles(crate::inputs::paths, || {
        crate::inputs::is_present()
            && crate::inputs::paths().len() == devices
            && crate::inputs::stats().map(|s| s.0) == posted
    });
    let capacity_after = crate::inputs::queue_capacity();
    let kept = crate::inputs::queued() == queued;
    let reads = input_reads();
    drain_input();
    r.check(
        "input-rebind",
        result.is_ok()
            && good == REBIND_CYCLES
            && heap_lost == 0
            && frames_lost == tables_grown
            && window_after == window
            && capacity_after == capacity
            && kept
            && reads,
        format_args!(
            "{REBIND_CYCLES} unbind/bind cycles {result:?}, {good} with {devices} devices and {posted:?} buffers posted; heap lost {heap_lost} bytes, frames lost {frames_lost}, page-table frames added {tables_grown}; PCI window bytes {window} -> {window_after}; queue capacity {capacity} -> {capacity_after}, {queued} events kept {kept}; then a read works {reads}"
        ),
    );
}

/// The reader asleep when the last input device goes is woken and told so; what was queued is
/// delivered first; a bound device is read again.
fn input_unbind_reader_test(r: &mut Results) {
    let paths = crate::inputs::paths();
    drain_input();
    let reader = spawn_reader(0);
    let slept = reader_asleep(reader);
    let unbound = unbind_all(&paths);
    let woken = read_returned(0);
    let mut ended = end_readers(&[reader]);

    let late = spawn_reader(1);
    let at_once = read_returned(1);
    let check = crate::inputs::read(&mut Vec::new(), 0, || true);
    ended &= end_readers(&[late]);

    let bound = bind_all(&paths);
    crate::inputs::test_enqueue(3);
    let unbound_queued = unbind_all(&paths);
    // Returns at once: three events are queued.
    let queued = read_input_once();
    let drained = spawn_reader(1);
    let then = read_returned(1);
    ended &= end_readers(&[drained]);

    let rebound = bind_all(&paths);
    crate::inputs::test_enqueue(2);
    let again = read_input_once();
    r.check(
        "input-unbind-reader",
        slept
            && unbound.is_ok()
            && woken == Some(READ_NO_DEVICE)
            && at_once == Some(READ_NO_DEVICE)
            && check == Err(crate::inputs::ReadError::NoDevice)
            && bound.is_ok()
            && unbound_queued.is_ok()
            && queued == 3
            && then == Some(READ_NO_DEVICE)
            && rebound.is_ok()
            && again == 2
            && ended,
        format_args!(
            "reader asleep {slept}; unbind all {unbound:?}: woken with {woken:x?}; unbound read {at_once:x?}, presence {check:?}; 3 events queued then unbound {unbound_queued:?}: read {queued}, then {then:x?}; bound {rebound:?}, read {again}; readers ended {ended} ({READ_NO_DEVICE:x} = no device)"
        ),
    );
}

const RACE_ROUNDS: usize = 256;
static RACE_GO: AtomicBool = AtomicBool::new(false);
static RACE_READY: AtomicBool = AtomicBool::new(false);
/// Counter ticks the racing reader waits after [`RACE_GO`].
static RACE_DELAY: AtomicU64 = AtomicU64::new(0);
/// Whether the racing reader saw a device just before its read.
static RACE_SAW_DEVICE: AtomicBool = AtomicBool::new(false);

fn racing_reader(slot: usize) {
    RACE_READY.store(true, Ordering::Release);
    while !RACE_GO.load(Ordering::Acquire) {
        core::hint::spin_loop();
    }
    let until = kcore::timer::counter() + RACE_DELAY.load(Ordering::Relaxed);
    while kcore::timer::counter() < until {
        core::hint::spin_loop();
    }
    RACE_SAW_DEVICE.store(crate::inputs::is_present(), Ordering::Relaxed);
    let got = loop {
        // Nothing (a stale wake-up): read again.
        match read_input_once() {
            0 => {}
            got => break got,
        }
    };
    READS[slot].store(got, Ordering::Release);
}

/// A reader entering `read` while the last input device is removed gets told that it is gone,
/// whichever comes first. Its delay follows the moment the device goes: later after a read that
/// still saw the device, earlier after one that did not.
fn input_reader_race_test(r: &mut Results) {
    let paths = crate::inputs::paths();
    let Some((last, others)) = paths.split_last() else {
        return;
    };
    drain_input();
    let prepared = unbind_all(others);
    let start = kcore::timer::counter();
    let mut result = crate::devices::unbind(last);
    // Longer than it takes the device to go.
    let span = (kcore::timer::counter() - start).max(64);
    result = result.and_then(|()| crate::devices::bind(last));
    let mut delay = span / 2;
    let mut step = span / 4;
    let mut random = 0x2545_f491_4f6c_dd1du64;
    let (mut rounds, mut saw, mut returned, mut hung) = (0, 0, 0, 0);
    let mut ended = true;
    while rounds < RACE_ROUNDS && result.is_ok() && hung == 0 {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        RACE_GO.store(false, Ordering::Release);
        RACE_READY.store(false, Ordering::Release);
        RACE_DELAY.store((delay + random % 64).saturating_sub(32), Ordering::Relaxed);
        READS[0].store(READ_PENDING, Ordering::Release);
        let reader = spawn_elsewhere(0, "input-racer", racing_reader, 0);
        if !wait_until(1000, || RACE_READY.load(Ordering::Acquire)) {
            ended = false;
            break;
        }
        RACE_GO.store(true, Ordering::Release);
        result = crate::devices::unbind(last);
        match read_returned(0) {
            Some(READ_NO_DEVICE) => returned += 1,
            Some(_) => {}
            None => hung += 1,
        }
        ended &= end_readers(&[reader]);
        if RACE_SAW_DEVICE.load(Ordering::Relaxed) {
            saw += 1;
            delay += step;
        } else {
            delay = delay.saturating_sub(step);
        }
        // Never too small to follow a removal time that moves.
        step = (step * 3 / 4).max(span / 128).max(8);
        result = result.and_then(|()| crate::devices::bind(last));
        rounds += 1;
    }
    let restored = bind_all(others);
    r.check(
        "input-reader-race",
        prepared.is_ok()
            && result.is_ok()
            && restored.is_ok()
            && rounds == RACE_ROUNDS
            && returned == RACE_ROUNDS
            && saw > 0
            && saw < RACE_ROUNDS
            && ended,
        format_args!(
            "{rounds} of {RACE_ROUNDS} removals of the last device under a reader {result:?}: {returned} reads returned no device, {hung} hung; {saw} readers came before the device went, {} after; readers ended {ended}",
            rounds - saw
        ),
    );
}

/// There is one reader slot: a second reader takes it and the first one returns, instead of
/// sleeping for good.
fn input_two_readers_test(r: &mut Results) {
    let paths = crate::inputs::paths();
    drain_input();
    let first = spawn_reader(0);
    let first_slept = reader_asleep(first);
    let second = spawn_reader(1);
    let displaced = read_returned(0);
    let second_slept = reader_asleep(second);
    let unbound = unbind_all(&paths);
    let woken = read_returned(1);
    let ended = end_readers(&[first, second]);
    let bound = bind_all(&paths);
    r.check(
        "input-two-readers",
        first_slept
            && displaced == Some(0)
            && second_slept
            && unbound.is_ok()
            && woken == Some(READ_NO_DEVICE)
            && bound.is_ok()
            && ended,
        format_args!(
            "first reader asleep {first_slept}; with a second, the first returned {displaced:x?} and the second sleeps {second_slept}; unbind {unbound:?}: the second got {woken:x?}; bind {bound:?}; readers ended {ended}"
        ),
    );
}

/// Two input devices are one service: it stays while either is bound.
fn multi_input_test(r: &mut Results) {
    let paths = crate::inputs::paths();
    let [first, second] = paths.as_slice() else {
        r.skip("virtio-input-multi", "not two input devices");
        return;
    };
    let posted = crate::inputs::stats().map(|s| s.0);
    drain_input();
    let reader = spawn_reader(0);
    let slept = reader_asleep(reader);
    // Whether the reader slept on through a removal.
    let undisturbed = || {
        sched::sleep_ms(20);
        READS[0].load(Ordering::Acquire) == READ_PENDING && reader_asleep(reader)
    };
    let one = crate::devices::unbind(first);
    let left = crate::inputs::paths();
    let present = crate::inputs::is_present();
    let kept = undisturbed();
    let swapped = crate::devices::bind(first).and_then(|()| crate::devices::unbind(second));
    let kept_again = undisturbed();
    let both = crate::devices::unbind(first);
    let woken = read_returned(0);
    let ended = end_readers(&[reader]);
    let bound = bind_all(&paths);
    let after = crate::inputs::stats().map(|s| s.0);
    r.check(
        "virtio-input-multi",
        slept
            && one.is_ok()
            && left == core::slice::from_ref(second)
            && present
            && kept
            && swapped.is_ok()
            && kept_again
            && both.is_ok()
            && woken == Some(READ_NO_DEVICE)
            && bound.is_ok()
            && after == posted
            && crate::inputs::paths() == paths
            && ended,
        format_args!(
            "{first} and {second}, {posted:?} buffers; unbind the first {one:?}: present {present}, reader asleep {kept}; bind it, unbind the second {swapped:?}: asleep {kept_again}; unbind both {both:?}: reader got {woken:x?}; bind {bound:?}, {after:?} buffers"
        ),
    );
}

/// A removal that cannot release the interrupt line is refused and leaves the device working.
fn input_unbind_refused_test(r: &mut Results) {
    let paths = crate::inputs::paths();
    let (Some(path), Some(parts)) = (paths.first(), crate::input::first_parts()) else {
        r.check(
            "input-unbind-refused",
            false,
            format_args!("no input device"),
        );
        return;
    };
    let RefusedRemoval {
        ok,
        released,
        refused,
        listed,
        attached,
        worked,
        cycle,
        after,
    } = refused_removal(parts, path, || crate::inputs::paths() == paths, input_reads);
    r.check(
        "input-unbind-refused",
        ok,
        format_args!(
            "line released {released:?}; unbind {refused:?}; still listed {listed}; reattached {attached:?}, reads {worked}; then unbind/bind {cycle:?}, reads {after}"
        ),
    );
}

/// [`failed_probes`] on an input device.
fn input_probe_undo_test(r: &mut Results) {
    let paths = crate::inputs::paths();
    let (Some(path), Some(parts)) = (paths.first(), crate::input::first_parts()) else {
        r.check("input-probe-undo", false, format_args!("no input device"));
        return;
    };
    let FailedProbes {
        ok,
        line: (busy, bound, reads),
        stream,
        heap_lost,
        window: (window, window_after),
    } = failed_probes(
        parts,
        || crate::devices::unbind(path),
        || crate::devices::bind(path),
        || crate::inputs::paths().len() == paths.len() && input_reads(),
    );
    r.check(
        "input-probe-undo",
        ok && heap_lost == 0 && window_after == window,
        format_args!(
            "line taken: bind {busy:?}, then {bound:?}, reads {reads}; stream taken (bind, bind after, reads): {stream:?}; heap lost {heap_lost} bytes; PCI window bytes {window} -> {window_after}"
        ),
    );
}

/// One handler instance: its own counter and its own tag, so two instances of the same type
/// can be told apart by which one ran.
struct CountingIrq {
    hits: core::sync::atomic::AtomicU32,
}

impl crate::interrupts::IrqHandler for CountingIrq {
    fn handle(&self) {
        self.hits.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
    }
}

/// Interrupt handlers that carry their own state (D2.2): two instances of one handler type on
/// two lines each count only their own interrupts, a taken line is refused, and a released line
/// no longer reaches the handler.
fn irq_context_test(r: &mut Results) {
    use crate::interrupts::{self, IrqError};
    use core::sync::atomic::Ordering::SeqCst;
    use gic_v3::Trigger;
    const A: u32 = 4; // SGIs 0-3 are the kernel's own IPIs
    const B: u32 = 5;
    fn leaked() -> &'static CountingIrq {
        alloc::boxed::Box::leak(alloc::boxed::Box::new(CountingIrq {
            hits: core::sync::atomic::AtomicU32::new(0),
        }))
    }
    let (a, b) = (leaked(), leaked());
    // An SGI is enabled on the CPU that registers it: send to that CPU.
    let aff = kcore::cpu::affinity();
    let reg_a = interrupts::register_handler(A, Trigger::Edge, a);
    let reg_b = interrupts::register_handler(B, Trigger::Edge, b);
    let same_cpu = kcore::cpu::affinity() == aff;
    let taken = interrupts::register_handler(A, Trigger::Edge, b);
    for _ in 0..3 {
        interrupts::send_sgi(A, aff);
    }
    interrupts::send_sgi(B, aff);
    let arrived = wait_until(1000, || {
        a.hits.load(SeqCst) >= 3 && b.hits.load(SeqCst) >= 1
    });
    let (hits_a, hits_b) = (a.hits.load(SeqCst), b.hits.load(SeqCst));
    let released = interrupts::release(A);
    let unhandled = interrupts::unhandled_count();
    interrupts::send_sgi(A, aff);
    let counted = wait_until(1000, || interrupts::unhandled_count() > unhandled);
    let after = a.hits.load(SeqCst);
    let freed = interrupts::release(B);
    let again = interrupts::release(B);
    if !same_cpu {
        r.skip(
            "irq-context",
            "the test thread moved CPUs while registering",
        );
        return;
    }
    r.check(
        "irq-context",
        reg_a.is_ok()
            && reg_b.is_ok()
            && taken == Err(IrqError::InUse)
            && arrived
            && (hits_a, hits_b) == (3, 1)
            && released.is_ok()
            && counted
            && after == 3
            && freed.is_ok()
            && again == Err(IrqError::NotRegistered),
        format_args!(
            "register {reg_a:?}/{reg_b:?}; a taken line {taken:?}; instance A heard {hits_a} of 3, instance B {hits_b} of 1; released {released:?}, twice {again:?}; after release A still {after}, interrupt counted unhandled {counted}"
        ),
    );
}

/// DMA isolation (K8): what the disk can and cannot reach through its IOMMU domain, and
/// what unbinding gives back.
fn iommu_tests(r: &mut Results) {
    use crate::block::SECTOR_SIZE;
    use crate::iommu::{self, IOVA_BASE};
    use mmio::dma::{DmaAllocator, DmaMemory};

    let Some(start) = iommu::stats() else {
        r.skip("iommu", "no IOMMU");
        return;
    };
    let disk = crate::block::domain();
    if disk.is_none() && crate::block::capacity().is_none() {
        r.skip("iommu", "an IOMMU but no disk bound through it");
        return;
    }
    let fb = crate::display::framebuffer_bus_address();
    r.check(
        "iommu-domains",
        disk.is_some() && fb.is_some_and(|a| a >= IOVA_BASE) && start.faults == 0 && !start.broken,
        format_args!(
            "{} domains, {} pages mapped in {} tables ({} us mapping); disk on stream {:x?}; framebuffer at bus address {fb:x?}; {} faults",
            start.domains,
            start.mapped_pages,
            start.tables,
            start.map_us,
            disk.map(|d| d.stream()),
            start.faults
        ),
    );
    let Some(disk) = disk else {
        r.skip("iommu-isolation", "the disk is not behind the IOMMU");
        return;
    };

    // A buffer mapped in the disk's own domain: the device reads into it directly.
    let own = crate::block::allocator().alloc(SECTOR_SIZE);
    let (result, back) = match own {
        Some(buf) => {
            let (result, back) = crate::block::read_into(3, buf);
            (result.map_err(|e| e.as_str()), back)
        }
        None => (Err("out of memory"), None),
    };
    let mut data = [0u8; SECTOR_SIZE];
    if let Some(b) = &back {
        b.read_bytes(0, &mut data);
    }
    let pattern_ok = data
        .iter()
        .enumerate()
        .all(|(j, &b)| b == disk_pattern(3, j));
    r.check(
        "iommu-own-buffer",
        result.is_ok() && pattern_ok && back.as_ref().is_some_and(|b| b.is_translated()),
        format_args!(
            "zero-copy read of sector 3 into IOVA {:x?}: {result:?}, data correct {pattern_ok}",
            back.as_ref().map(|b| b.bus_address())
        ),
    );
    drop(back);

    // A buffer mapped for a different stream: the disk must not be able to write it.
    const MARK: u8 = 0x5a;
    let scratch = iommu::attach_scratch();
    let foreign = scratch.ok().and_then(|d| d.alloc(SECTOR_SIZE, SECTOR_SIZE));
    let Some(foreign) = foreign else {
        r.check(
            "iommu-blocked",
            false,
            format_args!("no scratch domain: {scratch:?}"),
        );
        return;
    };
    foreign.memory().fill(0, SECTOR_SIZE, MARK);
    let iova = foreign.iova();
    let faults_before = start.faults;
    let (result, back) = crate::block::read_into(3, crate::dma::Buffer::Mapped(foreign));
    let reported = wait_until(500, || {
        iommu::stats().is_some_and(|s| s.faults > faults_before)
    });
    let faults = iommu::stats().map_or(0, |s| s.faults) - faults_before;
    let log = iommu::faults();
    let fault = log.last().copied();
    // Every fault recorded is the disk writing inside the foreign buffer.
    let attributed = !log.is_empty()
        && log.iter().all(|f| {
            f.sid == disk.stream() && !f.read && (iova..iova + SECTOR_SIZE as u64).contains(&f.iova)
        });
    let mut data = [0u8; SECTOR_SIZE];
    if let Some(b) = &back {
        b.read_bytes(0, &mut data);
    }
    let untouched = data.iter().all(|&b| b == MARK);
    let disk_out = crate::block::read(0, &mut [0u8; SECTOR_SIZE]);
    // Whether the request then fails is the device's business (QEMU's virtio-blk reports
    // success after its blocked write-back); what matters is that nothing landed.
    r.check(
        "iommu-blocked",
        reported && attributed && untouched && back.is_some() && disk_out.is_ok(),
        format_args!(
            "disk told to write IOVA {iova:#x} (mapped for stream {:#x} only): request {result:?}; {faults} faults reported, all by the disk inside that buffer {attributed} (last {fault:x?}); buffer untouched {untouched}; disk afterwards {disk_out:?}",
            scratch.map_or(0, |d| d.stream())
        ),
    );
    drop(back);
    if let Ok(d) = scratch {
        let _ = iommu::detach(d);
    }

    // Unbind: the device is reset and cut off, its buffers and tables freed; rebind works.
    let (frames_bound, _) = kcore::mm::frame_stats();
    let tables_bound = iommu::stats().map_or(0, |s| s.tables);
    let unbound = crate::block::unbind();
    let (frames_unbound, _) = kcore::mm::frame_stats();
    let after_unbind = iommu::stats();
    let stale = iommu::mapped_pages(disk);
    let rebound = crate::block::rebind();
    let mut sector = [0u8; SECTOR_SIZE];
    let read = crate::block::read(5, &mut sector);
    let read_ok = read.is_ok()
        && sector
            .iter()
            .enumerate()
            .all(|(j, &b)| b == disk_pattern(5, j));
    let (frames_rebound, _) = kcore::mm::frame_stats();
    let end = iommu::stats();
    let tables_rebound = end.map_or(0, |s| s.tables);
    // The new binding holds what the old one did, up to the number of page-table pages
    // (its IOVAs are fresh, so the tables may split differently).
    let balanced =
        frames_bound as i64 - frames_rebound as i64 == tables_rebound as i64 - tables_bound as i64;
    r.check(
        "iommu-rebind",
        unbound.is_ok()
            && frames_unbound > frames_bound
            && stale == 0
            && rebound.is_ok()
            && read_ok
            && balanced
            && end.is_some_and(|s| s.leaked_pages == 0 && !s.broken && s.domains == start.domains),
        format_args!(
            "unbind {unbound:?} freed {} frames (domains {:?}); old domain maps {stale} pages; rebind {rebound:?}, read {read:?} correct {read_ok}; frames balanced {balanced}; {:?}",
            frames_unbound as i64 - frames_bound as i64,
            after_unbind.map(|s| s.domains),
            end
        ),
    );
}

fn block_tests(r: &mut Results, capacity: u64) {
    use crate::block::{self, SECTOR_SIZE};
    // 256 sectors: two requests (the driver carries at most 128 per request).
    let sectors = 256.min(capacity - 1);
    let mut buf = alloc::vec![0u8; sectors as usize * SECTOR_SIZE];
    let freq = kcore::timer::frequency();
    let start = kcore::timer::counter();
    let read = block::read(0, &mut buf);
    let us = kcore::timer::ticks_to_us(kcore::timer::counter() - start, freq);
    let mismatch = buf.chunks(SECTOR_SIZE).enumerate().find_map(|(i, sector)| {
        let i = i as u64;
        sector
            .iter()
            .enumerate()
            .position(|(j, &b)| b != disk_pattern(i, j))
            .map(|j| (i, j))
    });
    r.check(
        "virtio-blk-read",
        read.is_ok() && mismatch.is_none(),
        format_args!(
            "{sectors} sectors ({} KiB) in {us} us, result {read:?}, first mismatch (sector, byte) {mismatch:?}",
            sectors as usize * SECTOR_SIZE / 1024
        ),
    );

    let last = capacity - 1;
    let mut data = [0u8; SECTOR_SIZE];
    for (j, b) in data.iter_mut().enumerate() {
        *b = j as u8 ^ 0xa5;
    }
    data[..DISK_WRITE_TAG.len()].copy_from_slice(DISK_WRITE_TAG);
    let written = block::write(last, &data).and_then(|()| block::flush());
    let mut back = [0u8; SECTOR_SIZE];
    let reread = block::read(last, &mut back);
    r.check(
        "virtio-blk-write",
        written.is_ok() && reread.is_ok() && back == data,
        format_args!(
            "sector {last}: write+flush {written:?}, read back {reread:?}, equal {}",
            back == data
        ),
    );

    let beyond = block::read(capacity, &mut back);
    let partial = block::read(0, &mut back[..100]);
    r.check(
        "virtio-blk-refusals",
        // Typed, not just failing: the driver refuses the range, the service refuses the length.
        matches!(beyond, Err(block::BlockError::Driver(_)))
            && partial == Err(block::BlockError::NotWholeSectors),
        format_args!("read past the end -> {beyond:?}; partial sector -> {partial:?}"),
    );
    block_class_test(r, capacity);
    multi_disk_test(r);
    disk_rebind_test(r, capacity);
    disk_unbind_busy_test(r, capacity);
    disk_unbind_refused_test(r, capacity);
    disk_probe_undo_test(r, capacity);
    disk_shutdown_test(r, capacity);
}

/// Power-off makes a disk durable and takes it out of service: the write is on the disk after
/// a rebind, the old handle and a second shutdown are refused, and the registry lets go of it.
fn disk_shutdown_test(r: &mut Results, capacity: u64) {
    use blockdev::{Error, SECTOR_SIZE};
    if capacity < 8 {
        r.skip("disk-shutdown", "disk smaller than 8 sectors");
        return;
    }
    // Not the first registry entry after the tests above rebound the primary disk.
    let Some((id, disk)) = crate::block::primary_handle() else {
        r.check(
            "disk-shutdown",
            false,
            format_args!("the primary disk is not in the registry"),
        );
        return;
    };
    // Away from capacity-1 and capacity-2, which tools/check-qemu-output.py reads.
    let sector = capacity - 3;
    let mut data = [0u8; SECTOR_SIZE];
    for (j, b) in data.iter_mut().enumerate() {
        *b = j as u8 ^ 0x3c;
    }
    data[..13].copy_from_slice(b"D2.5 shutdown");
    let written = disk.write(sector, &data);
    let down = disk.shutdown();
    let stale = disk.write(sector, &data);
    let listed = crate::disks::get(id).is_some();
    let again = disk.shutdown();
    // Still bound in the device graph, with its driver gone: removing it must work.
    let unbound = crate::block::unbind();
    let rebound = crate::block::rebind();
    let mut back = [0u8; SECTOR_SIZE];
    let reread = crate::block::read(sector, &mut back);
    r.check(
        "disk-shutdown",
        written.is_ok()
            && down.is_ok()
            && stale == Err(Error::NotBound)
            && !listed
            && again == Err(Error::NotBound)
            && unbound.is_ok()
            && rebound.is_ok()
            && reread.is_ok()
            && back == data,
        format_args!(
            "sector {sector}: write {written:?}, shutdown {down:?}, write after {stale:?}, still listed {listed}, second shutdown {again:?}; unbind {unbound:?}, rebind {rebound:?}, read back {reread:?}, equal {}",
            back == data
        ),
    );
}

/// Removing the disk's driver gives back everything it took (D2.7): after many cycles the
/// heap, the frames and the PCI window are as after the first, and an old handle is dead.
fn disk_rebind_test(r: &mut Results, capacity: u64) {
    use crate::block::SECTOR_SIZE;
    const CYCLES: usize = 4;

    let Some((_, old)) = crate::block::primary_handle() else {
        r.check(
            "disk-rebind",
            false,
            format_args!("the primary disk is not in the registry"),
        );
        return;
    };
    let at = 5.min(capacity - 1);
    let disks = crate::disks::count();
    let window = crate::pci::window_used();
    let mut result = Ok(());
    let mut reads = 0;
    let mut heap = [0; CYCLES];
    let mut frames = [0; CYCLES];
    let mut tables = [0; CYCLES];
    for ((free, free_frames), used_tables) in heap.iter_mut().zip(&mut frames).zip(&mut tables) {
        result = result.and_then(|()| crate::block::unbind());
        result = result.and_then(|()| crate::block::rebind());
        reads += usize::from(pattern_reads(at));
        *free = kcore::mm::heap_stats().0;
        *free_frames = kcore::mm::frame_stats().0;
        *used_tables = crate::iommu::stats().map_or(0, |s| s.tables);
    }
    let stale = old.read(at, &mut [0u8; SECTOR_SIZE]);
    let stale_capacity = old.capacity();
    let heap_lost = heap[0] as i64 - heap[CYCLES - 1] as i64;
    let frames_lost = frames[0] as i64 - frames[CYCLES - 1] as i64;
    // Behind an IOMMU the fresh IOVAs may split the page tables differently (iommu-rebind);
    // without one there are none.
    let tables_grown = tables[CYCLES - 1] as i64 - tables[0] as i64;
    let window_after = crate::pci::window_used();
    r.check(
        "disk-rebind",
        result.is_ok()
            && reads == CYCLES
            && stale == Err(blockdev::Error::NotBound)
            && stale_capacity == 0
            && heap_lost == 0
            && frames_lost == tables_grown
            && window_after == window
            && crate::disks::count() == disks,
        format_args!(
            "{CYCLES} unbind/bind cycles {result:?}, {reads} reads correct; old handle {stale:?}, capacity {stale_capacity}; heap lost {heap_lost} bytes, frames lost {frames_lost}, page-table frames added {tables_grown}; PCI window bytes {window} -> {window_after}; {} of {disks} disks",
            crate::disks::count()
        ),
    );
}

/// Whether the primary disk reads `sector` with the test image's contents.
fn pattern_reads(sector: u64) -> bool {
    let mut data = [0u8; crate::block::SECTOR_SIZE];
    crate::block::read(sector, &mut data).is_ok()
        && data
            .iter()
            .enumerate()
            .all(|(j, &b)| b == disk_pattern(sector, j))
}

static BUSY_STOP: AtomicBool = AtomicBool::new(false);
static BUSY_SECTOR: AtomicU64 = AtomicU64::new(0);
static BUSY_GOOD: AtomicUsize = AtomicUsize::new(0);
static BUSY_NOT_BOUND: AtomicUsize = AtomicUsize::new(0);
static BUSY_BAD: AtomicUsize = AtomicUsize::new(0);
/// A handle from before the first removal.
static BUSY_OLD: IrqCell<Option<Arc<dyn blockdev::BlockDevice>>> = IrqCell::new(None);

/// Reads the sector through `read` and counts what came of it: the right data, `NotBound`, or
/// anything else.
fn busy_read(read: impl FnOnce(u64, &mut [u8]) -> Result<(), blockdev::Error>) {
    let sector = BUSY_SECTOR.load(Ordering::Relaxed);
    let mut data = [0u8; blockdev::SECTOR_SIZE];
    let count = match read(sector, &mut data) {
        Ok(())
            if data
                .iter()
                .enumerate()
                .all(|(j, &b)| b == disk_pattern(sector, j)) =>
        {
            &BUSY_GOOD
        }
        Err(blockdev::Error::NotBound) => &BUSY_NOT_BOUND,
        _ => &BUSY_BAD,
    };
    count.fetch_add(1, Ordering::Relaxed);
}

/// Reads until told to stop, through every way there is to the disk.
fn busy_reader(_: usize) {
    let old = BUSY_OLD.with(|d| d.clone());
    while !BUSY_STOP.load(Ordering::Acquire) {
        if let Some((_, disk)) = crate::block::primary_handle() {
            busy_read(|at, data| disk.read(at, data));
        }
        if let Some(old) = &old {
            busy_read(|at, data| old.read(at, data));
        }
        busy_read(|at, data| crate::block::read(at, data).map_err(Into::into));
        sched::yield_now();
    }
}

/// Spawns `f(arg)` on the `i`th of the other CPUs, counting round them; on this one if it is
/// alone.
fn spawn_elsewhere(i: usize, name: &'static str, f: fn(usize), arg: usize) -> Option<sched::Tid> {
    let me = kcore::cpu::id();
    let others: Vec<usize> = (0..kcore::smp::MAX_CPUS)
        .filter(|&c| c != me && kcore::smp::is_online(c))
        .collect();
    let cpu = others.get(i % others.len().max(1)).copied().unwrap_or(me);
    sched::spawn(cpu, PRIO_NORMAL, name, f, arg)
}

/// Starts `count` threads running `f`, spread over the other CPUs.
fn on_other_cpus(count: usize, name: &'static str, f: fn(usize)) -> Vec<usize> {
    (0..count)
        .filter_map(|i| spawn_elsewhere(i, name, f, 0))
        .collect()
}

/// The disk is removed and bound again while other CPUs read it (D2.7): no removal or binding
/// fails, and every read gives the right data or says the disk is gone.
fn disk_unbind_busy_test(r: &mut Results, capacity: u64) {
    const CYCLES: usize = 32;
    const READERS: usize = 3;

    let Some((_, old)) = crate::block::primary_handle() else {
        r.check(
            "disk-unbind-busy",
            false,
            format_args!("the primary disk is not in the registry"),
        );
        return;
    };
    BUSY_OLD.with(|d| *d = Some(old));
    BUSY_SECTOR.store(5.min(capacity - 1), Ordering::Relaxed);
    BUSY_STOP.store(false, Ordering::Release);
    let readers = on_other_cpus(READERS, "disk-busy", busy_reader);
    let reading = wait_until(3000, || BUSY_GOOD.load(Ordering::Relaxed) >= READERS);
    let before = BUSY_GOOD.load(Ordering::Relaxed);
    let mut result = Ok(());
    let mut cycles = 0;
    while cycles < CYCLES && result.is_ok() {
        result = crate::block::unbind().and_then(|()| crate::block::rebind());
        cycles += usize::from(result.is_ok());
    }
    let good = BUSY_GOOD.load(Ordering::Relaxed) - before;
    BUSY_STOP.store(true, Ordering::Release);
    // Their stacks too: later tests count frames.
    let joined = wait_until(10_000, || gone(&readers)) && stacks_released();
    let old = BUSY_OLD.with(|d| d.take());
    drop(old);
    if crate::block::capacity().is_none() {
        let _ = crate::block::rebind(); // for the tests after this one
    }
    let not_bound = BUSY_NOT_BOUND.load(Ordering::Relaxed);
    let bad = BUSY_BAD.load(Ordering::Relaxed);
    r.check(
        "disk-unbind-busy",
        readers.len() == READERS
            && reading
            && joined
            && result.is_ok()
            && good > 0
            && not_bound > 0
            && bad == 0,
        format_args!(
            "{cycles} of {CYCLES} unbind/bind cycles {result:?} under {} readers; reads during them: {good} correct; {not_bound} not bound, {bad} wrong; readers joined {joined}",
            readers.len()
        ),
    );
}

/// A removal that cannot release the interrupt line is refused and leaves the disk working.
fn disk_unbind_refused_test(r: &mut Results, capacity: u64) {
    use crate::devices::LifecycleError;
    let at = 5.min(capacity - 1);
    let disks = crate::disks::count();
    let Some(crate::virtio::Parts { line, handler, .. }) = crate::block::primary_parts() else {
        r.check("disk-unbind-refused", false, format_args!("no disk"));
        return;
    };
    // With the line released already, the disk's own release fails.
    let released = line.release();
    let refused = crate::block::unbind();
    let listed = crate::block::primary_handle().is_some() && crate::disks::count() == disks;
    let driver = crate::block::capacity();
    let attached = line.attach(handler);
    let read = pattern_reads(at);
    let cycle = crate::block::unbind().and_then(|()| crate::block::rebind());
    let after = pattern_reads(at);
    r.check(
        "disk-unbind-refused",
        released.is_ok()
            && refused == Err(LifecycleError::Refused("no handler on this interrupt line"))
            && listed
            && driver == Some(capacity)
            && attached.is_ok()
            && read
            && cycle.is_ok()
            && after,
        format_args!(
            "line released {released:?}; unbind {refused:?}; still listed {listed}, driver installed {}; reattached {attached:?}, read correct {read}; then unbind/bind {cycle:?}, read correct {after}",
            driver.is_some()
        ),
    );
}

struct IdleIrq;

impl crate::interrupts::IrqHandler for IdleIrq {
    fn handle(&self) {}
}

type Lifecycle = Result<(), crate::devices::LifecycleError>;

/// What [`failed_probes`] saw.
struct FailedProbes {
    ok: bool,
    /// The bind with the line taken, the bind once it is free, and whether the device worked.
    line: (Lifecycle, Lifecycle, bool),
    /// The same with the stream taken (behind an IOMMU).
    stream: Option<(Lifecycle, Lifecycle, bool)>,
    heap_lost: i64,
    window: (u64, u64),
}

/// Makes a probe of the device of `parts` fail before and after its handler is installed, and
/// binds it again each time.
fn failed_probes(
    parts: crate::virtio::Parts,
    unbind: impl Fn() -> Lifecycle,
    bind: impl Fn() -> Lifecycle,
    works: impl Fn() -> bool,
) -> FailedProbes {
    use crate::devices::LifecycleError;
    use devgraph::ProbeError;
    let failed = |why| Err(LifecycleError::Probe(ProbeError::Failed(why)));
    let crate::virtio::Parts {
        line,
        handler,
        iommu,
    } = parts;
    drop(handler);
    let heap = kcore::mm::heap_stats().0;
    let window = crate::pci::window_used();

    // Its line taken by another handler: fails before the driver starts.
    let unbound = unbind();
    let occupied = line.attach(Arc::new(IdleIrq));
    let busy = bind();
    let freed = line.release();
    let bound = bind();
    let worked = works();
    let mut ok = unbound.is_ok()
        && occupied.is_ok()
        && busy == failed("interrupt line already in use (sharing not supported)")
        && freed.is_ok()
        && bound.is_ok()
        && worked;

    // Its stream taken: starting fails with the handler installed and the registers claimed.
    let stream = iommu.map(|(phandle, sid)| {
        let unbound = unbind();
        let domain = crate::iommu::attach(phandle, sid, "probe-undo test".into());
        let refused = bind();
        let detached = domain.map(crate::iommu::detach);
        let bound = bind();
        let worked = works();
        ok &= unbound.is_ok()
            && detached == Ok(Ok(()))
            && refused == failed("stream already attached")
            && bound.is_ok()
            && worked;
        (refused, bound, worked)
    });

    FailedProbes {
        ok,
        line: (busy, bound, worked),
        stream,
        heap_lost: heap as i64 - kcore::mm::heap_stats().0 as i64,
        window: (window, crate::pci::window_used()),
    }
}

/// A probe that fails gives back what it had taken: binding works once the cause is gone.
fn disk_probe_undo_test(r: &mut Results, capacity: u64) {
    let at = 5.min(capacity - 1);
    let Some(parts) = crate::block::primary_parts() else {
        r.check("disk-probe-undo", false, format_args!("no disk"));
        return;
    };
    let FailedProbes {
        ok,
        line: (busy, bound, read),
        stream,
        heap_lost,
        window: (window, window_after),
    } = failed_probes(parts, crate::block::unbind, crate::block::rebind, || {
        pattern_reads(at)
    });
    r.check(
        "disk-probe-undo",
        ok && heap_lost == 0 && window_after == window,
        format_args!(
            "line taken: bind {busy:?}, then {bound:?}, read correct {read}; stream taken (bind, bind after, read): {stream:?}; heap lost {heap_lost} bytes; PCI window bytes {window} -> {window_after}"
        ),
    );
}

/// What `virtio-blk-multi` stores in the second-to-last sector of every disk, followed by that
/// disk's own size (little-endian u64): tools/check-qemu-output.py `disk-id` compares it with
/// the image, so a write that went to the wrong disk shows.
const DISK_ID_TAG: &[u8] = b"D2 disk identity";
const MULTI_ROUNDS: usize = 64;
static MULTI_GOOD: AtomicUsize = AtomicUsize::new(0);
static MULTI_DONE: AtomicUsize = AtomicUsize::new(0);

fn disk_identity(capacity: u64) -> [u8; blockdev::SECTOR_SIZE] {
    let mut data = [0u8; blockdev::SECTOR_SIZE];
    let n = DISK_ID_TAG.len();
    data[..n].copy_from_slice(DISK_ID_TAG);
    data[n..n + 8].copy_from_slice(&capacity.to_le_bytes());
    data
}

/// Reads the identity sector `MULTI_ROUNDS` times; returns how many reads were correct.
fn identity_reads(disk: &dyn blockdev::BlockDevice) -> usize {
    let capacity = disk.capacity();
    let want = disk_identity(capacity);
    let mut back = [0u8; blockdev::SECTOR_SIZE];
    (0..MULTI_ROUNDS)
        .filter(|_| {
            back.fill(0);
            disk.read(capacity.saturating_sub(2), &mut back).is_ok() && back == want
        })
        .count()
}

fn identity_reader(id: usize) {
    if let Some(disk) = crate::disks::get(blockdev::Id(id as u32)) {
        MULTI_GOOD.store(identity_reads(&*disk), Ordering::Relaxed);
    }
    MULTI_DONE.store(1, Ordering::Release);
}

/// Two disks are two instances: each keeps its own data, both serve requests at the same
/// time from two CPUs, and unbinding the primary leaves the other in service.
fn multi_disk_test(r: &mut Results) {
    let ids = crate::disks::ids();
    if ids.len() < 2 {
        r.skip("virtio-blk-multi", "fewer than two disks");
        return;
    }
    let disks: Vec<_> = ids.iter().filter_map(|&i| crate::disks::get(i)).collect();
    let mut sizes: Vec<u64> = disks.iter().map(|d| d.capacity()).collect();
    sizes.sort_unstable();
    sizes.dedup();
    let distinct = sizes.len() == ids.len() && sizes[0] >= 3;
    // Every write lands before any read, so a mix-up cannot be hidden by the next write.
    let written = distinct
        && disks.iter().all(|d| {
            let c = d.capacity();
            d.write(c - 2, &disk_identity(c)).is_ok() && d.flush().is_ok()
        });

    let me = kcore::cpu::id();
    let other = (0..kcore::smp::MAX_CPUS)
        .find(|&c| c != me && kcore::smp::is_online(c))
        .unwrap_or(me);
    let spawned = sched::spawn(
        other,
        PRIO_NORMAL,
        "disk-reader",
        identity_reader,
        ids[1].0 as usize,
    );
    let here = identity_reads(&*disks[0]);
    let finished =
        spawned.is_some() && wait_until(10_000, || MULTI_DONE.load(Ordering::Acquire) == 1);
    let there = MULTI_GOOD.load(Ordering::Relaxed);

    // block_class_test rebound the primary, so it is the newest entry, not the first.
    let unbound = crate::block::unbind();
    let left = crate::disks::ids();
    let survivor = left
        .first()
        .and_then(|&i| crate::disks::get(i))
        .map_or(0, |d| identity_reads(&*d));
    let rebound = crate::block::rebind();
    r.check(
        "virtio-blk-multi",
        written
            && finished
            && here == MULTI_ROUNDS
            && there == MULTI_ROUNDS
            && unbound.is_ok()
            && left.len() == ids.len() - 1
            && survivor == MULTI_ROUNDS
            && rebound.is_ok()
            && crate::disks::count() == ids.len(),
        format_args!(
            "{} disks, sizes {sizes:?} sectors, identities written {written}; concurrent reads correct {here} and {there} of {MULTI_ROUNDS} (CPUs {me} and {other}); primary unbound {unbound:?}: {} left, reads correct {survivor}; rebind {rebound:?}",
            ids.len(),
            left.len()
        ),
    );
}

/// The disk as a member of the block device class: found in the registry, used through the
/// trait only, refused with the class's own errors, withdrawn on unbind, listed again on rebind.
fn block_class_test(r: &mut Results, capacity: u64) {
    use crate::block::SECTOR_SIZE;
    use blockdev::Error;
    let Some((id, disk)) = crate::disks::first() else {
        r.check(
            "block-class",
            false,
            format_args!("a disk is bound but the registry is empty"),
        );
        return;
    };
    let listed = crate::disks::count();
    let mut sector = [0u8; SECTOR_SIZE];
    let read = disk.read(5.min(capacity - 1), &mut sector);
    let pattern = sector
        .iter()
        .enumerate()
        .all(|(j, &b)| b == disk_pattern(5.min(capacity - 1), j));
    let beyond = disk.read(capacity, &mut sector);
    let partial = disk.read(0, &mut sector[..100]);

    // Read now: after the unbind this handle belongs to a removed disk.
    let size = disk.capacity();
    let unbound = crate::block::unbind();
    let after_unbind = crate::disks::count();
    let gone = crate::disks::get(id).is_none();
    let stale = disk.read(0, &mut sector);
    let rebound = crate::block::rebind();
    // The rebound disk is the newest entry (another disk may now be the first).
    let again = crate::disks::ids()
        .last()
        .and_then(|&i| crate::disks::get(i).map(|d| (i, d)));
    let new_id = again.as_ref().map(|(i, _)| *i);
    let works = again
        .as_ref()
        .is_some_and(|(_, d)| d.read(0, &mut sector).is_ok());
    r.check(
        "block-class",
        listed >= 1
            && read.is_ok()
            && pattern
            && size == capacity
            && beyond == Err(Error::OutOfRange)
            && partial == Err(Error::NotWholeSectors)
            && unbound.is_ok()
            && after_unbind == listed - 1
            && gone
            && stale == Err(Error::NotBound)
            && rebound.is_ok()
            && new_id.is_some_and(|n| n != id)
            && works,
        format_args!(
            "{listed} disk(s) listed, read {read:?} pattern {pattern}; past the end {beyond:?}; partial {partial:?}; unbind {unbound:?} leaves {after_unbind} listed, old handle {stale:?}; rebind {rebound:?} as {new_id:?} (was {id:?}), read works {works}"
        ),
    );
}

fn display_test(r: &mut Results, w: u32, h: u32) {
    const PROBE: u32 = 0x0012_3456;
    let first_frame = crate::timeline::since_entry_us("first-frame");
    let rect = displaydev::Rect::new(0, h - 8, 8, 8);
    let freq = kcore::timer::frequency();
    let start = kcore::timer::counter();
    let filled = crate::displays::fill(rect, PROBE);
    let us = kcore::timer::ticks_to_us(kcore::timer::counter() - start, freq);
    let pixel = crate::displays::pixel(7, h - 1);
    r.check(
        "virtio-gpu-frame",
        first_frame > 0 && filled.is_ok() && pixel == Some(PROBE),
        format_args!(
            "{w}x{h}, first frame at {first_frame} us; 8x8 fill+flush {filled:?} in {us} us, pixel {pixel:x?}"
        ),
    );
}

/// Whether the active display takes a fill and reads it back.
fn draws() -> bool {
    const PROBE: u32 = 0x0065_4321;
    let Some((_, h)) = crate::displays::size() else {
        return false;
    };
    let rect = displaydev::Rect::new(0, h - 8, 8, 8);
    crate::displays::fill(rect, PROBE).is_ok() && crate::displays::pixel(7, h - 1) == Some(PROBE)
}

/// [`crate::devices::unbind`] of every one of `paths`.
fn unbind_all(paths: &[alloc::string::String]) -> Lifecycle {
    paths.iter().try_for_each(|p| crate::devices::unbind(p))
}

/// [`crate::devices::bind`] of every one of `paths`, in order.
fn bind_all(paths: &[alloc::string::String]) -> Lifecycle {
    paths.iter().try_for_each(|p| crate::devices::bind(p))
}

/// Two GPUs are two displays: removing the active one leaves the other active, and binding it
/// again adds it at the end.
fn multi_display_test(r: &mut Results) {
    let paths = crate::displays::paths();
    let [first, second] = paths.as_slice() else {
        r.skip("virtio-gpu-multi", "not two displays");
        return;
    };
    let unbound = crate::devices::unbind(first);
    let left = crate::displays::paths();
    let survivor_draws = draws();
    let rebound = crate::devices::bind(first);
    let after = crate::displays::paths();
    let still_draws = draws();
    r.check(
        "virtio-gpu-multi",
        unbound.is_ok()
            && left == core::slice::from_ref(second)
            && survivor_draws
            && rebound.is_ok()
            && after == [second.clone(), first.clone()]
            && still_draws,
        format_args!(
            "{first} and {second}; unbind the first {unbound:?}: active {left:?}, draws {survivor_draws}; bind {rebound:?}: {after:?}, draws {still_draws}"
        ),
    );
}

/// What [`rebind_cycles`] saw.
struct RebindCycles {
    result: Lifecycle,
    /// Cycles after which the device worked.
    good: usize,
    heap_lost: i64,
    frames_lost: i64,
    tables_grown: i64,
    window: (u64, u64),
}

const REBIND_CYCLES: usize = 4;

/// Removes and binds again the first of `paths()`, [`REBIND_CYCLES`] times, and compares what
/// is free after the last cycle with what was after the first.
fn rebind_cycles(
    paths: fn() -> Vec<alloc::string::String>,
    works: impl Fn() -> bool,
) -> RebindCycles {
    let window = crate::pci::window_used();
    let mut result = Ok(());
    let mut good = 0;
    let mut heap = [0; REBIND_CYCLES];
    let mut frames = [0; REBIND_CYCLES];
    let mut tables = [0; REBIND_CYCLES];
    for ((free, free_frames), used_tables) in heap.iter_mut().zip(&mut frames).zip(&mut tables) {
        if let Some(path) = paths().first() {
            result = result.and_then(|()| crate::devices::unbind(path));
            result = result.and_then(|()| crate::devices::bind(path));
        }
        good += usize::from(works());
        *free = kcore::mm::heap_stats().0;
        *free_frames = kcore::mm::frame_stats().0;
        *used_tables = crate::iommu::stats().map_or(0, |s| s.tables);
    }
    const LAST: usize = REBIND_CYCLES - 1;
    RebindCycles {
        result,
        good,
        heap_lost: heap[0] as i64 - heap[LAST] as i64,
        frames_lost: frames[0] as i64 - frames[LAST] as i64,
        tables_grown: tables[LAST] as i64 - tables[0] as i64,
        window: (window, crate::pci::window_used()),
    }
}

/// Removing a display's driver gives back everything it took (D2.7).
fn display_rebind_test(r: &mut Results) {
    let displays = crate::displays::count();
    let RebindCycles {
        result,
        good: drawn,
        heap_lost,
        frames_lost,
        tables_grown,
        window: (window, window_after),
    } = rebind_cycles(crate::displays::paths, draws);
    r.check(
        "display-rebind",
        result.is_ok()
            && drawn == REBIND_CYCLES
            && heap_lost == 0
            && frames_lost == tables_grown
            && window_after == window
            && crate::displays::count() == displays,
        format_args!(
            "{REBIND_CYCLES} unbind/bind cycles {result:?}, {drawn} fills read back; heap lost {heap_lost} bytes, frames lost {frames_lost}, page-table frames added {tables_grown}; PCI window bytes {window} -> {window_after}; {} of {displays} displays",
            crate::displays::count()
        ),
    );
}

static FILL_GOOD: AtomicUsize = AtomicUsize::new(0);
static FILL_NO_DISPLAY: AtomicUsize = AtomicUsize::new(0);
static FILL_BAD: AtomicUsize = AtomicUsize::new(0);

/// Fills until told to stop.
fn busy_filler(_: usize) {
    while !BUSY_STOP.load(Ordering::Acquire) {
        let rect = displaydev::Rect::new(0, 0, 8, 8);
        let count = match crate::displays::fill(rect, 0x0012_3456) {
            Ok(()) => &FILL_GOOD,
            Err(displaydev::Error::NoDisplay) => &FILL_NO_DISPLAY,
            Err(_) => &FILL_BAD,
        };
        count.fetch_add(1, Ordering::Relaxed);
        sched::yield_now();
    }
}

/// Every display is removed and bound again while other CPUs draw (D2.7): no removal or
/// binding fails, and every fill succeeds or says there is no display.
fn display_unbind_busy_test(r: &mut Results) {
    const CYCLES: usize = 16;
    const FILLERS: usize = 3;

    let paths = crate::displays::paths();
    BUSY_STOP.store(false, Ordering::Release);
    let fillers = on_other_cpus(FILLERS, "display-busy", busy_filler);
    let filling = wait_until(3000, || FILL_GOOD.load(Ordering::Relaxed) >= FILLERS);
    let good = FILL_GOOD.load(Ordering::Relaxed);
    let none = FILL_NO_DISPLAY.load(Ordering::Relaxed);
    let mut result = Ok(());
    let mut cycles = 0;
    while cycles < CYCLES && result.is_ok() {
        result = unbind_all(&paths).and_then(|()| bind_all(&paths));
        cycles += usize::from(result.is_ok());
    }
    let good = FILL_GOOD.load(Ordering::Relaxed) - good;
    let none = FILL_NO_DISPLAY.load(Ordering::Relaxed) - none;
    BUSY_STOP.store(true, Ordering::Release);
    let joined = wait_until(10_000, || gone(&fillers)) && stacks_released();
    let bad = FILL_BAD.load(Ordering::Relaxed);
    r.check(
        "display-unbind-busy",
        fillers.len() == FILLERS
            && filling
            && joined
            && result.is_ok()
            && good > 0
            && none > 0
            && bad == 0,
        format_args!(
            "{cycles} of {CYCLES} unbind/bind cycles {result:?} under {} fillers; fills during them: {good} ok; {none} no display, {bad} failed; fillers joined {joined}",
            fillers.len()
        ),
    );
}

/// A display whose framebuffer a process has mapped cannot be removed; once the process has
/// ended it can, and nothing can be claimed until it is bound again.
fn display_unbind_mapped_test(r: &mut Results) {
    use crate::devices::LifecycleError;
    use displaydev::Error;
    /// A process id no process has.
    const NOBODY: u64 = u64::MAX - 1;
    if !sched::is_running() {
        r.skip("display-unbind-mapped", "scheduler not running");
        return;
    }
    let cpu = usize::from(crate::smp::cpus().len() > 1);
    let paths = crate::displays::paths();
    let Some(path) = paths.first() else {
        r.check("display-unbind-mapped", false, format_args!("no display"));
        return;
    };
    let owner = process::spawn("compositor", process::INIT_ELF, cpu, FB_HOLD, 0).ok();
    let owned = owner.is_some()
        && wait_until(2000, || process::framebuffer_owner().is_some())
        && process::framebuffer_owner() == owner;
    let refused = crate::devices::unbind(path);
    let hold = owner.and_then(|p| process::wait_reap(p, 5000));
    let marker = crate::displays::pixel(3, 2);
    let unbound = unbind_all(&crate::displays::paths());
    let size = crate::displays::size();
    let claimed = crate::displays::claim(NOBODY).map(|_| ());
    crate::displays::release(NOBODY);
    let bound = bind_all(&paths);
    let again = run_user("compositor2", cpu, FB_HOLD, 0);
    r.check(
        "display-unbind-mapped",
        owned
            && refused
                == Err(LifecycleError::Refused(
                    "its framebuffer is mapped by a process",
                ))
            && hold == Some(Status::Exited(0))
            && marker == Some(FB_MARKER)
            && unbound.is_ok()
            && size.is_none()
            && claimed == Err(Error::NoDisplay)
            && bound.is_ok()
            && again == Some(Status::Exited(0)),
        format_args!(
            "owner holds the framebuffer {owned}; unbind {refused:?}; owner {hold:?}, its pixel {marker:x?}; then unbind {unbound:?}, size {size:?}, claim {claimed:?}; bind {bound:?}, next owner {again:?}"
        ),
    );
}

/// What [`refused_removal`] saw.
struct RefusedRemoval {
    ok: bool,
    released: Result<(), crate::interrupts::IrqError>,
    refused: Lifecycle,
    listed: bool,
    attached: Result<(), devgraph::ProbeError>,
    worked: bool,
    cycle: Lifecycle,
    after: bool,
}

/// Unbinds `path`, the device of `parts`, when its line cannot be released, then puts the
/// handler back and removes and binds it for real.
fn refused_removal(
    parts: crate::virtio::Parts,
    path: &str,
    listed: impl Fn() -> bool,
    works: impl Fn() -> bool,
) -> RefusedRemoval {
    use crate::devices::LifecycleError;
    let crate::virtio::Parts { line, handler, .. } = parts;
    // With the line released already, the device's own release fails.
    let released = line.release();
    let refused = crate::devices::unbind(path);
    let listed = listed();
    let attached = line.attach(handler);
    let worked = works();
    let cycle = crate::devices::unbind(path).and_then(|()| crate::devices::bind(path));
    let after = works();
    RefusedRemoval {
        ok: released.is_ok()
            && refused == Err(LifecycleError::Refused("no handler on this interrupt line"))
            && listed
            && attached.is_ok()
            && worked
            && cycle.is_ok()
            && after,
        released,
        refused,
        listed,
        attached,
        worked,
        cycle,
        after,
    }
}

/// A removal that cannot release the interrupt line is refused and leaves the display working.
fn display_unbind_refused_test(r: &mut Results) {
    let paths = crate::displays::paths();
    let (Some(path), Some(parts)) = (paths.first(), crate::display::active_parts()) else {
        r.check("display-unbind-refused", false, format_args!("no display"));
        return;
    };
    let RefusedRemoval {
        ok,
        released,
        refused,
        listed,
        attached,
        worked: drawn,
        cycle,
        after,
    } = refused_removal(parts, path, || crate::displays::paths() == paths, draws);
    r.check(
        "display-unbind-refused",
        ok,
        format_args!(
            "line released {released:?}; unbind {refused:?}; still listed {listed}; reattached {attached:?}, draws {drawn}; then unbind/bind {cycle:?}, draws {after}"
        ),
    );
}

/// [`failed_probes`] on a display.
fn display_probe_undo_test(r: &mut Results) {
    let paths = crate::displays::paths();
    let (Some(path), Some(parts)) = (paths.first(), crate::display::active_parts()) else {
        r.check("display-probe-undo", false, format_args!("no display"));
        return;
    };
    let FailedProbes {
        ok,
        line: (busy, bound, drawn),
        stream,
        heap_lost,
        window: (window, window_after),
    } = failed_probes(
        parts,
        || crate::devices::unbind(path),
        || crate::devices::bind(path),
        || crate::displays::count() == paths.len() && draws(),
    );
    r.check(
        "display-probe-undo",
        ok && heap_lost == 0 && window_after == window,
        format_args!(
            "line taken: bind {busy:?}, then {bound:?}, draws {drawn}; stream taken (bind, bind after, draws): {stream:?}; heap lost {heap_lost} bytes; PCI window bytes {window} -> {window_after}"
        ),
    );
}
