//! Hardware abstraction traits. Drivers implement them; the kernel consumes them.
//!
//! Deliberately small: a trait is added when a second implementation or a second consumer
//! exists, not before. Next additions (milestones K3+): block device, framebuffer, input.

#![no_std]
#![forbid(unsafe_code)]

pub mod console {
    use core::fmt;

    /// A byte-oriented debug console (UART). Implementations must not block indefinitely:
    /// a wedged UART drops output instead of hanging the kernel.
    pub trait Console {
        fn write_bytes(&self, bytes: &[u8]);
        fn read_byte(&self) -> Option<u8>;
    }

    /// `core::fmt::Write` adapter for any console.
    pub struct Writer<'a, C: Console + ?Sized>(pub &'a C);

    impl<C: Console + ?Sized> fmt::Write for Writer<'_, C> {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            self.0.write_bytes(s.as_bytes());
            Ok(())
        }
    }
}
