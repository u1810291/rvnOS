//! AArch64 stage 1 translation tables, 4 KiB granule, 48-bit VA, 4 levels (L0–L3).
//! Descriptor formats: Arm ARM, "VMSAv8-64 translation table format descriptors" (D8.3).
//!
//! The builder never edits memory directly: it goes through [`TableMemory`], which kcore
//! implements with physical pointers and tests implement with a map. Mapping is additive only:
//! it fills invalid entries and accepts identical re-mappings, and reports a conflict instead of
//! replacing a live entry (which would need break-before-make and TLB maintenance).
//! [`map_new`] is the all-or-nothing form: on failure it takes back what it wrote.

use crate::PAGE_SIZE;

pub const ENTRIES: usize = 512;
pub const VA_BITS: u32 = 48;
/// First address translated through TTBR1 (all of the top 16 bits set).
pub const UPPER_BASE: u64 = !0 << VA_BITS;

/// Whether `va` is a canonical 48-bit address of either half.
pub const fn is_canonical(va: u64) -> bool {
    va < 1 << VA_BITS || va >= UPPER_BASE
}

/// MAIR_EL1 value the descriptors assume: Attr0 = Normal, Inner/Outer Write-Back
/// Read/Write-Allocate (0xff); Attr1 = Device-nGnRE (0x04).
pub const MAIR_VALUE: u64 = 0x04_ff;
const ATTR_INDEX_NORMAL: u64 = 0 << 2;
const ATTR_INDEX_DEVICE: u64 = 1 << 2;
const ATTR_INDEX_MASK: u64 = 7 << 2;

const VALID: u64 = 1 << 0;
/// Bit 1: "table" at L0–L2, "page" at L3; clear = block (L1/L2).
const TABLE_OR_PAGE: u64 = 1 << 1;
/// AP[1]: EL0 may access (with AP[2] giving read-only for both ELs).
const AP_EL0: u64 = 1 << 6;
const AP_READ_ONLY: u64 = 1 << 7;
const SH_INNER: u64 = 3 << 8;
const AF: u64 = 1 << 10;
/// Not global: the TLB entry is tagged with the current ASID (user mappings).
const NG: u64 = 1 << 11;
const PXN: u64 = 1 << 53;
const UXN: u64 = 1 << 54;
const ADDR_MASK: u64 = 0x0000_ffff_ffff_f000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryType {
    Normal,
    Device,
}

/// Mapping attributes. Kernel mappings (`user: false`) are EL1-only, global, never
/// executable at EL0. User mappings (`user: true`) are EL0-accessible, tagged with the ASID
/// (not global), and never executable at EL1 (PXN), so the kernel cannot be tricked into
/// running user code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attributes {
    pub memory: MemoryType,
    pub writable: bool,
    pub executable: bool,
    pub user: bool,
}

impl Attributes {
    const fn new(memory: MemoryType, writable: bool, executable: bool, user: bool) -> Self {
        Self {
            memory,
            writable,
            executable,
            user,
        }
    }

