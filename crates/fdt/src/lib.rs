//! Flattened Device Tree (DTB) parser: safe, `no_std`, no allocation.
//!
//! Format: Devicetree Specification v0.4, chapter 5 ("Flattened Devicetree (DTB) Format").
//! Semantics used here: `#address-cells` / `#size-cells` defaults of 2 / 1 (§2.3.5), `ranges`
//! address translation (§2.3.8), `interrupt-parent` / `#interrupt-cells` (§2.4), `/chosen`
//! `stdout-path` with an optional `:options` suffix and alias resolution (§3.6, §3.3).
//!
//! The DTB comes from the bootloader and is treated as untrusted input. Malformed data must
//! yield `None` / `Err` and never panic or loop; `tests/robustness.rs` fuzzes this.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use core::fmt;

const FDT_MAGIC: u32 = 0xd00d_feed;
const FDT_BEGIN_NODE: u32 = 0x1;
const FDT_END_NODE: u32 = 0x2;
const FDT_PROP: u32 = 0x3;
const FDT_NOP: u32 = 0x4;
const HEADER_SIZE: usize = 40;

/// Deepest node nesting followed. The GS101 mainline tree is 5 levels deep.
pub const MAX_DEPTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Truncated,
    BadMagic,
    UnsupportedVersion(u32),
    BadLayout,
}

fn be32(data: &[u8], off: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(off..off.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

fn be64(data: &[u8], off: usize) -> Option<u64> {
    let bytes: [u8; 8] = data.get(off..off.checked_add(8)?)?.try_into().ok()?;
    Some(u64::from_be_bytes(bytes))
}

fn align4(x: usize) -> Option<usize> {
    Some(x.checked_add(3)? & !3)
}

/// NUL-terminated UTF-8 string at `off`; returns it and the offset just past the NUL.
fn cstr(data: &[u8], off: usize) -> Option<(&str, usize)> {
    let rest = data.get(off..)?;
    let len = rest.iter().position(|&b| b == 0)?;
    let s = core::str::from_utf8(&rest[..len]).ok()?;
    Some((s, off + len + 1))
}

/// Reads an address or size made of `n` 32-bit cells (n ≤ 2).
fn read_cells(data: &[u8], off: usize, n: usize) -> Option<u64> {
    match n {
        0 => Some(0),
        1 => be32(data, off).map(u64::from),
        2 => be64(data, off),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub base: u64,
    pub size: u64,
}

impl Region {
    pub fn end(&self) -> Option<u64> {
        self.base.checked_add(self.size)
    }

    pub fn overlaps(&self, other: &Region) -> bool {
        let (Some(a_end), Some(b_end)) = (self.end(), other.end()) else {
            return true;
        };
        self.base < b_end && other.base < a_end
    }
}

#[derive(Clone, Copy)]
pub struct Fdt<'a> {
    data: &'a [u8],
    structs: &'a [u8],
    strings: &'a [u8],
    rsvmap: usize,
    boot_cpuid: u32,
}

impl fmt::Debug for Fdt<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fdt")
            .field("total_size", &self.data.len())
            .finish()
    }
}

impl<'a> Fdt<'a> {
    /// Validates the magic in the first 8 bytes and returns the header's `totalsize`.
    /// Lets the boot code size a DTB it only has a pointer to.
    pub fn total_size_from_header(head: &[u8]) -> Result<usize, Error> {
        if be32(head, 0).ok_or(Error::Truncated)? != FDT_MAGIC {
            return Err(Error::BadMagic);
        }
        Ok(be32(head, 4).ok_or(Error::Truncated)? as usize)
    }

    pub fn new(data: &'a [u8]) -> Result<Self, Error> {
        let total = Self::total_size_from_header(data)?;
        if total < HEADER_SIZE || total > data.len() {
            return Err(Error::Truncated);
        }
        let data = &data[..total];
        let field = |i: usize| {
            be32(data, i * 4)
                .map(|v| v as usize)
                .ok_or(Error::Truncated)
        };
        let off_struct = field(2)?;
        let off_strings = field(3)?;
        let rsvmap = field(4)?;
        let version = field(5)? as u32;
        let last_comp = field(6)? as u32;
        let boot_cpuid = field(7)? as u32;
        let size_strings = field(8)?;
        let size_struct = field(9)?;
        // v17 added size_dt_struct; every dtc/libfdt since 2007 emits it.
        if version < 17 || last_comp > 17 {
            return Err(Error::UnsupportedVersion(version));
        }
        if off_struct % 4 != 0 || rsvmap % 8 != 0 || rsvmap >= total {
            return Err(Error::BadLayout);
        }
        let slice = |off: usize, len: usize| {
            data.get(off..off.checked_add(len).ok_or(Error::BadLayout)?)
                .ok_or(Error::Truncated)
        };
        Ok(Self {
            data,
            structs: slice(off_struct, size_struct)?,
            strings: slice(off_strings, size_strings)?,
            rsvmap,
            boot_cpuid,
        })
    }

