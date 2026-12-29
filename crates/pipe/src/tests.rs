extern crate std;

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use super::*;

const NOBODY: Vec<u32> = Vec::new();

/// A pipe with its ring, as the kernel has it.
struct Ring {
    pipe: Pipe<u32>,
    bytes: Vec<u8>,
}

impl Ring {
    fn new(capacity: usize) -> Self {
        Self {
            pipe: Pipe::new(capacity),
            bytes: vec![0; capacity],
        }
    }

    /// The caller has asked whether there is room.
    fn put(&mut self, data: &[u8]) -> Vec<u32> {
        let spans = self.pipe.free(data.len());
        assert_eq!(spans.iter().map(|s| s.len()).sum::<usize>(), data.len());
        let (first, second) = data.split_at(spans[0].len());
        self.bytes[spans[0].clone()].copy_from_slice(first);
        self.bytes[spans[1].clone()].copy_from_slice(second);
        self.pipe.commit(data.len())
    }

    fn peek(&self, n: usize) -> Vec<u8> {
        let [first, second] = self.pipe.filled(n);
        [&self.bytes[first], &self.bytes[second]].concat()
    }
}

#[test]
fn empty_full_and_closed() {
    let mut r = Ring::new(8);
    assert_eq!(r.pipe.readable(), Readable::Nothing);
    assert_eq!(r.pipe.writable(8), Writable::Room);
    assert_eq!(r.pipe.writable(9), Writable::Full);
    assert_eq!(r.put(b"abcdefgh"), NOBODY);
    assert_eq!(r.pipe.readable(), Readable::Bytes(8));
    assert_eq!(r.pipe.writable(1), Writable::Full);
    assert_eq!(r.pipe.writable(0), Writable::Room);
    // What is there outlives the end to write.
    assert_eq!(r.pipe.close_writer(), NOBODY);
    assert_eq!(r.pipe.readable(), Readable::Bytes(8));
    assert_eq!(r.peek(100), b"abcdefgh");
    assert_eq!(r.pipe.consume(8), NOBODY);
    assert_eq!(r.pipe.readable(), Readable::End);
}

#[test]
fn spans_wrap_around() {
    let mut r = Ring::new(8);
    let _ = r.put(b"abcdef");
    let _ = r.pipe.consume(5);
    assert_eq!(r.pipe.free(7), [6..8, 0..5]);
    let _ = r.put(b"ghijk");
    assert_eq!(r.pipe.filled(6), [5..8, 0..3]);
    assert_eq!(r.peek(6), b"fghijk");
    assert_eq!(r.peek(2), b"fg");
    // Looking takes nothing out.
    assert_eq!(r.pipe.readable(), Readable::Bytes(6));
}

#[test]
fn a_piece_enters_whole_or_not_at_all() {
    let mut r = Ring::new(8);
    let _ = r.put(b"abcde");
    assert_eq!(r.pipe.writable(4), Writable::Full);
    assert_eq!(r.pipe.sleep_writer(1, 4), Sleep::Queued);
    // Another's smaller piece still fits.
    assert_eq!(r.pipe.writable(3), Writable::Room);
    assert_eq!(r.pipe.sleep_writer(2, 3), Sleep::Ready);
    assert_eq!(r.pipe.consume(1), [1]);
    assert_eq!(r.pipe.writable(4), Writable::Room);
}

#[test]
fn every_sleeper_is_woken_once() {
    let mut r = Ring::new(4);
    for me in [1, 2, 1, 3, 2] {
        assert_eq!(r.pipe.sleep_reader(me), Sleep::Queued);
    }
    r.pipe.forget(2);
    r.pipe.forget(9);
    assert_eq!(r.put(b"a"), [1, 3]);
    assert_eq!(r.pipe.sleep_reader(1), Sleep::Ready);
    assert_eq!(r.put(b"b"), NOBODY);
}

#[test]
fn closing_wakes_the_other_side_once() {
    let mut pipe = Pipe::new(4);
    assert_eq!(pipe.sleep_reader(1), Sleep::Queued);
    assert_eq!(pipe.close_writer(), [1]);
    assert_eq!(pipe.close_writer(), NOBODY);
    assert_eq!(pipe.sleep_reader(1), Sleep::Ready);

    let mut pipe = Pipe::new(4);
    let _ = pipe.commit(4);
    assert_eq!(pipe.sleep_writer(1, 1), Sleep::Queued);
    assert_eq!(pipe.sleep_writer(2, 4), Sleep::Queued);
    assert_eq!(pipe.close_reader(), [1, 2]);
    assert_eq!(pipe.close_reader(), NOBODY);
    // Closed counts for more than full, and than room.
    assert_eq!(pipe.writable(1), Writable::Broken);
    assert_eq!(pipe.writable(0), Writable::Broken);
    assert_eq!(pipe.sleep_writer(1, 1), Sleep::Ready);
}

