//! Arm SMMUv3: the IOMMU in front of QEMU `virt`'s PCIe host bridge (`iommu=smmuv3`).
//!
//! Sources: Arm System Memory Management Unit Architecture Specification, SMMU
//! architecture version 3 (IHI 0070); register offsets, structure fields and command
//! encodings as Linux v6.12 `drivers/iommu/arm/arm-smmu-v3/arm-smmu-v3.h`, the reset
//! sequence as `arm_smmu_device_reset` in `arm-smmu-v3.c`, and the stage-1 context as
//! `arm_smmu_make_s1_cd` / `arm_smmu_make_cdtable_ste`. Field positions were cross-checked
//! against QEMU 8.2.0's model (`hw/arm/smmuv3-internal.h`).
//!
//! What this driver does:
//! * **Stream table**: linear, covering the stream IDs of PCI bus 0 (256 entries). Every
//!   entry starts as *abort*: a device whose stream was never attached cannot reach memory.
//! * **Contexts**: one stage-1 context per attached stream, with its own ASID, one context
//!   descriptor (no substreams) and its own [`IoPageTable`]. Mapping and unmapping go
//!   through [`Smmu::map`] / [`Smmu::unmap`], which invalidate the SMMU's TLB before
//!   returning, so a page is never reused while the device can still reach it.
//! * **Command queue**: every batch ends with `CMD_SYNC`, and the driver waits for the SMMU
//!   to consume it. A command error stops the driver (fail closed): later operations
//!   report [`Error::Disabled`], and callers keep the affected memory rather than reuse it.
//! * **Event queue**: faults (a device touching memory it was not given) are reported by
//!   [`Smmu::drain_events`].
//!
//! Only coherent SMMUs (IDR0.COHACC) with AArch64 stage-1 tables and a 4 KiB granule are
//! driven: there is no cache maintenance for the tables and queues.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(test)]
mod model;
pub mod pagetable;

pub use pagetable::{Access, IoPageTable};

use mmio::Io;
use mmio::dma::{self, DmaAllocator, DmaMemory};

const IDR0: usize = 0x00;
const IDR1: usize = 0x04;
const IDR5: usize = 0x14;
const CR0: usize = 0x20;
const CR0ACK: usize = 0x24;
const CR1: usize = 0x28;
const CR2: usize = 0x2c;
const GBPA: usize = 0x44;
const IRQ_CTRL: usize = 0x50;
const IRQ_CTRLACK: usize = 0x54;
const GERROR: usize = 0x60;
const GERRORN: usize = 0x64;
const STRTAB_BASE: usize = 0x80;
const STRTAB_BASE_CFG: usize = 0x88;
const CMDQ_BASE: usize = 0x90;
const CMDQ_PROD: usize = 0x98;
const CMDQ_CONS: usize = 0x9c;
const EVTQ_BASE: usize = 0xa0;
/// In register page 1 (offset 64 KiB) when the region has one.
const EVTQ_PROD: usize = 0xa8;
const EVTQ_CONS: usize = 0xac;
const PAGE1: usize = 0x1_0000;

const IDR0_S1P: u32 = 1 << 1;
const IDR0_COHACC: u32 = 1 << 4;
const IDR0_ASID16: u32 = 1 << 12;
const IDR1_QUEUES_PRESET: u32 = 1 << 29;
const IDR1_TABLES_PRESET: u32 = 1 << 30;
const IDR5_GRAN4K: u32 = 1 << 4;

const CR0_SMMUEN: u32 = 1 << 0;
const CR0_EVTQEN: u32 = 1 << 2;
const CR0_CMDQEN: u32 = 1 << 3;
const CR2_RECINVSID: u32 = 1 << 1;
const CR2_PTM: u32 = 1 << 2;
const GBPA_ABORT: u32 = 1 << 20;
const GBPA_UPDATE: u32 = 1 << 31;
const IRQ_CTRL_GERROR_IRQEN: u32 = 1 << 0;
const IRQ_CTRL_EVTQ_IRQEN: u32 = 1 << 2;
pub const GERROR_CMDQ_ERR: u32 = 1 << 0;
pub const GERROR_EVTQ_ABT_ERR: u32 = 1 << 2;
/// Linux `GERROR_ERR_MASK`.
const GERROR_ERR_MASK: u32 = 0x1fd;

/// CR1 / STE / CD cacheability and shareability: write-back, inner shareable.
const SH_ISH: u64 = 3;
const CACHE_WB: u64 = 1;
const STE_CACHE_WBRA: u64 = 1;

const Q_BASE_RWA: u64 = 1 << 62;
const ADDR_MASK_51_5: u64 = 0x000f_ffff_ffff_ffe0;
const ADDR_MASK_51_6: u64 = 0x000f_ffff_ffff_ffc0;
const ADDR_MASK_51_4: u64 = 0x000f_ffff_ffff_fff0;
const Q_OVF: u32 = 1 << 31;
const CMDQ_CONS_ERR_SHIFT: u32 = 24;

