//! Kernel threads: the glue between the `sched` policy and `kcore::thread` switching.
//!
//! * Threads are pinned to a CPU. Each CPU has an idle thread: the adopted secondary-CPU
//!   context on secondaries, a created thread on the boot CPU (whose boot context becomes
//!   the "boot" thread that runs the shell).
//! * Preemption happens only at the end of interrupt dispatch, after EOI ([`preempt_point`]),
//!   when the tick or a wake-up asked for it. A thread woken from an interrupt or by another CPU
//!   runs before the busy threads of its priority at once; one woken by a thread of its own CPU
//!   when that blocks or yields, or at the next tick. Every spinlock masks IRQs while held, so a
//!   thread is never preempted while holding a lock.
//! * [`park`]/[`unpark`] block and wake without lost wake-ups (see `sched` crate); a wake-up
//!   for another CPU is delivered with an IPI.

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use gic_v3::Trigger;
use kcore::smp::MAX_CPUS;
use kcore::sync::{CacheAligned, IrqCell};
use kcore::thread::Thread;
use proc::Name;
use sched::Scheduler;
pub use sched::State;

pub use sched::Tid;

pub use sched::PRIORITIES;

pub const IPI_RESCHED: u32 = 2;
/// Two ticks (20 ms at 100 Hz).
const SLICE_TICKS: u32 = 2;
pub const PRIO_HIGH: u8 = 0;
pub const PRIO_NORMAL: u8 = 1;
pub const PRIO_LOW: u8 = 2;
const PRIO_IDLE: u8 = 3;

static SCHED: IrqCell<Option<Scheduler<Arc<Thread>>>> = IrqCell::new(None);
/// Entry function and argument of threads that have not started yet.
type StartTable = BTreeMap<Tid, (fn(usize), usize)>;
static START: IrqCell<StartTable> = IrqCell::new(BTreeMap::new());
static NAMES: IrqCell<BTreeMap<Tid, Name>> = IrqCell::new(BTreeMap::new());
/// Threads that have exited and are not reaped yet. Changes under `SCHED` only.
static EXITED: AtomicUsize = AtomicUsize::new(0);
static NEED_RESCHED: [CacheAligned<AtomicBool>; MAX_CPUS] =
    [const { CacheAligned(AtomicBool::new(false)) }; MAX_CPUS];

pub fn is_running() -> bool {
    SCHED.with(|s| s.is_some())
}

/// On the boot CPU, after the heap and interrupt controller are up and before secondaries
/// start: adopts the boot context as thread "boot" and creates CPU 0's idle thread.
pub fn init() -> Result<(), &'static str> {
    crate::interrupts::register(IPI_RESCHED, Trigger::Edge, on_resched_ipi)
        .map_err(|e| e.as_str())?;
    let boot = SCHED.with(|s| {
        let mut sched = Scheduler::new(MAX_CPUS, SLICE_TICKS);
        let tid = sched
            .add(0, PRIO_NORMAL, false, true)
            .map_err(|_| "cannot add boot thread")?;
        *s = Some(sched);
        Ok::<_, &'static str>(tid)
    })?;
    let ctx = kcore::thread::adopt_current(boot).ok_or("boot CPU already has a thread")?;
    attach(boot, ctx)?;
    NAMES.with(|n| n.insert(boot, "boot".into()));
    spawn_inner(
        None,
        0,
        PRIO_IDLE,
        true,
        "idle0".into(),
        idle_main,
        0,
        Memory::Kernel,
    )
    .ok_or("cannot create idle thread")?;
    Ok(())
}

/// On a secondary CPU: its current context becomes the CPU's idle thread.
pub fn init_secondary(cpu: usize) -> Result<(), &'static str> {
    let tid = SCHED
        .with(|s| s.as_mut().map(|s| s.add(cpu, PRIO_IDLE, true, true)))
        .ok_or("scheduler not initialised")?
        .map_err(|_| "cannot adopt secondary context")?;
    let ctx = kcore::thread::adopt_current(tid).ok_or("CPU already has a thread")?;
    attach(tid, ctx)?;
    NAMES.with(|n| n.insert(tid, "idle".into()));
    Ok(())
}

