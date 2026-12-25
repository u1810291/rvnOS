//! A virtio-mmio device model for host tests of device drivers (feature `mock`).
//!
//! It sits behind a [`MockIo`] register file and walks the driver's real rings in a
//! [`MockRam`]: on a QueueNotify write it takes every new chain from the available ring and
//! passes it to the test's request handler, which may complete it at once (returning the
//! number of bytes written) or leave it pending for [`MockDevice::complete_next`] (an input
//! device holds buffers until an event happens). Completions go to the used ring and raise
//! InterruptStatus bit 0, as a device would.

extern crate std;

use std::boxed::Box;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::vec;
use std::vec::Vec;

use ::mmio::mock::{MockIo, MockRam};

use crate::transport::{F_VERSION_1, INT_VRING, status};
use crate::mmio::MAGIC_VALUE;

/// One descriptor of a chain, as the device sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Desc {
    pub addr: u64,
    pub len: u32,
    pub device_writes: bool,
}

type Handler = Box<dyn FnMut(&MockRam, u16, &[Desc]) -> Option<u32>>;

#[derive(Default, Clone)]
struct Queue {
    max: u32,
    num: u32,
    ready: bool,
    desc: u64,
    avail: u64,
    used: u64,
    last_avail: u16,
    used_idx: u16,
    pending: VecDeque<(u16, Vec<Desc>)>,
}

struct State {
    features: u64,
    driver_features: u64,
    sel: usize,
    queues: Vec<Queue>,
    handler: Option<Handler>,
    notifies: usize,
}

pub struct MockDevice {
    pub io: MockIo,
    pub ram: MockRam,
    state: Rc<RefCell<State>>,
}

const RAM_SIZE: usize = 32 << 20;

fn set_half(word: &mut u64, high: bool, value: u64) {
    *word = if high {
        (*word & 0xffff_ffff) | value << 32
    } else {
        (*word & !0xffff_ffff) | value
    };
}

impl MockDevice {
    /// A version 2 device of type `device_id` offering `features` (VERSION_1 is added), with
    /// one queue per entry of `queue_max` (its QueueNumMax).
    pub fn new(device_id: u32, features: u64, queue_max: &[u32]) -> Self {
        let ram = MockRam::new(RAM_SIZE);
        let state = Rc::new(RefCell::new(State {
            features: features | F_VERSION_1,
            driver_features: 0,
            sel: 0,
            queues: queue_max
                .iter()
                .map(|&max| Queue {
                    max,
                    ..Queue::default()
                })
                .collect(),
            handler: None,
            notifies: 0,
        }));
        let (hook_state, hook_ram) = (state.clone(), ram.clone());
        let io = MockIo::new(0x200).on_write(move |off, val, regs| {
            let mut guard = hook_state.borrow_mut();
            let s = &mut *guard;
            match off {
                0x014 => {
                    let word = (s.features >> (32 * (val & 1))) as u32;
                    regs.insert(0x010, u64::from(word));
                }
                0x020 => {
                    let sel = regs.get(&0x024).copied().unwrap_or(0) & 1;
                    set_half(&mut s.driver_features, sel == 1, val);
                }
                0x030 => {
                    s.sel = val as usize;
                    let q = s.queues.get(s.sel);
                    regs.insert(0x034, q.map_or(0, |q| u64::from(q.max)));
                    regs.insert(0x044, q.map_or(0, |q| u64::from(q.ready)));
                }
                0x038 | 0x044 | 0x080 | 0x084 | 0x090 | 0x094 | 0x0a0 | 0x0a4 => {
                    let Some(q) = s.queues.get_mut(s.sel) else {
                        return;
                    };
                    match off {
                        0x038 => q.num = val as u32,
                        0x044 => q.ready = val != 0,
                        0x080 | 0x084 => set_half(&mut q.desc, off == 0x084, val),
                        0x090 | 0x094 => set_half(&mut q.avail, off == 0x094, val),
                        _ => set_half(&mut q.used, off == 0x0a4, val),
                    }
                }
                0x050 => {
                    s.notifies += 1;
                    if process(s, &hook_ram, val as u16) {
                        let pending = regs.get(&0x060).copied().unwrap_or(0);
                        regs.insert(0x060, pending | u64::from(INT_VRING));
                    }
                }
                0x064 => {
                    let pending = regs.get(&0x060).copied().unwrap_or(0);
                    regs.insert(0x060, pending & !val);
                }
                0x070 => {
                    if val == 0 {
                        s.driver_features = 0;
                        for q in &mut s.queues {
                            *q = Queue {
                                max: q.max,
                                ..Queue::default()
                            };
                        }
                    } else if val as u32 & status::FEATURES_OK != 0
                        && s.driver_features & !s.features != 0
                    {
                        // Unknown features requested: FEATURES_OK does not stick (§3.1.1).
                        regs.insert(0x070, val & !u64::from(status::FEATURES_OK));
                    }
                }
                _ => {}
            }
        });
        io.set(0x000, MAGIC_VALUE.into());
        io.set(0x004, 2);
        io.set(0x008, device_id.into());
        io.set(0x00c, 0x554d_4551);
        Self { io, ram, state }
    }

