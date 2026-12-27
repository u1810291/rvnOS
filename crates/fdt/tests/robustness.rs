//! The DTB is bootloader input: corrupt or truncated data must never panic or hang the parser.
//! Integer overflow checks are on in test builds, so arithmetic bugs surface here too.

use fdt::Fdt;
use std::fmt::Write;

const SEEDS: [&[u8]; 3] = [
    include_bytes!("fixtures/qemu-virt-gicv3.dtb"),
    include_bytes!("fixtures/qemu-virt-gicv3-smmuv3.dtb"),
    include_bytes!("fixtures/gs101-raven-mainline.dtb"),
];

fn exercise(blob: &[u8]) {
    let Ok(fdt) = Fdt::new(blob) else { return };
    let mut sink = String::new();
    let _ = fdt.stdout();
    let _ = fdt.bootargs();
    let _ = fdt.memory().count();
    let _ = fdt.reservations().take(64).count();
    let _ = fdt.find_compatible(&["arm,gic-v3"]);
    let _ = fdt.reserved_memory().take(64).count();
    let _ = fdt.cpus().take(64).count();
    let _ = fdt.alias("serial0");
    let _ = fdt.resolve("/soc");
    let _ = fdt.resolve("serial0");
    let _ = fdt.find_node("/");
    let _ = fdt.find_phandle(1);
    let _ = fdt.root().map(|r| (r.address_cells(), r.size_cells()));
    for (i, node) in fdt.nodes().take(4096).enumerate() {
        let _ = write!(sink, "{}", node.path());
        let _ = node.properties().count();
        let _ = node.prop_strings("compatible").count();
        let _ = node.children().count();
        let _ = node.parent();
        let _ = node.regions().take(64).count();
        let _ = node.mmio_region(0);
        let _ = node.region(1);
        let _ = node.translate(0x1000);
        let _ = node.translate(u64::MAX);
        let _ = (
            node.prop_u32("phandle"),
            node.prop_u64("reg"),
            node.prop_str("status"),
        );
        let _ = (
            node.is_available(),
            node.unit_address(),
            node.depth(),
            node.offset(),
        );
        // interrupt_parent() is a linear phandle search; sample it to keep the test O(n).
        if i % 32 == 0
            && let Some(irqs) = node.interrupts()
        {
            let _ = irqs.take(64).count();
        }
        if i % 32 == 0 {
            node.for_each_supplier(&|p| fdt.find_phandle(p), &mut |_, _| {});
        }
        if let Some(map) = node.interrupt_map() {
            let _ = map.take(64).count();
        }
        let _ = node.interrupt_map_mask();
        let _ = node.id_map("iommu-map").take(64).count();
        sink.clear();
    }
}

struct XorShift(u64);
impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn truncated_inputs_do_not_panic() {
    for seed in SEEDS {
        for len in (0..seed.len()).step_by(37) {
            exercise(&seed[..len]);
        }
    }
}

#[test]
fn corrupted_inputs_do_not_panic() {
    let mut rng = XorShift(0x9e37_79b9_7f4a_7c15);
    for seed in SEEDS {
        for _ in 0..400 {
            let mut blob = seed.to_vec();
            for _ in 0..1 + rng.next() % 8 {
                let i = (rng.next() as usize) % blob.len();
                blob[i] = match rng.next() % 4 {
                    0 => blob[i] ^ (1 << (rng.next() % 8)),
                    1 => 0xff,
                    2 => 0,
                    _ => rng.next() as u8,
                };
            }
            exercise(&blob);
        }
    }
}

// ---- FUZZ-001 (docs/testing/test-plan.md): structure-aware mutation, hang watchdog ----

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

/// DTB header (Devicetree Specification, "Flattened Devicetree (DTB) Format"): big-endian u32
/// fields at these offsets: totalsize, off_dt_struct, off_dt_strings, off_mem_rsvmap, version,
/// last_comp_version, boot_cpuid_phys, size_dt_strings, size_dt_struct.
const HEADER_FIELDS: [usize; 9] = [4, 8, 12, 16, 20, 24, 28, 32, 36];

fn be32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_be_bytes(s.try_into().unwrap()))
}

fn put_be32(b: &mut [u8], o: usize, v: u32) {
    if let Some(s) = b.get_mut(o..o + 4) {
        s.copy_from_slice(&v.to_be_bytes());
    }
}