/// Gives an adopted thread its context.
fn attach(tid: Tid, ctx: Arc<Thread>) -> Result<(), &'static str> {
    SCHED
        .with(|s| s.as_mut().map(|s| s.attach(tid, ctx)))
        .ok_or("scheduler not initialised")?
        .map_err(|_| "adopted thread is gone")
}

fn idle_main(_: usize) {
    loop {
        crate::tick::idle_enter();
        kcore::cpu::wait_for_interrupt();
    }
}

fn thread_main(tid: usize) -> ! {
    reap_exited();
    if let Some((f, arg)) = START.with(|s| s.remove(&tid)) {
        f(arg);
    }
    exit()
}

/// What a new thread runs on.
enum Memory {
    /// The kernel's: a kernel thread.
    Kernel,
    /// A user address space.
    User(Arc<kcore::mm::AddressSpace>),
    /// The address space of a forked process, with the caller's FP/SIMD registers.
    Forked(Arc<kcore::mm::AddressSpace>),
}

#[allow(clippy::too_many_arguments)]
fn spawn_inner(
    claimed: Option<Tid>,
    cpu: usize,
    priority: u8,
    idle: bool,
    name: Name,
    f: fn(usize),
    arg: usize,
    memory: Memory,
) -> Option<Tid> {
    // If nothing is started, kept until the lock is free: dropping the last reference to an address
    // space frees all of it, which is too long to do with the lock held and IRQs masked.
    let mut kept = match &memory {
        Memory::Kernel => None,
        Memory::User(a) | Memory::Forked(a) => Some(a.clone()),
    };
    let spawned = SCHED.with(|s| {
        let s = s.as_mut()?;
        // Create the context before the thread becomes runnable, under the scheduler lock,
        // so no CPU can pick it up half-built.
        let tid = claimed.unwrap_or_else(|| s.claim_tid());
        // Refused rather than fatal when the heap cannot hold one more thread's entry.
        s.reserve(cpu, priority).ok()?;
        let ctx = match memory {
            Memory::Kernel => kcore::thread::create(tid, thread_main, tid, None)?,
            Memory::User(a) => kcore::thread::create(tid, thread_main, tid, Some(a))?,
            Memory::Forked(a) => kcore::thread::create_forked(tid, thread_main, tid, a)?,
        };
        s.add_claimed(tid, cpu, priority, idle).ok()?;
        START.with(|m| m.insert(tid, (f, arg)));
        NAMES.with(|n| n.insert(tid, name));
        // Before the thread can run: from then on only its process holds its memory, which `exec`
        // relies on to give up the screen. `ctx` has a reference, so nothing is freed here.
        kept = None;
        s.attach(tid, ctx).ok()?;
        Some(tid)
    });
    drop(kept);
    spawned
}

/// Starts `f(arg)` in a new kernel thread on `cpu` at `priority` (0 = highest).
pub fn spawn(
    cpu: usize,
    priority: u8,
    name: impl Into<Name>,
    f: fn(usize),
    arg: usize,
) -> Option<Tid> {
    if usize::from(priority) >= PRIORITIES - 1 || cpu >= MAX_CPUS {
        return None;
    }
    spawn_with(cpu, priority, name, f, arg, None)
}

/// Like [`spawn`], with the thread running on a user address space (TTBR0) when switched in.
pub fn spawn_with(
    cpu: usize,
    priority: u8,
    name: impl Into<Name>,
    f: fn(usize),
    arg: usize,
    aspace: Option<Arc<kcore::mm::AddressSpace>>,
) -> Option<Tid> {
    let memory = aspace.map_or(Memory::Kernel, Memory::User);
    spawn_on(None, cpu, priority, name.into(), f, arg, memory)
}

/// The ID of a user thread to be made with [`spawn_claimed`]; `None` once the scheduler holds
/// `limit` threads. CPUs that ask at once can each go one past it.
pub fn claim_tid(limit: usize) -> Option<Tid> {
    SCHED.with(|s| {
        s.as_mut()
            .filter(|s| s.count() < limit)
            .map(Scheduler::claim_tid)
    })
}

