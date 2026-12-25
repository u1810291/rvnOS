//! An SMMUv3 model for host tests.
//!
//! It answers the register handshakes, consumes the command queue, and translates device
//! accesses by walking the stream table, context descriptor and page tables in fake RAM,
//! decoding fields with the positions QEMU 8.2.0 uses (`hw/arm/smmuv3-internal.h`: STE V,
//! Config, S1ContextPtr; CD V, T0SZ, TG0, AA64, A, ASID, TTB0). Like hardware, it caches
//! stream table entries, context descriptors and translations until the matching CFGI or
//! TLBI command arrives, so a driver that forgets an invalidation fails these tests.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::vec::Vec;

use mmio::mock::{MockIo, MockRam};

pub const STE_ABORT: u8 = 0;
pub const C_BAD_STREAMID: u8 = 0x02;
pub const C_BAD_STE: u8 = 0x04;
pub const C_BAD_CD: u8 = 0x0a;
pub const F_TRANSLATION: u8 = 0x10;
pub const F_ACCESS: u8 = 0x12;
pub const F_PERMISSION: u8 = 0x13;

/// QEMU 8.2.0 `smmuv3_init_regs` with stage 1: S1P, TTF AArch64, COHACC, ASID16, VMID16,
/// TTENDIAN little, STALL_MODEL 1 (no stall), TERM_MODEL, STLEVEL 2-level.
pub const QEMU_IDR0: u32 =
    1 << 1 | 2 << 2 | 1 << 4 | 1 << 12 | 1 << 18 | 2 << 21 | 1 << 24 | 1 << 26 | 1 << 27;
/// SIDSIZE 16, EVENTQS 19, CMDQS 19.
pub const QEMU_IDR1: u32 = 16 | 19 << 16 | 19 << 21;
/// OAS 44 bits, 4K/16K/64K granules.
pub const QEMU_IDR5: u32 = 4 | 1 << 4 | 1 << 5 | 1 << 6;

const MASK_51_6: u64 = 0x000f_ffff_ffff_ffc0;
const MASK_51_5: u64 = 0x000f_ffff_ffff_ffe0;
const MASK_51_4: u64 = 0x000f_ffff_ffff_fff0;
const OA: u64 = 0x0000_ffff_ffff_f000;

#[derive(Default)]
struct State {
    /// Opcodes in the order executed.
    executed: Vec<u8>,
    ste_cache: BTreeMap<u32, [u64; 8]>,
    cd_cache: BTreeMap<u32, [u64; 8]>,
    tlb: BTreeMap<(u16, u64), u64>,
    /// Refuse commands with this opcode (CMDQ_CONS.ERR = 1, illegal command).
    fail_opcode: Option<u8>,
}

pub struct Model {
    pub io: MockIo,
    pub ram: MockRam,
    state: Rc<RefCell<State>>,
}

fn read8x(ram: &MockRam, at: u64) -> [u64; 8] {
    core::array::from_fn(|i| ram.read_u64(at + 8 * i as u64))
}

impl Model {
    pub fn new(idr0: u32, idr1: u32, idr5: u32) -> Self {
        let ram = MockRam::new(16 << 20);
        let state = Rc::new(RefCell::new(State::default()));
        let (s, r) = (state.clone(), ram.clone());
        let io = MockIo::new(0x2_0000).on_write(move |off, val, regs| match off {
            0x20 => {
                regs.insert(0x24, val);
            }
            0x50 => {
                regs.insert(0x54, val);
            }
            0x44 if val & 1 << 31 != 0 => {
                regs.insert(0x44, val & !(1 << 31));
            }
            0x98 => consume(&mut s.borrow_mut(), &r, regs),
            _ => {}
        });
        io.set(0x00, idr0.into());
        io.set(0x04, idr1.into());
        io.set(0x14, idr5.into());
        Self { io, ram, state }
    }

    pub fn qemu() -> Self {
        Self::new(QEMU_IDR0, QEMU_IDR1, QEMU_IDR5)
    }

    pub fn executed(&self) -> Vec<u8> {
        self.state.borrow().executed.clone()
    }

    pub fn fail_opcode(&self, op: u8) {
        self.state.borrow_mut().fail_opcode = Some(op);
    }