const STE_SIZE: usize = 64;
const STE_V: u64 = 1;
const STE_CFG_ABORT: u64 = 0;
const STE_CFG_S1_TRANS: u64 = 5;
const STE_S1DSS_SSID0: u64 = 2;
const STE_S1STALLD: u64 = 1 << 27;

const CD_SIZE: usize = 64;
const CD_EPD1: u64 = 1 << 30;
const CD_V: u64 = 1 << 31;
const CD_AA64: u64 = 1 << 41;
const CD_R: u64 = 1 << 45;
const CD_A: u64 = 1 << 46;
const CD_ASET: u64 = 1 << 47;

const CMD_CFGI_STE: u64 = 0x03;
const CMD_CFGI_ALL: u64 = 0x04;
const CMD_CFGI_CD: u64 = 0x05;
const CMD_TLBI_NH_ASID: u64 = 0x11;
const CMD_TLBI_NH_VA: u64 = 0x12;
const CMD_TLBI_NSNH_ALL: u64 = 0x30;
const CMD_SYNC: u64 = 0x46;

/// Stream IDs covered by the stream table: PCI bus 0 (RID = device << 3 | function).
pub const STREAM_BITS: u32 = 8;
/// Queue sizes (log2 entries), capped by IDR1: 256 commands (4 KiB), 512 events (16 KiB).
/// A device that keeps touching memory it was not given records one event per access
/// (QEMU's virtio-blk writes a blocked 512-byte buffer back in 128 pieces), and a full queue
/// loses events.
const CMDQ_LOG2: u32 = 8;
const EVTQ_LOG2: u32 = 9;
/// Register polls before a step is declared stuck (QEMU completes them synchronously).
const POLLS: usize = 1_000_000;
/// Unmaps of more pages than this invalidate the whole ASID instead of page by page.
const TLBI_PAGES_MAX: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A required feature is missing (the text names it).
    Unsupported(&'static str),
    /// A register handshake did not complete (the text names it).
    Timeout(&'static str),
    /// The command queue stopped with this CMDQ_CONS.ERR code (1 = illegal command,
    /// 2 = abort on fetch).
    Command(u8),
    /// An earlier command error stopped the driver.
    Disabled,
    OutOfMemory,
    StreamOutOfRange(u32),
    AlreadyMapped(u64),
    /// Misaligned, or outside the input or output address range.
    BadAddress(u64),
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Error::Unsupported(what) | Error::Timeout(what) => what,
            Error::Command(_) => "command queue error",
            Error::Disabled => "SMMU stopped after a command error",
            Error::OutOfMemory => "out of memory for SMMU structures",
            Error::StreamOutOfRange(_) => "stream ID outside the stream table",
            Error::AlreadyMapped(_) => "IOVA already mapped",
            Error::BadAddress(_) => "address misaligned or out of range",
        }
    }
}

/// What the SMMU reported about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features {
    /// IDR1.SIDSIZE.
    pub sid_bits: u32,
    /// IDR5.OAS encoding (also the CD's IPS field): 0 = 32 bits … 4 = 44 bits, 5 = 48 bits.
    pub oas: u32,
    pub asid_bits: u32,
    /// IDR0.STALL_MODEL == 0: stalling faults supported, so STEs set S1STALLD.
    pub stalls: bool,
}

impl Features {
    pub fn oas_bits(&self) -> u32 {
        match self.oas {
            0 => 32,
            1 => 36,
            2 => 40,
            3 => 42,
            4 => 44,
            5 => 48,
            _ => 52,
        }
    }
}

/// One record from the event queue (32 bytes; fields as `EVTQ_*` in `arm-smmu-v3.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub id: u8,
    pub sid: u32,
    pub ssid: Option<u32>,
    /// The input address (IOVA) the device used.
    pub addr: u64,
    /// RnW: the access was a read.
    pub read: bool,
    pub raw: [u64; 4],
}

impl Event {
    /// Event names (SMMUv3 §7.3; numbering as QEMU's `SMMUEventType`).
    pub fn name(&self) -> &'static str {
        match self.id {
            0x01 => "F_UUT",
            0x02 => "C_BAD_STREAMID",
            0x03 => "F_STE_FETCH",
            0x04 => "C_BAD_STE",
            0x05 => "F_BAD_ATS_TREQ",
            0x06 => "F_STREAM_DISABLED",
            0x07 => "F_TRANS_FORBIDDEN",
            0x08 => "C_BAD_SUBSTREAMID",
            0x09 => "F_CD_FETCH",
            0x0a => "C_BAD_CD",
            0x0b => "F_WALK_EABT",
            0x10 => "F_TRANSLATION",
            0x11 => "F_ADDR_SIZE",
            0x12 => "F_ACCESS",
            0x13 => "F_PERMISSION",
            0x20 => "F_TLB_CONFLICT",
            0x21 => "F_CFG_CONFLICT",
            _ => "unknown event",
        }
    }

    fn decode(raw: [u64; 4]) -> Self {
        Self {
            id: raw[0] as u8,
            sid: (raw[0] >> 32) as u32,
            ssid: (raw[0] & 1 << 11 != 0).then_some((raw[0] >> 12) as u32 & 0xf_ffff),
            addr: raw[2],
            read: raw[1] & 1 << 35 != 0,
            raw,
        }
    }
}