    pub fn total_size(&self) -> usize {
        self.data.len()
    }

    pub fn boot_cpuid(&self) -> u32 {
        self.boot_cpuid
    }

    fn token(&self, off: usize) -> Option<u32> {
        be32(self.structs, off)
    }

    /// Whether the string at `off` in the strings block is exactly `name`.
    fn name_is(&self, off: usize, name: &str) -> bool {
        let n = name.len();
        off.checked_add(n).is_some_and(|end| {
            self.strings.get(off..end) == Some(name.as_bytes()) && self.strings.get(end) == Some(&0)
        })
    }

    /// Property at a FDT_PROP token; returns it and the offset of the next token.
    fn prop_at(&self, off: usize) -> Option<(Property<'a>, usize)> {
        let len = be32(self.structs, off + 4)? as usize;
        let name_off = be32(self.structs, off + 8)? as usize;
        let start = off + 12;
        let end = start.checked_add(len)?;
        let value = self.structs.get(start..end)?;
        let (name, _) = cstr(self.strings, name_off)?;
        Some((Property { name, value }, align4(end)?))
    }

    fn node_at(&self, off: usize, depth: usize, ancestors: [usize; MAX_DEPTH]) -> Option<Node<'a>> {
        if depth >= MAX_DEPTH || self.token(off)? != FDT_BEGIN_NODE {
            return None;
        }
        let (name, after) = cstr(self.structs, off + 4)?;
        Some(Node {
            fdt: *self,
            offset: off,
            props: align4(after)?,
            depth,
            ancestors,
            name,
        })
    }

    /// Offset just past the FDT_END_NODE closing the node that starts at `off`.
    fn skip_node(&self, off: usize) -> Option<usize> {
        let mut depth = 0usize;
        let mut pos = off;
        loop {
            match self.token(pos)? {
                FDT_BEGIN_NODE => {
                    depth += 1;
                    pos = align4(cstr(self.structs, pos + 4)?.1)?;
                }
                FDT_END_NODE => {
                    depth = depth.checked_sub(1)?;
                    pos += 4;
                    if depth == 0 {
                        return Some(pos);
                    }
                }
                FDT_PROP => pos = self.prop_at(pos)?.1,
                FDT_NOP => pos += 4,
                _ => return None,
            }
        }
    }

    pub fn root(&self) -> Option<Node<'a>> {
        let mut off = 0;
        while self.token(off)? == FDT_NOP {
            off += 4;
        }
        self.node_at(off, 0, [0; MAX_DEPTH])
    }

    /// Every node, depth-first, in DTB order.
    pub fn nodes(&self) -> NodeIter<'a> {
        NodeIter {
            fdt: *self,
            pos: 0,
            depth: 0,
            ancestors: [0; MAX_DEPTH],
            done: false,
        }
    }

    /// Looks up an absolute path. A component without a unit address (`/memory`) matches a
    /// node whose name before `@` is equal (`memory@40000000`).
    pub fn find_node(&self, path: &str) -> Option<Node<'a>> {
        if !path.starts_with('/') {
            return None;
        }
        let mut node = self.root()?;
        for comp in path.split('/').filter(|c| !c.is_empty()) {
            node = node
                .children()
                .find(|c| c.name() == comp || (!comp.contains('@') && c.node_name() == comp))?;
        }
        Some(node)
    }

    pub fn alias(&self, name: &str) -> Option<&'a str> {
        self.find_node("/aliases")?.prop_str(name)
    }

    /// Resolves an absolute path or an alias name.
    pub fn resolve(&self, path_or_alias: &str) -> Option<Node<'a>> {
        if path_or_alias.starts_with('/') {
            self.find_node(path_or_alias)
        } else {
            self.find_node(self.alias(path_or_alias)?)
        }
    }

    pub fn chosen(&self) -> Option<Node<'a>> {
        self.find_node("/chosen")
    }

    pub fn bootargs(&self) -> Option<&'a str> {
        self.chosen()?.prop_str("bootargs")
    }

    /// The console device named by `/chosen/stdout-path`, and its `:options` suffix if any.
    pub fn stdout(&self) -> Option<(Node<'a>, Option<&'a str>)> {
        let chosen = self.chosen()?;
        let spec = chosen
            .prop_str("stdout-path")
            .or_else(|| chosen.prop_str("linux,stdout-path"))?;
        let (path, options) = match spec.split_once(':') {
            Some((p, o)) => (p, Some(o)),
            None => (spec, None),
        };
        Some((self.resolve(path)?, options))
    }

    /// First available node compatible with any of `compatible`.
    pub fn find_compatible(&self, compatible: &[&str]) -> Option<Node<'a>> {
        self.nodes()
            .find(|n| n.is_available() && n.is_compatible_any(compatible))
    }

    pub fn find_phandle(&self, phandle: u32) -> Option<Node<'a>> {
        self.nodes().find(|n| {
            n.prop_u32("phandle") == Some(phandle) || n.prop_u32("linux,phandle") == Some(phandle)
        })
    }

    /// All `reg` ranges of available `device_type = "memory"` nodes.
    pub fn memory(&self) -> impl Iterator<Item = Region> + use<'a> {
        self.nodes()
            .filter(|n| n.prop_str("device_type") == Some("memory") && n.is_available())
            .flat_map(|n| n.regions())
    }

    /// Static `/reserved-memory` regions (children with `reg`) and whether each is `no-map`
    /// (must not be mapped at all, e.g. firmware or secure memory). Dynamic reservations
    /// (`size` + `alloc-ranges`, no `reg`) are requests to the OS and are not returned.
    pub fn reserved_memory(&self) -> impl Iterator<Item = (Region, bool)> + use<'a> {
        self.find_node("/reserved-memory")
            .into_iter()
            .flat_map(|parent| parent.children())
            .filter(|n| n.is_available())
            .flat_map(|n| {
                let no_map = n.property("no-map").is_some();
                n.regions().map(move |r| (r, no_map))
            })
    }

    /// CPUs under `/cpus` (`cpu@…` nodes, available), in DT order. `mpidr` is the node's `reg`:
    /// the MPIDR_EL1 affinity fields (Aff3 in bits 39:32 when `#address-cells` is 2).
    pub fn cpus(&self) -> impl Iterator<Item = Cpu<'a>> + use<'a> {
        self.find_node("/cpus")
            .into_iter()
            .flat_map(|cpus| cpus.children())
            .filter(|n| n.node_name() == "cpu" && n.is_available())
            .filter_map(|node| {
                Some(Cpu {
                    node,
                    mpidr: node.region(0)?.base,
                    enable_method: node.prop_str("enable-method"),
                })
            })
    }

    /// Entries of the memory reservation block (`/memreserve/`).
    pub fn reservations(&self) -> Reservations<'a> {
        Reservations {
            data: self.data,
            pos: Some(self.rsvmap),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Cpu<'a> {
    pub node: Node<'a>,
    pub mpidr: u64,
    pub enable_method: Option<&'a str>,
}

