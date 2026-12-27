//! Prints its arguments. `args exit N [MS]` then sleeps MS milliseconds and exits with N; `args full ...` checks that the
//! arguments are the kernel test's 64 (kernel/src/fstest.rs; keep in sync) and exits with 0,
//! or with 1 + the index of the first that is wrong (65 if their number is).

#![no_std]
#![no_main]

use ulib::println;

ulib::entry!(main);

fn main() -> i64 {
    for (i, arg) in ulib::args().enumerate() {
        println!(
            "args: {i} = \"{}\"",
            core::str::from_utf8(arg).unwrap_or("?")
        );
    }
    let mut args = ulib::args().skip(1);
    match args.next() {
        Some(b"exit") => {
            let code = args.next().and_then(ulib::decimal).map_or(99, |n| n as i64);
            if let Some(ms) = args.next().and_then(ulib::decimal) {
                ulib::sys::sleep_ms(ms);
            }
            code
        }
        Some(b"full") => full(),
        _ => 0,
    }
}

fn full() -> i64 {
    let mut count = 0;
    for (i, arg) in ulib::args().enumerate() {
        let right = match i {
            0 => arg == b"/bin/args",
            1 => arg == b"full",
            2 => arg.is_empty(),
            3 => arg == b" two  spaces and one at each end ",
            _ => arg.strip_prefix(b"arg-").and_then(ulib::decimal) == Some(i as u64),
        };
        if !right {
            return i as i64 + 1;
        }
        count += 1;
    }
    if count == 64 { 0 } else { 65 }
}
