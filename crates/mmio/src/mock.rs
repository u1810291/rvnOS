//! A recording, scriptable register file for driver unit tests on the host.
//!
//! * Unwritten registers read as 0; written registers read back their last value.
//! * [`MockIo::script_reads`] queues values returned by successive reads of one offset
//!   (status registers that change while a driver polls them).
//! * [`MockIo::on_write`] installs a hook that models hardware side effects of a write
//!   (for example, clearing GICR_WAKER.ProcessorSleep also clearing ChildrenAsleep).
//! * Every access is logged in order, with its width, so tests can assert exact sequences.

extern crate std;

use std::boxed::Box;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::vec::Vec;

use crate::{Io, check_access};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read32 { offset: usize, value: u32 },
    Write32 { offset: usize, value: u32 },
    Read64 { offset: usize, value: u64 },
    Write64 { offset: usize, value: u64 },
}

impl Access {
    pub fn is_write(&self) -> bool {
        matches!(self, Access::Write32 { .. } | Access::Write64 { .. })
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
                Access::Read32 { offset: o, .. } | Access::Read64 { offset: o, .. } => o == offset,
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
        state.log.push(if width == 4 {
            Access::Read32 {
                offset,
                value: value as u32,
            }
        } else {
            Access::Read64 { offset, value }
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
        log.push(if width == 4 {
            Access::Write32 {
                offset,
                value: value as u32,
            }
        } else {
            Access::Write64 { offset, value }
        });
        if let Some(hook) = hook.as_mut() {
            hook(offset, value, regs);
        }
    }
}

impl Io for MockIo {
    fn size(&self) -> usize {
        self.size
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

#[cfg(test)]
mod tests {
    use super::*;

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
