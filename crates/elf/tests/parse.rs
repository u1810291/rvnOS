//! Load plans from hand-built ELF files (layout per the System V gABI).

use elf::{Error, Image, LoadError, Relative, Source};

/// The load plan of `data`, read as a byte slice.
fn parse(data: &[u8]) -> Result<Image, Error> {
    elf::parse(&mut { data }).map_err(format_error)
}

fn format_error(e: LoadError<Error>) -> Error {
    match e {
        LoadError::Format(e) | LoadError::Source(e) => e,
    }
}

fn relocations(image: &Image, data: &[u8]) -> Result<Vec<Relative>, Error> {
    let mut buffer = [0; 100];
    image
        .relocations(&mut { data }, &mut buffer)
        .collect::<Result<_, _>>()
        .map_err(format_error)
}

/// Everything a loader does with a file but the copying.
fn load(data: &[u8]) -> Result<(Image, Vec<Relative>), Error> {
    let image = parse(data)?;
    let relocations = relocations(&image, data)?;
    Ok((image, relocations))
}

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
        relocations(&img, &program().build()),
        Ok(vec![Relative {
            offset: 0x2018,
            addend: 0x1010
        }])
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
    assert_eq!(load(&b.build()), Err(Error::UnsupportedRelocationType(257)));
    let mut data = rela(0x9000, 1027, 0);
    data.extend_from_slice(&[0; 8]);
    let b = Builder::new()
        .seg(1, R | X, 0x1000, vec![0; 8], 8)
        .seg(1, R | W, 0x2000, data, 0x100)
        .seg(2, R, 0x3000, dynamic(&[(7, 0x2000), (8, 24), (0, 0)]), 32);
    assert_eq!(load(&b.build()), Err(Error::RelocationOutOfImage));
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
        let _ = load(&bad);
    }
}

// ---- FUZZ-001 (docs/testing/test-plan.md): structure-aware mutation with a safety oracle ----

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Values that break unchecked arithmetic: zero, page edges, the sign bit, the top of u64, and
/// the loader's own size limit.
fn boundary(rng: &mut Rng, len: usize) -> u64 {
    const FIXED: [u64; 20] = [
        0,
        1,
        2,
        7,
        8,
        0xfff,
        0x1000,
        0x1001,
        0xffff,
        0x1_0000,
        0x7fff_ffff,
        0x8000_0000,
        0xffff_ffff,
        0x1_0000_0000,
        1 << 47,
        (1 << 63) - 1,
        1 << 63,
        u64::MAX - 0xfff,
        u64::MAX - 1,
        u64::MAX,
    ];
    match rng.below(FIXED.len() + 6) {
        i if i < FIXED.len() => FIXED[i],
        20 => len as u64,
        21 => len as u64 + 1,
        22 => (len as u64).saturating_sub(1),
        23 => elf::MAX_IMAGE,
        24 => elf::MAX_IMAGE + 1,
        _ => elf::MAX_IMAGE - 0x1000,
    }
}

fn mutate(rng: &mut Rng, seed: &[u8], other: &[u8]) -> Vec<u8> {
    let mut b = seed.to_vec();
    for _ in 0..1 + rng.below(3) {
        match rng.below(7) {
            // A whole 8, 4 or 2 byte field replaced by a boundary value (hits header, program
            // header, dynamic and relocation fields alike, whatever their offset).
            0..=2 => {
                let width = [8, 4, 2][rng.below(3)];
                if b.len() >= width {
                    let at = rng.below(b.len() - width + 1) & !(width - 1);
                    let v = boundary(rng, b.len()).to_le_bytes();
                    b[at..at + width].copy_from_slice(&v[..width]);
                }
            }
            3 => {
                if !b.is_empty() {
                    let i = rng.below(b.len());
                    b[i] ^= 1 << rng.below(8);
                }
            }
            4 => {
                let keep = rng.below(b.len() + 1);
                b.truncate(keep);
            }
            5 => {
                if !b.is_empty() {
                    let at = rng.below(b.len());
                    let n = (1 + rng.below(40)).min(b.len() - at);
                    b.drain(at..at + n);
                }
            }
            _ => {
                if !other.is_empty() {
                    let from = rng.below(other.len());
                    let n = (1 + rng.below(80)).min(other.len() - from);
                    let at = rng.below(b.len() + 1);
                    b.splice(at..at, other[from..from + n].iter().copied());
                }
            }
        }
    }
    b
}

