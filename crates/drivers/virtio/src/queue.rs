//! Split virtqueues (Virtual I/O Device (VIRTIO) Version 1.2, §2.7 "Split Virtqueues").
//!
//! One DMA buffer holds the three parts, each at its required alignment (§2.7, table
//! "Virtqueue Part / Alignment / Size"):
//!
//! | Part            | Offset                        | Size      | Layout |
//! |-----------------|-------------------------------|-----------|--------|
//! | Descriptor table| 0                             | 16 × N    | `le64 addr, le32 len, le16 flags, le16 next` (§2.7.5) |
//! | Available ring  | 16 × N                        | 6 + 2 × N | `le16 flags, le16 idx, le16 ring[N], le16 used_event` (§2.7.6) |
//! | Used ring       | above, rounded up to 4        | 6 + 8 × N | `le16 flags, le16 idx, {le32 id, le32 len} ring[N], le16 avail_event` (§2.7.8) |
//!
//! Bookkeeping (the free list and chain lengths) is kept in driver memory, never read back
//! from the descriptor table: the device can write the rings, and a used element naming a
//! descriptor that is not the head of an outstanding chain is rejected instead of corrupting
//! the free list.

use alloc::vec;
use alloc::vec::Vec;

use ::mmio::dma::{self, DmaAllocator, DmaMemory};

use crate::Error;

const DESC_SIZE: usize = 16;
const DESC_F_NEXT: u16 = 1;
const DESC_F_WRITE: u16 = 2;
/// §2.7: "The maximum Queue Size value is 32768".
pub const MAX_SIZE: u16 = 32768;

/// One buffer of a request: `len` bytes at bus address `addr`, written by the device if
/// `device_writes`, read by it otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buffer {
    pub addr: u64,
    pub len: u32,
    pub device_writes: bool,
}

impl Buffer {
    /// A buffer the device reads.
    pub fn readable(addr: u64, len: u32) -> Self {
        Self {
            addr,
            len,
            device_writes: false,
        }
    }

    /// A buffer the device writes.
    pub fn writable(addr: u64, len: u32) -> Self {
        Self {
            addr,
            len,
            device_writes: true,
        }
    }
}

/// A completed request: the head descriptor [`Virtqueue::add`] returned, and the number of
/// bytes the device reports having written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Used {
    pub head: u16,
    pub written: u32,
}

pub struct Virtqueue<M: DmaMemory> {
    mem: M,
    size: u16,
    avail: usize,
    used: usize,
    /// Free descriptors, linked through `next`.
    free_head: u16,
    num_free: u16,
    next: Vec<u16>,
    /// Descriptors in the chain headed here; 0 = not an outstanding head.
    chain: Vec<u16>,
    avail_idx: u16,
    last_used: u16,
}

impl<M: DmaMemory> Virtqueue<M> {
    /// Allocates a queue of `size` descriptors (a power of two, at most [`MAX_SIZE`]).
    pub fn new<A: DmaAllocator<Memory = M>>(alloc: &A, size: u16) -> Result<Self, Error> {
        if !size.is_power_of_two() || size > MAX_SIZE {
            return Err(Error::BadQueueSize(size));
        }
        let n = usize::from(size);
        let avail = DESC_SIZE * n;
        let used = (avail + 6 + 2 * n).next_multiple_of(4);
        let mem = alloc.alloc(used + 6 + 8 * n).ok_or(Error::OutOfMemory)?;
        let next = (1..=size).collect(); // the last entry is never followed
        Ok(Self {
            mem,
            size,
            avail,
            used,
            free_head: 0,
            num_free: size,
            next,
            chain: vec![0; n],
            avail_idx: 0,
            last_used: 0,
        })
    }

    pub fn size(&self) -> u16 {
        self.size
    }

    pub fn num_free(&self) -> u16 {
        self.num_free
    }

    pub fn desc_address(&self) -> u64 {
        self.mem.bus_address()
    }

    pub fn avail_address(&self) -> u64 {
        self.mem.bus_address() + self.avail as u64
    }

    pub fn used_address(&self) -> u64 {
        self.mem.bus_address() + self.used as u64
    }

