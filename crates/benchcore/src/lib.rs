//! Benchmark workloads that run unchanged on this kernel (user space, `aarch64-unknown-none`)
//! and on Linux (`aarch64-unknown-linux-musl`), plus the one-line result format both print.
//!
//! The workloads are pure computation with a deterministic checksum: if the two systems print
//! different checksums for the same scenario, the numbers are not comparable (or one of the
//! compilers removed the work). Operating-system scenarios (system call, context switch,
//! sleep) live in each platform's own program because they call the platform's own interface.
//!
//! Timings from these scenarios are only meaningful as a ratio between two systems measured
//! the same way on the same machine (see docs/testing/benchmarks.md).

#![no_std]
#![forbid(unsafe_code)]

use core::fmt::{self, Write};
use core::hint::black_box;

/// Iteration counts, shared so both sides do the same amount of work.
pub mod iters {
    /// Null system calls (`getpid`).
    pub const SYSCALL: u64 = 200_000;
    /// Yields per task in the context-switch scenarios (two processes, two threads).
    pub const YIELD: u64 = 20_000;
    /// Integer hash rounds.
    pub const INT_HASH: u64 = 10_000_000;
    /// 32x32 matrix products.
    pub const MATMUL: u64 = 300;
    /// Sieves of `SIEVE_LIMIT`.
    pub const SIEVE: u64 = 200;
    /// Sleeps of `SLEEP_MS`.
    pub const SLEEP: u64 = 5;
    /// Raw clock reads (a system call on both sides, not the Linux vDSO).
    pub const CLOCK: u64 = 200_000;
    /// Start a trivial process and wait for it.
    pub const PROC: u64 = 100;
    /// Start a process that faults, and reap it.
    pub const PROC_FAULT: u64 = 100;
    /// Integer hash rounds the survivor of the isolation scenario computes.
    pub const ISOLATION_ROUNDS: u64 = 20_000_000;
    /// Faulting processes started (one after the other) while the survivor computes.
    pub const ISOLATION_FAULTERS: u64 = 20;
    /// 4 KiB reads and writes.
    pub const BLK_4K_OPS: u64 = 256;
    /// 1 MiB reads, back to back from the start of the disk.
    pub const BLK_1M_OPS: u64 = 16;
}

/// About 30 ms of computing (on the development Mac's cores), to run before the context-switch
/// scenarios. The sleep scenario leaves the CPU idle; a host that runs the guest on its own cores
/// then starts the next one slowly, which made the same kernel's switches look 37% slower.
pub fn warm_up() {
    black_box(int_hash(iters::INT_HASH));
}

/// The block-device scenarios (virtio-blk): the same requests on both systems, on a disk made
/// by `tools/make-test-disk.py` with `blk::DISK_SECTORS` sectors, where byte `j` of sector `i`
/// is `disk_byte(i, j)`. Reads touch the first 16 MiB; writes go to the 1 MiB after it.
pub mod blk {
    pub const SECTOR: usize = 512;
    /// Bytes per small request.
    pub const OP_BYTES: usize = 4096;
    /// Bytes per large request (one MiB).
    pub const MIB_BYTES: usize = 1 << 20;
    /// Sectors per MiB.
    pub const MIB_SECTORS: u64 = (MIB_BYTES / SECTOR) as u64;
    /// Sectors a read may touch (16 MiB).
    pub const READ_SECTORS: u64 = 32 * MIB_SECTORS;
    /// First sector the write scenario owns; it writes `BLK_4K_OPS` requests from here.
    pub const WRITE_START: u64 = READ_SECTORS;
    /// Size of the test disk: the read region plus 2 MiB for the writes.
    pub const DISK_SECTORS: u64 = READ_SECTORS + 4 * MIB_SECTORS;

    /// Byte `j` of sector `i` of the test disk (the formula of `tools/make-test-disk.py`).
    pub const fn disk_byte(sector: u64, j: usize) -> u8 {
        (sector.wrapping_mul(7).wrapping_add(j as u64) & 0xff) as u8
    }

    /// First sector of the `i`th small read: 4 KiB aligned, spread over the read region.
    pub const fn read_sector(i: u64) -> u64 {
        8 * ((i * 311) % (READ_SECTORS / 8))
    }

    /// First sector of the `i`th small write.
    pub const fn write_sector(i: u64) -> u64 {
        WRITE_START + 8 * i
    }

    /// The data of the `op`th small write.
    pub fn fill_write_pattern(buf: &mut [u8], op: u64) {
        for (j, b) in buf.iter_mut().enumerate() {
            *b = (op
                .wrapping_mul(13)
                .wrapping_add(j as u64 * 3)
                .wrapping_add(5)
                & 0xff) as u8;
        }
    }
}

/// Folds `bytes` into a running 64-bit checksum (FNV-1a), so two systems that read the same
/// data print the same value.
pub fn fold(mut check: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        check ^= u64::from(b);
        check = check.wrapping_mul(0x0000_0100_0000_01b3);
    }
    check
}

/// The starting value of [`fold`].
pub const FOLD_START: u64 = 0xcbf2_9ce4_8422_2325;