#[derive(Debug, Clone, Copy)]
pub struct Property<'a> {
    pub name: &'a str,
    pub value: &'a [u8],
}

#[derive(Clone, Copy)]
pub struct Node<'a> {
    fdt: Fdt<'a>,
    /// Offset of this node's FDT_BEGIN_NODE token in the structure block.
    offset: usize,
    /// Offset of the first token after the node name.
    props: usize,
    depth: usize,
    /// `ancestors[d]` is the offset of the ancestor at depth `d`, for `d < depth`.
    ancestors: [usize; MAX_DEPTH],
    name: &'a str,
}

impl fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Node({})", self.path())
    }
}

impl<'a> Node<'a> {
    pub fn name(&self) -> &'a str {
        self.name
    }

    /// Name without the unit address.
    pub fn node_name(&self) -> &'a str {
        self.name.split('@').next().unwrap_or(self.name)
    }

    pub fn unit_address(&self) -> Option<&'a str> {
        self.name.split_once('@').map(|(_, a)| a)
    }

    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Stable identity of the node within its DTB.
    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn path(&self) -> NodePath<'a> {
        NodePath(*self)
    }

    pub fn properties(&self) -> PropIter<'a> {
        PropIter {
            fdt: self.fdt,
            pos: Some(self.props),
        }
    }

    /// Value of property `name`. Compares raw name bytes in the strings block (no UTF-8
    /// validation or NUL scan per property): this is the parser's hottest path.
    pub fn property(&self, name: &str) -> Option<&'a [u8]> {
        let fdt = &self.fdt;
        let mut pos = self.props;
        loop {
            match fdt.token(pos)? {
                FDT_NOP => pos += 4,
                FDT_PROP => {
                    let len = be32(fdt.structs, pos + 4)? as usize;
                    let name_off = be32(fdt.structs, pos + 8)? as usize;
                    let start = pos + 12;
                    let end = start.checked_add(len)?;
                    if fdt.name_is(name_off, name) {
                        return fdt.structs.get(start..end);
                    }
                    pos = align4(end)?;
                }
                _ => return None,
            }
        }
    }

    pub fn prop_u32(&self, name: &str) -> Option<u32> {
        let v = self.property(name)?;
        if v.len() == 4 { be32(v, 0) } else { None }
    }

    /// A one- or two-cell integer property.
    pub fn prop_u64(&self, name: &str) -> Option<u64> {
        let v = self.property(name)?;
        match v.len() {
            4 => be32(v, 0).map(u64::from),
            8 => be64(v, 0),
            _ => None,
        }
    }

    /// First string of a string property (empty for `[00]`).
    pub fn prop_str(&self, name: &str) -> Option<&'a str> {
        let v = self.property(name)?;
        let end = v.iter().position(|&b| b == 0).unwrap_or(v.len());
        core::str::from_utf8(&v[..end]).ok()
    }

    pub fn prop_strings(&self, name: &str) -> Strings<'a> {
        Strings {
            rest: self.property(name).unwrap_or(&[]),
        }
    }

    pub fn is_compatible(&self, compatible: &str) -> bool {
        self.prop_strings("compatible").any(|s| s == compatible)
    }

    pub fn is_compatible_any(&self, compatible: &[&str]) -> bool {
        self.prop_strings("compatible")
            .any(|s| compatible.contains(&s))
    }

    /// `status` absent, `"okay"` or `"ok"`.
    pub fn is_available(&self) -> bool {
        matches!(self.prop_str("status"), None | Some("okay") | Some("ok"))
    }

    pub fn children(&self) -> Children<'a> {
        Children {
            parent: *self,
            pos: (self.depth + 1 < MAX_DEPTH).then_some(self.props),
        }
    }

    pub fn parent(&self) -> Option<Node<'a>> {
        let d = self.depth.checked_sub(1)?;
        self.fdt.node_at(self.ancestors[d], d, self.ancestors)
    }

    /// `#address-cells` this node declares for its children.
    pub fn address_cells(&self) -> u32 {
        self.prop_u32("#address-cells").unwrap_or(2)
    }

    /// `#size-cells` this node declares for its children.
    pub fn size_cells(&self) -> u32 {
        self.prop_u32("#size-cells").unwrap_or(1)
    }

    /// `reg` entries, in the parent bus's address space (untranslated).
    pub fn regions(&self) -> RegionIter<'a> {
        let (ac, sc) = match self.parent() {
            Some(p) => (p.address_cells() as usize, p.size_cells() as usize),
            None => (2, 1),
        };
        RegionIter {
            data: self.property("reg").unwrap_or(&[]),
            ac,
            sc,
            pos: 0,
        }
    }

    pub fn region(&self, index: usize) -> Option<Region> {
        self.regions().nth(index)
    }

    /// `reg` entry `index` translated to a CPU physical address through every ancestor's
    /// `ranges`. `None` if some bus on the way has no `ranges` (not memory-mapped).
    pub fn mmio_region(&self, index: usize) -> Option<Region> {
        let r = self.region(index)?;
        Some(Region {
            base: self.translate(r.base)?,
            size: r.size,
        })
    }

    /// Translates `addr`, given in the parent bus's address space, to the root's.
    pub fn translate(&self, addr: u64) -> Option<u64> {
        let mut addr = addr;
        let mut bus = self.parent()?;
        while let Some(up) = bus.parent() {
            match bus.property("ranges") {
                None => return None,
                Some([]) => {}
                Some(ranges) => {
                    let ca = bus.address_cells() as usize;
                    let pa = up.address_cells() as usize;
                    let sz = bus.size_cells() as usize;
                    if ca > 2 || pa > 2 || sz > 2 || ca + pa + sz == 0 {
                        return None;
                    }
                    let mut mapped = None;
                    for entry in ranges.chunks_exact((ca + pa + sz) * 4) {
                        let child = read_cells(entry, 0, ca)?;
                        let parent = read_cells(entry, ca * 4, pa)?;
                        let size = read_cells(entry, (ca + pa) * 4, sz)?;
                        if addr >= child && addr - child < size {
                            mapped = parent.checked_add(addr - child);
                            break;
                        }
                    }
                    addr = mapped?;
                }
            }
            bus = up;
        }
        Some(addr)
    }

    /// The interrupt controller this node's `interrupts` refer to.
    pub fn interrupt_parent(&self) -> Option<Node<'a>> {
        let mut node = Some(*self);
        while let Some(n) = node {
            if let Some(phandle) = n.prop_u32("interrupt-parent") {
                return self.fdt.find_phandle(phandle);
            }
            node = n.parent();
        }
        None
    }

    /// Phandle of the interrupt parent (from this node or the nearest ancestor), without
    /// resolving it. Cheap: no phandle search.
    pub fn interrupt_parent_phandle(&self) -> Option<u32> {
        let mut node = Some(*self);
        while let Some(n) = node {
            if let Some(phandle) = n.prop_u32("interrupt-parent") {
                return Some(phandle);
            }
            node = n.parent();
        }
        None
    }

    /// `interrupts` split into specifiers of `cells` cells (the caller knows the controller).
    pub fn interrupts_with_cells(&self, cells: usize) -> Option<Interrupts<'a>> {
        if cells == 0 || cells > MAX_INTERRUPT_CELLS {
            return None;
        }
        Some(Interrupts {
            data: self.property("interrupts")?,
            cells,
        })
    }

    /// Interrupt specifiers, split by the interrupt parent's `#interrupt-cells`.
    pub fn interrupts(&self) -> Option<Interrupts<'a>> {
        let cells = self.interrupt_parent()?.prop_u32("#interrupt-cells")? as usize;
        if cells == 0 || cells > MAX_INTERRUPT_CELLS {
            return None;
        }
        Some(Interrupts {
            data: self.property("interrupts")?,
            cells,
        })
    }
}

