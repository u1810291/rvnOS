//! Pipes: a ring of bytes in page frames with an end to read and an end to write
//! (docs/design/threads-pipes-signals.md, "P3.4: pipes"). What is in the ring, which ends are open
//! and who sleeps is pure code in `crates/pipe`; here are the bytes, the locks and the sleeping.
//!
//! The pipe's spinlock is held only for one look at the state and one copy of at most [`CHUNK`]
//! bytes between the ring and a kernel buffer. Never under it: touching a program's memory,
//! sleeping, waking, allocating frames or dropping an end.
//!
//! An end is open while anything holds it: the descriptors that `dup` and `fork` made of it, and a
//! call that is using it. Dropping the last holder closes it and wakes the other side.

use alloc::vec::Vec;
use core::ops::Range;
use core::sync::atomic::{AtomicUsize, Ordering};

use ::pipe::{Readable, Sleep, Writable};
use kcore::mm::OwnedFrames;
use kcore::sync::IrqCell;
use kcore::try_arc::TryArc;

use crate::files::{CHUNK, buffer, partial};
use crate::process::{self, sys};
use crate::sched::{self, Tid};
use crate::wait::SleepLock;

const PAGE: usize = mm::PAGE_SIZE as usize;
/// Single frames, so that a pipe does not need contiguous memory.
const PAGES: usize = 4;

static PIPES: AtomicUsize = AtomicUsize::new(0);

/// How many pipes exist.
pub fn pipes() -> usize {
    PIPES.load(Ordering::Relaxed)
}

struct Pipe {
    ring: IrqCell<Ring>,
    /// Held while bytes are copied out to a program, so that no two readers get the same ones.
    /// Never while sleeping for data: a reader that waits for this lock cannot be killed.
    reading: SleepLock<()>,
}

struct Ring {
    state: ::pipe::Pipe<Tid>,
    pages: [OwnedFrames; PAGES],
}

/// The end to read.
pub struct ReadEnd(TryArc<Pipe>);
/// The end to write.
pub struct WriteEnd(TryArc<Pipe>);

/// A new pipe, or `None` without memory; then nothing of it is left. Refused below the heap's
/// reserve: programs can keep thousands of them.
pub fn new() -> Option<(TryArc<ReadEnd>, TryArc<WriteEnd>)> {
    if crate::memory::heap_is_low() {
        return None;
    }
    let page = || kcore::mm::alloc_frames(1, 1);
    let ring = Ring {
        state: ::pipe::Pipe::new(PAGES * PAGE),
        pages: [page()?, page()?, page()?, page()?],
    };
    let reading = SleepLock::new();
    reading.install(());
    PIPES.fetch_add(1, Ordering::Relaxed); // its drop takes it back, also if it is refused here
    let pipe = TryArc::try_new(Pipe {
        ring: IrqCell::new(ring),
        reading,
    })
    .ok()?;
    let reader = TryArc::try_new(ReadEnd(pipe.clone())).ok()?;
    let writer = TryArc::try_new(WriteEnd(pipe)).ok()?;
    Some((reader, writer))
}

