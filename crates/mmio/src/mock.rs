//! A recording, scriptable register file for driver unit tests on the host.
//!
//! * Unwritten registers read as 0; written registers read back their last value.
//! * [`MockIo::script_reads`] queues values returned by successive reads of one offset
//!   (status registers that change while a driver polls them).
//! * [`MockIo::on_write`] installs a hook that models hardware side effects of a write
//!   (for example, clearing GICR_WAKER.ProcessorSleep also clearing ChildrenAsleep).
//! * Every access is logged in order, with its width, so tests can assert exact sequences.
//!
//! [`MockRam`] is fake physical memory for DMA: drivers get [`MockDma`] buffers from it
//! through [`DmaAllocator`], and a device model in the test reads and writes the same bytes
//! by bus address.

extern crate std;

use std::boxed::Box;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::vec;
use std::vec::Vec;

use crate::dma::{DmaAllocator, DmaMemory, check_range};
use crate::{Io, check_access};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read8 { offset: usize, value: u8 },
    Write8 { offset: usize, value: u8 },
    Read16 { offset: usize, value: u16 },
    Write16 { offset: usize, value: u16 },
    Read32 { offset: usize, value: u32 },
    Write32 { offset: usize, value: u32 },
    Read64 { offset: usize, value: u64 },
    Write64 { offset: usize, value: u64 },
}

impl Access {
    pub fn is_write(&self) -> bool {
        matches!(
            self,
            Access::Write8 { .. }
                | Access::Write16 { .. }
                | Access::Write32 { .. }
                | Access::Write64 { .. }
        )
    }
}

pub type Registers = BTreeMap<usize, u64>;
type WriteHook = Box<dyn FnMut(usize, u64, &mut Registers)>;

struct State {
    regs: Registers,
    scripted: BTreeMap<usize, VecDeque<u64>>,
    log: Vec<Access>,
    hook: Option<WriteHook>,
}

pub struct MockIo {
    size: usize,
    state: RefCell<State>,
}

impl MockIo {
    pub fn new(size: usize) -> Self {
        Self {
            size,
            state: RefCell::new(State {
                regs: Registers::new(),
                scripted: BTreeMap::new(),
                log: Vec::new(),
                hook: None,
            }),
        }
    }

    /// Runs `hook(offset, value, registers)` after every write is stored.
    pub fn on_write(self, hook: impl FnMut(usize, u64, &mut Registers) + 'static) -> Self {
        self.state.borrow_mut().hook = Some(Box::new(hook));
        self
    }

    /// Sets a register's value without logging an access.
    pub fn set(&self, offset: usize, value: u64) {
        self.state.borrow_mut().regs.insert(offset, value);
    }

    /// Current stored value of a register (ignores scripted reads), without logging.
    pub fn get(&self, offset: usize) -> u64 {
        self.state.borrow().regs.get(&offset).copied().unwrap_or(0)
    }

    /// Queues values returned by the next reads of `offset`, before falling back to the
    /// stored value.
    pub fn script_reads(&self, offset: usize, values: impl IntoIterator<Item = u64>) {
        self.state
            .borrow_mut()
            .scripted
            .entry(offset)
            .or_default()
            .extend(values);
    }

    pub fn log(&self) -> Vec<Access> {
        self.state.borrow().log.clone()
    }

    /// `(offset, value)` of every write, in order.
    pub fn writes(&self) -> Vec<(usize, u64)> {
        self.state
            .borrow()
            .log
            .iter()
            .filter_map(|a| match *a {
                Access::Write8 { offset, value } => Some((offset, u64::from(value))),
                Access::Write16 { offset, value } => Some((offset, u64::from(value))),
                Access::Write32 { offset, value } => Some((offset, u64::from(value))),
                Access::Write64 { offset, value } => Some((offset, value)),
                _ => None,
            })
            .collect()
    }

    /// Number of reads (any width) of `offset`.
    pub fn reads_of(&self, offset: usize) -> usize {
        self.state
            .borrow()
            .log
            .iter()
            .filter(|a| match **a {
                Access::Read8 { offset: o, .. }
                | Access::Read16 { offset: o, .. }
                | Access::Read32 { offset: o, .. }
                | Access::Read64 { offset: o, .. } => o == offset,
                _ => false,
            })
            .count()
    }

    pub fn clear_log(&self) {
        self.state.borrow_mut().log.clear();
    }

