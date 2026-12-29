//! The IDs of a process: the calls that read and set them (34 and 35), and the frame for the calls
//! that look at them and act later (docs/design/users-and-permissions.md, "One step for all
//! threads").

use core::sync::atomic::{AtomicU64, Ordering};

use cred::{Credentials, RECORD_BYTES};
use kcore::user::{copy_from_user, copy_to_user};
use proctable::{Changes, SetError};

use super::{PROCS, SpawnError, address_space_lock, current_pid, me, must_leave, sys, with_irqs};

/// Attempts that found the IDs changed and began again, for the tests.
pub static RESTARTS: AtomicU64 = AtomicU64::new(0);

/// Why an attempt ended without a result.
pub(crate) enum Refused {
    /// The IDs changed since the attempt began.
    Changed,
    Errno(i64),
}

impl From<i64> for Refused {
    fn from(errno: i64) -> Self {
        Self::Errno(errno)
    }
}

impl From<SpawnError> for Refused {
    fn from(e: SpawnError) -> Self {
        match e {
            SpawnError::Changed => Self::Changed,
            e => Self::Errno(e.errno()),
        }
    }
}

/// Runs `attempt` with the IDs of the process as they are now, and again whenever it finds that they
/// have changed before it took effect, or gives an errno after they have. An attempt that does
/// either has changed nothing yet.
///
/// It ends: each repetition needs another successful `set_ids`, and after user 0 is given up there is
/// none. A thread that must leave meanwhile gets `EINTR` instead of a new attempt.
pub(crate) fn with_ids<T>(
    mut attempt: impl FnMut(&Credentials, Changes) -> Result<T, Refused>,
) -> Result<T, i64> {
    let me = me().ok_or(sys::EINVAL)?;
    loop {
        let (ids, seen) = PROCS.with(|p| p.credentials(me.pid)).ok_or(sys::EINVAL)?;
        match attempt(&ids, seen) {
            Ok(done) => return Ok(done),
            // A refusal judged by IDs that are gone may be wrong now: again, as after `Changed`.
            Err(Refused::Errno(errno)) if PROCS.with(|p| p.unchanged(me.pid, seen)) => {
                return Err(errno);
            }
            Err(Refused::Errno(_) | Refused::Changed) => {
                RESTARTS.fetch_add(1, Ordering::Relaxed);
            }
        }
        if must_leave(me) {
            return Err(sys::EINTR);
        }
    }
}

/// Whether the process of the calling thread is of user 0 now. `false` for a thread without one.
pub(crate) fn is_root() -> bool {
    current_pid()
        .and_then(|pid| PROCS.with(|p| p.credentials(pid)))
        .is_some_and(|(ids, _)| ids.user() == 0)
}

/// Whether the calling program may read input: user 0 and the owner of the screen. Kernel threads
/// do not come here. The two locks are taken one after the other.
pub(crate) fn may_read_input() -> bool {
    is_root() || current_pid().is_some_and(|pid| crate::displays::owner() == Some(pid))
}

/// The `get_ids` call.
pub(super) fn get(buf: u64) -> Result<i64, i64> {
    let pid = current_pid().ok_or(sys::EINVAL)?;
    let (ids, _) = PROCS.with(|p| p.credentials(pid)).ok_or(sys::EINVAL)?;
    copy_to_user(buf, &ids.to_record()).map_err(|_| sys::EFAULT)?;
    Ok(0)
}

/// The `set_ids` call. The record is copied once and the program's memory not read again, so what
/// is checked is what is applied, whatever other threads write there.
pub(super) fn set(buf: u64) -> Result<i64, i64> {
    let me = me().ok_or(sys::EINVAL)?;
    let mut record = [0; RECORD_BYTES];
    copy_from_user(&mut record, buf).map_err(|_| sys::EFAULT)?;
    let new = Credentials::from_record(&record).ok_or(sys::EINVAL)?;
    with_irqs(|| {
        // Keeps a `fork` or an `fb_map` of another thread wholly before or after the change.
        let lock = address_space_lock(me.pid).ok_or(sys::EINVAL)?;
        let _unchanging = lock.lock();
        PROCS
            .with(|p| p.set_credentials(me.pid, me.key, new))
            .map_err(|e| match e {
                SetError::Leaving => sys::EINTR, // it ends on the way back to EL0
                SetError::NotAllowed => sys::EPERM,
            })
    })?;
    Ok(0)
}
