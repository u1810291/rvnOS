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
    for (i, node) in fdt.nodes().take(4096).enumerate() {
        let _ = write!(sink, "{}", node.path());
        let _ = node.properties().count();
        let _ = node.prop_strings("compatible").count();
        let _ = node.children().count();
        let _ = node.parent();
        let _ = node.regions().take(64).count();
        let _ = node.mmio_region(0);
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
