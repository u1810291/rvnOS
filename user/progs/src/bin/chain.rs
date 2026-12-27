//! `chain COUNT PID [tick]`: replaces itself with `exec` COUNT times, then exits with 0. PID is
//! the pid every round must have (0: the first round's own). With `tick` it prints a dot every
//! 50 rounds, so the kernel's tests can see it go on. Exit codes: 1 bad arguments, 2 the pid
//! changed, 3 `exec` returned.

#![no_std]
#![no_main]

use ulib::{println, sys};

ulib::entry!(main);

/// Appends `word` and its NUL to `block`.
fn push(block: &mut [u8], len: &mut usize, word: &[u8]) {
    block[*len..*len + word.len()].copy_from_slice(word);
    *len += word.len() + 1;
}

/// The decimal digits of `n` in `buf`.
fn digits(mut n: u64, buf: &mut [u8; 20]) -> &[u8] {
    let mut at = buf.len();
    loop {
        at -= 1;
        buf[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            return &buf[at..];
        }
    }
}

fn main() -> i64 {
    let mut args = ulib::args().skip(1);
    let (Some(count), Some(pid)) = (
        args.next().and_then(ulib::decimal),
        args.next().and_then(ulib::decimal),
    ) else {
        return 1;
    };
    let tick = args.next().is_some();
    let me = sys::getpid();
    if pid != 0 && pid != me {
        return 2;
    }
    if count == 0 {
        return 0;
    }
    if tick && count.is_multiple_of(50) {
        sys::write(b".");
    }
    let mut block = [0u8; 64];
    let mut len = 0;
    push(&mut block, &mut len, b"chain");
    push(&mut block, &mut len, digits(count - 1, &mut [0; 20]));
    push(&mut block, &mut len, digits(me, &mut [0; 20]));
    if tick {
        push(&mut block, &mut len, b"tick");
    }
    let error = sys::exec("/bin/chain", &block[..len]);
    println!("chain: exec returned {error}");
    3
}