/// Length of each sleep in the sleep scenario.
pub const SLEEP_MS: u64 = 10;
/// TMR-001 (docs/testing/test-plan.md): the sleep lengths of the sweep, in ms. They straddle the
/// tick period on both sides, include zero, exact multiples and values just past a multiple.
pub const SLEEP_SWEEP_MS: [u64; 14] = [0, 1, 2, 5, 9, 10, 11, 15, 19, 20, 21, 50, 99, 100];
/// Most samples per case the sweep prints on one line (a line holds about 8 bytes per sample).
pub const SLEEP_SWEEP_MAX_SAMPLES: usize = 120;

/// xorshift64* generator with a fixed seed, so the "random" pauses of the sweep repeat exactly.
pub struct Rng(u64);

impl Rng {
    pub const fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A value in `0..n` (`n > 0`); the modulo bias is below 2^-40 for the small `n` used here.
    pub fn below(&mut self, n: u64) -> u64 {
        (self.next_u64() >> 11) % n.max(1)
    }
}

/// The scenarios that do the same work on several CPUs at once, with nothing shared between them:
/// what the CPUs still cost each other is the kernel's doing, or the host's.
pub mod scale {
    /// What the processes of a scenario do; the number the kernel gives them.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Work {
        /// No system call: what the host gives, to which the others are compared.
        Compute = 0,
        /// The null system call.
        Getpid = 1,
        /// Two processes yield to each other.
        Yield = 2,
        /// Two threads take turns through a futex: each turn wakes the other and sleeps.
        Futex = 3,
    }

    /// Every process works from the same start until this much later.
    pub const WINDOW_MS: u64 = 300;
    /// From the start of the first process to the start of the work: time to create them all.
    pub const LEAD_MS: u64 = 50;
    /// Operations between two readings of the clock, which is a system call too.
    pub const BATCH: u64 = 1000;
    /// Rounds of [`super::int_hash`] in one operation of [`Work::Compute`].
    pub const ROUNDS: u64 = 100;

    /// `work` and the counter value it starts at, in one program argument.
    pub const fn argument(work: Work, start: u64) -> u64 {
        start << 2 | work as u64
    }

    /// The parts of an [`argument`].
    pub const fn parts(argument: u64) -> (Work, u64) {
        let work = match argument & 3 {
            0 => Work::Compute,
            1 => Work::Getpid,
            2 => Work::Yield,
            _ => Work::Futex,
        };
        (work, argument >> 2)
    }
}

/// Upper bound of the sieve (primes below it: 3245 for 30000).
pub const SIEVE_LIMIT: usize = 30_000;
/// Matrix side.
pub const MATRIX: usize = 32;

/// xorshift64* rounds: a dependent chain of shifts, xors and one multiply (integer ALU speed).
pub fn int_hash(rounds: u64) -> u64 {
    let mut x: u64 = black_box(0x9e37_79b9_7f4a_7c15);
    for _ in 0..rounds {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        x = x.wrapping_mul(0x2545_f491_4f6c_dd1d);
    }
    black_box(x)
}

/// `reps` products of two 32x32 f64 matrices (floating-point multiply-add speed); returns a
/// checksum of the last product's trace, exact because every value is a small integer.
pub fn matmul(reps: u64) -> u64 {
    let mut a = [[0.0_f64; MATRIX]; MATRIX];
    let mut b = [[0.0_f64; MATRIX]; MATRIX];
    for i in 0..MATRIX {
        for j in 0..MATRIX {
            a[i][j] = ((i * 3 + j) % 7) as f64;
            b[i][j] = ((i + j * 5) % 11) as f64;
        }
    }
    let mut c = [[0.0_f64; MATRIX]; MATRIX];
    for _ in 0..reps {
        let (a, b) = (black_box(&a), black_box(&b));
        for i in 0..MATRIX {
            for j in 0..MATRIX {
                let mut s = 0.0_f64;
                for k in 0..MATRIX {
                    s += a[i][k] * b[k][j];
                }
                c[i][j] = s;
            }
        }
        black_box(&c);
    }
    let mut trace = 0.0_f64;
    for (i, row) in c.iter().enumerate() {
        trace += row[i];
    }
    trace as u64
}

/// Sieve of Eratosthenes below `SIEVE_LIMIT`, `reps` times (memory access in strides); returns
/// the number of primes found by the last pass.
pub fn sieve(reps: u64) -> u64 {
    let mut count = 0;
    for _ in 0..reps {
        let mut composite = [false; SIEVE_LIMIT + 1];
        let mut i = 2;
        while i * i <= SIEVE_LIMIT {
            if !composite[i] {
                let mut j = i * i;
                while j <= SIEVE_LIMIT {
                    composite[j] = true;
                    j += i;
                }
            }
            i += 1;
        }
        black_box(&composite);
        count = composite.iter().skip(2).filter(|c| !**c).count() as u64;
    }
    count
}

/// Converts counter ticks to nanoseconds; 0 if the frequency is unknown.
pub fn ticks_to_ns(ticks: u64, frequency: u64) -> u64 {
    if frequency == 0 {
        return 0;
    }
    (u128::from(ticks) * 1_000_000_000 / u128::from(frequency)) as u64
}

