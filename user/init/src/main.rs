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
        _ => 2,
    }
}
