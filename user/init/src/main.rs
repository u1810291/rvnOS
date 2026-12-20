//! First user program. `mode` (x0 at entry) selects what it does; `aux` (x1) is a parameter.
//! Exit code 0 = behaved as expected. Faulting modes never exit: the kernel kills them.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU64, Ordering};

use ulib::{println, sys};

ulib::entry!(main);

pub const HELLO: u64 = 0;
pub const FAULT_UNMAPPED: u64 = 1;
pub const FAULT_KERNEL_WRITE: u64 = 2;
pub const SYSCALL_KERNEL_POINTER: u64 = 3;
pub const ISOLATION: u64 = 4;
pub const SPIN: u64 = 5;
pub const PRIVILEGED_INSTRUCTION: u64 = 6;
pub const SLEEP: u64 = 7;
/// Boot mode: greet, then, if there is a display and an input device, show each key press
/// on screen until killed.
pub const SESSION: u64 = 8;

/// Session colours (`0x00RRGGBB`), checked by scripts/test-qemu.sh in a screenshot.
const STATUS_BAR: u32 = 0x0030_50a0;
const KEY_COLOURS: [u32; 8] = [
    0x00e0_4040, 0x0040_c040, 0x0040_80e0, 0x00e0_c040, 0x00c0_40c0, 0x0040_c0c0, 0x00f0_f0f0,
    0x0080_8080,
];

/// Each process has its own copy at the same virtual address.
static MARK: AtomicU64 = AtomicU64::new(0);

fn main(mode: u64, aux: u64) -> i64 {
    let pid = sys::getpid();
    match mode {
        HELLO => {
            println!("[pid {pid}] hello from user space (EL0)");
            0
        }
        FAULT_UNMAPPED => {
            // Load from an address that is not mapped for EL0: translation fault.
            // SAFETY (user code): deliberately faulting; the kernel kills this process.
            unsafe { core::arch::asm!("ldr {t}, [{a}]", a = in(reg) aux, t = out(reg) _) };
            1
        }
        FAULT_KERNEL_WRITE => {
            // Store to a kernel address (mapped EL1-only): permission fault.
            // SAFETY (user code): deliberately faulting.
            unsafe { core::arch::asm!("str xzr, [{a}]", a = in(reg) aux) };
            1
        }
        SYSCALL_KERNEL_POINTER => {
            // Ask the kernel to print kernel memory: must be refused with EFAULT.
            let r = sys::write_raw(aux, 16);
            println!("[pid {pid}] write(kernel pointer) = {r}");
            if r == sys::EFAULT { 0 } else { 1 }
        }
        ISOLATION => {
            MARK.store(pid, Ordering::Relaxed);
            for _ in 0..200 {
                sys::yield_now();
                if MARK.load(Ordering::Relaxed) != pid {
                    return 1;
                }
            }
            0
        }
        SPIN => loop {
            core::hint::spin_loop();
        },
        PRIVILEGED_INSTRUCTION => {
            // EL0 may not mask interrupts (SCTLR_EL1.UMA = 0): traps to EL1.
            // SAFETY (user code): deliberately faulting.
            unsafe { core::arch::asm!("msr daifset, #2") };
            1
        }
        SLEEP => {
            for _ in 0..5 {
                sys::sleep_ms(20);
            }
            0
        }
        SESSION => {
            println!("[pid {pid}] hello from user space (EL0)");
            session(pid)
        }
        _ => 2,
    }
}

/// Draws a status bar, then answers every key press with a coloured square in the middle of
/// the screen (colour from the key code). Returns only if a device is missing.
fn session(pid: u64) -> i64 {
    let (Some((w, h)), true) = (sys::display_info(), sys::has_input()) else {
        return 0;
    };
    if sys::fill_rect(0, 0, w, h / 20, STATUS_BAR) < 0 {
        return 1;
    }
    println!("[pid {pid}] display {w}x{h}; waiting for input");
    let side = h / 4;
    let mut events = [sys::InputEvent::default(); 16];
    loop {
        let n = sys::read_input(&mut events);
        if n < 0 {
            return 1;
        }
        for e in events.iter().take(n as usize) {
            if e.kind != sys::EV_KEY {
                continue;
            }
            match e.value {
                1 => {
                    let colour = KEY_COLOURS[usize::from(e.code) % KEY_COLOURS.len()];
                    sys::fill_rect(w / 2 - side / 2, h / 2 - side / 2, side, side, colour);
                    println!("[pid {pid}] key {} pressed", e.code);
                }
                0 => println!("[pid {pid}] key {} released", e.code),
                _ => {}
            }
        }
    }
}
