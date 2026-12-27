//! ELF64 parsing for the user-program loader. Produces a load plan; never touches memory.
//!
//! Format: System V gABI ("ELF-64 Object File Format") and the AArch64 ELF ABI (EM_AARCH64 =
//! 183, R_AARCH64_RELATIVE = 1027). Supported: little-endian ELF64 executables, static
//! (ET_EXEC) or position-independent (ET_DYN) with only RELATIVE relocations, which is what
//! our user programs are. Everything else is rejected, as are layouts the kernel must not map:
//! writable+executable segments, segments that share a page with different permissions, an
//! entry point outside executable code, relocations outside the image's writable segments,
//! more than [`MAX_SEGMENTS`] loadable segments, and images larger than [`MAX_IMAGE`] (so no
//! program maps more than that for its segments). The input is untrusted: malformed files
//! return errors, never panic. The plan takes a bounded amount of heap whatever the file says:
//! relocations are not stored, but read again from the file ([`Image::relocations`]).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;

pub const PAGE: u64 = 4096;
/// Largest span of virtual memory an image may cover.
pub const MAX_IMAGE: u64 = 64 << 20;
/// Most loadable segments a file may have.
pub const MAX_SEGMENTS: usize = 16;
/// Bytes of one `Elf64_Rela`.
const RELA_SIZE: u64 = 24;

const ET_EXEC: u16 = 2;
const ET_DYN: u16 = 3;
const EM_AARCH64: u16 = 183;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const DT_NULL: u64 = 0;
const DT_RELA: u64 = 7;
const DT_RELASZ: u64 = 8;
const DT_RELAENT: u64 = 9;
const DT_REL: u64 = 17;
const DT_JMPREL: u64 = 23;
const DT_RELR: u64 = 36;
pub const R_AARCH64_RELATIVE: u32 = 1027;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Truncated,
    NotElf64LittleEndian,
    NotAarch64,
    UnsupportedType(u16),
    BadProgramHeaders,
    NoLoadableSegments,
    SegmentOutOfFile,
    WritableAndExecutable,
    SegmentsSharePage,
    TooLarge,
    EntryNotExecutable,
    UnsupportedRelocations,
    UnsupportedRelocationType(u32),
    RelocationOutOfImage,
    /// A relocation targets a segment the program may not write.
    RelocationReadOnly,
    /// More than [`MAX_SEGMENTS`] loadable segments.
    TooManySegments,
    /// No heap for the load plan.
    NoMemory,
    /// A segment would lie outside the range the loader allows.
    OutsideRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub vaddr: u64,
    pub memsz: u64,
    pub offset: u64,
    pub filesz: u64,
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
}

impl Segment {
    /// Page-aligned virtual range covering the segment.
    pub fn pages(&self) -> (u64, u64) {
        (
            self.vaddr & !(PAGE - 1),
            (self.vaddr + self.memsz).next_multiple_of(PAGE),
        )
    }
}

/// `*(base + offset) = base + addend` (R_AARCH64_RELATIVE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relative {
    pub offset: u64,
    pub addend: u64,
}

impl Relative {
    /// The word to store when the image is loaded at `base`. The addend comes from the file
    /// and may be anything: the sum wraps, as the result is only a value the program sees.
    pub fn value(&self, base: u64) -> u64 {
        base.wrapping_add(self.addend)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub entry: u64,
    pub position_independent: bool,
    pub segments: Vec<Segment>,
    pub rela: RelaTable,
}

/// Where the relocation table lies in the file; [`Image::relocations`] reads it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelaTable {
    /// File offset of the first entry.
    pub offset: u64,
    pub count: u64,
}

/// `r_offset`, `r_info` and `r_addend` of the `Elf64_Rela` at `at`.
fn rela_at(data: &[u8], at: u64) -> Result<(u64, u64, u64), Error> {
    let at = usize::try_from(at)
        .ok()
        .filter(|at| at.checked_add(RELA_SIZE as usize).is_some())
        .ok_or(Error::Truncated)?;
    Ok((
        u64_at(data, at)?,
        u64_at(data, at + 8)?,
        u64_at(data, at + 16)?,
    ))
}

