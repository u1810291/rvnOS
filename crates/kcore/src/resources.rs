//! Issues MMIO capabilities. Every [`MmioRegion`] in the kernel comes from [`claim_mmio`], which
//! refuses ranges that overlap RAM or an earlier claim. This is what makes `MmioRegion`'s
//! "exclusive" contract hold.
//!
//! Register regions are described by physical address; `mmio` adds the kernel's linear-map
//! offset on every access, so the same region works with the early tables and with the real ones. Claims made before `mm::enable` are mapped as
//! Device memory when the tables are built; later claims are mapped here, on demand.

use mmio::{Io, MmioRegion};

use crate::sync::IrqCell;

const MAX_CLAIMS: usize = 256;
const MAX_RAM: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimError {
    Empty,
    AddressOverflow,
    OverlapsRam,
    AlreadyClaimed,
    TableFull,
    /// The range could not be mapped (out of page-table frames, or conflicts with a mapping).
    MapFailed,
}

#[derive(Clone, Copy)]
struct Range {
    start: u64,
    end: u64,
}

impl Range {
    fn overlaps(&self, other: &Range) -> bool {
        self.start < other.end && other.start < self.end
    }
}

struct Registry {
    ram: [Range; MAX_RAM],
    ram_len: usize,
    claims: [Range; MAX_CLAIMS],
    claims_len: usize,
}

const EMPTY: Range = Range { start: 0, end: 0 };

static REGISTRY: IrqCell<Registry> = IrqCell::new(Registry {
    ram: [EMPTY; MAX_RAM],
    ram_len: 0,
    claims: [EMPTY; MAX_CLAIMS],
    claims_len: 0,
});

fn range(base: u64, size: u64) -> Result<Range, ClaimError> {
    if size == 0 {
        return Err(ClaimError::Empty);
    }
    let end = base.checked_add(size).ok_or(ClaimError::AddressOverflow)?;
    if usize::try_from(end).is_err() {
        return Err(ClaimError::AddressOverflow);
    }
    Ok(Range { start: base, end })
}

/// Records a RAM range (from the DT). MMIO claims overlapping it are refused.
pub fn add_ram(base: u64, size: u64) -> Result<(), ClaimError> {
    let r = range(base, size)?;
    REGISTRY.with(|reg| {
        let slot = reg.ram.get_mut(reg.ram_len).ok_or(ClaimError::TableFull)?;
        *slot = r;
        reg.ram_len += 1;
        Ok(())
    })
}

/// Claims `base..base + size` as device registers for exactly one owner.
pub fn claim_mmio(base: u64, size: u64) -> Result<MmioRegion, ClaimError> {
    let r = range(base, size)?;
    REGISTRY.with(|reg| {
        if reg.ram[..reg.ram_len].iter().any(|ram| ram.overlaps(&r)) {
            return Err(ClaimError::OverlapsRam);
        }
        if reg.claims[..reg.claims_len].iter().any(|c| c.overlaps(&r)) {
            return Err(ClaimError::AlreadyClaimed);
        }
        let slot = reg
            .claims
            .get_mut(reg.claims_len)
            .ok_or(ClaimError::TableFull)?;
        *slot = r;
        reg.claims_len += 1;
        Ok(())
    })?;
    if crate::mm::map_device(mm::range::PhysRange {
        start: r.start,
        end: r.end,
    })
    .is_err()
    {
        release(r);
        return Err(ClaimError::MapFailed);
    }
    // SAFETY: the range is accessible at this physical address through the linear map (early
    // device block, or mapped as Device memory just above); it is not RAM the kernel knows about, and the registry has recorded
    // it as owned by this region alone, so no other MmioRegion covers any byte of it.
    Ok(unsafe { MmioRegion::new(r.start as usize, size as usize) })
}

/// Forgets the claim on exactly `r`.
fn release(r: Range) {
    REGISTRY.with(|reg| {
        let n = reg.claims_len;
        if let Some(i) = reg.claims[..n]
            .iter()
            .position(|c| c.start == r.start && c.end == r.end)
        {
            reg.claims.swap(i, n - 1);
            reg.claims_len -= 1;
        }
    });
}

/// Device registers that go back to the pool when dropped, for drivers that can be removed.
/// The region never leaves this type (only `Io` access is offered), so nothing can reach the
/// registers after the claim is given up. The mapping stays: claiming the same range again
/// finds it in place.
pub struct OwnedMmio {
    region: MmioRegion,
    claim: Range,
}

/// [`claim_mmio`], released again when the result is dropped.
pub fn claim_owned(base: u64, size: u64) -> Result<OwnedMmio, ClaimError> {
    let claim = range(base, size)?;
    Ok(OwnedMmio {
        region: claim_mmio(base, size)?,
        claim,
    })
}

impl Drop for OwnedMmio {
    fn drop(&mut self) {
        release(self.claim);
    }
}

impl Io for OwnedMmio {
    fn size(&self) -> usize {
        self.region.size()
    }
    #[inline]
    fn read8(&self, offset: usize) -> u8 {
        self.region.read8(offset)
    }
    #[inline]
    fn write8(&self, offset: usize, value: u8) {
        self.region.write8(offset, value)
    }
    #[inline]
    fn read16(&self, offset: usize) -> u16 {
        self.region.read16(offset)
    }
    #[inline]
    fn write16(&self, offset: usize, value: u16) {
        self.region.write16(offset, value)
    }
    #[inline]
    fn read32(&self, offset: usize) -> u32 {
        self.region.read32(offset)
    }
    #[inline]
    fn write32(&self, offset: usize, value: u32) {
        self.region.write32(offset, value)
    }
    #[inline]
    fn read64(&self, offset: usize) -> u64 {
        self.region.read64(offset)
    }
    #[inline]
    fn write64(&self, offset: usize, value: u64) {
        self.region.write64(offset, value)
    }
}

/// Calls `f` with every claimed range (used to build the initial page tables).
pub(crate) fn for_each_claim(mut f: impl FnMut(mm::range::PhysRange)) {
    REGISTRY.with(|reg| {
        for c in &reg.claims[..reg.claims_len] {
            f(mm::range::PhysRange {
                start: c.start,
                end: c.end,
            });
        }
    });
}