/// What the loader relies on: an accepted image can be loaded without a panic and obeys the
/// layout rules the crate documents.
fn assert_safe(data: &[u8], image: &elf::Image) {
    for s in &image.segments {
        assert!(s.filesz <= s.memsz, "filesz > memsz: {s:?}");
        let end = s
            .offset
            .checked_add(s.filesz)
            .expect("offset + filesz overflows");
        assert!(
            end <= data.len() as u64,
            "segment bytes outside the file: {s:?}"
        );
        let (lo, hi) = s.pages();
        assert!(lo < hi, "empty or inverted page range: {s:?}");
        assert!(
            !(s.writable && s.executable),
            "writable and executable: {s:?}"
        );
    }
    let (lo, hi) = image.extent();
    assert!(hi - lo <= elf::MAX_IMAGE, "image larger than MAX_IMAGE");
    for (i, a) in image.segments.iter().enumerate() {
        for b in &image.segments[i + 1..] {
            let (al, ah) = a.pages();
            let (bl, bh) = b.pages();
            if al < bh && bl < ah {
                assert!(
                    (a.readable, a.writable, a.executable)
                        == (b.readable, b.writable, b.executable),
                    "segments share a page with different permissions: {a:?} {b:?}"
                );
            }
        }
    }
    assert!(
        image
            .segments
            .iter()
            .any(|s| s.executable && image.entry >= s.vaddr && image.entry < s.vaddr + s.memsz),
        "entry {:#x} not inside an executable segment",
        image.entry
    );
    assert!(
        image.segments.len() <= elf::MAX_SEGMENTS,
        "too many segments"
    );
    // What comes before the first error is what the loader applies.
    let mut buffer = [0; 48];
    let (mut good, mut refused) = (0, false);
    for r in image.relocations(&mut { data }, &mut buffer) {
        assert!(!refused, "a relocation after an error");
        let Ok(r) = r else {
            refused = true;
            continue;
        };
        good += 1;
        let end = r
            .offset
            .checked_add(8)
            .expect("relocation offset overflows");
        assert!(
            image
                .segments
                .iter()
                .any(|s| s.writable && r.offset >= s.vaddr && end <= s.vaddr + s.memsz),
            "relocation at {:#x} outside the writable image",
            r.offset
        );
    }
    assert!(refused || good == image.rela.count, "a lost relocation");
}

fn seeds() -> Vec<Vec<u8>> {
    let mut tiny = Builder::new();
    tiny.e_type = 2; // ET_EXEC
    tiny = tiny.seg(1, R | X, 0x1000, vec![0xd5; 16], 16);
    vec![
        program().build(),
        tiny.build(),
        program().seg(1, R, 0x6000, vec![1; 64], 128).build(),
    ]
}