/// One result line: `BENCH <name> total_ns=<n> iters=<n> check=<hex>`. The comparison tool
/// (tools/bench-compare.py) parses exactly this.
pub fn emit<W: Write>(
    out: &mut W,
    name: &str,
    total_ns: u64,
    iterations: u64,
    check: u64,
) -> fmt::Result {
    writeln!(
        out,
        "BENCH {name} total_ns={total_ns} iters={iterations} check={check:x}"
    )
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::String;

    #[test]
    fn sieve_counts_primes_below_30000() {
        // pi(30000) = 3245, computed independently with a plain Python sieve.
        assert_eq!(sieve(1), 3245);
    }

    #[test]
    fn matmul_checksum_matches_integer_reference() {
        // The same product in exact integer arithmetic.
        let mut trace = 0_u64;
        for i in 0..MATRIX {
            for k in 0..MATRIX {
                trace += (((i * 3 + k) % 7) * ((k + i * 5) % 11)) as u64;
            }
        }
        assert_eq!(matmul(1), trace);
    }

    #[test]
    fn int_hash_is_deterministic_and_sensitive_to_rounds() {
        assert_eq!(int_hash(1000), int_hash(1000));
        assert_ne!(int_hash(1000), int_hash(1001));
        assert_ne!(int_hash(0), 0);
    }

    #[test]
    fn fold_is_order_sensitive_and_matches_fnv1a() {
        // FNV-1a 64 of "a" (published test vector).
        assert_eq!(fold(FOLD_START, b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(fold(FOLD_START, b"ab"), fold(FOLD_START, b"ba"));
        assert_eq!(fold(fold(FOLD_START, b"a"), b"b"), fold(FOLD_START, b"ab"));
    }

    #[test]
    fn disk_formula_matches_the_disk_tool() {
        // tools/make-test-disk.py: byte j of sector i is (i * 7 + j) & 255.
        assert_eq!(blk::disk_byte(0, 0), 0);
        assert_eq!(blk::disk_byte(1, 0), 7);
        assert_eq!(blk::disk_byte(1, 300), ((7 + 300) & 255) as u8);
        assert_eq!(blk::disk_byte(100, 5), ((700 + 5) & 255) as u8);
    }

    #[test]
    fn block_requests_stay_inside_their_regions() {
        for i in 0..iters::BLK_4K_OPS {
            let r = blk::read_sector(i);
            assert_eq!(r % 8, 0);
            assert!(r + 8 <= blk::READ_SECTORS);
            let w = blk::write_sector(i);
            assert!(w >= blk::WRITE_START && w + 8 <= blk::DISK_SECTORS);
        }
        assert!(iters::BLK_1M_OPS * blk::MIB_SECTORS <= blk::READ_SECTORS);
        // The write requests do not overlap each other.
        assert_eq!(
            blk::write_sector(iters::BLK_4K_OPS - 1) + 8,
            blk::WRITE_START + iters::BLK_4K_OPS * 8
        );
    }

    #[test]
    fn write_pattern_differs_per_op_and_from_the_disk() {
        let (mut a, mut b) = ([0u8; 64], [0u8; 64]);
        blk::fill_write_pattern(&mut a, 0);
        blk::fill_write_pattern(&mut b, 1);
        assert_ne!(a, b);
        assert!(
            a.iter()
                .enumerate()
                .any(|(j, &x)| x != blk::disk_byte(0, j))
        );
    }

    #[test]
    fn ticks_convert_without_overflow() {
        assert_eq!(ticks_to_ns(62_500_000, 62_500_000), 1_000_000_000);
        assert_eq!(ticks_to_ns(u64::MAX, 1_000_000_000), u64::MAX);
        assert_eq!(ticks_to_ns(5, 0), 0);
    }

    #[test]
    fn rng_repeats_and_stays_in_range() {
        let (mut a, mut b) = (Rng::new(7), Rng::new(7));
        for _ in 0..1000 {
            let v = a.below(10_000);
            assert_eq!(v, b.below(10_000));
            assert!(v < 10_000);
        }
        // Covers the whole range, not a corner of it.
        let mut r = Rng::new(1);
        let mut seen = [false; 10];
        for _ in 0..1000 {
            seen[r.below(10) as usize] = true;
        }
        assert!(seen.iter().all(|s| *s));
    }

    #[test]
    fn sweep_is_sorted_and_includes_zero() {
        assert_eq!(SLEEP_SWEEP_MS[0], 0);
        assert!(SLEEP_SWEEP_MS.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn scale_argument_keeps_both_parts() {
        use scale::Work;
        for work in [Work::Compute, Work::Getpid, Work::Yield, Work::Futex] {
            for start in [0, 1, u64::MAX >> 2] {
                assert_eq!(scale::parts(scale::argument(work, start)), (work, start));
            }
        }
    }

    #[test]
    fn emit_writes_the_parsed_format() {
        let mut s = String::new();
        emit(&mut s, "syscall_null", 1500, 3, 0xab).unwrap();
        assert_eq!(s, "BENCH syscall_null total_ns=1500 iters=3 check=ab\n");
    }
}
