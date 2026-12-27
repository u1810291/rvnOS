//! ELF64 parsing for the user-program loader. Produces a load plan; never touches memory.
//!
//! Format: System V gABI ("ELF-64 Object File Format") and the AArch64 ELF ABI (EM_AARCH64 =
//! 183, R_AARCH64_RELATIVE = 1027). Supported: little-endian ELF64 executables, static
//! (ET_EXEC) or position-independent (ET_DYN) with only RELATIVE relocations, which is what
//! our user programs are. Everything else is rejected, as are layouts the kernel must not map:
//! writable+executable segments, segments that share a page with different permissions, an
//! entry point outside executable code, relocations outside the image's writable segments,
//! more than [`MAX_SEGMENTS`] loadable segments, a dynamic table longer than [`MAX_DYNAMIC`]
//! entries, and images larger than [`MAX_IMAGE`] (so no program maps more than that for its
//! segments). The input is untrusted: malformed files return errors, never panic.
//!
//! The file is read piece by piece through a [`Source`], so nothing here depends on its size:
//! the headers go through small buffers on the stack, and the plan takes a bounded amount of
//! heap whatever the file says. Relocations are neither stored nor read by [`parse`]: each
//! entry is read once, checked and handed to the loader in one step ([`Image::relocations`]),
//! so what is applied is what was checked.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;

pub const PAGE: u64 = 4096;
/// Largest span of virtual memory an image may cover.
pub const MAX_IMAGE: u64 = 64 << 20;
/// Most loadable segments a file may have.
pub const MAX_SEGMENTS: usize = 16;
/// Most entries of the dynamic table that are looked at. A file's size has no limit, so the
/// table's must.
pub const MAX_DYNAMIC: u64 = 4096;
/// Bytes of one `Elf64_Rela`.
const RELA_SIZE: u64 = 24;
/// Bytes of one `Elf64_Ehdr` and one `Elf64_Phdr`.
const EHDR_SIZE: usize = 64;
const PHDR_SIZE: usize = 56;
/// Bytes of one `Elf64_Dyn`, and how many of them are read at a time.
const DYN_SIZE: u64 = 16;
const DYN_CHUNK: usize = 16;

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
    /// More than [`MAX_DYNAMIC`] entries in the dynamic table without its end.
    DynamicTooLong,
}

/// What the file is read from.
pub trait Source {
    type Error;
    /// Bytes in the file.
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Fills the whole of `buf` from `offset`, or fails.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), Self::Error>;
}

impl Source for &[u8] {
    type Error = Error;

    fn len(&self) -> u64 {
        <[u8]>::len(self) as u64
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        let bytes = usize::try_from(offset)
            .ok()
            .and_then(|at| self.get(at..at.checked_add(buf.len())?))
            .ok_or(Error::Truncated)?;
        buf.copy_from_slice(bytes);
        Ok(())
    }
}

/// Why a file was not read: what it holds, or the [`Source`] it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadError<E> {
    Format(Error),
    Source(E),
}

impl<E> From<Error> for LoadError<E> {
    fn from(e: Error) -> Self {
        Self::Format(e)
    }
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
    /// The relocations, read from `source` through `buffer`, which holds at least one entry
    /// (24 bytes). Each entry is read once and checked as it is decoded: the caller stops at
    /// the first error, after which there is nothing more.
    pub fn relocations<'a, S: Source + ?Sized>(
        &'a self,
        source: &'a mut S,
        buffer: &'a mut [u8],
    ) -> Relocations<'a, S> {
        let whole = buffer.len() - buffer.len() % RELA_SIZE as usize;
        Relocations {
            image: self,
            source,
            buffer: buffer.get_mut(..whole).unwrap_or_default(),
            next: 0,
            filled: 0,
            used: 0,
            failed: false,
        }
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