fn iterations() -> u64 {
    std::env::var("FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(20_000)
}

/// Runs `iters` mutations per seed on a worker thread; a hang (no progress for 30 s) or a
/// panic fails the test, naming the iteration and saving the input.
#[test]
fn structure_aware_mutations_never_panic_hang_or_yield_an_unsafe_image() {
    static PROGRESS: AtomicU64 = AtomicU64::new(0);
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    std::thread::spawn(move || {
        let seeds = seeds();
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        let mut accepted = 0u64;
        for iter in 0..iterations() {
            for (si, seed) in seeds.iter().enumerate() {
                let input = mutate(&mut rng, seed, &seeds[(si + 1) % seeds.len()]);
                PROGRESS.fetch_add(1, Ordering::Relaxed);
                let r = catch_unwind(AssertUnwindSafe(|| {
                    if let Ok(image) = parse(&input) {
                        assert_safe(&input, &image);
                        1u64
                    } else {
                        0
                    }
                }));
                match r {
                    Ok(n) => accepted += n,
                    Err(e) => {
                        let msg = e
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                            .unwrap_or_default();
                        let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
                            .join(format!("elf-fuzz-crash-{si}-{iter}.bin"));
                        let _ = std::fs::write(&path, &input);
                        let _ = tx.send(Err(format!(
                            "seed {si}, iteration {iter}: {msg}; input saved to {}",
                            path.display()
                        )));
                        return;
                    }
                }
            }
        }
        eprintln!(
            "elf fuzz: {} inputs, {accepted} accepted and checked by the oracle",
            iterations() * 3
        );
        // The mutator must still reach valid files, or the oracle never runs.
        let _ = tx.send(if accepted > 0 {
            Ok(())
        } else {
            Err("no mutated input was ever accepted".into())
        });
    });
    let (mut last, mut stuck) = (0, 0);
    loop {
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(r) => return r.unwrap(),
            Err(_) => {
                let now = PROGRESS.load(Ordering::Relaxed);
                stuck = if now == last { stuck + 1 } else { 0 };
                last = now;
                assert!(
                    stuck < 3,
                    "no progress for 30 s after {now} inputs: parse() hangs"
                );
            }
        }
    }
}

#[test]
fn the_oracle_rejects_images_the_loader_must_never_see() {
    // Controls: hand-made images that violate each rule must trip `assert_safe`.
    let data = vec![0u8; 64];
    let good = elf::Segment {
        vaddr: 0x1000,
        memsz: 32,
        offset: 0,
        filesz: 32,
        readable: true,
        writable: false,
        executable: true,
    };
    let image = |segments: Vec<elf::Segment>, entry| elf::Image {
        entry,
        position_independent: true,
        segments,
        rela: elf::RelaTable::default(),
    };
    assert_safe(&data, &image(vec![good], 0x1000));
    let bad = [
        image(
            vec![elf::Segment {
                filesz: 4096,
                memsz: 4096,
                ..good
            }],
            0x1000,
        ), // bytes outside the file
        image(
            vec![elf::Segment {
                writable: true,
                ..good
            }],
            0x1000,
        ), // W+X
        image(vec![good], 0x9000), // entry outside
        image(
            vec![elf::Segment {
                offset: u64::MAX - 4,
                ..good
            }],
            0x1000,
        ), // offset overflow
    ];
    for img in bad {
        assert!(
            catch_unwind(AssertUnwindSafe(|| assert_safe(&data, &img))).is_err(),
            "{img:?}"
        );
    }
}

// ---- Hostile files (P2.1: programs now come from disk) ----

/// A text segment and a data segment holding one relocation aimed at `target`.
fn relocating(target: u64, addend: u64) -> Vec<u8> {
    let mut data = rela(target, 1027, addend);
    data.extend_from_slice(&[0; 8]);
    Builder::new()
        .seg(1, R | X, 0x1000, vec![0; 32], 32)
        .seg(1, R | W, 0x2000, data, 0x100)
        .seg(2, R, 0x3000, dynamic(&[(7, 0x2000), (8, 24), (0, 0)]), 32)
        .build()
}

#[test]
fn relocations_only_into_writable_segments() {
    assert!(load(&relocating(0x2018, 0)).is_ok());
    assert_eq!(load(&relocating(0x1000, 0)), Err(Error::RelocationReadOnly));
    for outside in [0, 0x20f9, 0x5000, u64::MAX, u64::MAX - 7] {
        assert_eq!(
            load(&relocating(outside, 0)),
            Err(Error::RelocationOutOfImage),
            "{outside:#x}"
        );
    }
}

#[test]
fn a_huge_addend_wraps_instead_of_overflowing() {
    let (_, relocations) = load(&relocating(0x2018, u64::MAX)).unwrap();
    assert_eq!(relocations[0].value(0x80_0000_0000), 0x7f_ffff_ffff);
}