/// An attached stream: its context descriptor and page table. Owned by the caller and
/// handed back to [`Smmu::detach`]; dropping it without detaching leaves the stream able to
/// reach whatever the table maps, so the caller must not.
pub struct Context<M: DmaMemory> {
    sid: u32,
    asid: u16,
    /// The context descriptor the stream table entry points to.
    cd: M,
    table: IoPageTable<M>,
}

impl<M: DmaMemory> Context<M> {
    pub fn sid(&self) -> u32 {
        self.sid
    }

    pub fn asid(&self) -> u16 {
        self.asid
    }

    pub fn table(&self) -> &IoPageTable<M> {
        &self.table
    }

    /// Bus address of the context descriptor.
    pub fn cd_address(&self) -> u64 {
        self.cd.bus_address()
    }
}

/// A command queue entry: two 64-bit words.
type Cmd = [u64; 2];

fn next(ptr: u32, log2: u32) -> u32 {
    (ptr + 1) & ((2 << log2) - 1)
}

pub struct Smmu<I: Io, M: DmaMemory> {
    io: I,
    page1: usize,
    features: Features,
    strtab: M,
    cmdq: M,
    cmdq_log2: u32,
    cmd_prod: u32,
    evtq: M,
    evtq_log2: u32,
    evt_cons: u32,
    broken: bool,
}

impl<I: Io, M: DmaMemory> Drop for Smmu<I, M> {
    /// Leaves the SMMU disabled with global bypass aborting, so no device reaches memory
    /// through tables that are about to be freed.
    fn drop(&mut self) {
        let _ = self.update_gbpa(GBPA_ABORT, 0);
        let _ = self.write_ack(CR0, CR0ACK, 0, "CR0");
    }
}

impl<I: Io, M: DmaMemory> Smmu<I, M> {
    /// Resets and enables the SMMU behind `io` (both 64 KiB register pages), with every
    /// stream aborting. The interrupt lines (event queue, global errors) are enabled; the
    /// caller routes them.
    pub fn new<A: DmaAllocator<Memory = M>>(io: I, alloc: &A) -> Result<Self, Error> {
        if io.size() < PAGE1 {
            return Err(Error::Unsupported("register region smaller than 64 KiB"));
        }
        let idr0 = io.read32(IDR0);
        let idr1 = io.read32(IDR1);
        let idr5 = io.read32(IDR5);
        if idr0 & IDR0_S1P == 0 {
            return Err(Error::Unsupported("no stage-1 translation"));
        }
        if (idr0 >> 2) & 3 < 2 {
            return Err(Error::Unsupported("no AArch64 translation tables"));
        }
        if idr0 & IDR0_COHACC == 0 {
            return Err(Error::Unsupported(
                "not coherent (cache maintenance not supported)",
            ));
        }
        if (idr0 >> 21) & 3 == 3 {
            return Err(Error::Unsupported("big-endian tables only"));
        }
        let stall_model = (idr0 >> 24) & 3;
        if stall_model == 2 {
            return Err(Error::Unsupported("stalls forced"));
        }
        if idr1 & (IDR1_TABLES_PRESET | IDR1_QUEUES_PRESET) != 0 {
            return Err(Error::Unsupported("fixed table or queue bases"));
        }
        if idr5 & IDR5_GRAN4K == 0 {
            return Err(Error::Unsupported("no 4 KiB granule"));
        }
        let features = Features {
            sid_bits: idr1 & 0x3f,
            oas: idr5 & 7,
            asid_bits: if idr0 & IDR0_ASID16 != 0 { 16 } else { 8 },
            stalls: stall_model == 0,
        };
        let strtab_log2 = STREAM_BITS.min(features.sid_bits);
        let cmdq_log2 = CMDQ_LOG2.min((idr1 >> 21) & 0x1f);
        let evtq_log2 = EVTQ_LOG2.min((idr1 >> 16) & 0x1f);
        // A linear stream table is aligned to its size; queues to theirs (at most a page).
        let strtab_size = STE_SIZE << strtab_log2;
        let strtab = alloc
            .alloc_aligned(strtab_size, strtab_size)
            .ok_or(Error::OutOfMemory)?;
        // Queues are aligned to their size (Linux: "Ensure DMA allocations are naturally
        // aligned").
        let cmdq = alloc
            .alloc_aligned(16 << cmdq_log2, 16 << cmdq_log2)
            .ok_or(Error::OutOfMemory)?;
        let evtq = alloc
            .alloc_aligned(32 << evtq_log2, 32 << evtq_log2)
            .ok_or(Error::OutOfMemory)?;
        let oas_limit = 1u64 << features.oas_bits();
        for buf in [&strtab, &cmdq, &evtq] {
            if buf.bus_address() + buf.size() as u64 > oas_limit {
                return Err(Error::BadAddress(buf.bus_address()));
            }
        }
        for sid in 0..1usize << strtab_log2 {
            strtab.write64(sid * STE_SIZE, STE_V | STE_CFG_ABORT << 1);
        }
        let mut smmu = Self {
            page1: if io.size() >= 2 * PAGE1 { PAGE1 } else { 0 },
            io,
            features,
            strtab,
            cmdq,
            cmdq_log2,
            cmd_prod: 0,
            evtq,
            evtq_log2,
            evt_cons: 0,
            broken: false,
        };
        smmu.reset(strtab_log2)?;
        Ok(smmu)
    }