/// [`spawn_with`] for a thread whose ID was claimed before.
pub fn spawn_claimed(
    tid: Tid,
    cpu: usize,
    name: Name,
    f: fn(usize),
    arg: usize,
    aspace: Arc<kcore::mm::AddressSpace>,
) -> Option<Tid> {
    let memory = Memory::User(aspace);
    spawn_on(Some(tid), cpu, PRIO_NORMAL, name, f, arg, memory)
}

/// [`spawn_with`] for the thread of a forked process: it starts with the FP/SIMD registers and
/// TPIDR_EL0 of the calling user thread.
pub fn spawn_forked(
    cpu: usize,
    priority: u8,
    name: Name,
    f: fn(usize),
    arg: usize,
    aspace: Arc<kcore::mm::AddressSpace>,
) -> Option<Tid> {
    spawn_on(None, cpu, priority, name, f, arg, Memory::Forked(aspace))
}

fn spawn_on(
    claimed: Option<Tid>,
    cpu: usize,
    priority: u8,
    name: Name,
    f: fn(usize),
    arg: usize,
    memory: Memory,
) -> Option<Tid> {
    if usize::from(priority) >= PRIORITIES - 1 || cpu >= MAX_CPUS {
        return None;
    }
    let tid = spawn_inner(claimed, cpu, priority, false, name, f, arg, memory)?;
    poke(cpu);
    preempt_now_if_needed(cpu);
    Some(tid)
}

/// Thread running on this CPU; `None` before the scheduler runs there. Without `SCHED`: every
/// context was made or adopted with its [`Tid`] as its ID.
pub fn current() -> Option<Tid> {
    kcore::thread::with_current(Thread::id)
}

/// Renames the calling thread (`exec`: a thread is called after its program).
pub fn set_current_name(name: Name) {
    let Some(tid) = current() else { return };
    // The entry exists: nothing is allocated.
    NAMES.with(|n| {
        if let Some(old) = n.get_mut(&tid) {
            *old = name;
        }
    });
}

/// After making a thread runnable on this CPU from thread context: switch now if it should
/// run before the caller (from IRQ context the switch happens at the end of dispatch).
fn preempt_now_if_needed(cpu: usize) {
    if cpu == kcore::cpu::id()
        && !kcore::irq::are_masked()
        && NEED_RESCHED[cpu].swap(false, Ordering::AcqRel)
    {
        yield_now();
    }
}

/// Asks `cpu` to reschedule if a queued thread should run now. With interrupts masked this is an
/// interrupt handler, or a thread that will be asked at the next interrupt; otherwise it is the
/// thread that did the wake-up, which goes on unless one of a higher priority is ready.
fn poke(cpu: usize) {
    let me = kcore::cpu::id();
    if cpu == me {
        let masked = kcore::irq::are_masked();
        let displaced = SCHED.with(|s| {
            s.as_ref().is_some_and(|s| {
                if masked {
                    s.preempts_from_interrupt(cpu)
                } else {
                    s.preempts_waker(cpu)
                }
            })
        });
        if displaced {
            NEED_RESCHED[cpu].store(true, Ordering::Release);
        }
    } else if let Some(desc) = crate::smp::cpus().get(cpu) {
        crate::interrupts::send_sgi(IPI_RESCHED, desc.affinity);
    }
}

fn on_resched_ipi() {
    let cpu = kcore::cpu::id();
    if SCHED.with(|s| s.as_ref().is_some_and(|s| s.preempts_from_interrupt(cpu))) {
        NEED_RESCHED[cpu].store(true, Ordering::Release);
    }
}

/// From the timer interrupt (IRQ context) at counter value `now`. `tick` is true when a
/// scheduling tick is due (charge the running thread); false when only a sleeper's deadline is.
pub fn on_timer(cpu: usize, now: u64, tick: bool) {
    let resched = SCHED.with(|s| {
        s.as_mut().is_some_and(|s| {
            if tick {
                s.tick(cpu, now)
            } else {
                s.wake_due(cpu, now)
            }
        })
    });
    if resched {
        NEED_RESCHED[cpu].store(true, Ordering::Release);
    }
}

/// Whether the calling CPU is running its idle thread.
pub fn current_is_idle() -> bool {
    let cpu = kcore::cpu::id();
    SCHED.with(|s| {
        s.as_ref()
            .and_then(|s| s.current(cpu).and_then(|t| s.thread(t)))
            .is_some_and(|t| t.idle)
    })
}