    #[track_caller]
    fn read(&self, offset: usize, width: usize) -> u64 {
        check_access(self.size, offset, width);
        let mut guard = self.state.borrow_mut();
        let state = &mut *guard;
        let scripted = state
            .scripted
            .get_mut(&offset)
            .and_then(VecDeque::pop_front);
        let value = scripted.unwrap_or_else(|| state.regs.get(&offset).copied().unwrap_or(0));
        let value = value & width_mask(width);
        state.log.push(match width {
            1 => Access::Read8 {
                offset,
                value: value as u8,
            },
            2 => Access::Read16 {
                offset,
                value: value as u16,
            },
            4 => Access::Read32 {
                offset,
                value: value as u32,
            },
            _ => Access::Read64 { offset, value },
        });
        value
    }

    #[track_caller]
    fn write(&self, offset: usize, width: usize, value: u64) {
        check_access(self.size, offset, width);
        let mut guard = self.state.borrow_mut();
        let State {
            regs, log, hook, ..
        } = &mut *guard;
        regs.insert(offset, value);
        log.push(match width {
            1 => Access::Write8 {
                offset,
                value: value as u8,
            },
            2 => Access::Write16 {
                offset,
                value: value as u16,
            },
            4 => Access::Write32 {
                offset,
                value: value as u32,
            },
            _ => Access::Write64 { offset, value },
        });
        if let Some(hook) = hook.as_mut() {
            hook(offset, value, regs);
        }
    }
}

/// Registers are keyed by offset: a narrow access reads or writes the register stored at its
/// own offset, truncated to its width (no byte lanes of wider registers are modelled).
fn width_mask(width: usize) -> u64 {
    if width >= 8 {
        u64::MAX
    } else {
        (1 << (8 * width)) - 1
    }
}

impl Io for MockIo {
    fn size(&self) -> usize {
        self.size
    }
    fn read8(&self, offset: usize) -> u8 {
        self.read(offset, 1) as u8
    }
    fn write8(&self, offset: usize, value: u8) {
        self.write(offset, 1, u64::from(value))
    }
    fn read16(&self, offset: usize) -> u16 {
        self.read(offset, 2) as u16
    }
    fn write16(&self, offset: usize, value: u16) {
        self.write(offset, 2, u64::from(value))
    }
    fn read32(&self, offset: usize) -> u32 {
        self.read(offset, 4) as u32
    }
    fn write32(&self, offset: usize, value: u32) {
        self.write(offset, 4, u64::from(value))
    }
    fn read64(&self, offset: usize) -> u64 {
        self.read(offset, 8)
    }
    fn write64(&self, offset: usize, value: u64) {
        self.write(offset, 8, value)
    }
}

/// Bus address of the first byte of every [`MockRam`].
pub const MOCK_RAM_BASE: u64 = 0x4000_0000;
const PAGE: usize = 4096;

struct Ram {
    bytes: Vec<u8>,
    next: usize,
    allocs_left: Option<usize>,
}

/// Fake physical memory shared by the driver under test (through [`MockDma`] buffers) and a
/// device model (through bus addresses). Clones share the same memory.
#[derive(Clone)]
pub struct MockRam(Rc<RefCell<Ram>>);

impl MockRam {
    pub fn new(size: usize) -> Self {
        Self(Rc::new(RefCell::new(Ram {
            bytes: vec![0; size],
            next: 0,
            allocs_left: None,
        })))
    }

    /// Makes allocations fail after `n` more succeed.
    pub fn fail_allocs_after(&self, n: usize) {
        self.0.borrow_mut().allocs_left = Some(n);
    }

    #[track_caller]
    fn index(&self, bus: u64, len: usize) -> usize {
        let size = self.0.borrow().bytes.len();
        let offset = bus
            .checked_sub(MOCK_RAM_BASE)
            .and_then(|o| usize::try_from(o).ok())
            .filter(|&o| o.checked_add(len).is_some_and(|end| end <= size));
        offset.unwrap_or_else(|| panic!("device access {bus:#x}+{len} outside mock RAM"))
    }

    /// Device-side read at a bus address.
    #[track_caller]
    pub fn read(&self, bus: u64, dst: &mut [u8]) {
        let i = self.index(bus, dst.len());
        dst.copy_from_slice(&self.0.borrow().bytes[i..i + dst.len()]);
    }

    /// Device-side write at a bus address.
    #[track_caller]
    pub fn write(&self, bus: u64, src: &[u8]) {
        let i = self.index(bus, src.len());
        self.0.borrow_mut().bytes[i..i + src.len()].copy_from_slice(src);
    }