    /// Translates a device access by stream `sid` to `iova`: the physical address, or the
    /// event the SMMU would record (`STE_ABORT`: terminated without an event).
    pub fn translate(&self, sid: u32, iova: u64, write: bool) -> Result<u64, u8> {
        let mut st = self.state.borrow_mut();
        assert_ne!(self.io.get(0x20) & 1, 0, "SMMUEN");
        let base = self.io.get(0x80) & MASK_51_6;
        let log2 = self.io.get(0x88) & 0x3f;
        if u64::from(sid) >= 1 << log2 {
            return Err(C_BAD_STREAMID);
        }
        let ste = *st
            .ste_cache
            .entry(sid)
            .or_insert_with(|| read8x(&self.ram, base + 64 * u64::from(sid)));
        if ste[0] & 1 == 0 {
            return Err(C_BAD_STE);
        }
        match (ste[0] >> 1) & 7 {
            c if c & 4 == 0 => return Err(STE_ABORT),
            4 => return Ok(iova),
            5 => {}
            _ => return Err(C_BAD_STE),
        }
        let cd_addr = ste[0] & MASK_51_6;
        let cd = *st
            .cd_cache
            .entry(sid)
            .or_insert_with(|| read8x(&self.ram, cd_addr));
        let v = cd[0] >> 31 & 1;
        let aa64 = cd[0] >> 41 & 1;
        let a = cd[0] >> 46 & 1;
        if v == 0 || aa64 == 0 || a == 0 || cd[0] & 0x3f != 25 || (cd[0] >> 6) & 3 != 0 {
            return Err(C_BAD_CD);
        }
        if cd[0] & 1 << 14 != 0 || iova >> 39 != 0 {
            return Err(F_TRANSLATION);
        }
        let asid = (cd[0] >> 48) as u16;
        let page = iova & !0xfff;
        let pte = match st.tlb.get(&(asid, page)) {
            Some(&pte) => pte,
            None => {
                let mut table = cd[1] & MASK_51_4;
                for level in 1..3 {
                    let idx = (iova >> (12 + 9 * (3 - level))) & 0x1ff;
                    let desc = self.ram.read_u64(table + 8 * idx);
                    if desc & 3 != 3 {
                        return Err(F_TRANSLATION);
                    }
                    table = desc & OA;
                }
                let pte = self.ram.read_u64(table + 8 * ((iova >> 12) & 0x1ff));
                if pte & 3 != 3 {
                    return Err(F_TRANSLATION);
                }
                if pte & 1 << 10 == 0 {
                    return Err(F_ACCESS);
                }
                st.tlb.insert((asid, page), pte);
                pte
            }
        };
        if write && pte & 1 << 7 != 0 {
            return Err(F_PERMISSION);
        }
        Ok(pte & OA | iova & 0xfff)
    }

    /// Records an event as the SMMU would: at EVTQ_PROD, which then advances.
    pub fn push_event(&self, raw: [u64; 4]) {
        let base = self.io.get(0xa0) & MASK_51_5;
        let log2 = self.io.get(0xa0) & 0x1f;
        let prod = self.io.get(0x1_00a8) as u32;
        let slot = u64::from(prod & ((1 << log2) - 1));
        for (i, w) in raw.iter().enumerate() {
            self.ram
                .write(base + 32 * slot + 8 * i as u64, &w.to_le_bytes());
        }
        let next = (prod & (1 << 31)) | ((prod + 1) & ((2 << log2) - 1));
        self.io.set(0x1_00a8, next.into());
    }

    /// Sets EVTQ_PROD directly (to model an overflow).
    pub fn set_event_prod(&self, value: u32) {
        self.io.set(0x1_00a8, value.into());
    }
}

/// Executes commands from CMDQ_CONS up to the new CMDQ_PROD.
fn consume(st: &mut State, ram: &MockRam, regs: &mut mmio::mock::Registers) {
    let base_reg = regs.get(&0x90).copied().unwrap_or(0);
    let base = base_reg & MASK_51_5;
    let log2 = (base_reg & 0x1f) as u32;
    let mask = (2u32 << log2) - 1;
    let prod = regs[&0x98] as u32 & mask;
    let mut cons = regs.get(&0x9c).copied().unwrap_or(0) as u32 & mask;
    while cons != prod {
        let at = base + 16 * u64::from(cons & ((1 << log2) - 1));
        let (w0, w1) = (ram.read_u64(at), ram.read_u64(at + 8));
        let op = w0 as u8;
        if st.fail_opcode == Some(op) {
            regs.insert(0x9c, u64::from(cons | 1 << 24));
            let gerror = regs.get(&0x60).copied().unwrap_or(0);
            regs.insert(0x60, gerror ^ 1);
            return;
        }
        let sid = (w0 >> 32) as u32;
        let asid = (w0 >> 48) as u16;
        match op {
            0x03 => {
                st.ste_cache.remove(&sid);
            }
            0x04 => {
                st.ste_cache.clear();
                st.cd_cache.clear();
            }
            0x05 => {
                st.cd_cache.remove(&sid);
            }
            0x11 => st.tlb.retain(|&(a, _), _| a != asid),
            0x12 => {
                st.tlb.remove(&(asid, w1 & !0xfff));
            }
            0x30 => st.tlb.clear(),
            0x46 => {}
            other => panic!("unexpected command {other:#x}"),
        }
        st.executed.push(op);
        cons = (cons + 1) & mask;
    }
    regs.insert(0x9c, u64::from(cons));
}
