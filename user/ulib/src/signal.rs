//! Signals: a process is asked to stop, or told that a child has ended.
//!
//! A handler runs on the stack of whichever thread takes the signal, between two of its
//! instructions. So **it must not lock a mutex** ([`crate::sync`]), nor call anything that does: the
//! thread it interrupted may hold it, and would never go on. Atomics and system calls are fine. The
//! signal itself is blocked for the thread until the handler returns; another one may interrupt it.
//!
//! The kernel saves and restores every register, so the interrupted code notices nothing. A handler
//! needs some 830 bytes of stack more than what it uses itself; without them the process ends.

use super::sys;

/// Ends the process, unless it is handled, ignored or blocked.
pub const INTERRUPT: u64 = 2;
/// Ends the process.
pub const KILL: u64 = 9;
/// Ends the process, unless it is handled, ignored or blocked.
pub const TERMINATE: u64 = 15;
/// Ignored, unless it is handled.
pub const CHILD_EXIT: u64 = 17;

/// Every signal, for [`block`]. The kernel leaves out 9, which nothing blocks.
pub const ALL: u64 = u64::MAX;

const DEFAULT: u64 = 0;
const IGNORE: u64 = 1;

/// Called with the signal and the address of what the kernel saved of the interrupted thread
/// (`crates/signal`, `Frame`).
pub type Handler = extern "C" fn(signal: u64, frame: u64);

// What a handler returns to: signal_return(), the frame at the stack pointer. The handler has
// put the stack pointer back to where it was when it began, which is there.
core::arch::global_asm!(
    r#"
.section .text.ulib_signal_return, "ax"
.global ulib_signal_return
ulib_signal_return:
    mov     x8, #33
    svc     #0
"#
);

unsafe extern "C" {
    fn ulib_signal_return();
}

/// The address of the restorer, for [`sys::signal_action`].
pub fn restorer() -> u64 {
    ulib_signal_return as *const () as u64
}

/// The set with only `signal`, for [`block`] and [`unblock`]; joined with `|`.
pub const fn bit(signal: u64) -> u64 {
    1 << (signal - 1)
}

/// Has `handler` called for each `signal`. All of these give the `handler` there was before, as a
/// number (0: the default, 1: ignored), or a negative error: `EINVAL` for signal 9.
pub fn handle(signal: u64, handler: Handler) -> i64 {
    sys::signal_action(signal, handler as usize as u64, restorer())
}

/// Drops `signal`, also one that waits.
pub fn ignore(signal: u64) -> i64 {
    sys::signal_action(signal, IGNORE, 0)
}

/// Does with `signal` what a new program does.
pub fn default(signal: u64) -> i64 {
    sys::signal_action(signal, DEFAULT, 0)
}

/// Keeps the signals of `set` from the calling thread: they wait, unless another thread takes them.
/// Returns the set it blocked before.
pub fn block(set: u64) -> u64 {
    sys::signal_mask(0, set) as u64
}

/// Lets the calling thread take the signals of `set`. One that waits has run its handler by the
/// time this returns. Returns the set it blocked before.
pub fn unblock(set: u64) -> u64 {
    sys::signal_mask(1, set) as u64
}

/// Makes `set` all that the calling thread blocks. Returns the set before.
pub fn set_mask(set: u64) -> u64 {
    sys::signal_mask(2, set) as u64
}

/// Sends `signal` to a process: 0, or `ESRCH` (no such process) or `EPERM` (it is another user's
/// and not this one, and this one is not of user 0). One that a process sends itself has run its
/// handler by the time this returns, if no other thread takes it.
pub fn send(pid: u64, signal: u64) -> i64 {
    sys::kill(pid, signal)
}
