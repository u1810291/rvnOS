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
    pub const READ_INPUT: u64 = 5;
    pub const DISPLAY_INFO: u64 = 6;
    pub const FILL_RECT: u64 = 7;
    pub const PAN_PROBE: u64 = 0x100;

    pub const EIO: i64 = -5;
    pub const EFAULT: i64 = -14;
    pub const ENODEV: i64 = -19;
    pub const EINVAL: i64 = -22;
    pub const ENOSYS: i64 = -38;

    /// evdev event types (Linux `include/uapi/linux/input-event-codes.h`).
    pub const EV_SYN: u16 = 0;
    pub const EV_KEY: u16 = 1;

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

    /// Self-test only: asks the kernel to read `addr` with an ordinary privileged load.
    /// 1 = the load faulted (PAN), 0 = it succeeded.
    pub fn pan_probe(addr: u64) -> i64 {
        syscall(PAN_PROBE, addr, 0, 0)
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

    /// One input event, as `read_input` delivers it.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct InputEvent {
        pub kind: u16,
        pub code: u16,
        pub value: u32,
        /// Microseconds after kernel entry at which the kernel received it.
        pub time_us: u64,
    }

    /// Fills `events` (at most 32 are used); blocks while none are queued. Returns the count
    /// (possibly 0 after a wake-up) or a negative error (`ENODEV`: no input device).
    pub fn read_input(events: &mut [InputEvent]) -> i64 {
        let mut raw = [0u8; 16 * 32];
        let max = events.len().min(32);
        let n = syscall(READ_INPUT, raw.as_mut_ptr() as u64, max as u64, 0);
        if n > 0 {
            for (e, b) in events.iter_mut().zip(raw.chunks_exact(16)).take(n as usize) {
                *e = InputEvent {
                    kind: u16::from_le_bytes([b[0], b[1]]),
                    code: u16::from_le_bytes([b[2], b[3]]),
                    value: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                    time_us: u64::from_le_bytes(b[8..16].try_into().unwrap_or_default()),
                };
            }
        }
        n
    }

    /// Whether an input device exists (does not block).
    pub fn has_input() -> bool {
        syscall(READ_INPUT, 0, 0, 0) >= 0
    }

    /// `(width, height)` of the display, if there is one.
    pub fn display_info() -> Option<(u32, u32)> {
        let r = syscall(DISPLAY_INFO, 0, 0, 0);
        (r >= 0).then_some(((r as u64 >> 32) as u32, r as u32))
    }

    /// Fills a rectangle with `color` (`0x00RRGGBB`) and shows it.
    pub fn fill_rect(x: u32, y: u32, width: u32, height: u32, color: u32) -> i64 {
        syscall(
            FILL_RECT,
            u64::from(x) | u64::from(y) << 32,
            u64::from(width) | u64::from(height) << 32,
            u64::from(color),
        )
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