#[test]
fn nothing_moved_wakes_nobody() {
    let mut pipe = Pipe::new(4);
    assert_eq!(pipe.sleep_reader(1), Sleep::Queued);
    assert_eq!(pipe.commit(0), NOBODY);
    assert_eq!(pipe.consume(3), NOBODY);
    assert_eq!(pipe.readable(), Readable::Nothing);
    assert_eq!(pipe.commit(1), [1]);
}

/// xorshift64 (Marsaglia, "Xorshift RNGs", 2003).
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Random operations against a queue. `asleep` is who the model says sleeps, and for what: a
/// reader (`None`) or a writer with its piece. Nobody may be asleep with something to do.
fn model(seed: u64, capacity: usize) {
    let mut random = Random(seed);
    let mut r = Ring::new(capacity);
    let mut queue: VecDeque<u8> = VecDeque::new();
    let mut asleep: Vec<(u32, Option<usize>)> = Vec::new();
    let (mut reading, mut writing) = (true, true);
    let mut next = 0u8;

    for step in 0..4000 {
        let woken = match random.below(16) {
            0..=4 => {
                let piece = random.below(capacity + 1);
                match r.pipe.writable(piece) {
                    Writable::Room => {
                        assert!(reading && queue.len() + piece <= capacity);
                        let data: Vec<u8> = (0..piece)
                            .map(|_| {
                                next = next.wrapping_add(1);
                                next
                            })
                            .collect();
                        queue.extend(&data);
                        Some((r.put(&data), true, piece > 0))
                    }
                    Writable::Broken => {
                        assert!(!reading);
                        None
                    }
                    Writable::Full => {
                        assert!(reading && queue.len() + piece > capacity);
                        None
                    }
                }
            }
            5..=9 => {
                let n = random.below(capacity + 2);
                let want: Vec<u8> = queue.iter().copied().take(n).collect();
                assert_eq!(r.peek(n), want);
                queue.drain(..want.len());
                Some((r.pipe.consume(n), false, !want.is_empty()))
            }
            10 | 11 => {
                let me = random.below(4) as u32;
                let idle = queue.is_empty() && writing;
                let slept = r.pipe.sleep_reader(me);
                assert_eq!(slept == Sleep::Queued, idle);
                if idle && !asleep.contains(&(me, None)) {
                    asleep.push((me, None));
                }
                None
            }
            12 | 13 => {
                // One thread asks for one piece at a time.
                let me = 10 + random.below(4) as u32;
                let piece = random.below(capacity + 1);
                r.pipe.forget(me);
                asleep.retain(|w| w.0 != me);
                let full = reading && queue.len() + piece > capacity;
                let slept = r.pipe.sleep_writer(me, piece);
                assert_eq!(slept == Sleep::Queued, full);
                if full {
                    asleep.push((me, Some(piece)));
                }
                None
            }
            14 => {
                let me = [0, 1, 2, 3, 10, 11, 12, 13][random.below(8)];
                r.pipe.forget(me);
                asleep.retain(|w| w.0 != me);
                None
            }
            // Rarely, and late enough that much has happened before.
            _ if step > 2000 && random.below(100) == 0 => {
                if random.below(2) == 0 {
                    writing = false;
                    Some((r.pipe.close_writer(), true, true))
                } else {
                    reading = false;
                    Some((r.pipe.close_reader(), false, true))
                }
            }
            _ => None,
        };
        if let Some((woken, readers, changed)) = woken {
            let side = |w: &(u32, Option<usize>)| changed && w.1.is_none() == readers;
            let want: Vec<u32> = asleep.iter().filter(|w| side(w)).map(|w| w.0).collect();
            assert_eq!(woken, want, "seed {seed}, step {step}");
            asleep.retain(|w| !side(w));
        }
        let want = match queue.len() {
            0 if writing => Readable::Nothing,
            0 => Readable::End,
            n => Readable::Bytes(n),
        };
        assert_eq!(r.pipe.readable(), want, "seed {seed}, step {step}");
        for &(me, piece) in &asleep {
            let idle = match piece {
                None => r.pipe.readable() == Readable::Nothing,
                Some(piece) => r.pipe.writable(piece) == Writable::Full,
            };
            assert!(
                idle,
                "seed {seed}, step {step}: {me} sleeps with something to do"
            );
        }
    }
}

#[test]
fn random_operations_match_a_queue() {
    for seed in 1..=60 {
        for capacity in [1, 2, 7, 16, 100] {
            model(seed, capacity);
        }
    }
}