    /// `arm_smmu_device_reset`: disable, program tables and queues, invalidate, enable.
    fn reset(&mut self, strtab_log2: u32) -> Result<(), Error> {
        if self.io.read32(CR0) & CR0_SMMUEN != 0 {
            self.update_gbpa(GBPA_ABORT, 0)?;
        }
        self.write_ack(CR0, CR0ACK, 0, "CR0 disable")?;
        let cr1 = (SH_ISH << 10 | CACHE_WB << 8 | CACHE_WB << 6)
            | (SH_ISH << 4 | CACHE_WB << 2 | CACHE_WB);
        self.io.write32(CR1, cr1 as u32);
        self.io.write32(CR2, CR2_PTM | CR2_RECINVSID);
        dma::wmb(); // initial STEs before the SMMU may fetch them
        self.io.write64(
            STRTAB_BASE,
            (self.strtab.bus_address() & ADDR_MASK_51_6) | Q_BASE_RWA,
        );
        self.io.write32(STRTAB_BASE_CFG, strtab_log2); // FMT = linear
        self.io.write64(
            CMDQ_BASE,
            Q_BASE_RWA | (self.cmdq.bus_address() & ADDR_MASK_51_5) | u64::from(self.cmdq_log2),
        );
        self.io.write32(CMDQ_PROD, 0);
        self.io.write32(CMDQ_CONS, 0);
        let mut enables = CR0_CMDQEN;
        self.write_ack(CR0, CR0ACK, enables, "command queue enable")?;
        self.submit(&[[CMD_CFGI_ALL, 31]])?;
        self.submit(&[[CMD_TLBI_NSNH_ALL, 0]])?;
        self.io.write64(
            EVTQ_BASE,
            Q_BASE_RWA | (self.evtq.bus_address() & ADDR_MASK_51_5) | u64::from(self.evtq_log2),
        );
        self.io.write32(self.page1 + EVTQ_PROD, 0);
        self.io.write32(self.page1 + EVTQ_CONS, 0);
        enables |= CR0_EVTQEN;
        self.write_ack(CR0, CR0ACK, enables, "event queue enable")?;
        self.write_ack(
            IRQ_CTRL,
            IRQ_CTRLACK,
            IRQ_CTRL_EVTQ_IRQEN | IRQ_CTRL_GERROR_IRQEN,
            "IRQ_CTRL",
        )?;
        enables |= CR0_SMMUEN;
        self.write_ack(CR0, CR0ACK, enables, "SMMU enable")
    }

    fn write_ack(
        &self,
        reg: usize,
        ack: usize,
        value: u32,
        what: &'static str,
    ) -> Result<(), Error> {
        self.io.write32(reg, value);
        if (0..POLLS).any(|_| self.io.read32(ack) == value) {
            Ok(())
        } else {
            Err(Error::Timeout(what))
        }
    }

    /// GBPA updates complete when UPDATE reads back clear (`arm_smmu_update_gbpa`).
    fn update_gbpa(&self, set: u32, clear: u32) -> Result<(), Error> {
        let idle = || {
            (0..POLLS).find_map(|_| {
                let v = self.io.read32(GBPA);
                (v & GBPA_UPDATE == 0).then_some(v)
            })
        };
        let value = idle().ok_or(Error::Timeout("GBPA"))?;
        self.io.write32(GBPA, (value & !clear) | set | GBPA_UPDATE);
        idle().map(|_| ()).ok_or(Error::Timeout("GBPA"))
    }

    pub fn features(&self) -> Features {
        self.features
    }

    /// Stream IDs below this have an entry in the stream table.
    pub fn streams(&self) -> u32 {
        1 << STREAM_BITS.min(self.features.sid_bits)
    }