    #[track_caller]
    pub fn bytes(&self, bus: u64, len: usize) -> Vec<u8> {
        let mut v = vec![0; len];
        self.read(bus, &mut v);
        v
    }

    #[track_caller]
    pub fn read_u16(&self, bus: u64) -> u16 {
        let mut b = [0; 2];
        self.read(bus, &mut b);
        u16::from_le_bytes(b)
    }

    #[track_caller]
    pub fn read_u32(&self, bus: u64) -> u32 {
        let mut b = [0; 4];
        self.read(bus, &mut b);
        u32::from_le_bytes(b)
    }

    #[track_caller]
    pub fn read_u64(&self, bus: u64) -> u64 {
        let mut b = [0; 8];
        self.read(bus, &mut b);
        u64::from_le_bytes(b)
    }

    #[track_caller]
    pub fn write_u16(&self, bus: u64, value: u16) {
        self.write(bus, &value.to_le_bytes());
    }

    #[track_caller]
    pub fn write_u32(&self, bus: u64, value: u32) {
        self.write(bus, &value.to_le_bytes());
    }

    /// Bytes handed out so far (allocations are never reused).
    pub fn used(&self) -> usize {
        self.0.borrow().next
    }
}

impl DmaAllocator for MockRam {
    type Memory = MockDma;

    fn alloc(&self, size: usize) -> Option<MockDma> {
        self.alloc_aligned(size, PAGE)
    }

    fn alloc_aligned(&self, size: usize, align: usize) -> Option<MockDma> {
        let mut ram = self.0.borrow_mut();
        if let Some(left) = ram.allocs_left.as_mut() {
            if *left == 0 {
                return None;
            }
            *left -= 1;
        }
        // MOCK_RAM_BASE is 1 GiB-aligned, so aligning the offset aligns the bus address.
        let start = ram.next.checked_next_multiple_of(align.max(PAGE))?;
        let end = start.checked_add(size.max(1).next_multiple_of(PAGE))?;
        if end > ram.bytes.len() {
            return None;
        }
        ram.next = end;
        Some(MockDma {
            ram: self.clone(),
            start,
            size,
        })
    }
}

/// A buffer inside a [`MockRam`].
pub struct MockDma {
    ram: MockRam,
    start: usize,
    size: usize,
}

impl core::fmt::Debug for MockDma {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "MockDma({:#x}+{:#x})", self.bus_address(), self.size)
    }
}

impl MockDma {
    #[track_caller]
    fn at(&self, offset: usize, len: usize, align: usize) -> usize {
        check_range(self.size, offset, len, align);
        self.start + offset
    }
}

impl DmaMemory for MockDma {
    fn bus_address(&self) -> u64 {
        MOCK_RAM_BASE + self.start as u64
    }
    fn size(&self) -> usize {
        self.size
    }
    fn read16(&self, offset: usize) -> u16 {
        let i = self.at(offset, 2, 2);
        let ram = self.ram.0.borrow();
        u16::from_le_bytes([ram.bytes[i], ram.bytes[i + 1]])
    }
    fn read32(&self, offset: usize) -> u32 {
        let mut b = [0; 4];
        self.read_bytes_aligned(offset, &mut b, 4);
        u32::from_le_bytes(b)
    }
    fn read64(&self, offset: usize) -> u64 {
        let mut b = [0; 8];
        self.read_bytes_aligned(offset, &mut b, 8);
        u64::from_le_bytes(b)
    }
    fn write16(&self, offset: usize, value: u16) {
        self.write_bytes_aligned(offset, &value.to_le_bytes(), 2)
    }
    fn write32(&self, offset: usize, value: u32) {
        self.write_bytes_aligned(offset, &value.to_le_bytes(), 4)
    }
    fn write64(&self, offset: usize, value: u64) {
        self.write_bytes_aligned(offset, &value.to_le_bytes(), 8)
    }
    fn read_bytes(&self, offset: usize, dst: &mut [u8]) {
        self.read_bytes_aligned(offset, dst, 1)
    }
    fn write_bytes(&self, offset: usize, src: &[u8]) {
        self.write_bytes_aligned(offset, src, 1)
    }
    fn fill(&self, offset: usize, len: usize, value: u8) {
        let i = self.at(offset, len, 1);
        self.ram.0.borrow_mut().bytes[i..i + len].fill(value);
    }
}