    /// Makes `bufs` (in order: device-readable ones first, then device-writable ones, as
    /// §2.7.4 requires) available to the device as one request. Returns its head descriptor.
    /// The caller then notifies the device through the transport.
    pub fn add(&mut self, bufs: &[Buffer]) -> Result<u16, Error> {
        if bufs.is_empty() || bufs.len() > usize::from(self.size) {
            return Err(Error::BadRequest);
        }
        if bufs
            .windows(2)
            .any(|w| w[0].device_writes && !w[1].device_writes)
        {
            return Err(Error::BadRequest);
        }
        if bufs.len() > usize::from(self.num_free) {
            return Err(Error::QueueFull);
        }
        let head = self.free_head;
        let mut d = head;
        for (i, b) in bufs.iter().enumerate() {
            let last = i + 1 == bufs.len();
            let off = usize::from(d) * DESC_SIZE;
            let mut flags = if b.device_writes { DESC_F_WRITE } else { 0 };
            let next = self.next[usize::from(d)];
            if !last {
                flags |= DESC_F_NEXT;
            }
            self.mem.write64(off, b.addr);
            self.mem.write32(off + 8, b.len);
            self.mem.write16(off + 12, flags);
            self.mem.write16(off + 14, if last { 0 } else { next });
            if !last {
                d = next;
            }
        }
        self.free_head = self.next[usize::from(d)];
        self.num_free -= bufs.len() as u16;
        self.chain[usize::from(head)] = bufs.len() as u16;

        let slot = usize::from(self.avail_idx % self.size);
        self.mem.write16(self.avail + 4 + 2 * slot, head);
        // The ring entry and descriptors must be visible before the index that publishes them
        // (§2.7.13.2).
        dma::wmb();
        self.avail_idx = self.avail_idx.wrapping_add(1);
        self.mem.write16(self.avail + 2, self.avail_idx);
        Ok(head)
    }

    /// Whether the device has returned a request not yet taken with [`Self::pop_used`].
    pub fn has_used(&self) -> bool {
        self.mem.read16(self.used + 2) != self.last_used
    }