impl<'a> Node<'a> {
    /// `interrupt-map` of an interrupt nexus (a PCI host bridge routing INTx pins), resolved
    /// entry by entry. Layout (Devicetree Specification v0.4 §2.4.3.1): child unit address
    /// (this node's `#address-cells`), child interrupt specifier (this node's
    /// `#interrupt-cells`), the parent's phandle, the parent unit address (the parent's
    /// `#address-cells`, 0 when absent, as Linux v6.12 `of_irq_parse_imap_parent`) and the
    /// parent interrupt specifier (the parent's `#interrupt-cells`). `None` without the
    /// property; iteration stops at the first malformed entry or unknown parent.
    pub fn interrupt_map(&self) -> Option<InterruptMap<'a>> {
        let unit_cells = self.prop_u32("#address-cells")? as usize;
        let child_cells = self.prop_u32("#interrupt-cells")? as usize;
        if unit_cells > MAX_UNIT_CELLS || child_cells == 0 || child_cells > MAX_INTERRUPT_CELLS {
            return None;
        }
        Some(InterruptMap {
            fdt: self.fdt,
            data: self.property("interrupt-map")?,
            unit_cells,
            child_cells,
        })
    }

    /// `interrupt-map-mask`, applied to a child unit address and specifier before matching
    /// (all ones when absent).
    pub fn interrupt_map_mask(&self) -> [u32; MAX_UNIT_CELLS + MAX_INTERRUPT_CELLS] {
        let mut mask = [u32::MAX; MAX_UNIT_CELLS + MAX_INTERRUPT_CELLS];
        if let Some(data) = self.property("interrupt-map-mask") {
            for (i, m) in mask.iter_mut().enumerate() {
                match be32(data, i * 4) {
                    Some(v) => *m = v,
                    None => break,
                }
            }
        }
        mask
    }

    /// An ID map such as `iommu-map` or `msi-map` (Linux
    /// `Documentation/devicetree/bindings/pci/pci-iommu.txt`): tuples of
    /// `(id-base, phandle, out-base, length)`, one cell each.
    pub fn id_map(&self, name: &str) -> IdMap<'a> {
        IdMap {
            data: self.property(name).unwrap_or(&[]),
        }
    }
}