    /// A transport onto this device (a version 2 device always identifies).
    pub fn transport(&self) -> crate::MmioTransport<&MockIo> {
        crate::MmioTransport::new(&self.io).expect("model identifies as virtio-mmio v2")
    }

    /// Handles each new request at notify time: `Some(written)` completes it, `None` keeps
    /// it pending.
    pub fn on_request(&self, handler: impl FnMut(&MockRam, u16, &[Desc]) -> Option<u32> + 'static) {
        self.state.borrow_mut().handler = Some(Box::new(handler));
    }

    /// Sets a 32-bit word of the device-specific configuration space.
    pub fn set_config32(&self, offset: usize, value: u32) {
        self.io.set(0x100 + offset, value.into());
    }

    /// Completes the oldest pending request of `queue` with `fill`'s byte count.
    pub fn complete_next(&self, queue: u16, fill: impl FnOnce(&MockRam, &[Desc]) -> u32) -> bool {
        let next = self.state.borrow_mut().queues[usize::from(queue)]
            .pending
            .pop_front();
        let Some((head, descs)) = next else {
            return false;
        };
        let written = fill(&self.ram, &descs);
        let mut s = self.state.borrow_mut();
        push_used(&mut s.queues[usize::from(queue)], &self.ram, head, written);
        let pending = self.io.get(0x060);
        self.io.set(0x060, pending | u64::from(INT_VRING));
        true
    }

    pub fn pending(&self, queue: u16) -> usize {
        self.state.borrow().queues[usize::from(queue)].pending.len()
    }

    pub fn driver_features(&self) -> u64 {
        self.state.borrow().driver_features
    }

    pub fn queue_ready(&self, queue: u16) -> bool {
        self.state.borrow().queues[usize::from(queue)].ready
    }

    pub fn queue_num(&self, queue: u16) -> u32 {
        self.state.borrow().queues[usize::from(queue)].num
    }

    pub fn notifies(&self) -> usize {
        self.state.borrow().notifies
    }

    pub fn status(&self) -> u32 {
        self.io.get(0x070) as u32
    }
}

fn push_used(q: &mut Queue, ram: &MockRam, head: u16, written: u32) {
    let elem = q.used + 4 + 8 * u64::from(q.used_idx % q.num as u16);
    ram.write_u32(elem, u32::from(head));
    ram.write_u32(elem + 4, written);
    q.used_idx = q.used_idx.wrapping_add(1);
    ram.write_u16(q.used + 2, q.used_idx);
}

/// Takes new chains from queue `index`; returns whether any completed.
fn process(s: &mut State, ram: &MockRam, index: u16) -> bool {
    let State {
        queues, handler, ..
    } = s;
    let Some(q) = queues.get_mut(usize::from(index)) else {
        panic!("notify for missing queue {index}");
    };
    assert!(q.ready, "notify before queue {index} is ready");
    let size = q.num as u16;
    let avail_idx = ram.read_u16(q.avail + 2);
    let mut completed = false;
    while q.last_avail != avail_idx {
        let head = ram.read_u16(q.avail + 4 + 2 * u64::from(q.last_avail % size));
        q.last_avail = q.last_avail.wrapping_add(1);
        let mut descs = vec![];
        let mut d = head;
        loop {
            assert!(d < size, "descriptor {d} outside a {size}-entry queue");
            let at = q.desc + 16 * u64::from(d);
            let flags = ram.read_u16(at + 12);
            descs.push(Desc {
                addr: ram.read_u64(at),
                len: ram.read_u32(at + 8),
                device_writes: flags & 2 != 0,
            });
            assert!(descs.len() <= usize::from(size), "descriptor loop");
            if flags & 1 == 0 {
                break;
            }
            d = ram.read_u16(at + 14);
        }
        let result = handler.as_mut().and_then(|h| h(ram, index, &descs));
        match result {
            Some(written) => {
                push_used(q, ram, head, written);
                completed = true;
            }
            None => q.pending.push_back((head, descs)),
        }
    }
    completed
}
