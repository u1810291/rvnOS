//! Memory plans computed from the real device trees (the same extraction the kernel does).

use fdt::Fdt;
use mm::plan::{self, Reservation};
use mm::range::PhysRange;

fn reservations(fdt: &Fdt) -> Vec<Reservation> {
    let to_range = |r: fdt::Region| PhysRange::new(r.base, r.size).unwrap();
    fdt.reserved_memory()
        .map(|(r, no_map)| Reservation {
            range: to_range(r),
            no_map,
        })
        .chain(fdt.reservations().map(|r| Reservation {
            range: to_range(r),
            no_map: false,
        }))
        .collect()
}

#[test]
fn qemu_plan_excludes_kernel_and_dtb() {
    let fdt = Fdt::new(include_bytes!(
        "../../fdt/tests/fixtures/qemu-virt-gicv3.dtb"
    ))
    .unwrap();
    let ram = fdt
        .memory()
        .map(|r| PhysRange::new(r.base, r.size).unwrap());
    // Addresses QEMU used in the K1 runs: image at 0x40200000 (136 KiB), DTB at 0x44000000 (1 MiB).
    let image = PhysRange::new(0x4020_0000, 0x2_2000).unwrap();
    let dtb = PhysRange::new(0x4400_0000, 0x10_0000).unwrap();
    let p = plan::compute(ram, reservations(&fdt), &[image, dtb]).unwrap();
    assert_eq!(
        p.map.as_slice(),
        [PhysRange {
            start: 0x4000_0000,
            end: 0x4800_0000
        }]
    );
    assert_eq!(
        p.usable.as_slice(),
        [
            PhysRange {
                start: 0x4000_0000,
                end: 0x4020_0000
            },
            PhysRange {
                start: 0x4022_2000,
                end: 0x4400_0000
            },
            PhysRange {
                start: 0x4410_0000,
                end: 0x4800_0000
            },
        ]
    );
}

#[test]
fn raven_no_map_regions_are_never_mapped() {
    let fdt = Fdt::new(include_bytes!(
        "../../fdt/tests/fixtures/gs101-raven-mainline.dtb"
    ))
    .unwrap();
    // The mainline DT has no /memory node (ABL adds it). Use a HYPOTHETICAL 2 GiB bank at
    // 0x80000000 just to exercise the reservations; the real map is unknown until E3.
    let ram = [PhysRange {
        start: 0x8000_0000,
        end: 0x1_0000_0000,
    }];
    let res = reservations(&fdt);
    let p = plan::compute(ram, res.iter().copied(), &[]).unwrap();
    for r in res.iter().filter(|r| r.no_map) {
        let r = r.range.align_outward(mm::PAGE_SIZE);
        assert!(
            p.map.as_slice().iter().all(|m| !m.overlaps(&r)),
            "{r:?} mapped"
        );
        assert!(
            p.usable.as_slice().iter().all(|u| !u.overlaps(&r)),
            "{r:?} usable"
        );
    }
    let removed: u64 = res
        .iter()
        .map(|r| r.range.align_outward(mm::PAGE_SIZE).len())
        .sum();
    assert_eq!(p.map.total(), 0x8000_0000 - removed);
}