impl Drop for Pipe {
    fn drop(&mut self) {
        PIPES.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Drop for ReadEnd {
    fn drop(&mut self) {
        wake(self.0.ring.with(|ring| ring.state.close_reader()));
    }
}

impl Drop for WriteEnd {
    fn drop(&mut self) {
        wake(self.0.ring.with(|ring| ring.state.close_writer()));
    }
}

/// Wakes the sleepers a change has returned. Call with no lock held.
fn wake(sleepers: Vec<Tid>) {
    for tid in sleepers {
        sched::unpark(tid);
    }
}

/// `span` of the ring as pieces within one page each: the page and where in it.
fn by_page(span: Range<usize>) -> impl Iterator<Item = (usize, Range<usize>)> {
    let mut at = span.start;
    core::iter::from_fn(move || {
        if at >= span.end {
            return None;
        }
        let (page, from) = (at / PAGE, at % PAGE);
        let len = (span.end - at).min(PAGE - from);
        at += len;
        Some((page, from..from + len))
    })
}

impl Ring {
    /// Copies the oldest bytes to `to`, as many as there are and fit; how many. They stay.
    fn peek(&self, to: &mut [u8]) -> usize {
        let mut done = 0;
        for (page, part) in self.state.filled(to.len()).into_iter().flat_map(by_page) {
            let bytes = &self.pages[page].as_bytes()[part];
            to[done..done + bytes.len()].copy_from_slice(bytes);
            done += bytes.len();
        }
        done
    }

    /// Adds `bytes`, for which there is room. Returns the readers to wake.
    fn put(&mut self, bytes: &[u8]) -> Vec<Tid> {
        let mut done = 0;
        for (page, part) in self.state.free(bytes.len()).into_iter().flat_map(by_page) {
            let to = &mut self.pages[page].as_bytes_mut()[part];
            to.copy_from_slice(&bytes[done..done + to.len()]);
            done += to.len();
        }
        self.state.commit(done)
    }
}

impl Pipe {
    /// Sleeps once until the other side has changed something, or not at all if it already has:
    /// `enter` looks again and puts the thread on the list in one step. `EINTR` if the thread must
    /// leave its process, or has a signal to handle and still nothing else to do. It is on no list
    /// afterwards.
    fn sleep(&self, me: Tid, enter: impl Fn(&mut ::pipe::Pipe<Tid>) -> Sleep) -> Result<(), i64> {
        let queued = match self.ring.with(|ring| enter(&mut ring.state)) {
            Sleep::Ready => return Ok(()),
            Sleep::Queued => true,
            Sleep::NoMemory => false,
        };
        process::race_pause(false);
        // Asked after entering the list. Whoever makes it so later leaves a wake-up behind, which
        // the park does not sleep over.
        let interrupted = process::interrupted();
        match queued {
            _ if interrupted => {}
            true => sched::park(),
            false => sched::park_timeout(1), // nobody will wake it
        }
        // The other side may have changed something before the signal came: that comes first. The
        // signal is this thread's by now, and is handled after the call.
        let look = interrupted && !process::leaving();
        let ready = self.ring.with(|ring| {
            let ready = look && enter(&mut ring.state) == Sleep::Ready;
            ring.state.forget(me);
            ready
        });
        if interrupted && !ready {
            return Err(sys::EINTR);
        }
        Ok(())
    }

    /// Delivers what there is, up to `len` bytes, to `buf` of the calling program: how many, 0 at
    /// the end of the data, `None` if there is nothing yet. Does not sleep for data. Bytes leave
    /// the ring only once the program has them.
    fn deliver(&self, buf: u64, len: u64, piece: &mut [u8]) -> Result<Option<u64>, i64> {
        let _alone = self.reading.lock();
        let mut done = 0;
        while done < len {
            let want = (len - done).min(piece.len() as u64) as usize;
            let part = &mut piece[..want];
            let (found, got) = self
                .ring
                .with(|ring| (ring.state.readable(), ring.peek(part)));
            match found {
                Readable::Bytes(_) => {}
                Readable::Nothing if done == 0 => return Ok(None),
                Readable::Nothing | Readable::End => break,
            }
            if kcore::user::copy_to_user(buf.saturating_add(done), &part[..got]).is_err() {
                return partial(done, sys::EFAULT).map(Some);
            }
            wake(self.ring.with(|ring| ring.state.consume(got)));
            done += got as u64;
        }
        Ok(Some(done))
    }
}

impl ReadEnd {
    /// The `read` call for `len` bytes, not 0: sleeps until there is at least one, or the end to
    /// write is closed, which gives 0. `EINTR` only if there is nothing. Call with IRQs on and no
    /// lock held.
    pub fn read(&self, buf: u64, len: u64) -> Result<u64, i64> {
        let me = sched::current().ok_or(sys::EINVAL)?;
        let mut piece = buffer(len.min(CHUNK as u64) as usize)?;
        loop {
            if let Some(done) = self.0.deliver(buf, len, &mut piece)? {
                return Ok(done);
            }
            // The lock of the reading side is free again.
            self.0.sleep(me, |state| state.sleep_reader(me))?;
        }
    }
}

impl WriteEnd {
    /// The `write` call: goes on until all `len` bytes are in the pipe. Each piece of up to
    /// [`CHUNK`] bytes enters whole. An error after some pieces gives the bytes of those instead.
    /// A signal ends it between two pieces, also if it never sleeps. Call with IRQs on and no lock
    /// held.
    pub fn write(&self, buf: u64, len: u64) -> Result<u64, i64> {
        let me = sched::current().ok_or(sys::EINVAL)?;
        let mut piece = buffer(len.min(CHUNK as u64) as usize)?;
        let mut done = 0;
        if process::leaving() {
            return Err(sys::EINTR);
        }
        while done < len {
            // The first piece goes in at once if it can.
            if done != 0 && process::interrupted() {
                break;
            }
            let want = (len - done).min(CHUNK as u64) as usize;
            let part = &mut piece[..want];
            if let Err(errno) = self.write_piece(me, buf.saturating_add(done), part) {
                return partial(done, errno);
            }
            done += want as u64;
        }
        Ok(done)
    }

    /// Copies one piece in from the program at `from`, then waits until there is room for it.
    fn write_piece(&self, me: Tid, from: u64, piece: &mut [u8]) -> Result<(), i64> {
        kcore::user::copy_from_user(piece, from).map_err(|_| sys::EFAULT)?;
        let pipe = &*self.0;
        loop {
            let (found, readers) = pipe
                .ring
                .with(|ring| match ring.state.writable(piece.len()) {
                    Writable::Room => (Writable::Room, ring.put(piece)),
                    other => (other, Vec::new()),
                });
            match found {
                Writable::Room => {
                    wake(readers);
                    return Ok(());
                }
                Writable::Broken => return Err(sys::EPIPE),
                Writable::Full => pipe.sleep(me, |state| state.sleep_writer(me, piece.len()))?,
            }
        }
    }
}
