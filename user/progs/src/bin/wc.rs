//! `wc [FILE...]`: a line for each file with its lines, words and bytes, and its name; without any,
//! the numbers of what descriptor 0 gives until its end. Words are apart by spaces, tabs, line
//! ends and the like. Exits with 1 if something failed, which descriptor 2 tells.

#![no_std]
#![no_main]

use core::fmt::Write as _;

use ulib::{Output, eprintln, error_text, sys};

ulib::entry!(main);

fn main() -> i64 {
    let mut status = 0;
    let mut output = Output::new(1);
    let mut files = ulib::args().skip(1).peekable();
    if files.peek().is_none() {
        match count(0) {
            Ok([lines, words, bytes]) => {
                let _ = writeln!(output, "{lines} {words} {bytes}");
            }
            Err(errno) => status = failed("input", errno),
        }
    }
    for name in files {
        let shown = core::str::from_utf8(name).unwrap_or("?");
        let fd = sys::open_raw(name.as_ptr() as u64, name.len() as u64, 0);
        if fd < 0 {
            status = failed(shown, fd);
            continue;
        }
        match count(fd as u64) {
            Ok([lines, words, bytes]) => {
                let _ = writeln!(output, "{lines} {words} {bytes} {shown}");
            }
            Err(errno) => status = failed(shown, errno),
        }
        sys::close(fd as u64);
    }
    match output.error {
        Some(errno) => failed("output", errno),
        None => status,
    }
}

/// Lines, words and bytes of `fd` up to its end.
fn count(fd: u64) -> Result<[u64; 3], i64> {
    let mut buf = [0u8; 16 << 10];
    let [mut lines, mut words, mut bytes] = [0; 3];
    let mut in_word = false;
    loop {
        let n = sys::read(fd, &mut buf);
        match n {
            0 => return Ok([lines, words, bytes]),
            _ if n < 0 => return Err(n),
            _ => {}
        }
        for &b in &buf[..n as usize] {
            // As `isspace` in the C locale.
            let space = matches!(b, b' ' | b'\t'..=b'\r');
            words += u64::from(!in_word && !space);
            in_word = !space;
            lines += u64::from(b == b'\n');
        }
        bytes += n as u64;
    }
}

fn failed(name: &str, errno: i64) -> i64 {
    eprintln!("wc: {name}: {} ({errno})", error_text(errno));
    1
}
