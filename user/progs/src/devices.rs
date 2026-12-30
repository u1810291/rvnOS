//! Who may use the screen and the input, and what reaches the console
//! (docs/design/users-and-permissions.md, sections 1, 3 and 6). Part of `user`.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use ulib::fb::{BASE, Framebuffer};
use ulib::mem::Mapping;
use ulib::signal::KILL;
use ulib::sys::{self, InputEvent};
use ulib::{eprintln, thread};

use super::signals::*;
use super::{DROPPED, KERNEL, STACK, UNMAPPED};

/// Shows one pixel: 0 if the caller owns the screen, else `EBUSY`.
fn flush() -> i64 {
    sys::fb_flush(0, 0, 1, 1)
}

fn fill() -> i64 {
    sys::fill_rect(0, 0, 1, 1, 0x0033_6699)
}

/// The presence check, which asks for the right to read without reading.
fn may_read() -> i64 {
    sys::syscall(sys::READ_INPUT, 0, 0, 0)
}

fn read() -> i64 {
    sys::read_input(&mut [InputEvent::default()])
}

/// What an ordinary program without the screen may not and may.
fn ordinary() -> i64 {
    // EPERM comes before every other error: bad addresses too.
    for va in [BASE, BASE + 1, KERNEL] {
        expect!(1, sys::fb_map(va), sys::EPERM);
    }
    expect!(2, fill(), sys::EPERM);
    expect!(3, flush(), sys::EBUSY);
    expect!(4, (may_read(), read()), (sys::EPERM, sys::EPERM));
    for buffer in [UNMAPPED, KERNEL] {
        expect!(5, sys::syscall(sys::READ_INPUT, buffer, 1, 0), sys::EPERM);
    }
    expect!(6, sys::display_info().is_some(), true);
    expect!(
        7,
        sys::clock_ticks() > 0 && sys::clock_frequency() > 0,
        true
    );
    0
}

/// What an owner of the screen that gave up user 0 has lost in another program or process.
fn lost() -> i64 {
    expect!(8, flush(), sys::EBUSY);
    expect!(9, fill(), sys::EPERM);
    expect!(10, (may_read(), read()), (sys::EPERM, sys::EPERM));
    expect!(11, sys::fb_map(BASE), sys::EPERM);
    0
}

/// Whether another process of user 0 can claim the screen; it gives it up as it ends.
fn claimable() -> bool {
    in_child(|| i64::from(Framebuffer::map().is_err())) == 0
}

/// `user devices`, started with two events queued, which the two reads that are allowed
/// take: a refused one takes none.
pub fn devices() -> i64 {
    // User 0 without the screen may all but flush.
    expect!(20, fill(), 0);
    expect!(21, (may_read(), flush()), (0, sys::EBUSY));
    let child = in_child(|| {
        expect!(22, sys::set_ids(&DROPPED), 0);
        ordinary()
    });
    expect!(23, child, 0);
    expect!(24, read(), 1);
    expect!(35, release(), 0);

    let Ok(mut screen) = Framebuffer::map() else {
        return 25;
    };
    expect!(26, (screen.flush(0, 0, 1, 1), fill()), (0, sys::EBUSY));
    let child = in_child(|| {
        expect!(27, sys::set_ids(&DROPPED), 0);
        // Not EBUSY, though another owns the screen.
        ordinary()
    });
    expect!(28, child, 0);
    // The owner that gives up user 0 keeps the screen and its input.
    expect!(29, sys::set_ids(&DROPPED), 0);
    screen.fill_rect(0, 0, 8, 8, 0x0033_6699);
    expect!(30, screen.flush(0, 0, 8, 8), 0);
    expect!(31, (may_read(), read()), (0, 1));
    expect!(32, sys::fb_map(BASE), sys::EPERM);
    expect!(33, fill(), sys::EPERM);
    expect!(34, in_child(lost), 0);
    0
}

/// Runs `first` as user 0 in a child, which owns the screen and then gives up user 0, and checks
/// that once `end` returns another process of user 0 can claim it.
fn released(end: impl FnOnce(i64, u32) -> i64) -> i64 {
    let (Ok((hold, release)), Ok((ready, told))) = (sys::pipe(), sys::pipe()) else {
        return 40;
    };
    let child = sys::fork();
    if child == 0 {
        sys::close(release.into());
        expect!(41, sys::fb_map(BASE) > 0, true);
        expect!(42, sys::set_ids(&DROPPED), 0);
        number_to(told, 1);
        number_from(hold);
        sys::exit(0);
    }
    sys::close(told.into());
    expect!(43, number_from(ready), 1);
    // Owned: nothing else can claim it.
    expect!(44, claimable(), false);
    let code = end(child, release);
    expect!(45, code, 0);
    expect!(46, claimable(), true);
    for fd in [hold, release, ready] {
        sys::close(fd.into());
    }
    0
}

