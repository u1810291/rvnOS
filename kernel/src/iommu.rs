//! DMA isolation: the Arm SMMUv3 in front of the PCIe host bridge (K8).
//!
//! Every PCI function the DT places behind the SMMU (`iommu-map`) gets its own **domain**: a
//! stage-1 context (its own ASID and page table) attached to its stream. Its driver's DMA
//! buffers are mapped into that domain only, at IOVAs from one global range that is never
//! reused, so an IOVA names exactly one buffer for the whole boot. A device can therefore
//! reach its own buffers and nothing else: no other device's buffers, no kernel memory, no
//! page tables. Streams never attached abort.
//!
//! Mappings live in the kernel-owned state here, not in the buffers:
//! * dropping a buffer unmaps it and invalidates the SMMU's TLB *before* its frames are
//!   freed;
//! * detaching a domain (device unbind) points the stream back at abort and invalidates its
//!   ASID, whatever buffers still exist; their frames are freed when they are dropped, by
//!   which time no translation reaches them;
//! * if the SMMU fails a command, nothing it might still translate to is ever freed: the
//!   affected buffers and contexts are leaked and counted.
//!
//! Faults (a device touching memory it was not given) arrive on the event queue interrupt
//! and are reported with the device's name; the kernel carries on.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::Arc;
use alloc::vec::Vec;

use devgraph::ProbeError;
use kcore::dma::{DmaBuffer, FrameDma};
use kcore::sync::{BootCell, IrqCell};
use mmio::MmioRegion;
use mmio::dma::DmaMemory;
use smmu_v3::{Access, Context, Smmu};

use crate::devices::Probe;

type Driver = Smmu<&'static MmioRegion, DmaBuffer>;

const PAGE: u64 = smmu_v3::pagetable::PAGE_SIZE;
/// First IOVA handed out: 64 GiB, above QEMU `virt`'s RAM, so a bus address is visibly not
/// a physical one.
pub const IOVA_BASE: u64 = 0x10_0000_0000;
const IOVA_END: u64 = 1 << smmu_v3::pagetable::IAS;
/// Faults remembered for reports (the count is exact).
const FAULT_LOG: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    pub sid: u32,
    pub iova: u64,
    pub read: bool,
    pub kind: &'static str,
}

struct Attached {
    ctx: Context<DmaBuffer>,
    generation: u64,
    label: Arc<str>,
}

struct State {
    smmu: Driver,
    contexts: BTreeMap<u32, Attached>,
    /// Streams with a device behind them (from PCI enumeration).
    present: BTreeSet<u32>,
    /// Contexts the SMMU could not be told to drop: kept, with what they map, forever.
    leaked: Vec<Context<DmaBuffer>>,
    leaked_pages: usize,
    next_iova: u64,
    next_asid: u16,
    free_asids: Vec<u16>,
    generation: u64,
    faults: u64,
    fault_log: Vec<Fault>,
    /// Counter ticks spent mapping and unmapping (tables plus SMMU commands).
    map_ticks: u64,
}

static REGS: BootCell<MmioRegion> = BootCell::new();
static PHANDLE: BootCell<u32> = BootCell::new();
static STATE: IrqCell<Option<State>> = IrqCell::new(None);

/// A device's attachment to the IOMMU. A plain handle: stale (every operation refused) once
/// detached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Domain {
    sid: u32,
    generation: u64,
}

pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    if REGS.get().is_some() {
        return Err(ProbeError::Failed("only one IOMMU is supported"));
    }
    let phandle = p
        .node
        .prop_u32("phandle")
        .ok_or(ProbeError::Failed("no phandle: no device can refer to it"))?;
    let regs = REGS.set(p.claim(0)?);
    let smmu = Smmu::new(regs, &FrameDma).map_err(|e| ProbeError::Failed(e.as_str()))?;
    let f = smmu.features();
    let streams = smmu.streams();
    STATE.with(|s| {
        *s = Some(State {
            smmu,
            contexts: BTreeMap::new(),
            present: BTreeSet::new(),
            leaked: Vec::new(),
            leaked_pages: 0,
            next_iova: IOVA_BASE,
            next_asid: 1,
            free_asids: Vec::new(),
            generation: 0,
            faults: 0,
            fault_log: Vec::new(),
            map_ticks: 0,
        })
    });
    PHANDLE.set(phandle);
    let names: Vec<&str> = p.node.prop_strings("interrupt-names").collect();
    for (name, handler) in [("eventq", on_event as fn()), ("gerror", on_gerror)] {
        let index = names
            .iter()
            .position(|n| *n == name)
            .ok_or(ProbeError::Failed("interrupt-names lacks eventq or gerror"))?;
        crate::interrupts::register_irq(p.node, index, handler)?;
    }
    kprintln!(
        "  iommu      : {} SMMUv3, stream table for {} streams, {}-bit output, {}-bit ASIDs; every stream aborts until attached",
        p.node.path(),
        streams,
        f.oas_bits(),
        f.asid_bits
    );
    Ok(())
}

/// Whether the IOMMU with this phandle is bound.
pub fn is_bound(phandle: u32) -> bool {
    PHANDLE.get() == Some(&phandle)
}

/// Records that a device sits behind stream `sid` (so [`attach_scratch`] never uses it).
pub fn note_stream(sid: u32) {
    STATE.with(|s| {
        if let Some(st) = s {
            st.present.insert(sid);
        }
    });
}

/// Why a domain could not be attached or detached. Contained: the device stays unbound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IommuError {
    /// The device's IOMMU has no driver bound.
    NotBound,
    /// No IOMMU state at all.
    NoIommu,
    StreamAttached,
    OutOfAsids,
    NoFreeStream,
    /// The domain is not (or no longer) attached.
    NotAttached,
    /// The SMMU driver refused.
    Smmu(smmu_v3::Error),
}

impl IommuError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NotBound => "the device's IOMMU is not bound",
            Self::NoIommu => "no IOMMU",
            Self::StreamAttached => "stream already attached",
            Self::OutOfAsids => "out of ASIDs",
            Self::NoFreeStream => "no free stream",
            Self::NotAttached => "domain not attached",
            Self::Smmu(e) => e.as_str(),
        }
    }
}

impl core::fmt::Display for IommuError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Gives stream `sid` (of the IOMMU `phandle`) an empty domain. `label` names the device in
/// fault reports.
pub fn attach(phandle: u32, sid: u32, label: Arc<str>) -> Result<Domain, IommuError> {
    if !is_bound(phandle) {
        return Err(IommuError::NotBound);
    }
    STATE.with(|s| {
        let st = s.as_mut().ok_or(IommuError::NoIommu)?;
        if st.contexts.contains_key(&sid) {
            return Err(IommuError::StreamAttached);
        }
        let asid = match st.free_asids.pop() {
            Some(a) => a,
            None => {
                let a = st.next_asid;
                st.next_asid = a.checked_add(1).ok_or(IommuError::OutOfAsids)?;
                a
            }
        };
        let ctx = match st.smmu.attach(&FrameDma, sid, asid) {
            Ok(ctx) => ctx,
            Err(e) => {
                st.free_asids.push(asid);
                return Err(IommuError::Smmu(e));
            }
        };
        st.generation += 1;
        let generation = st.generation;
        st.contexts.insert(
            sid,
            Attached {
                ctx,
                generation,
                label,
            },
        );
        Ok(Domain { sid, generation })
    })
}

/// A domain on a stream no device uses, for tests: memory mapped there is reachable by no
/// device at all.
pub fn attach_scratch() -> Result<Domain, IommuError> {
    let (phandle, sid) = STATE.with(|s| {
        let st = s.as_ref().ok_or(IommuError::NoIommu)?;
        let sid = (0..st.smmu.streams())
            .rev()
            .find(|sid| !st.present.contains(sid) && !st.contexts.contains_key(sid))
            .ok_or(IommuError::NoFreeStream)?;
        Ok::<_, IommuError>((*PHANDLE.get().ok_or(IommuError::NoIommu)?, sid))
    })?;
    attach(phandle, sid, "scratch (no device)".into())
}

