//! Signals: the calls, and a handler's way in and out (docs/design/threads-pipes-signals.md, P3.5).
//! Who takes a signal is decided in `crates/proctable`.
//!
//! A handler runs on the stack of the thread it interrupts, above a frame with that thread's whole
//! state (`signal::Frame`), and its return goes through a call that takes the state back from
//! there. The program can write anything into the frame, so nothing of it is trusted.

use kcore::exception::TrapFrame;
use kcore::mm::{USER_BASE, USER_TOP};
use kcore::thread::UserFp;
use kcore::user::{copy_from_user, copy_to_user};
use proctable::{Next, SendError};
use signal::{Action, Change, Frame, Set, Signal};

use super::{PROCS, Status, asked, leave, me, sys, wake_flagged, with_irqs};

/// On every way back to EL0, with IRQs masked: a thread that must leave its process does so here,
/// and one that takes a signal goes to its handler instead. Each round blocks one more signal, so
/// there are at most three. Nothing comes after the last look: what asks something of the thread
/// after it also sends an interrupt, taken as soon as EL0 is reached.
///
/// Almost always there is nothing, and [`asked`] says so without a lock that other CPUs use. Why
/// that is enough is written there.
pub(super) fn before_user_return(frame: &mut TrapFrame) {
    if !asked() {
        return;
    }
    let Some(me) = me() else { return };
    loop {
        match PROCS.with(|p| p.next_signal(me.pid, me.key)) {
            Next::Nothing => return,
            Next::Leave => {
                wake_flagged(); // it may have ended the process just now
                leave(None)
            }
            Next::Handler {
                signal,
                entry,
                restorer,
                mask,
            } => {
                // Writing the frame may copy a shared page. Interrupts can be served meanwhile for
                // the reasons given in `leave`: on every way here no lock is held and nothing of an
                // interrupt is left to do. The trap frame is on this thread's stack, and an
                // interrupt from here on makes one of its own below it.
                with_irqs(|| enter_handler(frame, signal, (entry, restorer), mask));
            }
        }
    }
}

/// The end of a process that cannot go on: `frame` says where it was.
fn stuck(reason: &'static str, frame: &TrapFrame) -> ! {
    leave(Some(Status::Killed {
        reason,
        class: 0,
        elr: frame.elr,
        far: frame.sp_el0,
    }))
}

/// Saves the thread's state on its stack and makes `frame` return to the handler of `signal`: the
/// number in x0, the address of what was saved in x1 and SP, the restorer in x30, the flags and
/// every other general register zero. The FP registers stay as they are.
fn enter_handler(frame: &mut TrapFrame, signal: Signal, (entry, restorer): (u64, u64), mask: Set) {
    let saved = kcore::thread::user_fp().and_then(|fp| {
        let state = Frame {
            x: frame.x,
            sp: frame.sp_el0,
            pc: frame.elr,
            flags: frame.spsr & signal::CONDITION_FLAGS,
            mask: mask.bits(),
            fpsr: fp.fpsr,
            fpcr: fp.fpcr,
            q: fp.q,
        };
        let at = Frame::address(frame.sp_el0)?;
        copy_to_user(at, &state.encode()).ok()?;
        Some(at)
    });
    let Some(at) = saved else {
        stuck("no stack for a signal handler", frame);
    };
    // Bits of the state other than the flags are the program's own settings, or none.
    let spsr = signal::return_state(0, frame.spsr);
    frame.start_user(entry, at, u64::from(signal.number()), at);
    frame.x[30] = restorer;
    frame.spsr = spsr;
}

/// The `signal_return` call. It may be made without a handler to return from: that only changes
/// registers the program can change anyway.
pub(super) fn signal_return(frame: &mut TrapFrame) {
    // One copy: the program may have a thread that writes there.
    let mut bytes = [0; Frame::SIZE];
    if copy_from_user(&mut bytes, frame.sp_el0).is_err() {
        stuck("no signal frame to return to", frame);
    }
    let saved = Frame::decode(&bytes);
    frame.x = saved.x;
    // A bad SP or PC is a fault of the program once it runs.
    frame.sp_el0 = saved.sp;
    frame.elr = saved.pc;
    frame.spsr = signal::return_state(saved.flags, frame.spsr);
    kcore::thread::set_user_fp(&UserFp {
        q: saved.q,
        fpsr: saved.fpsr,
        fpcr: saved.fpcr,
    });
    change_mask(Change::Replace(Set::from_bits(saved.mask)));
}

/// Changes the calling thread's mask and gives the one before. A signal that waits for it is taken
/// on the way back to EL0.
fn change_mask(change: Change) -> Set {
    let before = me().map_or(Set::EMPTY, |me| {
        PROCS.with(|p| p.change_mask(me.pid, me.key, change))
    });
    wake_flagged();
    before
}

/// The `signal_mask` call.
pub(super) fn mask(how: u64, set: u64) -> i64 {
    let set = Set::from_bits(set);
    let change = match how {
        0 => Change::Block(set),
        1 => Change::Unblock(set),
        2 => Change::Replace(set),
        _ => return sys::EINVAL,
    };
    change_mask(change).bits() as i64
}

/// The `signal_action` call.
pub(super) fn action(signal: u64, handler: u64, restorer: u64) -> i64 {
    let code = |at: u64| (USER_BASE..USER_TOP).contains(&at) && at.is_multiple_of(4);
    let action = match handler {
        0 => Action::Default,
        1 => Action::Ignore,
        entry if code(entry) && code(restorer) => Action::Handler { entry, restorer },
        _ => return sys::EINVAL,
    };
    let (Some(signal), Some(me)) = (Signal::from_number(signal), me()) else {
        return sys::EINVAL;
    };
    let before = PROCS.with(|p| p.set_action(me.pid, signal, action));
    wake_flagged();
    match before {
        None => sys::EINVAL, // signal 9
        Some(Action::Default) => 0,
        Some(Action::Ignore) => 1,
        Some(Action::Handler { entry, .. }) => entry as i64,
    }
}

/// The `kill` call.
pub(super) fn kill(pid: u64, signal: u64) -> i64 {
    let signal = match (signal, Signal::from_number(signal)) {
        (0, _) => None,
        (_, Some(signal)) => Some(signal),
        (_, None) => return sys::EINVAL,
    };
    let Some(me) = me() else { return sys::EINVAL };
    let sent = PROCS.with(|p| p.send(me.pid, pid, signal));
    wake_flagged();
    match sent {
        Ok(()) => 0,
        Err(SendError::NoProcess) => sys::ESRCH,
        Err(SendError::NotAllowed) => sys::EPERM,
    }
}
