//! Stage-1 I/O page tables in the VMSAv8-64 format, 4 KiB granule, 39-bit input addresses
//! (T0SZ = 25: three levels, the walk starts at level 1).
//!
//! Descriptor bits as Linux v6.12 `drivers/iommu/io-pgtable-arm.c` builds them for a
//! coherent stage-1 table (`ARM_64_LPAE_S1`):
//! * table descriptor: next-level address | 0b11;
//! * page descriptor (level 3): output address | 0b11 | AF (bit 10) | SH inner shareable
//!   (0b11 << 8) | AttrIndx 1 (`ARM_LPAE_MAIR_ATTR_IDX_CACHE`, Normal write-back) | nG
//!   (bit 11) | AP[1] unprivileged (bit 6) | AP[2] read-only (bit 7) when the device may only
//!   read | XN (bits 53–54: a device never executes from DMA memory).
//!
//! The tables live in DMA memory because the SMMU walks them; the bookkeeping (which table
//! sits where) is kept in driver memory and never read back from them.

use alloc::collections::BTreeMap;

use mmio::dma::{self, DmaAllocator, DmaMemory};

use crate::Error;

pub const PAGE_SIZE: u64 = 4096;
/// Input address bits (CD.T0SZ = 64 - IAS).
pub const IAS: u32 = 39;
pub const T0SZ: u64 = 64 - IAS as u64;
/// Largest output address this format can hold (bits 47:12 of a descriptor).
const OA_MASK: u64 = 0x0000_ffff_ffff_f000;

const ENTRIES: usize = 512;
const VALID_TABLE: u64 = 0b11;
const VALID_PAGE: u64 = 0b11;
const AF: u64 = 1 << 10;
const SH_INNER: u64 = 3 << 8;
const ATTR_IDX_CACHE: u64 = 1 << 2;
const NG: u64 = 1 << 11;
const AP_UNPRIV: u64 = 1 << 6;
const AP_RDONLY: u64 = 1 << 7;
const XN: u64 = 3 << 53;

/// MAIR for these tables (`arm_64_lpae_alloc_pgtable_s1`): index 0 Normal non-cacheable
/// (0x44), 1 Normal write-back read/write-allocate (0xff), 2 Device-nGnRE (0x04), 3 Normal
/// inner non-cacheable outer write-back (0xf4).
pub const MAIR: u64 = 0x44 | 0xff << 8 | 0x04 << 16 | 0xf4 << 24;

/// Device access rights for a mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    ReadWrite,
}

pub struct IoPageTable<M: DmaMemory> {
    /// Level-1 table: the context descriptor's TTB0.
    root: M,
    /// Lower-level tables by bus address.
    tables: BTreeMap<u64, M>,
    mapped: usize,
}

fn index(iova: u64, level: u32) -> usize {
    ((iova >> (12 + 9 * (3 - level))) & 0x1ff) as usize
}

impl<M: DmaMemory> IoPageTable<M> {
    pub fn new<A: DmaAllocator<Memory = M>>(alloc: &A) -> Result<Self, Error> {
        let root = alloc
            .alloc(ENTRIES * 8)
            .ok_or(Error::OutOfMemory)?;
        Ok(Self {
            root,
            tables: BTreeMap::new(),
            mapped: 0,
        })
    }

    /// Bus address of the level-1 table.
    pub fn root(&self) -> u64 {
        self.root.bus_address()
    }

    /// Pages currently mapped.
    pub fn mapped_pages(&self) -> usize {
        self.mapped
    }

    /// Tables in use (including the root).
    pub fn tables(&self) -> usize {
        1 + self.tables.len()
    }

    fn table(&self, addr: Option<u64>) -> &M {
        match addr {
            None => &self.root,
            Some(a) => &self.tables[&a],
        }
    }

    /// The level-3 table covering `iova` (creating missing tables when `create`).
    fn leaf_table<A: DmaAllocator<Memory = M>>(
        &mut self,
        iova: u64,
        alloc: Option<&A>,
    ) -> Result<Option<u64>, Error> {
        let mut table: Option<u64> = None;
        for level in 1..3 {
            let slot = index(iova, level) * 8;
            let desc = self.table(table).read64(slot);
            let next = if desc & 0b11 == VALID_TABLE {
                desc & OA_MASK
            } else {
                let Some(alloc) = alloc else {
                    return Ok(None);
                };
                let new = alloc.alloc(ENTRIES * 8).ok_or(Error::OutOfMemory)?;
                let addr = new.bus_address();
                if addr & !OA_MASK != 0 {
                    return Err(Error::BadAddress(addr));
                }
                self.tables.insert(addr, new);
                // The zeroed table must be visible before the descriptor that points to it.
                dma::wmb();
                self.table(table).write64(slot, addr | VALID_TABLE);
                addr
            };
            if !self.tables.contains_key(&next) {
                return Err(Error::BadAddress(next)); // a descriptor we did not write
            }
            table = Some(next);
        }
        Ok(table)
    }