fn pick_boundary(rng: &mut XorShift, len: usize, original: u32) -> u32 {
    let fixed = [
        0,
        1,
        3,
        4,
        7,
        8,
        16,
        40,
        0x7fff_ffff,
        0x8000_0000,
        0xffff_fffc,
        0xffff_ffff,
        len as u32,
        len as u32 + 1,
        (len as u32).wrapping_sub(1),
        original.wrapping_add(1),
        original.wrapping_sub(1),
        original.wrapping_add(4),
        original.wrapping_sub(4),
    ];
    fixed[(rng.next() as usize) % fixed.len()]
}

fn mutate(rng: &mut XorShift, seed: &[u8], other: &[u8]) -> Vec<u8> {
    let mut b = seed.to_vec();
    for _ in 0..1 + rng.next() % 3 {
        match rng.next() % 7 {
            // A header field set to a boundary value.
            0 | 1 => {
                let o = HEADER_FIELDS[(rng.next() as usize) % HEADER_FIELDS.len()];
                let v = pick_boundary(rng, b.len(), be32(&b, o));
                put_be32(&mut b, o, v);
            }
            // A token or property header inside the structure block replaced.
            2 | 3 => {
                let (off, size) = (be32(seed, 8) as usize, be32(seed, 36) as usize);
                if size >= 8 && off.saturating_add(size) <= b.len() {
                    let at = off + ((rng.next() as usize) % (size / 4)) * 4;
                    let v = match rng.next() % 4 {
                        0 => (rng.next() % 11) as u32, // a token value 0..=10
                        1 => 0xffff_ffff,
                        2 => pick_boundary(rng, b.len(), be32(&b, at)),
                        _ => rng.next() as u32,
                    };
                    put_be32(&mut b, at, v);
                }
            }
            4 => {
                let at = (rng.next() as usize) % (b.len() + 1);
                let n = (1 + rng.next() as usize % 64).min(b.len() - at);
                b.drain(at..at + n);
            }
            5 => {
                let at = (rng.next() as usize) % (b.len() + 1);
                let junk: Vec<u8> = (0..1 + rng.next() % 64).map(|_| rng.next() as u8).collect();
                b.splice(at..at, junk);
            }
            _ => {
                if !other.is_empty() {
                    let from = (rng.next() as usize) % other.len();
                    let n = (1 + rng.next() as usize % 200).min(other.len() - from);
                    let at = (rng.next() as usize) % (b.len() + 1);
                    b.splice(at..at, other[from..from + n].iter().copied());
                }
            }
        }
    }
    b
}

fn iterations() -> u64 {
    std::env::var("FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100)
}

/// Mutated blobs must never panic (overflow checks are on in test builds) and never hang: a
/// worker runs them, and no progress for 30 s fails the test.
#[test]
fn structure_aware_mutations_never_panic_or_hang() {
    static PROGRESS: AtomicU64 = AtomicU64::new(0);
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    std::thread::spawn(move || {
        let mut rng = XorShift(0x2545_f491_4f6c_dd1d);
        let mut parsed = 0u64;
        for iter in 0..iterations() {
            for (si, seed) in SEEDS.iter().enumerate() {
                let input = mutate(&mut rng, seed, SEEDS[(si + 1) % SEEDS.len()]);
                PROGRESS.fetch_add(1, Ordering::Relaxed);
                let r = catch_unwind(AssertUnwindSafe(|| {
                    let ok = Fdt::new(&input).is_ok();
                    exercise(&input);
                    ok
                }));
                match r {
                    Ok(ok) => parsed += u64::from(ok),
                    Err(e) => {
                        let msg = e
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                            .unwrap_or_default();
                        let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
                            .join(format!("fdt-fuzz-crash-{si}-{iter}.dtb"));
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
            "fdt fuzz: {} inputs, {parsed} still parsed (and were exercised in full)",
            iterations() * 3
        );
        // Some mutants must still parse, or only the header check is being tested.
        let _ = tx.send(if parsed > 0 {
            Ok(())
        } else {
            Err("no mutated blob ever parsed".into())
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
                    "no progress for 30 s after {now} inputs: the parser hangs"
                );
            }
        }
    }
}

/// Differential check: two ways of walking the tree must agree on a well-formed blob.
#[test]
fn flat_and_recursive_walks_agree_on_the_fixtures() {
    fn count(node: fdt::Node<'_>, depth: usize) -> usize {
        assert!(depth < 64);
        1 + node.children().map(|c| count(c, depth + 1)).sum::<usize>()
    }
    for seed in SEEDS {
        let fdt = Fdt::new(seed).unwrap();
        assert_eq!(fdt.nodes().count(), count(fdt.root().unwrap(), 0));
    }
}