fn u16_at(d: &[u8], o: usize) -> Result<u16, Error> {
    Ok(u16::from_le_bytes(
        d.get(o..o + 2).ok_or(Error::Truncated)?.try_into().unwrap(),
    ))
}
fn u32_at(d: &[u8], o: usize) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(
        d.get(o..o + 4).ok_or(Error::Truncated)?.try_into().unwrap(),
    ))
}
fn u64_at(d: &[u8], o: usize) -> Result<u64, Error> {
    Ok(u64::from_le_bytes(
        d.get(o..o + 8).ok_or(Error::Truncated)?.try_into().unwrap(),
    ))
}

impl Image {
    /// The file bytes of `segment` (its first `filesz` bytes; the rest is zero-filled).
    pub fn file_bytes<'a>(&self, data: &'a [u8], segment: &Segment) -> &'a [u8] {
        let start = segment.offset as usize;
        &data[start..start + segment.filesz as usize]
    }

    /// The relocations, decoded from `data`: the bytes [`parse`] accepted, which it has
    /// checked entry by entry. Handed other bytes, it yields what they hold, up to where they
    /// end.
    pub fn relocations<'a>(&self, data: &'a [u8]) -> impl Iterator<Item = Relative> + use<'a> {
        let table = self.rela;
        (0..table.count).map_while(move |i| {
            let at = i.checked_mul(RELA_SIZE)?.checked_add(table.offset)?;
            let (offset, _, addend) = rela_at(data, at).ok()?;
            Some(Relative { offset, addend })
        })
    }

    /// Lowest and highest (exclusive) page-aligned virtual addresses used.
    pub fn extent(&self) -> (u64, u64) {
        let lo = self.segments.iter().map(|s| s.pages().0).min().unwrap_or(0);
        let hi = self.segments.iter().map(|s| s.pages().1).max().unwrap_or(0);
        (lo, hi)
    }

    /// Checks that every segment's pages, loaded at `base`, lie in `lowest..end`: the loader
    /// keeps them inside user space and clear of the stack.
    pub fn check_range(&self, base: u64, lowest: u64, end: u64) -> Result<(), Error> {
        for segment in &self.segments {
            let (lo, hi) = segment.pages();
            let inside = base.checked_add(lo).is_some_and(|lo| lo >= lowest)
                && base.checked_add(hi).is_some_and(|hi| hi <= end);
            if !inside {
                return Err(Error::OutsideRange);
            }
        }
        Ok(())
    }

    fn segment_containing(&self, vaddr: u64, len: u64) -> Option<&Segment> {
        self.segments.iter().find(|s| {
            vaddr >= s.vaddr
                && vaddr
                    .checked_add(len)
                    .is_some_and(|e| e <= s.vaddr + s.memsz)
        })
    }

    /// File offset of virtual address `vaddr` (within some segment's file bytes).
    fn file_offset(&self, vaddr: u64, len: u64) -> Option<u64> {
        let s = self.segment_containing(vaddr, len)?;
        (vaddr + len <= s.vaddr + s.filesz).then(|| s.offset + (vaddr - s.vaddr))
    }
}