/// The earliest counter value at which a sleeper on `cpu` is due, if any.
pub fn next_wake(cpu: usize) -> Option<u64> {
    SCHED.with(|s| s.as_ref().and_then(|s| s.next_wake(cpu)))
}

/// The counter value `ms` milliseconds from now, rounded up to a whole counter tick; the last one
/// there is if that is past it.
pub fn deadline_in(ms: u64) -> u64 {
    let freq = u128::from(kcore::timer::frequency());
    let ticks = (u128::from(ms) * freq).div_ceil(1000);
    kcore::timer::counter().saturating_add(u64::try_from(ticks).unwrap_or(u64::MAX))
}

/// End of interrupt dispatch (after EOI, IRQs masked): switch if asked to.
pub fn preempt_point() {
    let cpu = kcore::cpu::id();
    if NEED_RESCHED[cpu].swap(false, Ordering::AcqRel) {
        reschedule();
    }
}

/// Picks the next thread and switches to it. Call with IRQs masked.
fn reschedule() {
    let cpu = kcore::cpu::id();
    // This decision answers any request made before it. Left standing, it would take the turn of
    // the next thread at the next interrupt, as if that had yielded. Only this CPU sets its flag.
    NEED_RESCHED[cpu].store(false, Ordering::Relaxed);
    let picked = SCHED.with(|s| {
        let (switch, next) = s.as_mut()?.schedule_context(cpu)?;
        Some((switch, next.cloned()))
    });
    let Some((switch, next)) = picked else {
        return;
    };
    crate::trace::event(
        crate::trace::Event::Switch,
        switch.next as u64,
        switch.prev.map_or(u64::MAX, |p| p as u64),
    );
    // Leaving idle for a thread that runs: the periodic tick resumes before it does.
    if !switch.idle {
        crate::tick::idle_leave();
    }
    let Some(next) = next else {
        panic!("sched: thread {} has no context", switch.next);
    };
    if let Err(e) = kcore::thread::switch_to(next) {
        panic!("sched: switch to thread {} failed: {e:?}", switch.next);
    }
    reap_exited();
}

/// Frees exited threads that no CPU is running.
fn reap_exited() {
    // Runs after every switch, and looks at every thread only if there is one to find. A thread
    // that exits is counted before its CPU switches away, so the thread that comes next there sees
    // it: none is left behind.
    if EXITED.load(Ordering::Acquire) == 0 {
        return;
    }
    let dead = SCHED.with(|s| {
        let Some(s) = s.as_mut() else {
            return Vec::new();
        };
        let exited: Vec<Tid> = s
            .threads()
            .filter(|(_, t)| t.state == State::Exited)
            .map(|(t, _)| t)
            .collect();
        let dead: Vec<_> = exited
            .into_iter()
            .filter_map(|t| Some((t, s.reap(t)?)))
            .collect();
        EXITED.fetch_sub(dead.len(), Ordering::Release);
        dead
    });
    for (tid, ctx) in dead {
        // A CPU may still be switching away from this thread: it holds its own reference
        // (kcore::thread `LAST`) and frees the thread when it lets go. Keeping ours instead
        // would leak it, since the scheduler has already forgotten the thread and no later
        // reap would find it.
        NAMES.with(|n| n.remove(&tid));
        drop(ctx); // outside the lock: may free the stack and address space
    }
}

/// Names whose thread the scheduler no longer knows (always 0 unless reaping leaks).
pub fn orphan_names() -> usize {
    let tids: Vec<Tid> = NAMES.with(|n| n.keys().copied().collect());
    SCHED.with(|s| {
        s.as_ref().map_or(0, |s| {
            tids.iter().filter(|&&t| s.thread(t).is_none()).count()
        })
    })
}

/// Gives the CPU to another runnable thread of the same or higher priority, if any.
pub fn yield_now() {
    kcore::irq::without_interrupts(reschedule);
}

/// Blocks the calling thread until [`unpark`] (returns at once if an unpark already came).
pub fn park() {
    let cpu = kcore::cpu::id();
    kcore::irq::without_interrupts(|| {
        if SCHED.with(|s| s.as_mut().map(|s| s.block_current(cpu))) == Some(Ok(true)) {
            reschedule();
        }
    });
}