    /// Takes the next request the device has finished, freeing its descriptors.
    pub fn pop_used(&mut self) -> Result<Option<Used>, Error> {
        if !self.has_used() {
            return Ok(None);
        }
        // Read the element only after seeing the index that covers it (§2.7.14).
        dma::rmb();
        let slot = usize::from(self.last_used % self.size);
        let id = self.mem.read32(self.used + 4 + 8 * slot);
        let written = self.mem.read32(self.used + 8 + 8 * slot);
        let head = u16::try_from(id)
            .ok()
            .filter(|&h| h < self.size && self.chain[usize::from(h)] != 0)
            .ok_or(Error::BadUsedId(id))?;
        self.last_used = self.last_used.wrapping_add(1);
        let count = core::mem::take(&mut self.chain[usize::from(head)]);
        let mut tail = head;
        for _ in 1..count {
            tail = self.next[usize::from(tail)];
        }
        self.next[usize::from(tail)] = self.free_head;
        self.free_head = head;
        self.num_free += count;
        Ok(Some(Used { head, written }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::mmio::mock::MockRam;

    fn queue(size: u16) -> (MockRam, Virtqueue<::mmio::mock::MockDma>) {
        let ram = MockRam::new(64 * 4096);
        let q = Virtqueue::new(&ram, size).unwrap();
        (ram, q)
    }

    /// Device side: completes avail entry `n` with `written` bytes.
    fn complete(ram: &MockRam, q: &Virtqueue<::mmio::mock::MockDma>, n: u16, written: u32) {
        let size = q.size();
        let head = ram.read_u16(q.avail_address() + 4 + 2 * u64::from(n % size));
        let used_idx = ram.read_u16(q.used_address() + 2);
        let elem = q.used_address() + 4 + 8 * u64::from(used_idx % size);
        ram.write_u32(elem, u32::from(head));
        ram.write_u32(elem + 4, written);
        ram.write_u16(q.used_address() + 2, used_idx.wrapping_add(1));
    }

    #[test]
    fn layout_follows_the_alignment_rules() {
        let (_, q) = queue(8);
        assert_eq!(q.avail_address() - q.desc_address(), 128);
        assert_eq!(
            q.used_address() - q.desc_address(),
            152,
            "128 + 6 + 16 = 150, rounded to 4"
        );
        assert!(q.desc_address().is_multiple_of(16));
        for bad in [0, 3, 6, 65535] {
            assert_eq!(
                Virtqueue::new(&MockRam::new(4096), bad).err(),
                Some(Error::BadQueueSize(bad))
            );
        }
    }

    #[test]
    fn chains_are_written_as_the_device_reads_them() {
        let (ram, mut q) = queue(4);
        let head = q
            .add(&[
                Buffer::readable(0x1000, 16),
                Buffer::writable(0x2000, 512),
                Buffer::writable(0x3000, 1),
            ])
            .unwrap();
        assert_eq!(head, 0);
        assert_eq!(q.num_free(), 1);
        let d = q.desc_address();
        let desc = |i: u64| {
            (
                ram.read_u64(d + 16 * i),
                ram.read_u32(d + 16 * i + 8),
                ram.read_u16(d + 16 * i + 12),
                ram.read_u16(d + 16 * i + 14),
            )
        };
        assert_eq!(desc(0), (0x1000, 16, DESC_F_NEXT, 1));
        assert_eq!(desc(1), (0x2000, 512, DESC_F_NEXT | DESC_F_WRITE, 2));
        assert_eq!(desc(2), (0x3000, 1, DESC_F_WRITE, 0));
        assert_eq!(ram.read_u16(q.avail_address() + 2), 1, "avail idx");
        assert_eq!(ram.read_u16(q.avail_address() + 4), 0, "ring[0] = head");
    }

    #[test]
    fn completion_frees_descriptors_for_reuse() {
        let (ram, mut q) = queue(4);
        let a = q.add(&[Buffer::readable(0x1000, 8); 2]).unwrap();
        let b = q.add(&[Buffer::writable(0x2000, 8); 2]).unwrap();
        assert_eq!(q.add(&[Buffer::readable(0, 1)]), Err(Error::QueueFull));
        assert_eq!(q.pop_used(), Ok(None));
        complete(&ram, &q, 1, 8); // out of order: b first
        assert_eq!(
            q.pop_used(),
            Ok(Some(Used {
                head: b,
                written: 8
            }))
        );
        assert_eq!(q.num_free(), 2);
        complete(&ram, &q, 0, 0);
        assert_eq!(
            q.pop_used(),
            Ok(Some(Used {
                head: a,
                written: 0
            }))
        );
        assert_eq!(q.num_free(), 4);
        // Indices wrap at 2^16 while slots wrap at the queue size.
        for i in 2..70_000u32 {
            q.add(&[Buffer::readable(0x1000, 4), Buffer::writable(0x2000, 4)])
                .unwrap();
            complete(&ram, &q, i as u16, 4);
            assert_eq!(q.pop_used().unwrap().map(|u| u.written), Some(4));
        }
        assert_eq!(q.num_free(), 4);
    }

    #[test]
    fn malformed_requests_are_refused() {
        let (_, mut q) = queue(4);
        assert_eq!(q.add(&[]), Err(Error::BadRequest));
        assert_eq!(
            q.add(&[Buffer::writable(0, 1), Buffer::readable(0, 1)]),
            Err(Error::BadRequest),
            "device-readable buffers must come first"
        );
        assert_eq!(q.add(&[Buffer::readable(0, 1); 5]), Err(Error::BadRequest));
        assert_eq!(q.num_free(), 4);
    }

    #[test]
    fn a_device_naming_a_bad_descriptor_is_caught() {
        let (ram, mut q) = queue(4);
        q.add(&[Buffer::readable(0, 1), Buffer::readable(0, 1)])
            .unwrap();
        let used = q.used_address();
        // id 1 is inside the chain, not its head.
        ram.write_u32(used + 4, 1);
        ram.write_u16(used + 2, 1);
        assert_eq!(q.pop_used(), Err(Error::BadUsedId(1)));
        ram.write_u32(used + 4, 9);
        assert_eq!(q.pop_used(), Err(Error::BadUsedId(9)));
        assert_eq!(q.num_free(), 2, "free list untouched");
    }
}