/// The iterator of [`Image::relocations`].
pub struct Relocations<'a, S: Source + ?Sized> {
    image: &'a Image,
    source: &'a mut S,
    /// A whole number of entries.
    buffer: &'a mut [u8],
    /// Entries read from the source so far.
    next: u64,
    /// Bytes of `buffer` that hold entries, and how many of them are decoded.
    filled: usize,
    used: usize,
    failed: bool,
}

impl<S: Source + ?Sized> Relocations<'_, S> {
    fn entry(&mut self) -> Result<Relative, LoadError<S::Error>> {
        if self.used == self.filled {
            let table = self.image.rela;
            let room = (self.buffer.len() as u64) / RELA_SIZE;
            let count = room.min(table.count - self.next);
            let at = self
                .next
                .checked_mul(RELA_SIZE)
                .and_then(|done| done.checked_add(table.offset))
                .ok_or(Error::Truncated)?;
            // No larger than the buffer, so it fits a `usize`.
            let bytes = (count * RELA_SIZE) as usize;
            let chunk = self.buffer.get_mut(..bytes).filter(|c| !c.is_empty());
            let chunk = chunk.ok_or(Error::Truncated)?; // a buffer below one entry
            self.source.read_at(at, chunk).map_err(LoadError::Source)?;
            self.next += count;
            (self.filled, self.used) = (bytes, 0);
        }
        let entry = self.buffer.get(self.used..self.filled).unwrap_or_default();
        let (offset, info, addend) = (u64_at(entry, 0)?, u64_at(entry, 8)?, u64_at(entry, 16)?);
        self.used += RELA_SIZE as usize;
        let kind = info as u32;
        if kind != R_AARCH64_RELATIVE || info >> 32 != 0 {
            return Err(Error::UnsupportedRelocationType(kind).into());
        }
        match self.image.segment_containing(offset, 8) {
            None => Err(Error::RelocationOutOfImage.into()),
            Some(s) if !s.writable => Err(Error::RelocationReadOnly.into()),
            Some(_) => Ok(Relative { offset, addend }),
        }
    }
}

impl<S: Source + ?Sized> Iterator for Relocations<'_, S> {
    type Item = Result<Relative, LoadError<S::Error>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || (self.used == self.filled && self.next >= self.image.rela.count) {
            return None;
        }
        let entry = self.entry();
        self.failed = entry.is_err();
        Some(entry)
    }
}