/// [`park`] with a deadline: returns after an [`unpark`] or once at least `ms` milliseconds
/// have passed (an absolute counter deadline, as in [`sleep_ms`]). Callers re-check their
/// condition.
pub fn park_timeout(ms: u64) {
    park_until(deadline_in(ms));
}

/// [`park_timeout`] with the deadline as a counter value.
pub fn park_until(until: u64) {
    let cpu = kcore::cpu::id();
    kcore::irq::without_interrupts(|| {
        if SCHED.with(|s| s.as_mut().map(|s| s.block_current_until(cpu, until))) == Some(Ok(true)) {
            crate::tick::arm_wake(until);
            reschedule();
        }
    });
}

pub fn unpark(tid: Tid) {
    wake(tid);
}

/// [`unpark`]. Gives the CPU on which the thread was running already.
fn wake(tid: Tid) -> Option<usize> {
    crate::trace::event(crate::trace::Event::Wake, tid as u64, 0);
    let (running, woken) = SCHED.with(|s| {
        let s = s.as_mut()?;
        let running = s.thread(tid).filter(|t| t.state == State::Running);
        Some((running.map(|t| t.cpu), s.wake(tid)))
    })?;
    if let Ok(Some(cpu)) = woken {
        poke(cpu);
        preempt_now_if_needed(cpu);
    }
    running
}

/// [`unpark`] for a thread that may be running a program on another CPU: that CPU then also
/// takes an interrupt, so that the thread passes the check before the return to EL0 now and not
/// at its next tick. A thread that is ready but not running was preempted by an interrupt, or
/// is in the kernel, and passes it as it goes on.
pub fn rouse(tid: Tid) {
    // A thread that starts to run after this look does so from the kernel.
    if let Some(cpu) = wake(tid).filter(|&cpu| cpu != kcore::cpu::id())
        && let Some(desc) = crate::smp::cpus().get(cpu)
    {
        crate::interrupts::send_sgi(IPI_RESCHED, desc.affinity);
    }
}

/// Sleeps the calling thread for at least `ms` milliseconds: it wakes at an absolute counter
/// deadline (the timer is armed for it, see `tick::arm_wake`), so it never wakes early and,
/// apart from interrupt and scheduling latency, not late. `sleep_ms(0)` just yields.
pub fn sleep_ms(ms: u64) {
    if ms == 0 {
        yield_now();
        return;
    }
    let cpu = kcore::cpu::id();
    kcore::irq::without_interrupts(|| {
        let until = deadline_in(ms);
        crate::trace::event(crate::trace::Event::Sleep, ms, until);
        if SCHED.with(|s| s.as_mut().map(|s| s.sleep_current(cpu, until))) == Some(Ok(())) {
            crate::tick::arm_wake(until);
            reschedule();
        }
    });
}

/// Panics while holding the scheduler lock (fault injection: the panic report must not wait
/// for, or assert on, a lock its own CPU holds).
pub fn crashtest_panic_in_lock() -> ! {
    SCHED.with(|_| panic!("crashtest: panic while holding the scheduler lock"))
}

/// Ends the calling thread.
pub fn exit() -> ! {
    let cpu = kcore::cpu::id();
    kcore::irq::disable();
    SCHED.with(|s| {
        if let Some(Ok(_)) = s.as_mut().map(|s| s.exit_current(cpu)) {
            EXITED.fetch_add(1, Ordering::Release);
        }
    });
    reschedule();
    panic!("sched: exited thread was scheduled again");
}

/// Where a thread's kernel stack is: lowest and one-past-highest address, and the unmapped guard
/// range below it (`None` with `kstack=linear`).
#[derive(Debug, Clone, Copy)]
pub struct StackInfo {
    pub bottom: u64,
    pub top: u64,
    pub guard: Option<(u64, u64)>,
}

pub fn stack_info(tid: Tid) -> Option<StackInfo> {
    let ctx = SCHED.with(|s| s.as_ref()?.context(tid).cloned())?;
    let stack = ctx.stack()?;
    Some(StackInfo {
        bottom: stack.bottom(),
        top: stack.top(),
        guard: stack.guard(),
    })
}

