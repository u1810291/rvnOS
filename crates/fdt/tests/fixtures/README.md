# Device tree fixtures

| File | Source | License |
|---|---|---|
| `qemu-virt-gicv3.dtb` | QEMU 8.2.0: `-M virt,gic-version=3,dumpdtb=… -cpu cortex-a76 -m 128M`, recompacted with `dtc -I dtb -O dtb` | Machine output of QEMU |
| `qemu-virt-gicv3-el2.dtb` | Same with `virtualization=on` (PSCI over SMC) | Machine output of QEMU |
| `qemu-virt-gicv3-smp4.dtb` | Same with `-smp 4` | Machine output of QEMU |
| `qemu-virt-gicv3-smmuv3.dtb` | Same with `iommu=smmuv3` (SMMUv3 in front of the PCIe host bridge) | Machine output of QEMU |
| `gs101-raven-mainline.dtb` | Pixel 6 Pro mainline DT, built by `tools/fixtures/build-raven-dtb.sh` from Linux `1e61db4fe7c3` (`arch/arm64/boot/dts/exynos/google/gs101-raven.dts` and its includes) | GPL-2.0-only sources (see their SPDX headers); test input only, never linked into the kernel |

The tests read these files as untrusted input; expected values in the tests were taken from
`dtc -I dtb -O dts` of the same files.