    pub const KERNEL_TEXT: Self = Self::new(MemoryType::Normal, false, true, false);
    pub const KERNEL_RODATA: Self = Self::new(MemoryType::Normal, false, false, false);
    pub const KERNEL_DATA: Self = Self::new(MemoryType::Normal, true, false, false);
    pub const DEVICE: Self = Self::new(MemoryType::Device, true, false, false);
    pub const USER_TEXT: Self = Self::new(MemoryType::Normal, false, true, true);
    pub const USER_RODATA: Self = Self::new(MemoryType::Normal, false, false, true);
    pub const USER_DATA: Self = Self::new(MemoryType::Normal, true, false, true);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapError {
    Unaligned,
    OutOfRange,
    /// W^X: a mapping may be writable or executable, never both.
    WritableAndExecutable,
    ExecutableDevice,
    /// Device memory is never mapped into user space directly.
    UserDevice,
    OutOfTables,
    /// `va` is already mapped differently.
    Conflict {
        va: u64,
    },
}

/// Access to translation-table memory by physical address.
pub trait TableMemory {
    /// A new, zeroed table; returns its physical address (4 KiB aligned).
    fn alloc_table(&mut self) -> Option<u64>;
    fn read(&self, table: u64, index: usize) -> u64;
    fn write(&mut self, table: u64, index: usize, value: u64);
    /// Orders all memory written so far before every later [`Self::write`], as the other CPUs and
    /// their table walkers see it. Called before an entry makes a new table or page reachable:
    /// without it a walker could follow the entry and find what the frame held before, which may be
    /// another process's data, or be read as an entry.
    fn publish(&mut self);
}

const fn shift(level: usize) -> u32 {
    39 - 9 * level as u32
}

/// Bytes mapped by one entry at `level` (L1: 1 GiB, L2: 2 MiB, L3: 4 KiB).
pub const fn entry_size(level: usize) -> u64 {
    1 << shift(level)
}

fn index(va: u64, level: usize) -> usize {
    ((va >> shift(level)) & (ENTRIES as u64 - 1)) as usize
}

/// Leaf (block or page) descriptor.
pub fn leaf_descriptor(pa: u64, attrs: Attributes, level: usize) -> u64 {
    let mut d = (pa & ADDR_MASK) | VALID | AF;
    if level == 3 {
        d |= TABLE_OR_PAGE;
    }
    d |= match attrs.memory {
        MemoryType::Normal => ATTR_INDEX_NORMAL | SH_INNER,
        MemoryType::Device => ATTR_INDEX_DEVICE,
    };
    if !attrs.writable {
        d |= AP_READ_ONLY;
    }
    if attrs.user {
        // EL0 code: executable only at EL0 (if at all), never at EL1.
        d |= AP_EL0 | NG | PXN;
        if !attrs.executable {
            d |= UXN;
        }
    } else {
        d |= UXN;
        if !attrs.executable {
            d |= PXN;
        }
    }
    d
}

/// Inverse of [`leaf_descriptor`] for descriptors this module creates.
pub fn decode_leaf(d: u64) -> Attributes {
    let user = d & AP_EL0 != 0;
    Attributes {
        memory: if d & ATTR_INDEX_MASK == ATTR_INDEX_DEVICE {
            MemoryType::Device
        } else {
            MemoryType::Normal
        },
        writable: d & AP_READ_ONLY == 0,
        executable: if user { d & UXN == 0 } else { d & PXN == 0 },
        user,
    }
}

fn is_leaf(d: u64, level: usize) -> bool {
    d & VALID != 0 && (level == 3 || d & TABLE_OR_PAGE == 0)
}

pub fn new_root<M: TableMemory>(mem: &mut M) -> Result<u64, MapError> {
    mem.alloc_table().ok_or(MapError::OutOfTables)
}

/// Maps `va..va + size` to `pa..`, using 1 GiB / 2 MiB blocks where both addresses are aligned
/// and the remaining size allows. Returns the number of leaf entries written.
pub fn map<M: TableMemory>(
    mem: &mut M,
    root: u64,
    va: u64,
    pa: u64,
    size: u64,
    attrs: Attributes,
) -> Result<usize, MapError> {
    check_range(va, pa, size, attrs)?;
    mem.publish(); // what the caller wrote to the pages
    let mut written = 0;
    for (v, p, level) in pieces(va, pa, size) {
        if map_one(mem, root, v, p, level, attrs)? {
            written += 1;
        }
    }
    Ok(written)
}

/// [`map`] for a range that nothing maps yet, all or nothing. A range any leaf entry covers,
/// even identically, is a [`MapError::Conflict`] and nothing changes. A failure part way (out
/// of tables, or a table where a block would go) clears the leaf entries this call wrote; the
/// tables it added stay, owned by the caller's `mem`. Those entries were valid for a moment:
/// if a walker can use `root`, the caller must invalidate the TLB after an error.
pub fn map_new<M: TableMemory>(
    mem: &mut M,
    root: u64,
    va: u64,
    pa: u64,
    size: u64,
    attrs: Attributes,
) -> Result<usize, MapError> {
    check_range(va, pa, size, attrs)?;
    check_unmapped(mem, root, va, size)?;
    mem.publish(); // what the caller wrote to the pages
    let mut written = 0;
    for (v, p, level) in pieces(va, pa, size) {
        if let Err(e) = map_one(mem, root, v, p, level, attrs) {
            for (done, _, level) in pieces(va, pa, size).take_while(|&(done, ..)| done < v) {
                clear_leaf(mem, root, done, level);
            }
            return Err(e);
        }
        written += 1;
    }
    Ok(written)
}

/// The arguments [`map`] accepts.
fn check_range(va: u64, pa: u64, size: u64, attrs: Attributes) -> Result<(), MapError> {
    if !(va | pa | size).is_multiple_of(PAGE_SIZE) {
        return Err(MapError::Unaligned);
    }
    let end = va.checked_add(size).ok_or(MapError::OutOfRange)?;
    // Lower half (TTBR0): below 2^48. Upper half (TTBR1): 0xffff_0000_0000_0000 and up. A
    // range may not straddle the non-canonical hole between them.
    let in_range = if va >= UPPER_BASE {
        true
    } else {
        end <= 1 << VA_BITS
    };
    if !in_range
        || pa
            .checked_add(size)
            .is_none_or(|e| e > ADDR_MASK + PAGE_SIZE)
    {
        return Err(MapError::OutOfRange);
    }
    if attrs.writable && attrs.executable {
        return Err(MapError::WritableAndExecutable);
    }
    if attrs.executable && attrs.memory == MemoryType::Device {
        return Err(MapError::ExecutableDevice);
    }
    if attrs.user && attrs.memory == MemoryType::Device {
        return Err(MapError::UserDevice);
    }
    Ok(())
}

/// The leaf entries that map a checked range, in address order, as `(va, pa, level)`.
fn pieces(va: u64, pa: u64, size: u64) -> impl Iterator<Item = (u64, u64, usize)> {
    let mut offset = 0;
    core::iter::from_fn(move || {
        (offset < size).then(|| {
            let (v, p, left) = (va + offset, pa + offset, size - offset);
            let level = (1..=3)
                .find(|&l| (v | p) % entry_size(l) == 0 && left >= entry_size(l))
                .unwrap_or(3);
            offset += entry_size(level);
            (v, p, level)
        })
    })
}

/// [`MapError::Conflict`] if a leaf entry covers any part of a checked range.
fn check_unmapped<M: TableMemory>(mem: &M, root: u64, va: u64, size: u64) -> Result<(), MapError> {
    let mut v = va;
    while v - va < size {
        let (mut table, mut level) = (root, 0);
        // Down to the entry that decides `v`: a leaf, or a hole.
        loop {
            let e = mem.read(table, index(v, level));
            if e & VALID == 0 {
                break;
            }
            if is_leaf(e, level) {
                return Err(MapError::Conflict { va: v });
            }
            table = e & ADDR_MASK;
            level += 1;
        }
        // On past everything that entry covers (the last one of the upper half wraps).
        match (v & !(entry_size(level) - 1)).checked_add(entry_size(level)) {
            Some(next) => v = next,
            None => break,
        }
    }
    Ok(())
}

/// Clears the leaf entry at `level` for `va`, which [`map_one`] has just written.
fn clear_leaf<M: TableMemory>(mem: &mut M, root: u64, va: u64, level: usize) {
    let mut table = root;
    for l in 0..level {
        table = mem.read(table, index(va, l)) & ADDR_MASK;
    }
    mem.write(table, index(va, level), 0);
}

/// Returns whether a new entry was written (false: identical mapping already present).
fn map_one<M: TableMemory>(
    mem: &mut M,
    root: u64,
    va: u64,
    pa: u64,
    target: usize,
    attrs: Attributes,
) -> Result<bool, MapError> {
    let mut table = root;
    for level in 0..target {
        let i = index(va, level);
        let e = mem.read(table, i);
        if e & VALID == 0 {
            let next = mem.alloc_table().ok_or(MapError::OutOfTables)?;
            mem.publish();
            mem.write(table, i, next | TABLE_OR_PAGE | VALID);
            table = next;
        } else if !is_leaf(e, level) {
            table = e & ADDR_MASK;
        } else {
            // A larger block already covers `va`: fine only if it maps it the same way.
            let block_pa = (e & ADDR_MASK) & !(entry_size(level) - 1);
            let same = block_pa + (va & (entry_size(level) - 1)) == pa && decode_leaf(e) == attrs;
            return if same && level > 0 {
                Ok(false)
            } else {
                Err(MapError::Conflict { va })
            };
        }
    }
    let i = index(va, target);
    let new = leaf_descriptor(pa, attrs, target);
    match mem.read(table, i) {
        0 => {
            mem.write(table, i, new);
            Ok(true)
        }
        e if e == new => Ok(false),
        _ => Err(MapError::Conflict { va }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnmapError {
    /// `va` is not mapped.
    NotMapped,
    /// `va` lies inside a 2 MiB or 1 GiB block: removing one page would mean splitting it.
    InBlock,
    NotCanonical,
}

/// Removes the 4 KiB mapping at `va` (which must be a page, not part of a block) and returns the
/// physical address it mapped. The intermediate tables stay. The caller must invalidate the TLB
/// for `va` on every CPU before reusing the address or the frame.
pub fn unmap_page<M: TableMemory>(mem: &mut M, root: u64, va: u64) -> Result<u64, UnmapError> {
    if !is_canonical(va) {
        return Err(UnmapError::NotCanonical);
    }
    let mut table = root;
    for level in 0..3 {
        let e = mem.read(table, index(va, level));
        if e & VALID == 0 {
            return Err(UnmapError::NotMapped);
        }
        if is_leaf(e, level) {
            return Err(UnmapError::InBlock);
        }
        table = e & ADDR_MASK;
    }
    let i = index(va, 3);
    let e = mem.read(table, i);
    if e & VALID == 0 {
        return Err(UnmapError::NotMapped);
    }
    mem.write(table, i, 0);
    Ok(e & ADDR_MASK)
}

/// Why a change to one existing page ([`protect_page`], [`remap_page`]) was refused. Nothing
/// is written and no table is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageError {
    /// No level-3 table for `va`, or (to change) no page there.
    NotMapped,
    /// `va` lies inside a 2 MiB or 1 GiB block.
    InBlock,
    /// (To write a new entry) the entry is still valid.
    Occupied,
    /// Arguments [`map`] would refuse.
    Refused(MapError),
}

/// The level-3 table and index that hold `va`'s entry, if the tables down to it exist.
fn page_entry<M: TableMemory>(mem: &M, root: u64, va: u64) -> Result<(u64, usize), PageError> {
    if !is_canonical(va) {
        return Err(PageError::NotMapped);
    }
    let mut table = root;
    for level in 0..3 {
        let e = mem.read(table, index(va, level));
        if e & VALID == 0 {
            return Err(PageError::NotMapped);
        }
        if is_leaf(e, level) {
            return Err(PageError::InBlock);
        }
        table = e & ADDR_MASK;
    }
    Ok((table, index(va, 3)))
}

/// Gives the mapped 4 KiB page at `va` the attributes `attrs`, keeping its physical address,
/// memory type and size, so no break-before-make is needed (Arm ARM, "break-before-make"; a
/// change of permissions alone does not call for it). The caller must invalidate the TLB for
/// `va` before relying on the new permissions.
pub fn protect_page<M: TableMemory>(
    mem: &mut M,
    root: u64,
    va: u64,
    attrs: Attributes,
) -> Result<(), PageError> {
    let (table, i) = page_entry(mem, root, va)?;
    let e = mem.read(table, i);
    if e & VALID == 0 {
        return Err(PageError::NotMapped);
    }
    check_range(va, e & ADDR_MASK, PAGE_SIZE, attrs).map_err(PageError::Refused)?;
    mem.write(table, i, leaf_descriptor(e & ADDR_MASK, attrs, 3));
    Ok(())
}

/// Maps `va` to `pa` where [`unmap_page`] left an invalid entry: the second half of
/// break-before-make. The caller has invalidated the TLB for `va` in between.
pub fn remap_page<M: TableMemory>(
    mem: &mut M,
    root: u64,
    va: u64,
    pa: u64,
    attrs: Attributes,
) -> Result<(), PageError> {
    check_range(va, pa, PAGE_SIZE, attrs).map_err(PageError::Refused)?;
    let (table, i) = page_entry(mem, root, va)?;
    if mem.read(table, i) & VALID != 0 {
        return Err(PageError::Occupied);
    }
    mem.publish(); // what the caller wrote to the page
    mem.write(table, i, leaf_descriptor(pa, attrs, 3));
    Ok(())
}

/// Software walk: physical address and attributes of `va`, or `None` if unmapped.
pub fn translate<M: TableMemory>(mem: &M, root: u64, va: u64) -> Option<(u64, Attributes)> {
    if !is_canonical(va) {
        return None;
    }
    let mut table = root;
    for level in 0..=3 {
        let e = mem.read(table, index(va, level));
        if e & VALID == 0 {
            return None;
        }
        if is_leaf(e, level) {
            if level == 0 {
                return None; // L0 blocks do not exist with a 4 KiB granule
            }
            let base = (e & ADDR_MASK) & !(entry_size(level) - 1);
            return Some((base + (va & (entry_size(level) - 1)), decode_leaf(e)));
        }
        table = e & ADDR_MASK;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeMemory {
        tables: HashMap<u64, [u64; ENTRIES]>,
        next: u64,
        limit: usize,
        /// Tables made since the last [`TableMemory::publish`].
        fresh: Vec<u64>,
        /// Whether that was called since the test last cleared this.
        published: bool,
    }

    impl FakeMemory {
        fn new(limit: usize) -> Self {
            Self {
                tables: HashMap::new(),
                next: 0x8000_0000,
                limit,
                fresh: Vec::new(),
                published: false,
            }
        }
    }

    impl TableMemory for FakeMemory {
        fn alloc_table(&mut self) -> Option<u64> {
            if self.tables.len() == self.limit {
                return None;
            }
            let pa = self.next;
            self.next += PAGE_SIZE;
            self.tables.insert(pa, [0; ENTRIES]);
            self.fresh.push(pa);
            Some(pa)
        }
        fn read(&self, table: u64, index: usize) -> u64 {
            self.tables[&table][index]
        }
        fn write(&mut self, table: u64, index: usize, value: u64) {
            let linked = value & ADDR_MASK;
            assert!(
                value & VALID == 0 || !self.fresh.contains(&linked),
                "table {linked:#x} linked before its zeroes are ordered"
            );
            self.tables.get_mut(&table).unwrap()[index] = value;
        }
        fn publish(&mut self) {
            self.fresh.clear();
            self.published = true;
        }
    }

    /// The other half of the check in [`FakeMemory::write`]: the contents of pages.
    #[test]
    fn the_contents_of_a_page_are_ordered_before_its_entry() {
        let data = Attributes::USER_DATA;
        let mut m = FakeMemory::new(16);
        let root = new_root(&mut m).unwrap();
        map(&mut m, root, GIB, 0x5000_0000, PAGE_SIZE, data).unwrap();
        // The tables are there now, so only the page itself asks for it.
        m.published = false;
        map(&mut m, root, GIB + PAGE_SIZE, 0x6000_0000, PAGE_SIZE, data).unwrap();
        assert!(m.published, "map");
        m.published = false;
        map_new(
            &mut m,
            root,
            GIB + 2 * PAGE_SIZE,
            0x7000_0000,
            PAGE_SIZE,
            data,
        )
        .unwrap();
        assert!(m.published, "map_new");
        unmap_page(&mut m, root, GIB).unwrap();
        m.published = false;
        remap_page(&mut m, root, GIB, 0x7000_1000, data).unwrap();
        assert!(m.published, "remap_page");
    }

    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;

    #[test]
    fn unmap_page_removes_only_that_page_and_the_address_can_be_mapped_again() {
        let mut m = FakeMemory::new(16);
        let root = new_root(&mut m).unwrap();
        let va = 0xffff_8000_0001_0000;
        map(
            &mut m,
            root,
            va,
            0x9000_0000,
            4 * PAGE_SIZE,
            Attributes::KERNEL_DATA,
        )
        .unwrap();
        assert_eq!(unmap_page(&mut m, root, va + PAGE_SIZE), Ok(0x9000_1000));
        assert_eq!(translate(&m, root, va + PAGE_SIZE), None);
        for i in [0, 2, 3] {
            assert_eq!(
                translate(&m, root, va + i * PAGE_SIZE).map(|t| t.0),
                Some(0x9000_0000 + i * PAGE_SIZE)
            );
        }
        // Again: nothing there any more. Then map it somewhere else.
        assert_eq!(
            unmap_page(&mut m, root, va + PAGE_SIZE),
            Err(UnmapError::NotMapped)
        );
        map(
            &mut m,
            root,
            va + PAGE_SIZE,
            0xa000_0000,
            PAGE_SIZE,
            Attributes::KERNEL_DATA,
        )
        .unwrap();
        assert_eq!(
            translate(&m, root, va + PAGE_SIZE).map(|t| t.0),
            Some(0xa000_0000)
        );
    }

    #[test]
    fn protect_page_changes_only_that_entrys_permissions() {
        let mut m = FakeMemory::new(16);
        let root = new_root(&mut m).unwrap();
        let data = Attributes::USER_DATA;
        map(&mut m, root, GIB, 0x5000_0000, 2 * PAGE_SIZE, data).unwrap();
        let tables = m.tables.len();
        let read_only = Attributes::USER_RODATA;
        assert_eq!(protect_page(&mut m, root, GIB, read_only), Ok(()));
        assert_eq!(translate(&m, root, GIB), Some((0x5000_0000, read_only)));
        assert_eq!(
            translate(&m, root, GIB + PAGE_SIZE),
            Some((0x5000_1000, data))
        );
        assert_eq!(protect_page(&mut m, root, GIB, data), Ok(()));
        assert_eq!(translate(&m, root, GIB), Some((0x5000_0000, data)));
        let rwx = Attributes {
            writable: true,
            ..Attributes::USER_TEXT
        };
        assert_eq!(
            protect_page(&mut m, root, GIB, rwx),
            Err(PageError::Refused(MapError::WritableAndExecutable))
        );
        for va in [GIB + 2 * PAGE_SIZE, 4 * GIB] {
            assert_eq!(
                protect_page(&mut m, root, va, data),
                Err(PageError::NotMapped)
            );
        }
        assert_eq!(translate(&m, root, GIB), Some((0x5000_0000, data)));
        assert_eq!(m.tables.len(), tables);
    }

    #[test]
    fn remap_page_fills_only_an_invalid_page_entry() {
        let mut m = FakeMemory::new(16);
        let root = new_root(&mut m).unwrap();
        let data = Attributes::USER_DATA;
        map(&mut m, root, GIB, 0x5000_0000, PAGE_SIZE, data).unwrap();
        assert_eq!(
            remap_page(&mut m, root, GIB, 0x6000_0000, data),
            Err(PageError::Occupied)
        );
        assert_eq!(unmap_page(&mut m, root, GIB), Ok(0x5000_0000));
        assert_eq!(remap_page(&mut m, root, GIB, 0x6000_0000, data), Ok(()));
        assert_eq!(translate(&m, root, GIB), Some((0x6000_0000, data)));
        let tables = m.tables.len();
        assert_eq!(
            remap_page(&mut m, root, 4 * GIB, 0x6000_0000, data),
            Err(PageError::NotMapped)
        );
        map(&mut m, root, 2 * GIB, 0x4000_0000, 2 * MIB, data).unwrap();
        assert_eq!(
            remap_page(&mut m, root, 2 * GIB, 0x6000_0000, data),
            Err(PageError::InBlock)
        );
        assert_eq!(
            protect_page(&mut m, root, 2 * GIB, data),
            Err(PageError::InBlock)
        );
        assert_eq!(m.tables.len(), tables + 1);
    }

    #[test]
    fn unmap_page_refuses_blocks_and_missing_tables_without_changing_anything() {
        let mut m = FakeMemory::new(16);
        let root = new_root(&mut m).unwrap();
        // 2 MiB aligned, so mapped as one block.
        map(
            &mut m,
            root,
            0xffff_0000_4000_0000,
            0x4000_0000,
            2 * MIB,
            Attributes::KERNEL_DATA,
        )
        .unwrap();
        let tables = m.tables.len();
        assert_eq!(
            unmap_page(&mut m, root, 0xffff_0000_4000_1000),
            Err(UnmapError::InBlock)
        );
        assert!(translate(&m, root, 0xffff_0000_4000_1000).is_some());
        assert_eq!(
            unmap_page(&mut m, root, 0xffff_8000_0000_0000),
            Err(UnmapError::NotMapped)
        );
        assert_eq!(
            unmap_page(&mut m, root, 0x0001_0000_0000_0000),
            Err(UnmapError::NotCanonical)
        );
        assert_eq!(m.tables.len(), tables);
    }

    #[test]
    fn upper_half_maps_and_translates() {
        let mut m = FakeMemory::new(16);
        let root = new_root(&mut m).unwrap();
        let va = UPPER_BASE + 0x4020_0000;
        map(
            &mut m,
            root,
            va,
            0x4020_0000,
            2 * PAGE_SIZE,
            Attributes::KERNEL_DATA,
        )
        .unwrap();
        assert_eq!(
            translate(&m, root, va + 0x1008),
            Some((0x4020_1008, Attributes::KERNEL_DATA))
        );
        // The non-canonical hole is refused.
        assert_eq!(
            map(&mut m, root, 1 << 55, 0, PAGE_SIZE, Attributes::KERNEL_DATA),
            Err(MapError::OutOfRange)
        );
        assert_eq!(translate(&m, root, 1 << 55), None);
    }

    #[test]
    fn descriptor_encoding() {
        // Normal, RW, XN page: VALID|PAGE (0b11), SH=11, AF, PXN, UXN.
        assert_eq!(
            leaf_descriptor(0x4000_0000, Attributes::KERNEL_DATA, 3),
            0x0060_0000_4000_0703
        );
        // Kernel text block at L2: no PXN, read-only, block (bit 1 clear).
        assert_eq!(
            leaf_descriptor(0x4020_0000, Attributes::KERNEL_TEXT, 2),
            0x0040_0000_4020_0781
        );
        // Device page: AttrIndx 1, no shareability bits, never executable.
        assert_eq!(
            leaf_descriptor(0x0900_0000, Attributes::DEVICE, 3),
            0x0060_0000_0900_0407
        );
    }

    #[test]
    fn user_descriptor_encoding() {
        // User text: AP[1] (EL0), nG, PXN (never at EL1), UXN clear (EL0 may execute).
        assert_eq!(
            leaf_descriptor(0x4100_0000, Attributes::USER_TEXT, 3),
            0x0020_0000_4100_0fc3
        );
        // User data: also UXN, writable.
        assert_eq!(
            leaf_descriptor(0x4100_0000, Attributes::USER_DATA, 3),
            0x0060_0000_4100_0f43
        );
        for a in [
            Attributes::USER_TEXT,
            Attributes::USER_RODATA,
            Attributes::USER_DATA,
            Attributes::KERNEL_TEXT,
            Attributes::DEVICE,
        ] {
            assert_eq!(decode_leaf(leaf_descriptor(0x1000, a, 3)), a);
        }
        let mut m = FakeMemory::new(8);
        let root = new_root(&mut m).unwrap();
        let udev = Attributes {
            user: true,
            ..Attributes::DEVICE
        };
        assert_eq!(
            map(&mut m, root, 0, 0, PAGE_SIZE, udev),
            Err(MapError::UserDevice)
        );
        let urwx = Attributes {
            writable: true,
            ..Attributes::USER_TEXT
        };
        assert_eq!(
            map(&mut m, root, 0, 0, PAGE_SIZE, urwx),
            Err(MapError::WritableAndExecutable)
        );
    }

    #[test]
    fn identity_map_uses_blocks_and_pages() {
        let mut m = FakeMemory::new(64);
        let root = new_root(&mut m).unwrap();
        // 128 MiB at 1 GiB (QEMU virt RAM): 64 × 2 MiB blocks, no L3 tables.
        let n = map(&mut m, root, GIB, GIB, 128 * MIB, Attributes::KERNEL_DATA).unwrap();
        assert_eq!(n, 64);
        assert_eq!(m.tables.len(), 3, "L0, L1, L2");
        // A 4 KiB device page needs its own L2 + L3.
        map(
            &mut m,
            root,
            0x0900_0000,
            0x0900_0000,
            PAGE_SIZE,
            Attributes::DEVICE,
        )
        .unwrap();
        assert_eq!(
            translate(&m, root, 0x0900_0123),
            Some((0x0900_0123, Attributes::DEVICE))
        );
        assert_eq!(translate(&m, root, 0x0900_1000), None);
        assert_eq!(
            translate(&m, root, GIB + 0x12_3456),
            Some((GIB + 0x12_3456, Attributes::KERNEL_DATA))
        );
        assert_eq!(translate(&m, root, GIB + 128 * MIB), None);
    }

    #[test]
    fn one_gib_block_when_aligned() {
        let mut m = FakeMemory::new(8);
        let root = new_root(&mut m).unwrap();
        assert_eq!(
            map(&mut m, root, 2 * GIB, 2 * GIB, GIB, Attributes::KERNEL_DATA),
            Ok(1)
        );
        assert_eq!(m.tables.len(), 2, "L0 + L1 only");
    }

    #[test]
    fn w_xor_x_and_device_rules() {
        let mut m = FakeMemory::new(8);
        let root = new_root(&mut m).unwrap();
        let rwx = Attributes {
            memory: MemoryType::Normal,
            writable: true,
            executable: true,
            user: false,
        };
        assert_eq!(
            map(&mut m, root, 0, 0, PAGE_SIZE, rwx),
            Err(MapError::WritableAndExecutable)
        );
        let xdev = Attributes {
            memory: MemoryType::Device,
            writable: false,
            executable: true,
            user: false,
        };
        assert_eq!(
            map(&mut m, root, 0, 0, PAGE_SIZE, xdev),
            Err(MapError::ExecutableDevice)
        );
        assert_eq!(
            map(&mut m, root, 1, 0, PAGE_SIZE, Attributes::DEVICE),
            Err(MapError::Unaligned)
        );
        assert_eq!(
            map(&mut m, root, 1 << 48, 0, PAGE_SIZE, Attributes::DEVICE),
            Err(MapError::OutOfRange)
        );
    }

    #[test]
    fn remapping_identically_is_allowed_differently_is_a_conflict() {
        let mut m = FakeMemory::new(16);
        let root = new_root(&mut m).unwrap();
        map(&mut m, root, GIB, GIB, 2 * MIB, Attributes::KERNEL_DATA).unwrap();
        // Same page inside the existing block, same attributes: OK, nothing written.
        assert_eq!(
            map(
                &mut m,
                root,
                GIB + PAGE_SIZE,
                GIB + PAGE_SIZE,
                PAGE_SIZE,
                Attributes::KERNEL_DATA
            ),
            Ok(0)
        );
        assert_eq!(
            map(&mut m, root, GIB, GIB, PAGE_SIZE, Attributes::KERNEL_TEXT),
            Err(MapError::Conflict { va: GIB })
        );
        map(
            &mut m,
            root,
            0x900_0000,
            0x900_0000,
            PAGE_SIZE,
            Attributes::DEVICE,
        )
        .unwrap();
        assert_eq!(
            map(
                &mut m,
                root,
                0x900_0000,
                0x900_0000,
                PAGE_SIZE,
                Attributes::DEVICE
            ),
            Ok(0)
        );
        assert_eq!(
            map(
                &mut m,
                root,
                0x900_0000,
                0x100_0000,
                PAGE_SIZE,
                Attributes::DEVICE
            ),
            Err(MapError::Conflict { va: 0x900_0000 })
        );
    }

    #[test]
    fn reports_table_exhaustion() {
        let mut m = FakeMemory::new(2);
        let root = new_root(&mut m).unwrap();
        assert_eq!(
            map(&mut m, root, 0, 0, PAGE_SIZE, Attributes::DEVICE),
            Err(MapError::OutOfTables)
        );
    }

    /// Every leaf entry reachable from `root`, as `(table, index, descriptor)`.
    fn leaves(m: &FakeMemory, root: u64) -> Vec<(u64, usize, u64)> {
        fn walk(m: &FakeMemory, table: u64, level: usize, out: &mut Vec<(u64, usize, u64)>) {
            for i in 0..ENTRIES {
                let e = m.read(table, i);
                if is_leaf(e, level) {
                    out.push((table, i, e));
                } else if e & VALID != 0 {
                    walk(m, e & ADDR_MASK, level + 1, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(m, root, 0, &mut out);
        out
    }

    /// 16 pages from 8 before a 2 MiB boundary, so that they need two L3 tables.
    const NEW_VA: u64 = GIB + 2 * MIB - 8 * PAGE_SIZE;
    const NEW_LEN: u64 = 16 * PAGE_SIZE;

    #[test]
    fn map_new_maps_what_map_maps() {
        // Pages, a block and pages again.
        let (va, pa, len) = (NEW_VA, 0x4000_0000 + NEW_VA, 16 * PAGE_SIZE + 2 * MIB);
        let mut a = FakeMemory::new(16);
        let root_a = new_root(&mut a).unwrap();
        let mut b = FakeMemory::new(16);
        let root_b = new_root(&mut b).unwrap();
        let written = map(&mut a, root_a, va, pa, len, Attributes::USER_DATA);
        assert_eq!(written, Ok(17));
        assert_eq!(
            map_new(&mut b, root_b, va, pa, len, Attributes::USER_DATA),
            written
        );
        assert_eq!(a.tables, b.tables);
    }

    #[test]
    fn map_new_leaves_an_occupied_range_untouched() {
        for page in [0, 8, 15] {
            let mut m = FakeMemory::new(16);
            let root = new_root(&mut m).unwrap();
            let at = NEW_VA + page * PAGE_SIZE;
            map(
                &mut m,
                root,
                at,
                0x5000_0000,
                PAGE_SIZE,
                Attributes::USER_DATA,
            )
            .unwrap();
            let before = m.tables.clone();
            assert_eq!(
                map_new(
                    &mut m,
                    root,
                    NEW_VA,
                    0x6000_0000,
                    NEW_LEN,
                    Attributes::USER_DATA
                ),
                Err(MapError::Conflict { va: at })
            );
            assert_eq!(m.tables, before, "page {page}");
        }
    }

    #[test]
    fn map_new_refuses_an_identical_mapping_and_keeps_it() {
        let mut m = FakeMemory::new(16);
        let root = new_root(&mut m).unwrap();
        let attrs = Attributes::USER_DATA;
        map(&mut m, root, NEW_VA, 0x5000_0000, PAGE_SIZE, attrs).unwrap();
        let before = m.tables.clone();
        assert_eq!(
            map_new(&mut m, root, NEW_VA, 0x5000_0000, NEW_LEN, attrs),
            Err(MapError::Conflict { va: NEW_VA })
        );
        assert_eq!(m.tables, before);
    }

    #[test]
    fn map_new_takes_back_pages_before_a_block_over_an_empty_table() {
        let mut m = FakeMemory::new(16);
        let root = new_root(&mut m).unwrap();
        let attrs = Attributes::USER_DATA;
        let block = GIB + 2 * MIB;
        map(&mut m, root, block, 0x5000_0000, PAGE_SIZE, attrs).unwrap();
        assert_eq!(unmap_page(&mut m, root, block), Ok(0x5000_0000));
        // Eight pages, then a block where the empty table is.
        let va = block - 8 * PAGE_SIZE;
        assert_eq!(
            map_new(
                &mut m,
                root,
                va,
                0x4000_0000 + va,
                8 * PAGE_SIZE + 2 * MIB,
                attrs
            ),
            Err(MapError::Conflict { va: block })
        );
        assert_eq!(leaves(&m, root), []);
    }

    #[test]
    fn map_new_takes_back_everything_at_every_failed_table_allocation() {
        let attrs = Attributes::USER_DATA;
        let kept = 0x20_0000_0000;
        // The root and three tables for the page that stays; the range then needs an L2 and
        // two L3 tables of its own.
        for limit in 4..7 {
            let mut m = FakeMemory::new(limit);
            let root = new_root(&mut m).unwrap();
            map(&mut m, root, kept, 0x5000_0000, PAGE_SIZE, attrs).unwrap();
            let before = leaves(&m, root);
            assert_eq!(
                map_new(&mut m, root, NEW_VA, 0x6000_0000, NEW_LEN, attrs),
                Err(MapError::OutOfTables),
                "limit {limit}"
            );
            assert_eq!(leaves(&m, root), before, "limit {limit}");
        }
        let mut m = FakeMemory::new(7);
        let root = new_root(&mut m).unwrap();
        map(&mut m, root, kept, 0x5000_0000, PAGE_SIZE, attrs).unwrap();
        assert_eq!(
            map_new(&mut m, root, NEW_VA, 0x6000_0000, NEW_LEN, attrs),
            Ok(16)
        );
    }
}