    /// Queues `cmds` followed by CMD_SYNC and waits until the SMMU has consumed them.
    fn submit(&mut self, cmds: &[Cmd]) -> Result<(), Error> {
        if self.broken {
            return Err(Error::Disabled);
        }
        let room = (1usize << self.cmdq_log2) - 1; // one slot for the sync
        for batch in cmds.chunks(room) {
            for cmd in batch.iter().chain(&[[CMD_SYNC, 0]]) {
                let slot = (self.cmd_prod & ((1 << self.cmdq_log2) - 1)) as usize * 16;
                self.cmdq.write64(slot, cmd[0]);
                self.cmdq.write64(slot + 8, cmd[1]);
                self.cmd_prod = next(self.cmd_prod, self.cmdq_log2);
            }
            // Commands (and any table or STE updates before them) before the doorbell.
            dma::wmb();
            self.io.write32(CMDQ_PROD, self.cmd_prod);
            self.wait_consumed()?;
        }
        Ok(())
    }

    fn wait_consumed(&mut self) -> Result<(), Error> {
        let mask = (2 << self.cmdq_log2) - 1;
        for _ in 0..POLLS {
            let cons = self.io.read32(CMDQ_CONS);
            let gerror = self.io.read32(GERROR) ^ self.io.read32(GERRORN);
            if gerror & GERROR_CMDQ_ERR != 0 {
                self.broken = true;
                return Err(Error::Command(((cons >> CMDQ_CONS_ERR_SHIFT) & 0x7f) as u8));
            }
            if cons & mask == self.cmd_prod {
                return Ok(());
            }
        }
        self.broken = true;
        Err(Error::Timeout("command queue"))
    }

    fn ste_offset(&self, sid: u32) -> Result<usize, Error> {
        if sid >= self.streams() {
            return Err(Error::StreamOutOfRange(sid));
        }
        Ok(sid as usize * STE_SIZE)
    }

    /// Gives stream `sid` a stage-1 context with address space `asid` and an empty page
    /// table: from now on the device behind it reaches exactly what [`Self::map`] maps.
    pub fn attach<A: DmaAllocator<Memory = M>>(
        &mut self,
        alloc: &A,
        sid: u32,
        asid: u16,
    ) -> Result<Context<M>, Error> {
        if self.broken {
            return Err(Error::Disabled);
        }
        let ste = self.ste_offset(sid)?;
        if u32::from(asid) >> self.features.asid_bits != 0 {
            return Err(Error::Unsupported("ASID wider than the SMMU supports"));
        }
        let cd = alloc.alloc(CD_SIZE).ok_or(Error::OutOfMemory)?;
        let table = IoPageTable::new(alloc)?;
        // Context descriptor (`arm_smmu_make_s1_cd`): TTB0 and MAIR first, then word 0 with V.
        cd.write64(8, table.root() & ADDR_MASK_51_4);
        cd.write64(24, pagetable::MAIR);
        dma::wmb();
        cd.write64(
            0,
            pagetable::T0SZ // TG0 (bits 7:6) = 0: 4 KiB granule
                | CACHE_WB << 8
                | CACHE_WB << 10
                | SH_ISH << 12
                | CD_EPD1
                | CD_V
                | u64::from(self.features.oas) << 32
                | CD_AA64
                | CD_R
                | CD_A
                | CD_ASET
                | u64::from(asid) << 48,
        );
        // Stream table entry (`arm_smmu_make_cdtable_ste`). The entry is currently abort,
        // which uses only word 0, so words 1–7 are written first and word 0 last, in one
        // 64-bit store: the entry is never seen half-written.
        let mut word1 = STE_S1DSS_SSID0 | STE_CACHE_WBRA << 2 | STE_CACHE_WBRA << 4 | SH_ISH << 6; // STRW = 0: non-secure EL1
        if self.features.stalls {
            word1 |= STE_S1STALLD;
        }
        self.strtab.write64(ste + 8, word1);
        for w in 2..8 {
            self.strtab.write64(ste + 8 * w, 0);
        }
        self.submit(&[cfgi_ste(sid)])?;
        self.strtab.write64(
            ste,
            STE_V | STE_CFG_S1_TRANS << 1 | (cd.bus_address() & ADDR_MASK_51_6),
        );
        self.submit(&[cfgi_cd(sid), cfgi_ste(sid)])?;
        Ok(Context {
            sid,
            asid,
            cd,
            table,
        })
    }

    /// Cuts the stream off (its entry back to abort), invalidates the context's cached
    /// configuration and translations, and frees its tables. On a command error the context
    /// is handed back: the device may still reach what it maps, so the caller must keep it
    /// (and the memory it maps) forever.
    pub fn detach(&mut self, ctx: Context<M>) -> Result<(), (Error, Context<M>)> {
        let ste = match self.ste_offset(ctx.sid) {
            Ok(s) => s,
            Err(e) => return Err((e, ctx)),
        };
        if self.broken {
            return Err((Error::Disabled, ctx));
        }
        self.strtab.write64(ste, STE_V | STE_CFG_ABORT << 1);
        match self.submit(&[cfgi_ste(ctx.sid), tlbi_asid(ctx.asid)]) {
            Ok(()) => Ok(()),
            Err(e) => Err((e, ctx)),
        }
    }