impl MockDma {
    #[track_caller]
    fn read_bytes_aligned(&self, offset: usize, dst: &mut [u8], align: usize) {
        let i = self.at(offset, dst.len(), align);
        dst.copy_from_slice(&self.ram.0.borrow().bytes[i..i + dst.len()]);
    }

    #[track_caller]
    fn write_bytes_aligned(&self, offset: usize, src: &[u8], align: usize) {
        let i = self.at(offset, src.len(), align);
        self.ram.0.borrow_mut().bytes[i..i + src.len()].copy_from_slice(src);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dma_buffers_share_ram_with_the_device_side() {
        let ram = MockRam::new(4 * PAGE);
        let a = ram.alloc(100).unwrap();
        let b = ram.alloc(PAGE + 1).unwrap();
        assert_eq!(a.bus_address(), MOCK_RAM_BASE);
        assert_eq!(b.bus_address(), MOCK_RAM_BASE + PAGE as u64, "page-aligned");
        assert!(ram.alloc(PAGE + 1).is_none(), "only one page left");
        b.write32(4, 0xdead_beef);
        assert_eq!(ram.read_u32(b.bus_address() + 4), 0xdead_beef);
        ram.write_u16(a.bus_address() + 2, 0x1234);
        assert_eq!(a.read16(2), 0x1234);
        a.fill(8, 4, 0xaa);
        assert_eq!(
            ram.bytes(a.bus_address() + 7, 6),
            [0, 0xaa, 0xaa, 0xaa, 0xaa, 0]
        );
    }

    #[test]
    fn aligned_allocations() {
        let ram = MockRam::new(64 * PAGE);
        let _ = ram.alloc(1).unwrap();
        let b = ram.alloc_aligned(PAGE, 4 * PAGE).unwrap();
        assert_eq!(b.bus_address() % (4 * PAGE as u64), 0);
        assert_eq!(b.bus_address(), MOCK_RAM_BASE + 4 * PAGE as u64);
    }

    #[test]
    fn allocation_failure_injection() {
        let ram = MockRam::new(8 * PAGE);
        ram.fail_allocs_after(1);
        assert!(ram.alloc(1).is_some());
        assert!(ram.alloc(1).is_none());
    }

    #[test]
    #[should_panic(expected = "outside")]
    fn dma_overrun_panics() {
        let ram = MockRam::new(PAGE);
        ram.alloc(16).unwrap().read64(12);
    }

    #[test]
    fn scripted_reads_then_stored_value() {
        let io = MockIo::new(0x100);
        io.set(0x10, 7);
        io.script_reads(0x10, [1, 2]);
        assert_eq!(io.read32(0x10), 1);
        assert_eq!(io.read32(0x10), 2);
        assert_eq!(io.read32(0x10), 7);
        assert_eq!(io.reads_of(0x10), 3);
    }

    #[test]
    fn write_hook_models_side_effects() {
        let io = MockIo::new(0x100).on_write(|off, val, regs| {
            if off == 0x0 {
                regs.insert(0x4, val * 2);
            }
        });
        io.write32(0x0, 21);
        assert_eq!(io.read32(0x4), 42);
        assert_eq!(io.writes(), [(0x0, 21)]);
    }

    #[test]
    fn narrow_accesses_are_logged_with_their_width() {
        let io = MockIo::new(0x100);
        io.set(0x14, 0x1ff);
        assert_eq!(io.read8(0x14), 0xff, "truncated to the access width");
        io.write16(0x16, 0xbeef);
        assert_eq!(io.read16(0x16), 0xbeef);
        assert_eq!(
            io.log(),
            [
                Access::Read8 {
                    offset: 0x14,
                    value: 0xff
                },
                Access::Write16 {
                    offset: 0x16,
                    value: 0xbeef
                },
                Access::Read16 {
                    offset: 0x16,
                    value: 0xbeef
                },
            ]
        );
    }

    #[test]
    #[should_panic(expected = "misaligned")]
    fn misaligned_narrow_access_panics() {
        MockIo::new(0x10).read16(0x3);
    }

    #[test]
    #[should_panic(expected = "outside")]
    fn out_of_bounds_access_panics() {
        MockIo::new(0x10).read32(0x10);
    }

    #[test]
    #[should_panic(expected = "misaligned")]
    fn misaligned_access_panics() {
        MockIo::new(0x10).read32(0x2);
    }
}
