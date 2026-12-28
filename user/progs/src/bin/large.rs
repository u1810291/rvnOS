//! A program larger than the kernel's heap, for the kernel's tests (kernel/src/fstest/fork.rs):
//! 6 MiB of data whose every word depends on where it is, and more relocations than the loader
//! reads at once. Exits with 0 if all arrived, with 1 for a wrong word and 2 for a wrong
//! relocation.

#![no_std]
#![no_main]
// Making the data takes the compiler a few million steps.
#![allow(long_running_const_eval)]

use core::hint::black_box;

use ulib::println;

ulib::entry!(main);

/// Not a whole number of the loader's buffers.
const WORDS: usize = (6 << 20) / 8 + 5;
/// 24 bytes each in the file: 120,000 bytes of relocations.
const REFS: usize = 5000;

const fn word(i: usize) -> u64 {
    (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// The word the `i`-th reference points at.
const fn target(i: usize) -> usize {
    i * 157 % WORDS
}

static DATA: [u64; WORDS] = {
    let mut data = [0; WORDS];
    let mut i = 0;
    while i < WORDS {
        data[i] = word(i);
        i += 1;
    }
    data
};

static TABLE: [&u64; REFS] = {
    let mut table = [&DATA[0]; REFS];
    let mut i = 0;
    while i < REFS {
        table[i] = &DATA[target(i)];
        i += 1;
    }
    table
};

fn main() -> i64 {
    // Read as the loader left them, not as the compiler knows them.
    for (i, &value) in black_box(&DATA).iter().enumerate() {
        if value != word(i) {
            println!("large: word {i} is {value:#x}");
            return 1;
        }
    }
    for (i, &at) in black_box(&TABLE).iter().enumerate() {
        if !core::ptr::eq(at, &DATA[target(i)]) || *at != word(target(i)) {
            println!("large: reference {i} is wrong");
            return 2;
        }
    }
    0
}