    /// Maps `pages` pages from `iova` to `phys` in `ctx`. On failure nothing stays mapped.
    pub fn map<A: DmaAllocator<Memory = M>>(
        &mut self,
        ctx: &mut Context<M>,
        alloc: &A,
        iova: u64,
        phys: u64,
        pages: usize,
        access: Access,
    ) -> Result<(), Error> {
        if self.broken {
            return Err(Error::Disabled);
        }
        if phys + (pages as u64) * pagetable::PAGE_SIZE > 1 << self.features.oas_bits() {
            return Err(Error::BadAddress(phys));
        }
        for i in 0..pages as u64 {
            let off = i * pagetable::PAGE_SIZE;
            if let Err(e) = ctx.table.map(alloc, iova + off, phys + off, access) {
                for j in 0..i {
                    ctx.table.unmap(iova + j * pagetable::PAGE_SIZE);
                }
                // Nothing was handed to the device yet: no invalidation needed.
                return Err(e);
            }
        }
        // New descriptors visible before the caller gives the IOVA to the device.
        dma::wmb();
        Ok(())
    }

    /// Unmaps `pages` pages from `iova` and invalidates them in the SMMU's TLB. Only after
    /// `Ok` may the memory be reused: on an error the device may still reach it.
    pub fn unmap(&mut self, ctx: &mut Context<M>, iova: u64, pages: usize) -> Result<(), Error> {
        for i in 0..pages as u64 {
            ctx.table.unmap(iova + i * pagetable::PAGE_SIZE);
        }
        if pages > TLBI_PAGES_MAX {
            return self.submit(&[tlbi_asid(ctx.asid)]);
        }
        let mut cmds = [[0u64; 2]; TLBI_PAGES_MAX];
        for (i, cmd) in cmds.iter_mut().take(pages).enumerate() {
            *cmd = tlbi_va(ctx.asid, iova + i as u64 * pagetable::PAGE_SIZE);
        }
        self.submit(&cmds[..pages])
    }

    /// Passes every new event record to `sink` and acknowledges them. Returns the number of
    /// records and whether the queue overflowed (records were lost) since the last call.
    pub fn drain_events(&mut self, mut sink: impl FnMut(Event)) -> (usize, bool) {
        let mask = (2 << self.evtq_log2) - 1;
        let prod = self.io.read32(self.page1 + EVTQ_PROD);
        let overflow = (prod ^ self.evt_cons) & Q_OVF != 0;
        let mut n = 0;
        // Bounded: at most one queue's worth per call.
        while (self.evt_cons & mask) != (prod & mask) && n < 1 << self.evtq_log2 {
            dma::rmb(); // the record after the index that covers it
            let slot = (self.evt_cons & ((1 << self.evtq_log2) - 1)) as usize * 32;
            let raw = [0, 8, 16, 24].map(|w| self.evtq.read64(slot + w));
            sink(Event::decode(raw));
            n += 1;
            self.evt_cons = (self.evt_cons & Q_OVF) | next(self.evt_cons & mask, self.evtq_log2);
        }
        // Mirroring PROD's overflow flag acknowledges an overflow.
        self.evt_cons = (prod & Q_OVF) | (self.evt_cons & mask);
        self.io.write32(self.page1 + EVTQ_CONS, self.evt_cons);
        (n, overflow)
    }

    /// Global errors that became active since the last call (GERROR bits: [`GERROR_CMDQ_ERR`],
    /// [`GERROR_EVTQ_ABT_ERR`] (an event could not be written; QEMU 8.2 also raises it when
    /// the event queue is full, `smmuv3_record_event`), …), acknowledged.
    pub fn global_errors(&mut self) -> u32 {
        let gerror = self.io.read32(GERROR);
        let active = (gerror ^ self.io.read32(GERRORN)) & GERROR_ERR_MASK;
        if active != 0 {
            self.io.write32(GERRORN, gerror);
        }
        active
    }

    /// Whether a command error has stopped the driver.
    pub fn is_broken(&self) -> bool {
        self.broken
    }
}

fn cfgi_ste(sid: u32) -> Cmd {
    [CMD_CFGI_STE | u64::from(sid) << 32, 1]
}

fn cfgi_cd(sid: u32) -> Cmd {
    [CMD_CFGI_CD | u64::from(sid) << 32, 1] // SSID 0, leaf
}

fn tlbi_asid(asid: u16) -> Cmd {
    [CMD_TLBI_NH_ASID | u64::from(asid) << 48, 0]
}