/// Exit, kill and `exec` each give up the screen.
fn release() -> i64 {
    let exit = released(|child, release| {
        sys::close(release.into());
        end_of(child)
    });
    expect!(47, exit, 0);
    let killed = released(|child, _| {
        expect!(48, sys::kill(child as u64, KILL), 0);
        expect!(49, end_of(child), 1000 + KILL as i64);
        0
    });
    expect!(50, killed, 0);
    // The new program lives while the screen is claimed, so it is `exec` that released it.
    let (Ok((hold, release)), Ok((ready, told))) = (sys::pipe(), sys::pipe()) else {
        return 51;
    };
    let child = sys::fork();
    if child == 0 {
        sys::close(release.into());
        expect!(52, sys::fb_map(BASE) > 0, true);
        expect!(53, sys::set_ids(&DROPPED), 0);
        expect!(
            54,
            (sys::dup(hold.into(), 10), sys::dup(told.into(), 11)),
            (10, 11)
        );
        sys::exec("/bin/user", b"/bin/user\0screen-exec\0");
        sys::exit(55);
    }
    sys::close(told.into());
    expect!(56, number_from(ready), 1);
    expect!(57, claimable(), true);
    sys::close(release.into());
    expect!(58, end_of(child), 0);
    sys::close(hold.into());
    sys::close(ready.into());
    0
}

/// The program an owner of the screen executed: says over descriptor 11 that it has checked, and
/// waits for the end of descriptor 10.
pub fn after_exec() -> i64 {
    let code = lost();
    number_to(11, 1);
    number_from(10);
    code
}

/// `user screen-lost` and `screen-root`: no screen, and reading input gives `input`.
pub fn probe(input: i64) -> i64 {
    i64::from(flush() != sys::EBUSY) + 2 * i64::from(may_read() != input)
}

/// What the forked child, the spawned program and the executed one of the caller get, as
/// [`probe`] says for `input`.
fn forked(input: i64) -> i64 {
    in_child(|| probe(input))
}

fn spawned(input: i64) -> i64 {
    let args: &[u8] = if input == 0 {
        b"/bin/user\0screen-root\0"
    } else {
        b"/bin/user\0screen-lost\0"
    };
    end_of(sys::spawn("/bin/user", args))
}

fn executed(input: i64) -> i64 {
    in_child(|| {
        let args: &[u8] = if input == 0 {
            b"/bin/user\0screen-root\0"
        } else {
            b"/bin/user\0screen-lost\0"
        };
        sys::exec("/bin/user", args);
        99
    })
}

/// `user screen`: every cell of the table of section 3 for the screen and the input. `fork`,
/// `spawn` and `exec` are each checked with a mapped screen (`fb_flush` shows who owns it), with
/// input as user 0 and with input as owner of the screen.
///
/// | Right | set_ids | fork | spawn | exec |
/// |---|---|---|---|---|
/// | Mapped screen | 61 | 65 | 66 | 67 |
/// | Input, as user 0 | 70 | 71, 74 | 72, 75 | 73, 76 |
/// | Input, as owner | 62 | 65 | 66 | 67 |
///
/// The children of 65 to 67 check both: not the screen, and no input.
pub fn screen() -> i64 {
    // The owner gives up user 0.
    let owner = in_child(|| {
        expect!(60, sys::fb_map(BASE) > 0, true);
        expect!(63, sys::set_ids(&DROPPED), 0);
        expect!(61, flush(), 0);
        expect!(62, may_read(), 0);
        expect!(65, forked(sys::EPERM), 0);
        expect!(66, spawned(sys::EPERM), 0);
        // Last: the program that replaces this one reports for it.
        sys::exec("/bin/user", b"/bin/user\0screen-lost\0");
        67
    });
    expect!(68, owner, 0);
    // User 0 without the screen: its children by their IDs, and `exec` keeps the right.
    expect!(71, forked(0), 0);
    expect!(72, spawned(0), 0);
    expect!(73, executed(0), 0);
    let dropped = in_child(|| {
        expect!(69, may_read(), 0);
        expect!(63, sys::set_ids(&DROPPED), 0);
        expect!(70, (may_read(), read()), (sys::EPERM, sys::EPERM));
        expect!(74, forked(sys::EPERM), 0);
        expect!(75, spawned(sys::EPERM), 0);
        expect!(76, executed(sys::EPERM), 0);
        0
    });
    expect!(77, dropped, 0);
    0
}