/// Points the domain's stream back at abort and drops its context. Buffers still mapped in
/// it become unreachable by the device; their frames are freed when they are dropped.
pub fn detach(domain: Domain) -> Result<(), IommuError> {
    STATE.with(|s| {
        let st = s.as_mut().ok_or(IommuError::NoIommu)?;
        match st.contexts.get(&domain.sid) {
            Some(a) if a.generation == domain.generation => {}
            _ => return Err(IommuError::NotAttached),
        }
        let attached = st.contexts.remove(&domain.sid).expect("checked above");
        let asid = attached.ctx.asid();
        match st.smmu.detach(attached.ctx) {
            Ok(()) => {
                st.free_asids.push(asid);
                Ok(())
            }
            Err((e, ctx)) => {
                st.leaked_pages += ctx.table().mapped_pages();
                st.leaked.push(ctx);
                Err(IommuError::Smmu(e))
            }
        }
    })
}

impl Domain {
    pub fn stream(&self) -> u32 {
        self.sid
    }

    /// A zeroed buffer of `size` bytes, mapped read/write into this domain at a fresh IOVA
    /// aligned to `align`.
    pub fn alloc(&self, size: usize, align: usize) -> Option<Mapped> {
        let buf = DmaBuffer::new_aligned(size, align)?;
        let pages = size.max(1).div_ceil(PAGE as usize);
        let iova = STATE.with(|s| {
            let State {
                smmu,
                contexts,
                next_iova,
                map_ticks,
                ..
            } = s.as_mut()?;
            let start = kcore::timer::counter();
            let attached = contexts
                .get_mut(&self.sid)
                .filter(|a| a.generation == self.generation)?;
            let iova = next_iova.checked_next_multiple_of((align as u64).max(PAGE))?;
            let end = iova.checked_add(pages as u64 * PAGE)?;
            if end > IOVA_END {
                return None;
            }
            smmu.map(
                &mut attached.ctx,
                &FrameDma,
                iova,
                buf.bus_address(),
                pages,
                Access::ReadWrite,
            )
            .ok()?;
            *map_ticks += kcore::timer::counter() - start;
            *next_iova = end;
            Some(iova)
        })?;
        Some(Mapped {
            buf: Some(buf),
            iova,
            pages,
            domain: *self,
        })
    }
}

/// A DMA buffer mapped into one domain. Dropping it unmaps it (and invalidates the SMMU's
/// TLB) before its frames are freed; if the SMMU cannot confirm that, the frames are leaked.
#[derive(Debug)]
pub struct Mapped {
    buf: Option<DmaBuffer>,
    iova: u64,
    pages: usize,
    domain: Domain,
}

impl Mapped {
    pub fn iova(&self) -> u64 {
        self.iova
    }

    pub fn memory(&self) -> &DmaBuffer {
        self.buf.as_ref().expect("present until drop")
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        let safe = STATE.with(|s| {
            let Some(State {
                smmu,
                contexts,
                leaked_pages,
                map_ticks,
                ..
            }) = s.as_mut()
            else {
                return false;
            };
            let start = kcore::timer::counter();
            let safe = match contexts
                .get_mut(&self.domain.sid)
                .filter(|a| a.generation == self.domain.generation)
            {
                Some(attached) => smmu.unmap(&mut attached.ctx, self.iova, self.pages).is_ok(),
                // Detached: the stream aborts and its ASID was invalidated, unless the SMMU
                // failed on the way (then it is broken).
                None => !smmu.is_broken(),
            };
            *map_ticks += kcore::timer::counter() - start;
            if !safe {
                *leaked_pages += self.pages;
            }
            safe
        });
        if !safe {
            core::mem::forget(self.buf.take());
        }
    }
}