#[test]
fn relocations_of_other_bytes_stop_instead_of_panicking() {
    let file = program().build();
    let image = parse(&file).unwrap();
    for other in [
        &file[..0],
        &file[..64],
        &file[..image.rela.offset as usize + 23],
    ] {
        assert_eq!(relocations(&image, other), Err(Error::Truncated));
    }
    for rela in [
        elf::RelaTable {
            offset: u64::MAX - 8,
            count: 3,
        },
        elf::RelaTable {
            offset: 0,
            count: u64::MAX,
        },
    ] {
        let mut wrong = image.clone();
        wrong.rela = rela;
        let mut buffer = [0; 48];
        let items: Vec<_> = wrong
            .relocations(&mut file.as_slice(), &mut buffer)
            .take(3)
            .collect();
        assert!(items.len() == 1 && items[0].is_err(), "{items:?}");
    }
}

// ---- Files read piece by piece (P3.0) ----

/// `count` relocations of the words from 0x2000, each with its index as the addend.
fn many(count: u64) -> Vec<u8> {
    let table: Vec<u8> = (0..count)
        .flat_map(|i| rela(0x2000 + 8 * i, 1027, i))
        .collect();
    let size = table.len() as u64;
    Builder::new()
        .seg(1, R | X, 0x1000, vec![0; 32], 32)
        .seg(1, R | W, 0x2000, table, size.max(8 * count))
        .seg(2, R, 0x9000, dynamic(&[(7, 0x2000), (8, size)]), 32)
        .build()
}

/// A file that notes every read, can fail one, and can change bytes once they have been read.
struct Watched {
    data: Vec<u8>,
    reads: Vec<(u64, usize)>,
    fail_at: Option<usize>,
    /// Every byte handed out is spoilt for the next read of it.
    changing: bool,
}

#[derive(Debug, PartialEq)]
struct Broken;

impl Watched {
    fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            reads: Vec::new(),
            fail_at: None,
            changing: false,
        }
    }
}

impl Source for Watched {
    type Error = Broken;

    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), Broken> {
        if self.fail_at == Some(self.reads.len()) {
            self.reads.push((offset, buf.len()));
            return Err(Broken);
        }
        self.reads.push((offset, buf.len()));
        let at = usize::try_from(offset).map_err(|_| Broken)?;
        let bytes = self.data.get_mut(at..at + buf.len()).ok_or(Broken)?;
        buf.copy_from_slice(bytes);
        if self.changing {
            bytes.fill(0xff);
        }
        Ok(())
    }
}

fn load_from(source: &mut Watched) -> Result<Vec<Relative>, LoadError<Broken>> {
    let image = elf::parse(source)?;
    let mut buffer = [0; 3 * 24];
    image.relocations(source, &mut buffer).collect()
}

#[test]
fn a_source_that_fails_gives_its_own_error_at_every_read() {
    let mut whole = Watched::new(many(10));
    assert_eq!(load_from(&mut whole).map(|r| r.len()), Ok(10));
    let reads = whole.reads.len();
    // The header, 3 program headers, the dynamic table and 4 chunks of relocations.
    assert_eq!(reads, 9);
    for n in 0..reads {
        let mut source = Watched::new(many(10));
        source.fail_at = Some(n);
        assert_eq!(
            load_from(&mut source),
            Err(LoadError::Source(Broken)),
            "{n}"
        );
        assert_eq!(source.reads.len(), n + 1, "read on after the failure");
    }
}

