//! Load plans from hand-built ELF files (layout per the System V gABI).

use elf::{Error, Relative, parse};

/// A minimal ELF64 AArch64 file builder.
struct Builder {
    e_type: u16,
    machine: u16,
    entry: u64,
    /// (p_type, flags, vaddr, file contents, memsz)
    phdrs: Vec<(u32, u32, u64, Vec<u8>, u64)>,
}

impl Builder {
    fn new() -> Self {
        Self {
            e_type: 3,
            machine: 183,
            entry: 0x1000,
            phdrs: Vec::new(),
        }
    }

    fn seg(mut self, p_type: u32, flags: u32, vaddr: u64, bytes: Vec<u8>, memsz: u64) -> Self {
        self.phdrs.push((p_type, flags, vaddr, bytes, memsz));
        self
    }

    fn build(&self) -> Vec<u8> {
        let phoff = 64usize;
        let mut data_off = phoff + 56 * self.phdrs.len();
        let mut out = vec![0u8; data_off];
        out[0..4].copy_from_slice(b"\x7fELF");
        out[4] = 2;
        out[5] = 1;
        out[6] = 1;
        out[16..18].copy_from_slice(&self.e_type.to_le_bytes());
        out[18..20].copy_from_slice(&self.machine.to_le_bytes());
        out[24..32].copy_from_slice(&self.entry.to_le_bytes());
        out[32..40].copy_from_slice(&(phoff as u64).to_le_bytes());
        out[52..54].copy_from_slice(&64u16.to_le_bytes());
        out[54..56].copy_from_slice(&56u16.to_le_bytes());
        out[56..58].copy_from_slice(&(self.phdrs.len() as u16).to_le_bytes());
        for (i, (t, f, vaddr, bytes, memsz)) in self.phdrs.iter().enumerate() {
            let o = phoff + i * 56;
            out[o..o + 4].copy_from_slice(&t.to_le_bytes());
            out[o + 4..o + 8].copy_from_slice(&f.to_le_bytes());
            out[o + 8..o + 16].copy_from_slice(&(data_off as u64).to_le_bytes());
            out[o + 16..o + 24].copy_from_slice(&vaddr.to_le_bytes());
            out[o + 32..o + 40].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
            out[o + 40..o + 48].copy_from_slice(&memsz.to_le_bytes());
            out.extend_from_slice(bytes);
            data_off += bytes.len();
        }
        out
    }
}

const R: u32 = 4;
const W: u32 = 2;
const X: u32 = 1;

fn dynamic(entries: &[(u64, u64)]) -> Vec<u8> {
    entries
        .iter()
        .flat_map(|(t, v)| t.to_le_bytes().into_iter().chain(v.to_le_bytes()))
        .collect()
}

fn rela(offset: u64, kind: u64, addend: u64) -> Vec<u8> {
    [offset, kind, addend]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

fn program() -> Builder {
    // text at 0x1000, data at 0x2000 holding one RELATIVE relocation table and a pointer.
    let mut data = rela(0x2018, 1027, 0x1010);
    data.extend_from_slice(&[0u8; 8]);
    Builder::new()
        .seg(1, R | X, 0x1000, vec![0xd5; 32], 32)
        .seg(1, R | W, 0x2000, data, 0x100)
        .seg(
            2,
            R | W,
            0x3000,
            dynamic(&[(7, 0x2000), (8, 24), (9, 24), (0, 0)]),
            64,
        )
}

#[test]
fn parses_pie_with_relative_relocations() {
    let img = parse(&program().build()).unwrap();
    assert!(img.position_independent);
    assert_eq!(img.entry, 0x1000);
    assert_eq!(img.segments.len(), 2);
    assert!(img.segments[0].executable && !img.segments[0].writable);
    assert!(img.segments[1].writable && !img.segments[1].executable);
    assert_eq!(
        img.segments[1].memsz, 0x100,
        "bss part zero-filled by the loader"
    );
    assert_eq!(
        img.relocations,
        [Relative {
            offset: 0x2018,
            addend: 0x1010
        }]
    );
    assert_eq!(img.extent(), (0x1000, 0x3000));
}

#[test]
fn rejects_unsafe_layouts() {
    let wx = Builder::new().seg(1, R | W | X, 0x1000, vec![0; 8], 8);
    assert_eq!(parse(&wx.build()), Err(Error::WritableAndExecutable));
    let shared =
        Builder::new()
            .seg(1, R | X, 0x1000, vec![0; 8], 8)
            .seg(1, R | W, 0x1800, vec![0; 8], 8);
    assert_eq!(parse(&shared.build()), Err(Error::SegmentsSharePage));
    let mut no_exec = Builder::new().seg(1, R, 0x1000, vec![0; 8], 8);
    no_exec.entry = 0x1000;
    assert_eq!(parse(&no_exec.build()), Err(Error::EntryNotExecutable));
    let huge = Builder::new().seg(1, R | X, 0x1000, vec![0; 8], 128 << 20);
    assert_eq!(parse(&huge.build()), Err(Error::TooLarge));
}

#[test]
fn rejects_unsupported_files_and_relocations() {
    let mut b = program();
    b.machine = 62;
    assert_eq!(parse(&b.build()), Err(Error::NotAarch64));
    let mut b = program();
    b.e_type = 1;
    assert_eq!(parse(&b.build()), Err(Error::UnsupportedType(1)));
    // A symbol-based relocation (R_AARCH64_ABS64 = 257) needs a dynamic linker.
    let mut data = rela(0x2018, 257, 0);
    data.extend_from_slice(&[0; 8]);
    let b = Builder::new()
        .seg(1, R | X, 0x1000, vec![0; 8], 8)
        .seg(1, R | W, 0x2000, data, 0x100)
        .seg(2, R, 0x3000, dynamic(&[(7, 0x2000), (8, 24), (0, 0)]), 32);
    assert_eq!(
        parse(&b.build()),
        Err(Error::UnsupportedRelocationType(257))
    );
    let mut data = rela(0x9000, 1027, 0);
    data.extend_from_slice(&[0; 8]);
    let b = Builder::new()
        .seg(1, R | X, 0x1000, vec![0; 8], 8)
        .seg(1, R | W, 0x2000, data, 0x100)
        .seg(2, R, 0x3000, dynamic(&[(7, 0x2000), (8, 24), (0, 0)]), 32);
    assert_eq!(parse(&b.build()), Err(Error::RelocationOutOfImage));
    assert_eq!(parse(b"\x7fELF"), Err(Error::NotElf64LittleEndian));
}

#[test]
fn truncated_and_corrupted_input_never_panics() {
    let good = program().build();
    for phoff in [u64::MAX, u64::MAX - 8, u64::MAX - 60, 1 << 63] {
        let mut bad = good.clone();
        bad[32..40].copy_from_slice(&phoff.to_le_bytes());
        assert!(parse(&bad).is_err());
    }
    for len in 0..good.len() {
        let _ = parse(&good[..len]);
    }
    let mut x: u64 = 0x2545_f491_4f6c_dd1d;
    for _ in 0..20_000 {
        let mut bad = good.clone();
        for _ in 0..4 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let i = (x as usize) % bad.len();
            bad[i] = (x >> 32) as u8;
        }
        let _ = parse(&bad);
    }
}