/// Consecutive faults of one kind by one stream, reported as one line.
struct Burst {
    sid: u32,
    read: bool,
    kind: &'static str,
    first: u64,
    last: u64,
    count: u64,
}

fn report(b: &Burst, who: &str) {
    kprintln!(
        "iommu: blocked DMA by {who} (stream {:#x}): {} {}{} at IOVA {:#x}{}: {}",
        b.sid,
        b.count,
        if b.read { "read" } else { "write" },
        if b.count == 1 { "" } else { "s" },
        b.first,
        if b.count == 1 {
            alloc::string::String::new()
        } else {
            alloc::format!("..{:#x}", b.last)
        },
        b.kind
    );
}

fn on_event() {
    STATE.with(|s| {
        let Some(State {
            smmu,
            contexts,
            faults,
            fault_log,
            ..
        }) = s.as_mut()
        else {
            return;
        };
        let label = |sid: u32| {
            contexts
                .get(&sid)
                .map_or("no attached device", |a| &*a.label)
        };
        let mut burst: Option<Burst> = None;
        let (_, overflow) = smmu.drain_events(|e| {
            *faults += 1;
            let fault = Fault {
                sid: e.sid,
                iova: e.addr,
                read: e.read,
                kind: e.name(),
            };
            if fault_log.len() == FAULT_LOG {
                fault_log.remove(0);
            }
            fault_log.push(fault);
            match &mut burst {
                Some(b) if b.sid == e.sid && b.read == e.read && b.kind == fault.kind => {
                    b.count += 1;
                    b.last = e.addr;
                }
                _ => {
                    if let Some(b) = burst.take() {
                        report(&b, label(b.sid));
                    }
                    burst = Some(Burst {
                        sid: e.sid,
                        read: e.read,
                        kind: fault.kind,
                        first: e.addr,
                        last: e.addr,
                        count: 1,
                    });
                }
            }
        });
        if let Some(b) = burst {
            report(&b, label(b.sid));
        }
        if overflow {
            kprintln!("iommu: event queue overflowed; some faults were not recorded");
        }
    });
}

fn on_gerror() {
    let active = STATE.with(|s| s.as_mut().map_or(0, |st| st.smmu.global_errors()));
    if active & smmu_v3::GERROR_EVTQ_ABT_ERR != 0 {
        kprintln!("iommu: an event could not be recorded (event queue full); faults were lost");
    }
    if active & !smmu_v3::GERROR_EVTQ_ABT_ERR != 0 {
        kprintln!("iommu: global error {active:#x}");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub domains: usize,
    pub mapped_pages: usize,
    pub tables: usize,
    pub faults: u64,
    pub leaked_pages: usize,
    pub broken: bool,
    /// Time spent mapping and unmapping since boot.
    pub map_us: u64,
}

pub fn stats() -> Option<Stats> {
    STATE.with(|s| {
        let st = s.as_ref()?;
        Some(Stats {
            domains: st.contexts.len(),
            mapped_pages: st
                .contexts
                .values()
                .map(|a| a.ctx.table().mapped_pages())
                .sum(),
            tables: st.contexts.values().map(|a| a.ctx.table().tables()).sum(),
            faults: st.faults,
            leaked_pages: st.leaked_pages,
            broken: st.smmu.is_broken(),
            map_us: kcore::timer::ticks_to_us(st.map_ticks, kcore::timer::frequency()),
        })
    })
}

/// The faults recorded since boot, oldest first (at most the last few).
pub fn faults() -> Vec<Fault> {
    STATE.with(|s| {
        s.as_ref()
            .map(|st| st.fault_log.clone())
            .unwrap_or_default()
    })
}

/// Pages mapped in `domain` (0 once detached).
pub fn mapped_pages(domain: Domain) -> usize {
    STATE.with(|s| {
        s.as_ref()
            .and_then(|st| st.contexts.get(&domain.sid))
            .filter(|a| a.generation == domain.generation)
            .map_or(0, |a| a.ctx.table().mapped_pages())
    })
}
