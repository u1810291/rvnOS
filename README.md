# Rust mobile OS: kernel

An independent Rust kernel for AArch64. It is developed in QEMU and targets the Pixel 6 Pro
(Google Tensor GS101, "raven"). Research that drives the design is in `docs/research/reports/` (Track 1:
platform survey; Track 2: boot chain, hardware inventory, driver plan).

- All documents, by category: [`docs/README.md`](docs/README.md)
- Architecture: [`docs/design/kernel-architecture.md`](docs/design/kernel-architecture.md)
- Milestones, acceptance criteria, QEMU → Pixel plan: [`docs/plans/kernel-and-pixel-roadmap.md`](docs/plans/kernel-and-pixel-roadmap.md)

## Layout

```
kernel/                  boot orchestration + services (safe Rust; deny(unsafe_code))
  link.ld                PIE link at 0, Image layout, NOLOAD BSS + boot stack
crates/kcore/            trusted core: entry.s, vectors.s, sysregs, exceptions, PSCI,
                         timer, GIC CPU interface, BootCell/IrqCell, MMIO claim registry,
                         MMU enable + frame/heap glue (mm.rs), SMP bring-up, thread switch,
                         user address spaces, EL0 entry, checked user copies, DMA buffers
crates/mmio/             Io trait, MmioRegion, MockIo; DmaMemory trait, DMA barriers,
                         MockRam (host tests)
crates/fdt/              device tree parser (forbid(unsafe_code)), fixtures incl. Pixel 6 Pro DT
crates/hal/              hardware abstraction traits
crates/mm/               memory plan, bitmap allocator, heap, page tables, zones (safe; host-tested)
crates/devgraph/         device dependency graph from the DT: waves, budgets, failure propagation
crates/sched/            scheduler policy: priority run queues, slices, sleep/wake (safe; host-tested)
crates/elf/              ELF64 load plans for user programs (safe; host-tested, fuzzed)
user/                    user-space workspace: ulib runtime, init (embedded in the kernel) and programs for the disk
crates/drivers/          pl011 · samsung-uart (GS101) · gic-v3 · amba · pl031 · pl061
                         · pci (ECAM, BARs, capabilities, host bridge from the DT)
                         · smmu-v3 (stream table, stage-1 contexts, I/O page tables, queues)
                         · virtio (split virtqueues, mmio + pci transports, device model)
                         · virtio-blk · virtio-gpu · virtio-input (all forbid(unsafe_code))
scripts/                 build.sh · qemu.sh · test-qemu.sh · pixel-bootimg.sh
tools/                   check-image.py · make-test-disk.py · check-qemu-output.py
                         · fixtures/build-raven-dtb.sh
```

## Build and test

Requires rustup (the toolchain is pinned in `rust-toolchain.toml` and installs itself),
`qemu-system-aarch64` (tested with 8.2.0) and `python3`; `lz4` optional.

```sh
. "$HOME/.cargo/env"           # if rustup was installed with --no-modify-path
cargo test                     # host: fdt (incl. real QEMU + Pixel DTs), mmio, drivers
scripts/build.sh               # → target/kernel/release/Image (+ Image.lz4), header-checked
scripts/test-qemu.sh           # acceptance (4 CPUs): {EL1,EL2} × {A55,A76} + HVF with virtio-pci disk/GPU/keyboard
                               # behind an SMMUv3 (DMA isolation), the same devices with direct DMA,
                               # memory layouts, device-graph fault isolation, virtio, RTC alarm IRQ, power key,
                               # key-injection session with screenshot (M2-M4), UP, crash, shell
scripts/qemu.sh                # interactive: shell on the console; Ctrl-C and Ctrl-\ go to it,
                               # Ctrl-A x quits QEMU
scripts/qemu.sh --devices      # + virtio disk, GPU and keyboard; in the QEMU monitor (Ctrl-A c):
                               # `sendkey a` types, `screendump out.ppm` captures the display
scripts/qemu.sh --pci          # the same devices as PCI functions behind an SMMUv3 (--no-iommu: direct)
scripts/qemu.sh --el2 --append "selftest"
scripts/qemu.sh --hvf --smp 4 --append "selftest devgraph.verbose"   # real cores (Apple Silicon)
scripts/qemu.sh --devices --disk my-ext2.img --append "root=0"   # then `ls /`, `cat PATH` (read-only),
                               # `run PATH [ARGS] [| PATH [ARGS]] [&]`, `kill PID [SIGNAL]`
```

### CI

`.github/workflows/ci.yml` runs on every push to `main` and every pull request: host tests,
`cargo fmt --check`, `cargo kclippy` and the kernel image build. `qemu.yml` runs
`scripts/test-qemu.sh` on a Linux runner (TCG only; the HVF rows need Apple Silicon and are
skipped there). Run the same checks locally before pushing: `cargo test`, `cargo fmt --all
--check`, `cargo kclippy`, `scripts/test-qemu.sh`.