    /// Maps the 4 KiB page at `iova` to `phys`. The caller makes the update visible to the
    /// SMMU (a barrier; no TLB invalidation is needed for a new mapping).
    pub fn map<A: DmaAllocator<Memory = M>>(
        &mut self,
        alloc: &A,
        iova: u64,
        phys: u64,
        access: Access,
    ) -> Result<(), Error> {
        if !iova.is_multiple_of(PAGE_SIZE) || iova >> IAS != 0 {
            return Err(Error::BadAddress(iova));
        }
        if !phys.is_multiple_of(PAGE_SIZE) || phys & !OA_MASK != 0 {
            return Err(Error::BadAddress(phys));
        }
        let leaf = self.leaf_table(iova, Some(alloc))?;
        let slot = index(iova, 3) * 8;
        let table = self.table(leaf);
        if table.read64(slot) & 1 != 0 {
            return Err(Error::AlreadyMapped(iova));
        }
        let mut pte = phys | VALID_PAGE | AF | SH_INNER | ATTR_IDX_CACHE | NG | AP_UNPRIV | XN;
        if access == Access::ReadOnly {
            pte |= AP_RDONLY;
        }
        table.write64(slot, pte);
        self.mapped += 1;
        Ok(())
    }

    /// Removes the mapping of the page at `iova`, returning the physical address it had.
    /// The SMMU may still hold it in its TLB: the caller invalidates before reusing the page.
    pub fn unmap(&mut self, iova: u64) -> Option<u64> {
        let leaf = self.leaf_table::<NoAlloc<M>>(iova, None).ok()??;
        let slot = index(iova, 3) * 8;
        let table = self.table(Some(leaf));
        let pte = table.read64(slot);
        if pte & 1 == 0 {
            return None;
        }
        table.write64(slot, 0);
        self.mapped -= 1;
        Some(pte & OA_MASK)
    }

    /// The physical address `iova` maps to (a software walk of the tables).
    pub fn lookup(&self, iova: u64) -> Option<u64> {
        let mut table: Option<u64> = None;
        for level in 1..3 {
            let desc = self.table(table).read64(index(iova, level) * 8);
            if desc & 0b11 != VALID_TABLE {
                return None;
            }
            table = Some(desc & OA_MASK);
            self.tables.get(&(desc & OA_MASK))?;
        }
        let pte = self.table(table).read64(index(iova, 3) * 8);
        (pte & 1 != 0).then_some((pte & OA_MASK) | (iova % PAGE_SIZE))
    }
}

/// Stands in for an allocator on walks that must not allocate.
struct NoAlloc<M>(core::marker::PhantomData<M>);

impl<M: DmaMemory> DmaAllocator for NoAlloc<M> {
    type Memory = M;
    fn alloc(&self, _: usize) -> Option<M> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::mock::MockRam;

    #[test]
    fn maps_walk_three_levels() {
        let ram = MockRam::new(64 * 4096);
        let mut pt = IoPageTable::new(&ram).unwrap();
        let iova = 0x10_0020_3000;
        pt.map(&ram, iova, 0x4000_5000, Access::ReadWrite).unwrap();
        assert_eq!(pt.tables(), 3, "root, level 2, level 3");
        assert_eq!(pt.lookup(iova + 0x10), Some(0x4000_5010));
        assert_eq!(pt.lookup(iova + PAGE_SIZE), None);
        // Device-side view: the level-1 descriptor points at the level-2 table.
        let l1 = ram.read_u64(pt.root() + 8 * index(iova, 1) as u64);
        assert_eq!(l1 & 0b11, 0b11);
        let l2 = ram.read_u64((l1 & OA_MASK) + 8 * index(iova, 2) as u64);
        let pte = ram.read_u64((l2 & OA_MASK) + 8 * index(iova, 3) as u64);
        assert_eq!(
            pte,
            0x4000_5000 | 0b11 | AF | SH_INNER | ATTR_IDX_CACHE | NG | AP_UNPRIV | XN
        );
        assert_eq!(
            pt.map(&ram, iova, 0x4000_6000, Access::ReadOnly),
            Err(Error::AlreadyMapped(iova))
        );
        assert_eq!(pt.unmap(iova), Some(0x4000_5000));
        assert_eq!(pt.unmap(iova), None);
        assert_eq!(pt.mapped_pages(), 0);
        pt.map(&ram, iova, 0x4000_6000, Access::ReadOnly).unwrap();
        let pte = ram.read_u64((l2 & OA_MASK) + 8 * index(iova, 3) as u64);
        assert_ne!(pte & AP_RDONLY, 0);
        assert_eq!(pt.tables(), 3, "tables are reused");
    }

    #[test]
    fn bad_addresses_are_refused() {
        let ram = MockRam::new(16 * 4096);
        let mut pt = IoPageTable::new(&ram).unwrap();
        for bad in [0x1001, 1 << IAS] {
            assert_eq!(
                pt.map(&ram, bad, 0x4000_0000, Access::ReadWrite),
                Err(Error::BadAddress(bad))
            );
        }
        assert_eq!(
            pt.map(&ram, 0, 1 << 48, Access::ReadWrite),
            Err(Error::BadAddress(1 << 48))
        );
        ram.fail_allocs_after(0);
        assert_eq!(
            pt.map(&ram, 0, 0x4000_0000, Access::ReadWrite),
            Err(Error::OutOfMemory)
        );
    }
}
