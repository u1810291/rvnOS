# Track 2, part 3: Rust driver architecture evidence, and REA as an investigation tool

Reference date 2026-12-20. Working notes in English.

## A. Rust driver architecture

### A.1 Evidence ledger

| ID | Claim | Evidence | Source | Date/version | Class | Limitations |
|---|---|---|---|---|---|---|
| T2-R01 | Rust-for-Linux models DMA coherent memory as an owned object tied to a bound device. It is released on drop. The authors document a known soundness gap. | `rust/kernel/dma.rs`: "An abstraction of the `dma_alloc_coherent` API … The region is released once [`Coherent`] is dropped." "The lifetime parameter ties DMA allocations to the device's bound scope … However, if a `Coherent` is leaked (e.g. via `mem::forget`), device resources such as IOMMU mappings will not be released. Making all constructors `unsafe` to prevent this is considered too restrictive for the common case; this soundness hole is accepted for now." | [dma.rs @ master](https://raw.githubusercontent.com/torvalds/linux/master/rust/kernel/dma.rs) | master 1e61db4f, 2026-12-20 | A | Linux-specific. It shows that lifetime-based ownership of DMA memory does not by itself make device access sound. |
| T2-R02 | RfL provides typed MMIO views (`Mmio`, `RelaxedMmio`, `MmioRaw`, `Region<SIZE>`) and `Devres`, which revokes access to a resource when the device unbinds. | `io.rs`: `pub struct Mmio<'a, T: ?Sized>`, `RelaxedMmio`, `io_read!`/`io_write!` macros; `devres.rs`: "[`Devres`] represents an abstraction for the kernel devres (device resource management)"; example `devres.try_access().ok_or(ENXIO)?` | [io.rs](https://raw.githubusercontent.com/torvalds/linux/master/rust/kernel/io.rs), [devres.rs](https://raw.githubusercontent.com/torvalds/linux/master/rust/kernel/devres.rs) | 2026-12-20 | A | Design reference only. GPL-2.0 code (copying it is H). |
| T2-R03 | Standalone MMIO crates exist for non-Linux kernels. **safe-mmio** (Google, `UniqueMmioPointer<T>` "roughly equivalent to an `&mut T` for a memory-mapped IO device", typed `ReadOnly`/`WriteOnly`/`ReadPure` fields, "This is not an officially supported Google product"), and **tock-registers** ("Memory-Mapped I/O and register interface developed for Tock"). | crates.io API: safe-mmio 0.4.2 (2026-12-10); tock-registers 0.12.0 (2026-11-04); safe-mmio README | [safe-mmio](https://github.com/google/safe-mmio); [tock-registers](https://github.com/tock/tock-registers) | 2026-12 | A (existence, README text) | Licenses not checked here: ⟨перепроверить⟩ before use. |
| T2-R04 | Language-based isolation can reach near-native driver performance on x86 servers. | RedLeaf NVMe: 453K vs SPDK 454K IOPS ("less than 1% slower") | Track 1 q09-11, #2 (OSDI'20 PDF read) | 2020 | A (paper) | x86, NIC/NVMe only. Not phone SoC drivers. |
| T2-R05 | Driver fault isolation and recovery in commodity and microkernel OSes are established research lines. | Nooks: "Improving the reliability of commodity operating systems", Swift, Bershad, Levy, SOSP 2003, DOI 10.1145/945445.945466. MINIX 3: "Failure Resilience for Device Drivers", Herder, Bos, Gras, Homburg, Tanenbaum, DSN 2007, DOI 10.1109/DSN.2007.46 | Crossref metadata | — | A (bibliographic only) | **Content not read**: no abstract was available via Crossref or Semantic Scholar. No result numbers are claimed. |
| T2-R06 | Commercial precedents for drivers outside the kernel: Fuchsia DFv2 ("Every driver lives in a driver host… Each driver host is a process"; "has not achieved ABI stability yet"); Apple DriverKit ("run in user space", not listed for iPhone); XNU hybrid. | Track 1 §5.1 | — | 2026-12 | A | No performance data for the phone class (track 1 E). |
| T2-R07 | Track 1 reported no primary-source comparison of seL4, Zircon, XNU and Linux on one platform, and no energy or memory measurement for any of them on phone hardware. | Track 1 §5.1 | — | — | E | — |

### A.2 How the GS101 facts constrain the architecture (F)

| Constraint (source) | Consequence |
|---|---|
| ACPM firmware owns DVFS, regulators and thermal through mailbox IPC (track 1) | Power management is an IPC client, not register-level control. A "power manager service" is a natural boundary in any architecture. |
| 28 SysMMU v8 + 33 S2MPU (t2-2) | Device DMA isolation hardware exists. Userspace or isolated drivers can be made DMA-safe only if we program these units. Until then, any driver with DMA is in the TCB regardless of the kernel design. |
| Probe-order fragility (`deferred_probe_timeout=60`, Q6-19) | We need an explicit dependency graph (clocks → regulators/ACPM → power domains → buses → devices) instead of retry-on-defer. |
| Shared buses with other processors (touch SPI ↔ AoC, t2-2; UWB reset via AoC) | Some "drivers" are protocols with firmware running on other cores. Isolation does not remove dependence on that firmware. |
| A single developer; every driver is rewritten for a non-Linux kernel (track 1 §7.4) | The architecture must minimise per-driver boilerplate and allow host-side unit tests. |

### A.3 Options compared (F, with evidence pointers)

| Criterion | Monolithic Rust kernel | Microkernel (drivers as processes) | Hybrid / framekernel (Asterinas-style: unsafe confined to a small core, drivers in safe Rust in one address space) |
|---|---|---|---|
| Fault isolation | Language safety only. A panic or logic bug takes down the kernel. | Address-space isolation plus restart (Nooks/MINIX lineage, T2-R05, content not read). For DMA drivers this needs IOMMU programming. | Language isolation. RedLeaf shows domain recovery is possible without hardware isolation (T2-R04). |
| Performance evidence | None for phones | seL4 IPC microbenchmarks only; no phone macrobenchmarks (track 1) | RedLeaf near-native on x86 (T2-R04) |
| Effort for one developer | Lowest | Highest (IPC, capability and driver-host machinery before the first useful driver) | Medium |
| Fit with ACPM/AoC IPC style | Neutral | Natural | Neutral |
| Precedent on a phone | Kestrel (framekernel, OnePlus 6, boot-level only, track 1 B) | OKL4 on Motorola Evoke (track 1 B) | Kestrel |

**Recommendation basis (F):** start with a **framekernel-style kernel**:
- `unsafe` is confined to a small core: MMU, GIC, exception vectors, DMA/IOMMU and an MMIO primitive;
- drivers are `#![forbid(unsafe_code)]` crates behind trait interfaces;
- an explicit init dependency graph replaces retry-on-defer;
- device-tree-driven binding.

Keep the driver interface narrow enough (message-shaped: requests and completions) that a driver can later be moved into a separate address space once SysMMU/S2MPU programming exists. **Why not a microkernel first:** without IOMMU control, user-space DMA drivers give no real isolation (A.2), and the IPC machinery costs effort before the first pixel. That is a sequencing argument, not an ideological one.

### A.4 Testing strategy evidence

- QEMU `virt` is where Asterinas, moss, ArceOS and Hermit document AArch64 (track 1 §4.1). `virtio-drivers` 0.13.0 (rcore-os) exists as a reusable VirtIO guest-driver crate (crates.io, 2026-03-03; license ⟨перепроверить⟩).
- Host-side unit tests are possible for register-sequence logic when drivers are written against a mock MMIO backend. safe-mmio advertises a "custom backend" (README).
- On-device validation is G throughout.

## B. REA (Reverse Engineer Anything)

### B.1 Facts

| ID | Claim | Evidence | Source | Class |
|---|---|---|---|---|
| T2-E01 | REA connects an agent (via MCP) or a CLI to inspection tools. Analysis runs locally. | "REA connects your agent to tools for inspecting native binaries, JavaScript and Electron apps, .NET assemblies, and websites… Analysis runs on your computer, and results include the evidence and limitations behind each conclusion." Setup: `npx rea-agents setup`; "Native analysis can use Hopper, Ghidra, IDA or Kuna" | [README](https://raw.githubusercontent.com/morluto/rea/main/README.md) | A |
| T2-E02 | Repository metadata. | Created 2026-04-14; pushed 2026-12-20; license MIT; language TypeScript; 505,020 stars, 120,713 forks (GitHub API via `gh`, 2026-12-20) | GitHub API | A (as reported by the API) |
| T2-E03 | Responsible-use scope and tool licensing. | "REA is for lawful research, education, interoperability, software preservation, and analysis of software you own or are authorized to examine." "You must legally obtain and be authorized to use commercial tools, including IDA Pro / Hex-Rays decompilers, Hopper, and JEB…" | README | A |
| T2-E04 | Relevant target types and their requirements. | **Firmware:** "Regions, extraction results and native-analysis handoffs", requires "Bundled UEFI/NVAR; external Binwalk/Unblob on Linux". **Native binaries:** "Pseudocode, assembly, strings, symbols, calls and references", needs Hopper, Ghidra, IDA or Kuna. **Linux kernel modules:** ".modinfo, … version CRCs, exported strings… and signature", built in. **Android devices:** "Devices, packages, processes, logs, dumps, screen captures, and APK/file transfers", needs caller-supplied adb. **Android APKs:** needs headless JADX + JDK. **Recorded logic signals:** "Decoder annotations, sample ranges and diagnostics", Linux: sigrok-cli 0.7.2 + prlimit. **Rust binaries:** embedded cargo-auditable data. macOS arm64 hosts: Hopper, Ghidra with a native decompiler, IDA or Kuna. | [supported-targets.md](https://raw.githubusercontent.com/morluto/rea/main/docs/reference/supported-targets.md) | A |
| T2-E05 | Not established: REA's accuracy on AArch64 bare-metal blobs (ABL, ACPM, AoC firmware), and whether its firmware extraction understands Pixel image formats. | No statement found in README or supported-targets | — | E |

### B.2 Which questions REA can and cannot answer (F)

| Question (from the track 1 and 2 unknowns) | REA usable? | Better or necessary instrument | Legal note |
|---|---|---|---|
| Which of our open questions are answered by public GPL source (panel, touch, LWIS, SysMMU, ACPM client, bcmdhd) | Not needed | Read the source directly (it is more reliable than decompilation) | GPL reuse: H |
| What the stock Android does at boot (timings, probe order, logs) | Yes ("Android devices" via adb) | `adb`, bootchart, `ro.boot.boottime` (t2-1) | Own device: OK |
| Which vendor kernel modules load and what they export | Yes ("Linux kernel modules") | The source is public anyway | — |
| Camera sensor init sequences | Partly. It can analyse recorded I²C captures (sigrok) and the HAL binaries. | A logic analyzer on camera I²C (hardware access), or LWIS ioctl tracing on a rooted device | Analysis of a proprietary HAL binary: **H** (factory-image licence forbids reverse engineering, track 1 Q6-04); interoperability exceptions are jurisdiction-specific |
| ABL behaviour (EL at handoff, image checks, DECON disable) | Technically (native analysis of an extracted ABL) | Experiments: boot a minimal image that reports `CurrentEL` over UART (cheaper, no licence issue) | Factory-image licence: "may not be disassembled, decompiled, reverse engineered" (Q6-04) → **H** |
| Modem SIT/SIPC protocol | Not alone. The vendor kernel driver source is public (track 1). Firmware internals would need RE. | Read the GPL `cpif` driver | Firmware RE: H |
| S2MPU and SysMMU state at handoff | No | Experiment: read registers from our kernel over UART | — |

**Host constraints (F, from the user's machine rules and T2-E04):** Binwalk, Unblob and sigrok pipelines are listed as **Linux** requirements, and the research Mac is macOS arm64 with 8 GB. Firmware extraction would need a Linux VM or container, which competes for RAM. Ghidra/IDA analysis of large firmware should be sized before running.