pub fn parse(data: &[u8]) -> Result<Image, Error> {
    if data.get(0..4) != Some(b"\x7fELF".as_slice())
        || data.get(4) != Some(&2)
        || data.get(5) != Some(&1)
    {
        return Err(Error::NotElf64LittleEndian);
    }
    let e_type = u16_at(data, 16)?;
    if u16_at(data, 18)? != EM_AARCH64 {
        return Err(Error::NotAarch64);
    }
    let position_independent = match e_type {
        ET_EXEC => false,
        ET_DYN => true,
        other => return Err(Error::UnsupportedType(other)),
    };
    let entry = u64_at(data, 24)?;
    let phoff = u64_at(data, 32)? as usize;
    let phentsize = u16_at(data, 54)? as usize;
    let phnum = u16_at(data, 56)? as usize;
    if phentsize < 56 || phnum == 0 || phnum > 64 {
        return Err(Error::BadProgramHeaders);
    }

    let mut segments = Vec::new();
    let mut dynamic = None;
    for i in 0..phnum {
        let o = phoff
            .checked_add(i * phentsize)
            .ok_or(Error::BadProgramHeaders)?;
        if o.checked_add(56).is_none_or(|end| end > data.len()) {
            return Err(Error::Truncated);
        }
        let p_type = u32_at(data, o)?;
        let flags = u32_at(data, o + 4)?;
        let offset = u64_at(data, o + 8)?;
        let vaddr = u64_at(data, o + 16)?;
        let filesz = u64_at(data, o + 32)?;
        let memsz = u64_at(data, o + 40)?;
        match p_type {
            PT_LOAD if memsz > 0 => {
                if segments.len() == MAX_SEGMENTS {
                    return Err(Error::TooManySegments);
                }
                let end = offset.checked_add(filesz).ok_or(Error::SegmentOutOfFile)?;
                if filesz > memsz || end > data.len() as u64 {
                    return Err(Error::SegmentOutOfFile);
                }
                if vaddr.checked_add(memsz).is_none_or(|e| e > MAX_IMAGE * 16) {
                    return Err(Error::TooLarge);
                }
                let (w, x) = (flags & PF_W != 0, flags & PF_X != 0);
                if w && x {
                    return Err(Error::WritableAndExecutable);
                }
                segments.try_reserve(1).map_err(|_| Error::NoMemory)?;
                segments.push(Segment {
                    vaddr,
                    memsz,
                    offset,
                    filesz,
                    readable: flags & PF_R != 0,
                    writable: w,
                    executable: x,
                });
            }
            PT_DYNAMIC => dynamic = Some((offset, filesz)),
            _ => {}
        }
    }
    if segments.is_empty() {
        return Err(Error::NoLoadableSegments);
    }
    segments.sort_by_key(|s| s.vaddr);
    for pair in segments.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.pages().1 > b.pages().0 {
            // Overlapping pages can only be mapped once, with one set of permissions.
            return Err(Error::SegmentsSharePage);
        }
    }
    let mut image = Image {
        entry,
        position_independent,
        segments,
        rela: RelaTable::default(),
    };
    let (lo, hi) = image.extent();
    if hi - lo > MAX_IMAGE {
        return Err(Error::TooLarge);
    }
    if !image
        .segment_containing(entry, 4)
        .is_some_and(|s| s.executable)
    {
        return Err(Error::EntryNotExecutable);
    }

    if let Some((offset, size)) = dynamic {
        let (mut rela, mut relasz, mut relaent) = (None, 0, 24);
        let end = offset
            .checked_add(size)
            .filter(|&e| e <= data.len() as u64)
            .ok_or(Error::Truncated)?;
        let mut o = offset;
        while o + 16 <= end {
            let tag = u64_at(data, o as usize)?;
            let val = u64_at(data, o as usize + 8)?;
            match tag {
                DT_NULL => break,
                DT_RELA => rela = Some(val),
                DT_RELASZ => relasz = val,
                DT_RELAENT => relaent = val,
                DT_REL | DT_JMPREL | DT_RELR => return Err(Error::UnsupportedRelocations),
                _ => {}
            }
            o += 16;
        }
        if let Some(rela) = rela {
            if relaent != 24 || relasz % 24 != 0 {
                return Err(Error::UnsupportedRelocations);
            }
            let file = image.file_offset(rela, relasz).ok_or(Error::Truncated)?;
            let count = relasz / RELA_SIZE;
            for i in 0..count {
                let (off, info, _) = rela_at(data, file + i * RELA_SIZE)?;
                let kind = info as u32;
                if kind != R_AARCH64_RELATIVE || info >> 32 != 0 {
                    return Err(Error::UnsupportedRelocationType(kind));
                }
                match image.segment_containing(off, 8) {
                    None => return Err(Error::RelocationOutOfImage),
                    Some(s) if !s.writable => return Err(Error::RelocationReadOnly),
                    Some(_) => {}
                }
            }
            image.rela = RelaTable {
                offset: file,
                count,
            };
        }
    }
    Ok(image)
}
