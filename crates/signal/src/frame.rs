//! What the kernel writes below the stack pointer before a handler runs, and reads back when it
//! returns. The program can change every byte of it meanwhile.

/// The condition flags N, Z, C and V in a saved processor state (Arm ARM, SPSR_EL1, bits 31:28).
pub const CONDITION_FLAGS: u64 = 0xf << 28;

/// The processor state to return with: the condition flags of `flags`, a word a program may have
/// written, and all else of `spsr`, which the CPU recorded. So no program gets out of EL0 or masks
/// an interrupt, whatever it writes.
pub const fn return_state(flags: u64, spsr: u64) -> u64 {
    flags & CONDITION_FLAGS | spsr & !CONDITION_FLAGS
}

/// The state of an interrupted thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub x: [u64; 31],
    pub sp: u64,
    pub pc: u64,
    pub flags: u64,
    /// The signals it blocked.
    pub mask: u64,
    pub fpsr: u64,
    pub fpcr: u64,
    pub q: [u128; 32],
}

/// Words before the vector registers, one of them unused, so that those are 16-byte aligned.
const WORDS: usize = 38;
const Q: usize = 8 * WORDS;

impl Frame {
    /// Bytes on the stack, which stays 16-byte aligned (AAPCS64).
    pub const SIZE: usize = Q + 32 * 16;

    /// Where the frame goes below the stack pointer `sp`, which may be anything. `None` if there is
    /// no such address.
    pub const fn address(sp: u64) -> Option<u64> {
        match sp.checked_sub(Self::SIZE as u64) {
            Some(at) => Some(at & !15),
            None => None,
        }
    }

    /// Little-endian: x0 to x30, SP, PC, flags, mask, FPSR, FPCR, a zero word, q0 to q31.
    pub fn encode(&self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        let (words, vectors) = bytes.split_at_mut(Q);
        let rest = [
            self.sp, self.pc, self.flags, self.mask, self.fpsr, self.fpcr,
        ];
        let words = words.as_chunks_mut().0;
        for (to, value) in words.iter_mut().zip(self.x.into_iter().chain(rest)) {
            *to = value.to_le_bytes();
        }
        for (to, value) in vectors.as_chunks_mut().0.iter_mut().zip(self.q) {
            *to = value.to_le_bytes();
        }
        bytes
    }

    pub fn decode(bytes: &[u8; Self::SIZE]) -> Self {
        let (words, vectors) = bytes.split_at(Q);
        let (words, vectors) = (words.as_chunks().0, vectors.as_chunks().0);
        let word = |i: usize| u64::from_le_bytes(words[i]);
        Self {
            x: core::array::from_fn(word),
            sp: word(31),
            pc: word(32),
            flags: word(33),
            mask: word(34),
            fpsr: word(35),
            fpcr: word(36),
            q: core::array::from_fn(|i| u128::from_le_bytes(vectors[i])),
        }
    }
}

const _: () = assert!(Frame::SIZE.is_multiple_of(16) && Q.is_multiple_of(16));

#[cfg(test)]
mod tests {
    use super::*;

    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    #[test]
    fn a_frame_comes_back_as_it_was() {
        let mut r = Random(0x9e37_79b9_7f4a_7c15);
        for _ in 0..1000 {
            let frame = Frame {
                x: core::array::from_fn(|_| r.next()),
                sp: r.next(),
                pc: r.next(),
                flags: r.next(),
                mask: r.next(),
                fpsr: r.next(),
                fpcr: r.next(),
                q: core::array::from_fn(|_| u128::from(r.next()) << 64 | u128::from(r.next())),
            };
            assert_eq!(Frame::decode(&frame.encode()), frame);
        }
    }

    #[test]
    fn every_field_has_its_place() {
        let frame = Frame {
            x: core::array::from_fn(|i| 0x100 + i as u64),
            sp: 1,
            pc: 2,
            flags: 3,
            mask: 4,
            fpsr: 5,
            fpcr: 6,
            q: core::array::from_fn(|i| (0x200 + i as u128) << 64 | 7),
        };
        let bytes = frame.encode();
        let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        assert_eq!(Frame::SIZE, 816);
        for i in 0..31 {
            assert_eq!(word(8 * i), 0x100 + i as u64);
        }
        for i in 0..6 {
            assert_eq!(word(248 + 8 * i), 1 + i as u64);
        }
        assert_eq!(word(296), 0);
        for i in 0..32 {
            assert_eq!(word(304 + 16 * i), 7);
            assert_eq!(word(312 + 16 * i), 0x200 + i as u64);
        }
        // The unused word is not looked at.
        let mut other = bytes;
        other[296..304].fill(0xff);
        assert_eq!(Frame::decode(&other), frame);
    }

    #[test]
    fn it_lies_aligned_below_the_stack_pointer() {
        let size = Frame::SIZE as u64;
        for sp in (0x10_0000..0x10_0040).chain([size, u64::MAX, 1 << 63]) {
            let at = Frame::address(sp).unwrap();
            assert_eq!(at % 16, 0);
            assert!(sp - at >= size && sp - at < size + 16, "{sp:#x} {at:#x}");
        }
        for sp in 0..size {
            assert_eq!(Frame::address(sp), None);
        }
        assert_eq!(Frame::address(size + 15), Some(0));
    }

    #[test]
    fn a_program_changes_the_condition_flags_only() {
        let mut r = Random(0x0123_4567_89ab_cdef);
        for _ in 0..100_000 {
            let (flags, spsr) = (r.next(), r.next());
            let state = return_state(flags, spsr);
            assert_eq!((state ^ spsr) & 0xffff_ffff_0fff_ffff, 0);
            assert_eq!((state ^ flags) & 0xf000_0000, 0);
        }
        // EL1h with all interrupts masked, asked for by a program at EL0.
        assert_eq!(return_state(0x3c5, 0), 0);
        assert_eq!(return_state(u64::MAX, 0), 0xf000_0000);
    }
}