fn tlbi_va(asid: u16, iova: u64) -> Cmd {
    [CMD_TLBI_NH_VA | u64::from(asid) << 48, 1 | (iova & !0xfff)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use mmio::mock::{MockDma, MockIo};

    type TestSmmu<'a> = Smmu<&'a MockIo, MockDma>;

    const IOVA: u64 = 0x10_0000_0000;

    fn enabled(model: &Model) -> TestSmmu<'_> {
        Smmu::new(&model.io, &model.ram).unwrap()
    }

    #[test]
    fn reset_enables_with_every_stream_aborting() {
        let model = Model::qemu();
        let smmu = enabled(&model);
        assert_eq!(
            model.io.get(CR0) as u32,
            CR0_CMDQEN | CR0_EVTQEN | CR0_SMMUEN
        );
        assert_eq!(model.io.get(STRTAB_BASE_CFG), 8, "linear, 256 streams");
        assert_eq!(
            model.io.get(STRTAB_BASE) % (256 * 64),
            Q_BASE_RWA % (256 * 64)
        );
        assert_eq!(
            model.io.get(IRQ_CTRL) as u32,
            IRQ_CTRL_EVTQ_IRQEN | IRQ_CTRL_GERROR_IRQEN
        );
        assert_eq!(model.executed(), [0x04, 0x46, 0x30, 0x46]);
        assert_eq!(smmu.features().oas_bits(), 44);
        assert_eq!(smmu.features().asid_bits, 16);
        assert!(!smmu.features().stalls);
        for sid in [0, 8, 255] {
            assert_eq!(model.translate(sid, IOVA, false), Err(STE_ABORT));
        }
        assert_eq!(model.translate(256, IOVA, false), Err(C_BAD_STREAMID));
    }

    #[test]
    fn a_stream_reaches_only_what_its_context_maps() {
        let model = Model::qemu();
        let mut smmu = enabled(&model);
        let buf = model.ram.alloc(2 * 4096).unwrap();
        let phys = buf.bus_address();
        let mut disk = smmu.attach(&model.ram, 8, 1).unwrap();
        smmu.map(&mut disk, &model.ram, IOVA, phys, 2, Access::ReadWrite)
            .unwrap();
        assert_eq!(model.translate(8, IOVA + 0x1234, true), Ok(phys + 0x1234));
        assert_eq!(model.translate(8, IOVA + 0x2000, false), Err(F_TRANSLATION));
        // Another stream, with its own context: the disk's IOVA means nothing there.
        let mut gpu = smmu.attach(&model.ram, 16, 2).unwrap();
        assert_eq!(model.translate(16, IOVA, false), Err(F_TRANSLATION));
        smmu.map(
            &mut gpu,
            &model.ram,
            IOVA + 0x10_0000,
            phys,
            1,
            Access::ReadOnly,
        )
        .unwrap();
        assert_eq!(model.translate(16, IOVA + 0x10_0000, false), Ok(phys));
        assert_eq!(
            model.translate(16, IOVA + 0x10_0000, true),
            Err(F_PERMISSION)
        );
        assert_eq!(
            model.translate(24, IOVA, false),
            Err(STE_ABORT),
            "never attached"
        );
        assert_eq!(disk.table().mapped_pages(), 2);
    }

    #[test]
    fn unmapping_invalidates_cached_translations() {
        let model = Model::qemu();
        let mut smmu = enabled(&model);
        let mut ctx = smmu.attach(&model.ram, 8, 1).unwrap();
        let phys = model.ram.alloc(64 * 4096).unwrap().bus_address();
        smmu.map(&mut ctx, &model.ram, IOVA, phys, 64, Access::ReadWrite)
            .unwrap();
        // Fill the model's TLB, then unmap a few pages (by address) and the rest (by ASID).
        for page in 0..64 {
            assert!(model.translate(8, IOVA + page * 4096, true).is_ok());
        }
        smmu.unmap(&mut ctx, IOVA, 2).unwrap();
        assert_eq!(model.translate(8, IOVA, false), Err(F_TRANSLATION));
        assert_eq!(model.translate(8, IOVA + 4096, false), Err(F_TRANSLATION));
        assert!(
            model.translate(8, IOVA + 2 * 4096, false).is_ok(),
            "still mapped"
        );
        smmu.unmap(&mut ctx, IOVA + 2 * 4096, 62).unwrap();
        assert_eq!(
            model.translate(8, IOVA + 63 * 4096, false),
            Err(F_TRANSLATION)
        );
        assert!(model.executed().contains(&0x12), "TLBI_NH_VA");
        assert!(model.executed().contains(&0x11), "TLBI_NH_ASID");
        assert_eq!(ctx.table().mapped_pages(), 0);
    }

    #[test]
    fn detaching_cuts_the_stream_off() {
        let model = Model::qemu();
        let mut smmu = enabled(&model);
        let mut ctx = smmu.attach(&model.ram, 8, 1).unwrap();
        let phys = model.ram.alloc(4096).unwrap().bus_address();
        smmu.map(&mut ctx, &model.ram, IOVA, phys, 1, Access::ReadWrite)
            .unwrap();
        assert_eq!(model.translate(8, IOVA, true), Ok(phys)); // cached now
        smmu.detach(ctx).map_err(|(e, _)| e).unwrap();
        assert_eq!(model.translate(8, IOVA, true), Err(STE_ABORT));
        // The stream can be attached again, with a fresh context.
        let ctx = smmu.attach(&model.ram, 8, 3).unwrap();
        assert_eq!(model.translate(8, IOVA, true), Err(F_TRANSLATION));
        assert_eq!(ctx.asid(), 3);
    }

    #[test]
    fn a_command_error_stops_the_driver() {
        let model = Model::qemu();
        let mut smmu = enabled(&model);
        let mut ctx = smmu.attach(&model.ram, 8, 1).unwrap();
        let phys = model.ram.alloc(4096).unwrap().bus_address();
        smmu.map(&mut ctx, &model.ram, IOVA, phys, 1, Access::ReadWrite)
            .unwrap();
        model.fail_opcode(0x12);
        assert_eq!(smmu.unmap(&mut ctx, IOVA, 1), Err(Error::Command(1)));
        assert!(smmu.is_broken());
        assert_eq!(
            smmu.map(&mut ctx, &model.ram, IOVA, phys, 1, Access::ReadWrite),
            Err(Error::Disabled)
        );
        let (e, ctx) = smmu.detach(ctx).unwrap_err();
        assert_eq!(e, Error::Disabled);
        assert_eq!(ctx.sid(), 8, "handed back to be kept");
        assert_eq!(smmu.global_errors(), GERROR_CMDQ_ERR);
        assert_eq!(smmu.global_errors(), 0, "acknowledged");
    }

    #[test]
    fn events_are_decoded_and_acknowledged() {
        let model = Model::qemu();
        let mut smmu = enabled(&model);
        // F_TRANSLATION by stream 8, a write (RnW = 0) to IOVA, then a read by stream 16.
        model.push_event([0x10 | 8 << 32, 0, IOVA + 0x40, 0]);
        model.push_event([0x10 | 16 << 32, 1 << 35, 0x1234, 0]);
        let mut seen = Vec::new();
        assert_eq!(smmu.drain_events(|e| seen.push(e)), (2, false));
        assert_eq!(
            (seen[0].name(), seen[0].sid, seen[0].addr),
            ("F_TRANSLATION", 8, IOVA + 0x40)
        );
        assert!(!seen[0].read && seen[1].read);
        assert_eq!(seen[0].ssid, None);
        assert_eq!(model.io.get(0x1_00ac), 2, "EVTQ_CONS in page 1");
        assert_eq!(smmu.drain_events(|_| panic!("no new events")), (0, false));
        // The SMMU flags an overflow by toggling PROD's bit 31; mirroring it acknowledges.
        model.set_event_prod(2 | 1 << 31);
        assert_eq!(smmu.drain_events(|_| {}), (0, true));
        assert_eq!(model.io.get(0x1_00ac), 2 | 1 << 31);
        assert_eq!(smmu.drain_events(|_| {}), (0, false));
    }

    #[test]
    fn unsupported_smmus_are_refused() {
        for (idr0, why) in [
            (
                QEMU_IDR0 & !(1 << 4),
                "not coherent (cache maintenance not supported)",
            ),
            (QEMU_IDR0 & !(1 << 1), "no stage-1 translation"),
            (QEMU_IDR0 & !(3 << 24) | 2 << 24, "stalls forced"),
        ] {
            let model = Model::new(idr0, QEMU_IDR1, QEMU_IDR5);
            let r: Result<TestSmmu, _> = Smmu::new(&model.io, &model.ram);
            assert_eq!(r.err(), Some(Error::Unsupported(why)));
        }
        let model = Model::new(QEMU_IDR0, QEMU_IDR1, 4);
        let r: Result<TestSmmu, _> = Smmu::new(&model.io, &model.ram);
        assert_eq!(r.err(), Some(Error::Unsupported("no 4 KiB granule")));
    }

    #[test]
    fn streams_outside_the_table_and_stall_capable_smmus() {
        let model = Model::new(QEMU_IDR0 & !(3 << 24), QEMU_IDR1, QEMU_IDR5);
        let mut smmu = enabled(&model);
        assert!(smmu.features().stalls);
        assert_eq!(
            smmu.attach(&model.ram, 256, 1).err().map(|e| e.as_str()),
            Some("stream ID outside the stream table")
        );
        let ctx = smmu.attach(&model.ram, 1, 1).unwrap();
        let ste1 = model
            .ram
            .read_u64((model.io.get(STRTAB_BASE) & ADDR_MASK_51_6) + 64 + 8);
        assert_ne!(ste1 & STE_S1STALLD, 0, "S1STALLD when stalls are possible");
        drop(ctx);
    }

    #[test]
    fn dropping_the_driver_leaves_the_smmu_aborting() {
        let model = Model::qemu();
        let smmu = enabled(&model);
        drop(smmu);
        assert_eq!(model.io.get(CR0), 0);
        assert_ne!(model.io.get(GBPA) as u32 & GBPA_ABORT, 0);
    }
}