/// One thread as the panic report shows it.
#[derive(Debug, Clone, Copy)]
pub struct PanicThread {
    pub tid: Tid,
    pub name: Name,
    pub cpu: usize,
    pub priority: u8,
    pub state: State,
    pub runtime: u64,
    pub switches: u64,
}

/// The scheduler as the panic report shows it: a bounded list of threads, no allocation.
pub struct PanicView {
    pub threads: [Option<PanicThread>; PANIC_THREADS],
    pub total: usize,
    pub current: [Option<Tid>; MAX_CPUS],
}

pub const PANIC_THREADS: usize = 16;

impl PanicView {
    pub fn shown(&self) -> usize {
        self.threads.iter().flatten().count()
    }
}

/// Reads the scheduler for the panic report without waiting for any lock: `None` if the
/// scheduler lock is held, including by this CPU (the panic happened inside it). Names are
/// "?" if their table is locked.
pub fn panic_view() -> Option<PanicView> {
    let mut view = PanicView {
        threads: [None; PANIC_THREADS],
        total: 0,
        current: [None; MAX_CPUS],
    };
    SCHED.try_with(|s| {
        let s = s.as_ref()?;
        for (cpu, slot) in view.current.iter_mut().enumerate() {
            *slot = s.current(cpu);
        }
        for (tid, t) in s.threads() {
            if view.total < PANIC_THREADS {
                view.threads[view.total] = Some(PanicThread {
                    tid,
                    name: Name::UNKNOWN,
                    cpu: t.cpu,
                    priority: t.priority,
                    state: t.state,
                    runtime: t.runtime,
                    switches: t.switches,
                });
            }
            view.total += 1;
        }
        Some(())
    })??;
    for t in view.threads.iter_mut().flatten() {
        if let Some(Some(name)) = NAMES.try_with(|n| n.get(&t.tid).copied()) {
            t.name = name;
        }
    }
    Some(view)
}

#[derive(Debug, Clone, Copy)]
pub struct ThreadInfo {
    pub tid: Tid,
    pub name: Name,
    pub cpu: usize,
    pub priority: u8,
    pub state: State,
    pub runtime: u64,
    pub switches: u64,
}

/// The thread with the smallest ID above `after`, or of all if `None` (the boot thread has ID 0).
/// No allocation, and the two locks are taken one after the other: whoever walks all of them misses
/// those that end meanwhile.
pub fn next_after(after: Option<Tid>) -> Option<ThreadInfo> {
    let mut next = SCHED.with(|s| {
        let (tid, t) = s
            .as_ref()?
            .threads()
            .filter(|&(other, _)| after.is_none_or(|tid| other > tid))
            .min_by_key(|&(other, _)| other)?;
        Some(ThreadInfo {
            tid,
            name: Name::UNKNOWN,
            cpu: t.cpu,
            priority: t.priority,
            state: t.state,
            runtime: t.runtime,
            switches: t.switches,
        })
    })?;
    if let Some(name) = NAMES.with(|n| n.get(&next.tid).copied()) {
        next.name = name;
    }
    Some(next)
}

/// For the tests: see [`::sched::Scheduler::kept_bytes`].
pub fn kept_bytes() -> usize {
    SCHED.with(|s| s.as_ref().map_or(0, |s| s.kept_bytes()))
}

/// Every thread, for the tests only: it allocates under the scheduler's lock, without a way to be
/// refused. [`next_after`] is for everything else.
pub fn threads() -> Vec<ThreadInfo> {
    let names = NAMES.with(|n| n.clone());
    SCHED.with(|s| {
        s.as_ref().map_or(Vec::new(), |s| {
            s.threads()
                .map(|(tid, t)| ThreadInfo {
                    tid,
                    name: names.get(&tid).copied().unwrap_or(Name::UNKNOWN),
                    cpu: t.cpu,
                    priority: t.priority,
                    state: t.state,
                    runtime: t.runtime,
                    switches: t.switches,
                })
                .collect()
        })
    })
}

pub fn thread(tid: Tid) -> Option<ThreadInfo> {
    threads().into_iter().find(|t| t.tid == tid)
}