/// The load plan of the file in `source`. Its relocations are not looked at, only where they
/// are: [`Image::relocations`] checks them.
pub fn parse<S: Source + ?Sized>(source: &mut S) -> Result<Image, LoadError<S::Error>> {
    let len = source.len();
    let mut header = [0u8; EHDR_SIZE];
    // What there is of the header: a short file fails at the first field it lacks.
    let have = usize::try_from(len).map_or(EHDR_SIZE, |len| len.min(EHDR_SIZE));
    let data = header.get_mut(..have).unwrap_or_default();
    source.read_at(0, data).map_err(LoadError::Source)?;
    let data: &[u8] = data;
    if data.get(0..4) != Some(b"\x7fELF".as_slice())
        || data.get(4) != Some(&2)
        || data.get(5) != Some(&1)
    {
        return Err(Error::NotElf64LittleEndian.into());
    }
    let e_type = u16_at(data, 16)?;
    if u16_at(data, 18)? != EM_AARCH64 {
        return Err(Error::NotAarch64.into());
    }
    let position_independent = match e_type {
        ET_EXEC => false,
        ET_DYN => true,
        other => return Err(Error::UnsupportedType(other).into()),
    };
    let entry = u64_at(data, 24)?;
    let phoff = u64_at(data, 32)?;
    let phentsize = u64::from(u16_at(data, 54)?);
    let phnum = u16_at(data, 56)? as usize;
    if phentsize < 56 || phnum == 0 || phnum > 64 {
        return Err(Error::BadProgramHeaders.into());
    }

    let mut segments = Vec::new();
    let mut dynamic = None;
    for i in 0..phnum {
        let o = phoff
            .checked_add(i as u64 * phentsize)
            .ok_or(Error::BadProgramHeaders)?;
        if o.checked_add(PHDR_SIZE as u64).is_none_or(|end| end > len) {
            return Err(Error::Truncated.into());
        }
        let mut header = [0u8; PHDR_SIZE];
        source.read_at(o, &mut header).map_err(LoadError::Source)?;
        let p_type = u32_at(&header, 0)?;
        let flags = u32_at(&header, 4)?;
        let offset = u64_at(&header, 8)?;
        let vaddr = u64_at(&header, 16)?;
        let filesz = u64_at(&header, 32)?;
        let memsz = u64_at(&header, 40)?;
        match p_type {
            PT_LOAD if memsz > 0 => {
                if segments.len() == MAX_SEGMENTS {
                    return Err(Error::TooManySegments.into());
                }
                let end = offset.checked_add(filesz).ok_or(Error::SegmentOutOfFile)?;
                if filesz > memsz || end > len {
                    return Err(Error::SegmentOutOfFile.into());
                }
                if vaddr.checked_add(memsz).is_none_or(|e| e > MAX_IMAGE * 16) {
                    return Err(Error::TooLarge.into());
                }
                let (w, x) = (flags & PF_W != 0, flags & PF_X != 0);
                if w && x {
                    return Err(Error::WritableAndExecutable.into());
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
        return Err(Error::NoLoadableSegments.into());
    }
    segments.sort_by_key(|s| s.vaddr);
    for pair in segments.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.pages().1 > b.pages().0 {
            // Overlapping pages can only be mapped once, with one set of permissions.
            return Err(Error::SegmentsSharePage.into());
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
        return Err(Error::TooLarge.into());
    }
    if !image
        .segment_containing(entry, 4)
        .is_some_and(|s| s.executable)
    {
        return Err(Error::EntryNotExecutable.into());
    }

    if let Some((offset, size)) = dynamic {
        let (mut rela, mut relasz, mut relaent) = (None, 0, 24);
        let end = offset
            .checked_add(size)
            .filter(|&e| e <= len)
            .ok_or(Error::Truncated)?;
        let entries = (end - offset) / DYN_SIZE;
        let mut chunk = [0u8; DYN_CHUNK * DYN_SIZE as usize];
        let mut ended = false;
        let mut index = 0;
        while !ended && index < entries.min(MAX_DYNAMIC) {
            let count = (entries.min(MAX_DYNAMIC) - index).min(DYN_CHUNK as u64);
            // No larger than the chunk, so it fits a `usize`.
            let bytes = chunk
                .get_mut(..(count * DYN_SIZE) as usize)
                .unwrap_or_default();
            source
                .read_at(offset + index * DYN_SIZE, bytes)
                .map_err(LoadError::Source)?;
            for entry in bytes.as_chunks::<{ DYN_SIZE as usize }>().0 {
                let (tag, val) = (u64_at(entry, 0)?, u64_at(entry, 8)?);
                match tag {
                    DT_NULL => {
                        ended = true;
                        break;
                    }
                    DT_RELA => rela = Some(val),
                    DT_RELASZ => relasz = val,
                    DT_RELAENT => relaent = val,
                    DT_REL | DT_JMPREL | DT_RELR => {
                        return Err(Error::UnsupportedRelocations.into());
                    }
                    _ => {}
                }
            }
            index += count;
        }
        if !ended && entries > MAX_DYNAMIC {
            return Err(Error::DynamicTooLong.into());
        }
        if let Some(rela) = rela {
            if relaent != RELA_SIZE || relasz % RELA_SIZE != 0 {
                return Err(Error::UnsupportedRelocations.into());
            }
            let file = image.file_offset(rela, relasz).ok_or(Error::Truncated)?;
            image.rela = RelaTable {
                offset: file,
                count: relasz / RELA_SIZE,
            };
        }
    }
    Ok(image)
}