/// Largest child unit address in an `interrupt-map` (PCI uses 3 cells).
pub const MAX_UNIT_CELLS: usize = 3;

/// One `interrupt-map` entry.
#[derive(Clone, Copy)]
pub struct MapEntry<'a> {
    /// Child unit address followed by the child interrupt specifier.
    pub child: [u32; MAX_UNIT_CELLS + MAX_INTERRUPT_CELLS],
    pub child_len: usize,
    pub parent: Node<'a>,
    pub parent_spec: Specifier,
}

impl MapEntry<'_> {
    /// Whether `key` (unit address then specifier, as `child`) masked by `mask` selects this
    /// entry.
    pub fn matches(&self, key: &[u32], mask: &[u32]) -> bool {
        key.len() == self.child_len
            && key
                .iter()
                .zip(&self.child)
                .zip(mask)
                .all(|((k, c), m)| k & m == *c)
    }
}

pub struct InterruptMap<'a> {
    fdt: Fdt<'a>,
    data: &'a [u8],
    unit_cells: usize,
    child_cells: usize,
}

impl<'a> Iterator for InterruptMap<'a> {
    type Item = MapEntry<'a>;

    fn next(&mut self) -> Option<MapEntry<'a>> {
        let child_len = self.unit_cells + self.child_cells;
        let mut child = [0u32; MAX_UNIT_CELLS + MAX_INTERRUPT_CELLS];
        for (i, c) in child.iter_mut().take(child_len).enumerate() {
            *c = be32(self.data, i * 4)?;
        }
        let phandle = be32(self.data, child_len * 4)?;
        let parent = self.fdt.find_phandle(phandle)?;
        let parent_cells = parent.prop_u32("#interrupt-cells")? as usize;
        let parent_unit = parent.prop_u32("#address-cells").unwrap_or(0) as usize;
        if parent_cells == 0 || parent_cells > MAX_INTERRUPT_CELLS || parent_unit > MAX_UNIT_CELLS
        {
            return None;
        }
        let spec_at = (child_len + 1 + parent_unit) * 4;
        let mut cells = [0u32; MAX_INTERRUPT_CELLS];
        for (i, c) in cells.iter_mut().take(parent_cells).enumerate() {
            *c = be32(self.data, spec_at + i * 4)?;
        }
        self.data = self.data.get(spec_at + parent_cells * 4..)?;
        Some(MapEntry {
            child,
            child_len,
            parent,
            parent_spec: Specifier {
                cells,
                len: parent_cells,
            },
        })
    }
}

