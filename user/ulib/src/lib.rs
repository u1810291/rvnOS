//! User-space runtime. The only `unsafe` here is the `svc` instruction itself.
//!
//! Syscall ABI (kernel/src/syscall.rs): `svc #0`, number in x8, arguments in x0..x2, result
//! in x0 (negative = error, Linux-style errno values). All other registers are preserved.

#![no_std]

use core::fmt;

pub mod sys {
    pub const EXIT: u64 = 0;
    pub const WRITE: u64 = 1;
    pub const YIELD: u64 = 2;
    pub const SLEEP_MS: u64 = 3;
    pub const GETPID: u64 = 4;

    pub const EFAULT: i64 = -14;
    pub const EINVAL: i64 = -22;
    pub const ENOSYS: i64 = -38;

    #[inline(always)]
    pub fn syscall(nr: u64, a0: u64, a1: u64, a2: u64) -> i64 {
        let ret: u64;
        // SAFETY: the kernel validates every argument; only x0 is written back.
        unsafe {
            core::arch::asm!("svc #0", inlateout("x0") a0 => ret, in("x1") a1, in("x2") a2, in("x8") nr,
                options(nostack))
        };
        ret as i64
    }

    pub fn exit(code: i64) -> ! {
        syscall(EXIT, code as u64, 0, 0);
        loop {
            core::hint::spin_loop();
        }
    }

    /// Writes to the console; returns bytes written or a negative error.
    pub fn write(bytes: &[u8]) -> i64 {
        write_raw(bytes.as_ptr() as u64, bytes.len() as u64)
    }

    /// `write` with an arbitrary address (to test the kernel's pointer checks).
    pub fn write_raw(addr: u64, len: u64) -> i64 {
        syscall(WRITE, 1, addr, len)
    }

    pub fn yield_now() {
        syscall(YIELD, 0, 0, 0);
    }

    pub fn sleep_ms(ms: u64) {
        syscall(SLEEP_MS, ms, 0, 0);
    }

    pub fn getpid() -> u64 {
        syscall(GETPID, 0, 0, 0) as u64
    }
}

pub struct Console;

impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if sys::write(s.as_bytes()) < 0 { Err(fmt::Error) } else { Ok(()) }
    }
}

#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        use core::fmt::Write as _;
        let _ = writeln!($crate::Console, $($arg)*);
    }};
}

/// Defines `_start(arg0, arg1)`, which calls `main(arg0, arg1) -> i64` and exits with its
/// result.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn _start(arg0: u64, arg1: u64) -> ! {
            let code: i64 = $main(arg0, arg1);
            $crate::sys::exit(code)
        }
    };
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("user panic: {info}");
    sys::exit(101)
}
