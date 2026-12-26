//! Benchmark workloads that run unchanged on this kernel (user space, `aarch64-unknown-none`)
//! and on Linux (`aarch64-unknown-linux-musl`), plus the one-line result format both print.
//!
//! The workloads are pure computation with a deterministic checksum: if the two systems print
//! different checksums for the same scenario, the numbers are not comparable (or one of the
//! compilers removed the work). Operating-system scenarios (system call, context switch,
//! sleep) live in each platform's own program because they call the platform's own interface.
//!
//! Timings from these scenarios are only meaningful as a ratio between two systems measured
//! the same way on the same machine (see docs/kernel/BENCHMARKS.md).

#![no_std]
#![forbid(unsafe_code)]

use core::fmt::{self, Write};
use core::hint::black_box;

/// Iteration counts, shared so both sides do the same amount of work.
pub mod iters {
    /// Null system calls (`getpid`).
    pub const SYSCALL: u64 = 200_000;
    /// Yields per process in the two-process context-switch scenario.
    pub const YIELD: u64 = 20_000;
    /// Integer hash rounds.
    pub const INT_HASH: u64 = 10_000_000;
    /// 32x32 matrix products.
    pub const MATMUL: u64 = 300;
    /// Sieves of `SIEVE_LIMIT`.
    pub const SIEVE: u64 = 200;
    /// Sleeps of `SLEEP_MS`.
    pub const SLEEP: u64 = 5;
}

/// Length of each sleep in the sleep scenario.
pub const SLEEP_MS: u64 = 10;
/// TMR-001 (docs/kernel/TEST-PLAN.md): the sleep lengths of the sweep, in ms. They straddle the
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
    fn emit_writes_the_parsed_format() {
        let mut s = String::new();
        emit(&mut s, "syscall_null", 1500, 3, 0xab).unwrap();
        assert_eq!(s, "BENCH syscall_null total_ns=1500 iters=3 check=ab\n");
    }
}