/// One `(id-base, phandle, out-base, length)` tuple of an ID map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdMapEntry {
    pub id_base: u32,
    pub phandle: u32,
    pub out_base: u32,
    pub length: u32,
}

impl IdMapEntry {
    /// The output ID for `id`, if this entry covers it.
    pub fn map(&self, id: u32) -> Option<u32> {
        let offset = id.checked_sub(self.id_base)?;
        (offset < self.length).then(|| self.out_base.wrapping_add(offset))
    }
}

pub struct IdMap<'a> {
    data: &'a [u8],
}

impl Iterator for IdMap<'_> {
    type Item = IdMapEntry;

    fn next(&mut self) -> Option<IdMapEntry> {
        let entry = IdMapEntry {
            id_base: be32(self.data, 0)?,
            phandle: be32(self.data, 4)?,
            out_base: be32(self.data, 8)?,
            length: be32(self.data, 12)?,
        };
        self.data = &self.data[16..];
        Some(entry)
    }
}

/// Phandle-list properties: entries are `<phandle args...>`, where the provider's `#…-cells`
/// property gives the number of argument cells (Devicetree Specification and the Linux
/// bindings for clocks, resets, power domains, IOMMUs, DMA, PHYs, mailboxes, interrupts).
const CELL_LISTS: &[(&str, &str)] = &[
    ("clocks", "#clock-cells"),
    ("resets", "#reset-cells"),
    ("power-domains", "#power-domain-cells"),
    ("iommus", "#iommu-cells"),
    ("dmas", "#dma-cells"),
    ("phys", "#phy-cells"),
    ("mboxes", "#mbox-cells"),
    ("interrupts-extended", "#interrupt-cells"),
];

/// Vendor properties holding one phandle followed by optional arguments. GS101 mainline DT
/// uses both `samsung,sysreg = <&sysreg>` (CMUs) and `samsung,sysreg = <&sysreg offset>`
/// (USIs), so the argument count is not fixed.
const SINGLE_PHANDLE: &[&str] = &["samsung,sysreg", "samsung,pmu-syscon"];

/// Upper bound on argument cells per entry; larger values mean a malformed provider.
const MAX_ARG_CELLS: usize = 16;