/// What thread B of [`sleeper`] got.
static GOT: AtomicU64 = AtomicU64::new(u64::MAX);

extern "C" fn sleeps(_: u64) -> ! {
    GOT.store(read() as u64, Ordering::Release);
    thread::exit()
}

/// `user sleeper`, started with no event queued: thread B sleeps in `read_input` while thread A
/// gives up user 0 and says so on the console. The kernel test then wakes B, which must be
/// refused.
pub fn sleeper() -> i64 {
    static ID: AtomicU32 = AtomicU32::new(0);
    let Ok(stack) = Mapping::new(STACK) else {
        return 80;
    };
    expect!(
        81,
        thread::spawn_joinable(sleeps, &stack, 0, &ID).is_ok(),
        true
    );
    // Long enough for B to be asleep; the test sees to it that it was.
    sys::sleep_ms(200);
    expect!(82, sys::set_ids(&DROPPED), 0);
    ulib::println!("user: sleeper: gave up user 0");
    thread::join(&ID);
    expect!(83, GOT.load(Ordering::Acquire) as i64, sys::EPERM);
    0
}

/// `user next`: the next allowed reader, which finds the event a refused one left.
pub fn next() -> i64 {
    expect!(84, read(), 1);
    0
}

/// Bytes of one [`every_byte`].
const EVERY: usize = 256;

fn every_byte() -> [u8; EVERY] {
    core::array::from_fn(|i| i as u8)
}

/// `user console`: what the kernel test must find on the console, in this order: all 256 bytes
/// as they are, from user 0; then from an ordinary user all 256 through descriptor 1, through a
/// copy of it made as user 0, and 768 in one call.
pub fn console() -> i64 {
    let bytes = every_byte();
    expect!(90, sys::dup(1, 5), 5);
    expect!(91, sys::write_to(1, &bytes), EVERY as i64);
    expect!(92, sys::set_ids(&DROPPED), 0);
    expect!(93, sys::write_to(1, &bytes), EVERY as i64);
    expect!(94, sys::write_to(5, &bytes), EVERY as i64);
    let long: [u8; 3 * EVERY] = core::array::from_fn(|i| i as u8);
    expect!(95, sys::write_to(1, &long), 3 * EVERY as i64);
    // A pipe carries all bytes as they are.
    let Ok((read, write)) = sys::pipe() else {
        return 96;
    };
    expect!(97, sys::write_to(write.into(), &bytes), EVERY as i64);
    let mut back = [0; EVERY];
    expect!(98, sys::read(read.into(), &mut back), EVERY as i64);
    expect!(99, back == bytes, true);
    0
}

/// Bytes of the long write of [`console_race`], several chunks of the kernel.
const LONG: usize = 2048;
static WRITING: AtomicU32 = AtomicU32::new(0);

extern "C" fn writes(_: u64) -> ! {
    let bytes = [1u8; LONG];
    WRITING.store(1, Ordering::Release);
    sys::write_to(1, &bytes);
    thread::exit()
}

/// `user console-race DELAY`: thread A writes [`LONG`] bytes of 0x01 in one call as user 0 while
/// this one gives up user 0 `DELAY` ticks later and then writes `M`. The kernel test counts what
/// came as it was after the `M`.
pub fn console_race(delay: Option<u64>) -> i64 {
    let Ok(stack) = Mapping::new(STACK) else {
        return 100;
    };
    static ID: AtomicU32 = AtomicU32::new(0);
    expect!(
        101,
        thread::spawn_joinable(writes, &stack, 0, &ID).is_ok(),
        true
    );
    while WRITING.load(Ordering::Acquire) == 0 {
        core::hint::spin_loop();
    }
    super::spin_for(delay.unwrap_or(0));
    expect!(102, sys::set_ids(&DROPPED), 0);
    sys::write(b"M");
    thread::join(&ID);
    0
}