#[test]
fn each_relocation_is_read_once_and_checked_as_it_is_used() {
    let file = many(10);
    let table = parse(&file).unwrap().rela;
    let (start, end) = (table.offset, table.offset + 24 * table.count);
    let mut source = Watched::new(file.clone());
    let image = elf::parse(&mut source).unwrap();
    let in_table = |&(at, len): &(u64, usize)| at < end && at + len as u64 > start;
    assert!(!source.reads.iter().any(in_table), "parse read the table");
    source.changing = true;
    let mut buffer = [0; 3 * 24];
    let loaded: Result<Vec<_>, _> = image.relocations(&mut source, &mut buffer).collect();
    assert_eq!(loaded.map(|r| r.len()), Ok(10));
    let read: u64 = source
        .reads
        .iter()
        .filter(|r| in_table(r))
        .map(|r| r.1 as u64)
        .sum();
    assert_eq!(read, 24 * table.count);
    // Bytes that changed since `parse` are what is checked.
    let again: Result<Vec<_>, _> = image.relocations(&mut source, &mut buffer).collect();
    assert_eq!(
        again,
        Err(LoadError::Format(Error::UnsupportedRelocationType(
            u32::MAX
        )))
    );
}

#[test]
fn any_buffer_of_an_entry_or_more_gives_every_relocation() {
    let file = many(100);
    let image = parse(&file).unwrap();
    for size in [24, 25, 47, 48, 72, 2400, 4096] {
        let mut buffer = vec![0; size];
        let addends: Vec<u64> = image
            .relocations(&mut file.as_slice(), &mut buffer)
            .map(|r| r.unwrap().addend)
            .collect();
        assert_eq!(addends, (0..100).collect::<Vec<_>>(), "{size}");
    }
    for size in [0, 23] {
        let mut buffer = vec![0; size];
        let items: Vec<_> = image
            .relocations(&mut file.as_slice(), &mut buffer)
            .take(3)
            .collect();
        assert_eq!(items, [Err(LoadError::Format(Error::Truncated))], "{size}");
    }
}

#[test]
fn the_dynamic_table_is_scanned_only_so_far() {
    let with = |entries: &[(u64, u64)]| {
        let size = 16 * entries.len() as u64;
        let b = Builder::new().seg(1, R | X, 0x1000, vec![0; 8], 8).seg(
            2,
            R,
            0x3000,
            dynamic(entries),
            size,
        );
        parse(&b.build()).map(|_| ())
    };
    let most = elf::MAX_DYNAMIC as usize;
    // DT_NEEDED (1) is one the loader passes over.
    let mut entries = vec![(1, 0); most];
    assert_eq!(with(&entries), Ok(()), "ends without DT_NULL in time");
    entries[most - 1] = (0, 0);
    entries.push((1, 0));
    assert_eq!(with(&entries), Ok(()), "DT_NULL is the last one looked at");
    entries[most - 1] = (1, 0);
    assert_eq!(with(&entries), Err(Error::DynamicTooLong));
    entries[most] = (0, 0);
    assert_eq!(with(&entries), Err(Error::DynamicTooLong));
}

#[test]
fn a_file_cut_at_any_length_is_refused() {
    let good = many(10);
    assert!(load(&good).is_ok());
    for len in 0..good.len() {
        assert!(load(&good[..len]).is_err(), "{len}");
    }
    let mut out = [0; 8];
    for offset in [good.len() as u64 - 7, u64::MAX - 3, u64::MAX] {
        assert_eq!(
            good.as_slice().read_at(offset, &mut out),
            Err(Error::Truncated)
        );
    }
}

#[test]
fn loadable_segments_are_capped() {
    let with = |n: u64| {
        let mut b = Builder::new();
        for i in 0..n {
            b = b.seg(1, R | X, 0x1000 * (i + 1), vec![0; 8], 8);
        }
        parse(&b.build()).map(|image| image.segments.len())
    };
    let most = elf::MAX_SEGMENTS;
    assert_eq!(with(most as u64), Ok(most));
    assert_eq!(with(most as u64 + 1), Err(Error::TooManySegments));
}