fn is_pinctrl_state(name: &str) -> bool {
    name.strip_prefix("pinctrl-")
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

impl<'a> Node<'a> {
    /// Calls `f(property, supplier)` for every node this device depends on: its interrupt
    /// parent (if it has `interrupts`), the parents in its `interrupt-map` and the IOMMUs in
    /// its `iommu-map` (a PCI host bridge), and phandles in clocks, resets, power-domains,
    /// iommus, dmas, phys, mboxes, interrupts-extended, `gpios`/`*-gpios`, `*-supply`,
    /// `pinctrl-N` and known vendor properties. `msi-map` is not followed: no MSI controller
    /// has a driver yet, and devices use INTx. Properties of descendants without their own `compatible`
    /// (e.g. the keys under `gpio-keys`) count as the device's own.
    ///
    /// `resolve` maps a phandle to its node; pass `|p| fdt.find_phandle(p)` or an index.
    /// The supplier may be a sub-node (a pinctrl state); mapping it to a device is the caller's.
    pub fn for_each_supplier(
        &self,
        resolve: &impl Fn(u32) -> Option<Node<'a>>,
        f: &mut impl FnMut(&'a str, Node<'a>),
    ) {
        self.own_suppliers(resolve, f);
        for child in self.children() {
            if child.property("compatible").is_none() {
                child.for_each_supplier(resolve, f);
            }
        }
    }

    fn own_suppliers(
        &self,
        resolve: &impl Fn(u32) -> Option<Node<'a>>,
        f: &mut impl FnMut(&'a str, Node<'a>),
    ) {
        if self.property("interrupts").is_some() {
            let mut node = Some(*self);
            while let Some(n) = node {
                if let Some(phandle) = n.prop_u32("interrupt-parent") {
                    if let Some(parent) = resolve(phandle) {
                        f("interrupts", parent);
                    }
                    break;
                }
                node = n.parent();
            }
        }
        for prop in self.properties() {
            let name = prop.name;
            if name == "interrupt-map" {
                // Every distinct parent (usually one interrupt controller).
                let mut seen: [u32; 4] = [0; 4];
                for entry in self.interrupt_map().into_iter().flatten() {
                    let ph = entry.parent.prop_u32("phandle").unwrap_or(0);
                    if seen.contains(&ph) {
                        continue;
                    }
                    if let Some(slot) = seen.iter_mut().find(|s| **s == 0) {
                        *slot = ph;
                    }
                    if let Some(parent) = resolve(ph) {
                        f(name, parent);
                    }
                }
            } else if name == "iommu-map" {
                let mut last = 0;
                for entry in self.id_map(name) {
                    if entry.phandle != last
                        && let Some(iommu) = resolve(entry.phandle)
                    {
                        f(name, iommu);
                    }
                    last = entry.phandle;
                }
            } else if let Some(&(_, cells)) = CELL_LISTS.iter().find(|(n, _)| *n == name) {
                phandle_list(name, prop.value, Some(cells), resolve, f);
            } else if name == "gpios" || name.ends_with("-gpios") || name.ends_with("-gpio") {
                phandle_list(name, prop.value, Some("#gpio-cells"), resolve, f);
            } else if name.ends_with("-supply") || is_pinctrl_state(name) {
                phandle_list(name, prop.value, None, resolve, f);
            } else if SINGLE_PHANDLE.contains(&name)
                && let Some(provider) = be32(prop.value, 0).and_then(resolve)
            {
                f(name, provider);
            }
        }
    }
}

fn phandle_list<'a>(
    name: &'a str,
    value: &[u8],
    cells_prop: Option<&str>,
    resolve: &impl Fn(u32) -> Option<Node<'a>>,
    f: &mut impl FnMut(&'a str, Node<'a>),
) {
    let mut pos = 0usize;
    while let Some(phandle) = be32(value, pos) {
        if phandle == 0 {
            pos += 4; // empty slot in a GPIO list
            continue;
        }
        let Some(provider) = resolve(phandle) else {
            return;
        };
        let args = cells_prop.map_or(0, |c| provider.prop_u32(c).unwrap_or(0) as usize);
        if args > MAX_ARG_CELLS {
            return;
        }
        f(name, provider);
        pos += (1 + args) * 4;
    }
}

/// Displays a node's absolute path.
#[derive(Clone, Copy)]
pub struct NodePath<'a>(Node<'a>);

impl fmt::Display for NodePath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = &self.0;
        if n.depth == 0 {
            return f.write_str("/");
        }
        for d in 1..n.depth {
            let name = n
                .fdt
                .node_at(n.ancestors[d], d, n.ancestors)
                .map_or("?", |a| a.name);
            write!(f, "/{name}")?;
        }
        write!(f, "/{}", n.name)
    }
}

pub struct NodeIter<'a> {
    fdt: Fdt<'a>,
    pos: usize,
    depth: usize,
    ancestors: [usize; MAX_DEPTH],
    done: bool,
}

impl<'a> Iterator for NodeIter<'a> {
    type Item = Node<'a>;

