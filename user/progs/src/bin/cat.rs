//! `cat [FILE...]`: writes the files, one after the other, to descriptor 1; without any, what
//! descriptor 0 gives until its end. Exits with 1 if something failed, which descriptor 2 tells.

#![no_std]
#![no_main]

use ulib::{eprintln, error_text, sys};

ulib::entry!(main);

fn main() -> i64 {
    let mut status = 0;
    let mut files = ulib::args().skip(1).peekable();
    if files.peek().is_none() {
        return copy(0, b"input").unwrap_or(1);
    }
    for name in files {
        let fd = sys::open_raw(name.as_ptr() as u64, name.len() as u64, 0);
        if fd < 0 {
            status = failed(name, fd);
            continue;
        }
        match copy(fd as u64, name) {
            Ok(0) => {}
            Ok(read) => status = read,
            Err(()) => return 1, // there is nowhere to write the others either
        }
        sys::close(fd as u64);
    }
    status
}

/// Writes all of `fd`; the exit status, or an error if it cannot be written.
fn copy(fd: u64, name: &[u8]) -> Result<i64, ()> {
    let mut buf = [0u8; 16 << 10];
    loop {
        let n = sys::read(fd, &mut buf);
        match n {
            0 => return Ok(0),
            _ if n < 0 => return Ok(failed(name, n)),
            _ => {}
        }
        if let Err(errno) = ulib::write_all(1, &buf[..n as usize]) {
            failed(b"output", errno);
            return Err(());
        }
    }
}

fn failed(name: &[u8], errno: i64) -> i64 {
    let name = core::str::from_utf8(name).unwrap_or("?");
    eprintln!("cat: {name}: {} ({errno})", error_text(errno));
    1
}