#[test]
fn sizes_offsets_and_overlaps_are_refused() {
    // More memory than one program may map.
    let huge = Builder::new().seg(1, R | X, 0x1000, vec![0; 8], 8).seg(
        1,
        R | W,
        0x10_0000,
        vec![0; 8],
        u64::MAX - 0x10_0000,
    );
    assert_eq!(parse(&huge.build()), Err(Error::TooLarge));
    let far = Builder::new().seg(1, R | X, 0x1000, vec![0; 8], 8).seg(
        1,
        R | W,
        elf::MAX_IMAGE + 0x2000,
        vec![0; 8],
        8,
    );
    assert_eq!(parse(&far.build()), Err(Error::TooLarge));
    let overlap = Builder::new()
        .seg(1, R | X, 0x1000, vec![0; 8], 0x3000)
        .seg(1, R | W, 0x2000, vec![0; 8], 8);
    assert_eq!(parse(&overlap.build()), Err(Error::SegmentsSharePage));
    // File bytes past the end, and an offset that overflows.
    let good = program().build();
    for offset in [good.len() as u64, u64::MAX, u64::MAX - 8] {
        let mut bad = good.clone();
        bad[64 + 8..64 + 16].copy_from_slice(&offset.to_le_bytes());
        assert_eq!(parse(&bad), Err(Error::SegmentOutOfFile), "{offset:#x}");
    }
    let mut outside = Builder::new().seg(1, R | X, 0x1000, vec![0; 8], 8);
    outside.entry = 0x5000;
    assert_eq!(parse(&outside.build()), Err(Error::EntryNotExecutable));
}

#[test]
fn segments_must_stay_inside_the_range_the_loader_gives() {
    let image = parse(&program().build()).unwrap();
    let base = 0x80_0000_0000;
    assert_eq!(image.check_range(base, base, base + 0x3000), Ok(()));
    // Reaching into what the loader keeps for the stack, below the range, or past 2^64.
    for (at, lowest, end) in [
        (base, base, base + 0x2000),
        (0, base, base + 0x3000),
        (u64::MAX - 0x1000, 0, u64::MAX),
    ] {
        assert_eq!(
            image.check_range(at, lowest, end),
            Err(Error::OutsideRange),
            "{at:#x}"
        );
    }
}

/// The ELF header and program headers of a build of user/init (static PIE, lld).
const REAL_HEADER: [u8; 568] = [
    0x7f, 0x45, 0x4c, 0x46, 0x02, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x03, 0x00, 0xb7, 0x00, 0x01, 0x00, 0x00, 0x00, 0x18, 0xb3, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc8, 0x0b, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x38, 0x00, 0x09, 0x00, 0x40, 0x00, 0x12, 0x00, 0x10, 0x00,
    0x06, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xf8, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf8, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x48, 0x2d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x48, 0x2d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x48, 0x2d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x48, 0x2d, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x48, 0x2d, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xd0, 0xad, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xd0, 0xad, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00,
    0x18, 0xdb, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0xdb, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x18, 0xdb, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x28, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xe8, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x40, 0xdd, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x40, 0xdd, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0xdd, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00,
    0x50, 0xdc, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x50, 0xdc, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x50, 0xdc, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x52, 0xe5, 0x74, 0x64, 0x04, 0x00, 0x00, 0x00, 0x18, 0xdb, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x18, 0xdb, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0xdb, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x28, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xe8, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x50, 0xe5, 0x74, 0x64, 0x04, 0x00, 0x00, 0x00,
    0x40, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x40, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x4c, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x4c, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x51, 0xe5, 0x74, 0x64, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Byte flips in a real header, with a fixed seed, never panic and never give an image that
/// breaks the loader's rules. The rest of the file is zeros (an empty dynamic section).
#[test]
fn byte_flips_in_a_real_header_are_harmless() {
    let mut good = REAL_HEADER.to_vec();
    good.resize(56640, 0);
    assert!(parse(&good).is_ok(), "the unchanged file loads");
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..20_000 {
        let mut bad = good.clone();
        for _ in 0..1 + rng.below(3) {
            let at = rng.below(REAL_HEADER.len());
            bad[at] ^= 1 + rng.below(255) as u8;
        }
        if let Ok(image) = parse(&bad) {
            assert_safe(&bad, &image);
        }
    }
}
