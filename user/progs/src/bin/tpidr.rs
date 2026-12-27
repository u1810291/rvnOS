//! `tpidr VALUE`: a new process must read TPIDR_EL0 = 0 (and TPIDRRO_EL0 = 0), and after
//! writing VALUE read it back however often others run on its CPU. Exit code 0 = it did.

#![no_std]
#![no_main]

use ulib::{println, sys};

ulib::entry!(main);

fn tpidr() -> u64 {
    let value;
    // SAFETY (user code): reads this thread's own register.
    unsafe { core::arch::asm!("mrs {}, tpidr_el0", out(reg) value, options(nomem, nostack)) };
    value
}

fn main() -> i64 {
    let Some(value) = ulib::args().nth(1).and_then(ulib::decimal) else {
        return 2;
    };
    let read_only: u64;
    // SAFETY (user code): reads a register EL0 may only read.
    unsafe { core::arch::asm!("mrs {}, tpidrro_el0", out(reg) read_only, options(nomem, nostack)) };
    if tpidr() != 0 || read_only != 0 {
        println!("tpidr: not zero in a new process");
        return 1;
    }
    // SAFETY (user code): the register is this program's to use; nothing here has
    // thread-local storage.
    unsafe { core::arch::asm!("msr tpidr_el0, {}", in(reg) value, options(nomem, nostack)) };
    println!("tpidr: set to {value}");
    // Sleeping, so that another process gets loaded and runs while this one still does.
    for round in 0..1100 {
        if round < 100 {
            sys::sleep_ms(2);
        } else {
            sys::yield_now();
        }
        if tpidr() != value {
            println!("tpidr: {value} became {} in round {round}", tpidr());
            return 1;
        }
    }
    0
}