    fn next(&mut self) -> Option<Node<'a>> {
        while !self.done {
            let Some(token) = self.fdt.token(self.pos) else {
                break;
            };
            match token {
                FDT_BEGIN_NODE => {
                    let Some(node) = self.fdt.node_at(self.pos, self.depth, self.ancestors) else {
                        break;
                    };
                    self.ancestors[self.depth] = self.pos;
                    self.depth += 1;
                    self.pos = node.props;
                    return Some(node);
                }
                FDT_END_NODE => {
                    let Some(d) = self.depth.checked_sub(1) else {
                        break;
                    };
                    self.depth = d;
                    self.pos += 4;
                    if d == 0 {
                        break;
                    }
                }
                FDT_PROP => match self.fdt.prop_at(self.pos) {
                    Some((_, next)) => self.pos = next,
                    None => break,
                },
                FDT_NOP => self.pos += 4,
                _ => break,
            }
        }
        self.done = true;
        None
    }
}

pub struct Children<'a> {
    parent: Node<'a>,
    pos: Option<usize>,
}

impl<'a> Iterator for Children<'a> {
    type Item = Node<'a>;

    fn next(&mut self) -> Option<Node<'a>> {
        let fdt = self.parent.fdt;
        let mut pos = self.pos.take()?;
        loop {
            match fdt.token(pos)? {
                FDT_PROP => pos = fdt.prop_at(pos)?.1,
                FDT_NOP => pos += 4,
                FDT_BEGIN_NODE => {
                    let mut ancestors = self.parent.ancestors;
                    ancestors[self.parent.depth] = self.parent.offset;
                    let child = fdt.node_at(pos, self.parent.depth + 1, ancestors)?;
                    self.pos = fdt.skip_node(pos);
                    return Some(child);
                }
                _ => return None,
            }
        }
    }
}

pub struct PropIter<'a> {
    fdt: Fdt<'a>,
    pos: Option<usize>,
}

impl<'a> Iterator for PropIter<'a> {
    type Item = Property<'a>;

    fn next(&mut self) -> Option<Property<'a>> {
        let mut pos = self.pos.take()?;
        loop {
            match self.fdt.token(pos)? {
                FDT_NOP => pos += 4,
                FDT_PROP => {
                    let (prop, next) = self.fdt.prop_at(pos)?;
                    self.pos = Some(next);
                    return Some(prop);
                }
                _ => return None,
            }
        }
    }
}

pub struct Strings<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Strings<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.rest.is_empty() {
            return None;
        }
        let end = self
            .rest
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.rest.len());
        let s = core::str::from_utf8(&self.rest[..end]).ok();
        self.rest = self.rest.get(end + 1..).unwrap_or(&[]);
        if s.is_none() {
            self.rest = &[];
        }
        s
    }
}

pub struct RegionIter<'a> {
    data: &'a [u8],
    ac: usize,
    sc: usize,
    pos: usize,
}

impl Iterator for RegionIter<'_> {
    type Item = Region;

    fn next(&mut self) -> Option<Region> {
        if self.ac > 2 || self.sc > 2 || self.ac + self.sc == 0 {
            return None;
        }
        let stride = (self.ac + self.sc) * 4;
        let end = self.pos.checked_add(stride)?;
        let entry = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(Region {
            base: read_cells(entry, 0, self.ac)?,
            size: read_cells(entry, self.ac * 4, self.sc)?,
        })
    }
}

/// Largest `#interrupt-cells` supported (GICv3 with PPI partitions uses 4).
pub const MAX_INTERRUPT_CELLS: usize = 4;

/// One interrupt specifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Specifier {
    cells: [u32; MAX_INTERRUPT_CELLS],
    len: usize,
}

impl Specifier {
    pub fn cells(&self) -> &[u32] {
        &self.cells[..self.len]
    }
}

pub struct Interrupts<'a> {
    data: &'a [u8],
    cells: usize,
}

impl Iterator for Interrupts<'_> {
    type Item = Specifier;

    fn next(&mut self) -> Option<Specifier> {
        let size = self.cells * 4;
        let chunk = self.data.get(..size)?;
        self.data = &self.data[size..];
        let mut cells = [0u32; MAX_INTERRUPT_CELLS];
        for (i, c) in cells.iter_mut().take(self.cells).enumerate() {
            *c = be32(chunk, i * 4)?;
        }
        Some(Specifier {
            cells,
            len: self.cells,
        })
    }
}

pub struct Reservations<'a> {
    data: &'a [u8],
    pos: Option<usize>,
}

impl Iterator for Reservations<'_> {
    type Item = Region;

    fn next(&mut self) -> Option<Region> {
        let pos = self.pos.take()?;
        let base = be64(self.data, pos)?;
        let size = be64(self.data, pos + 8)?;
        if base == 0 && size == 0 {
            return None;
        }
        self.pos = Some(pos + 16);
        Some(Region { base, size })
    }
}
