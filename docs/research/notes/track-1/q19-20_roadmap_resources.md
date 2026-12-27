# Q19–Q20: Single-developer porting roadmap (Pixel 6 Pro / GS101) and verified learning resources

Research cutoff / reference date: 18 Dec 2026. All pages listed under "Sources actually opened" were fetched on that date. Evidence classes follow track-1-platform-survey-prompt §6 (A–H). "Lead only" means seen in a search result but not opened, so it cannot support a claim on its own.

Access limits that affected this research (and should be stated in the final report):
- `wiki.postmarketos.org/wiki/Porting_to_a_new_device` and `.../Mainlining_Guide` returned HTTP 301 to `wiki.nura.eco/...`, which served an "Anubis" bot-protection "access denied" page. `pkgs.postmarketos.org/...device-google-raven` also redirected to `pkgs.nura.eco`. **No postmarketOS wiki content could be read**, so postmarketOS porting methodology and the status of the postmarketOS Pixel 6 Pro port are NOT verified here (class E).
- `lore.kernel.org`, `git.kernel.org`, `phoronix.com`, `uefi.org/specifications` and `doc.redox-os.org` returned HTTP 403 to the fetch tool. Where possible, the same primary material was read from mailing-list mirrors (lists.infradead.org pipermail, patchew.org) or the GitHub mirror of torvalds/linux.
- The LPC 2023 slide PDF (`LPC2023_p21mainline.pdf`) could not be parsed (image-only) and its contents are not used.

---

## Q19 — Evidence-based milestone roadmap for one developer

### Takeaway
The best documented comparable work for this exact SoC is the Google+Linaro upstreaming of GS101/Pixel 6. The order and dates are verifiable: a board DT that "boots to a shell" over a serial earlycon was posted 10 Oct 2023. It shipped in Linux 6.8 (released 10 Mar 2024). UFS was "functional upstream" with a series posted 26 Apr 2024, and simple-framebuffer for Pixel 6/6 Pro was applied 24 Jan 2025. This was done by a multi-person corporate team with vendor downstream sources, not by one person. Asahi Linux (Apple M1) is the best documented reverse-engineering timeline: shell boot in Jan–Feb 2021, a basic desktop without GPU by Sep 2021, an alpha on 18 Mar 2022 and a GPU driver on 7 Dec 2022. It was done by a volunteer group whose lead worked on it full-time. Neither source supports a duration for one developer. Every single-developer duration below is therefore left unresolved, or labeled as an inference.

### Research matrix (milestone × what was searched × result)

| # | Milestone | Primary sources searched | Evidence found? |
|---|---|---|---|
| 1 | Build env / toolchain | source.android.com Pixel kernel build page; docs.kernel.org Rust arch support | Yes (A) for Android/Kleaf path; Yes (A) for Rust-in-Linux arm64 support level |
| 2 | Boot chain & recovery | source.android.com bootloader + boot image header; Pixel build page (fastboot flashing) | Partial (A for generic Android; Pixel-specific bootloader internals NOT covered) |
| 3 | Minimal kernel boot | docs.kernel.org arm64 booting; Oriole DT patch v2; kernelnewbies 6.8 | Yes (A) |
| 4 | Serial / debug path | kernel-parameters earlycon; Oriole DT bootargs; Asahi Jan/Feb 2021 report | Yes for the software side (A). How the Pixel 6 UART is physically reached is NOT found (E) |
| 5 | MMU & interrupts | arm64 booting (MMU off, DAIF, GICv3 SRE); gs101.dtsi (`arm,gic-v3`) | Yes (A) for requirements and the GIC type |
| 6 | Display / framebuffer | simplefb series v4 (patchew) | Yes (A/B): simplefb applied Jan 2025; full DRM/DPU NOT verified |
| 7 | Touch | — | NOT FOUND (E): no source opened |
| 8 | Storage (UFS) | UFS v3 cover letter (infradead) | Yes (B): "functional upstream" claim by the author; merge version is a lead only |
| 9 | USB | gs101.dtsi has `google,gs101-dwusb3` node | Partial (C): node exists in DT; the functional status of gadget/ACM/NCM/adb is NOT verified |
| 10 | Wi-Fi | — | NOT FOUND (E) |
| 11 | Audio/GPU/camera/cellular | — | NOT FOUND (E) for GS101 mainline |
| 12 | Suspend/PM | LPC 2025 abstract (modularizing timers/clocks/regulators as a hurdle) | Partial (C) |
| 13 | Userspace + mobile UI | postmarketOS (blocked) | NOT FOUND (E) |
| 14 | Security/updates/recovery | Android boot docs (AVB, A/B, recovery mentioned) | Generic only (C) |
| 15 | Daily-driver reliability | — | NOT FOUND (E) for GS101 |

### Evidence ledger (Cited Findings)

| ID | Claim | Evidence (verbatim / exact) | Source | Date/version | Class | Limitations |
|---|---|---|---|---|---|---|
| Q19-01 | The arm64 Linux boot protocol requires the bootloader to set up RAM and a DTB, optionally decompress, then call the kernel image | Steps: "Setup and initialise the RAM", "Setup the device tree", "Decompress the kernel image", "Call the kernel image"; the DTB must be on an 8-byte boundary and must not exceed 2 MB | [docs.kernel.org – Booting AArch64 Linux](https://docs.kernel.org/arch/arm64/booting.html) | docs as of 18 Dec 2026 | A | Linux protocol only; a custom kernel may define its own entry but still receives what the Pixel bootloader provides (not verified) |
| Q19-02 | At kernel entry, the CPU should be in EL2 (recommended) or EL1, with the MMU off and interrupts masked; GICv3 system-register access must be enabled by firmware | "EL2 (RECOMMENDED in order to have access to the virtualisation extensions), or in EL1"; "The MMU must be off"; "All forms of interrupts must be masked in PSTATE.DAIF"; "ICC_SRE_EL3.Enable (bit 3) must be initialised to 0b1"…; for EL1 entry "ICC_SRE_EL2.SRE (bit 0) must be initialised to 0b1"; "x0 = physical address of device tree blob (dtb) in system RAM" | [same](https://docs.kernel.org/arch/arm64/booting.html) | same | A | Which EL the Pixel 6 bootloader enters the kernel at is NOT established here (G) |
| Q19-03 | GS101 has 4× Cortex-A55, 2× Cortex-A76 and 2× Cortex-X1, a GICv3, and Samsung-derived UART/UFS/USB/watchdog/pinctrl/CMU nodes in mainline DT | `compatible = "arm,cortex-a55"` (cpu0–3), `"arm,cortex-a76"` (cpu4–5), `"arm,cortex-x1"` (cpu6–7); `compatible = "arm,gic-v3"` @0x10400000; `"google,gs101-uart"`; `"google,gs101-ufs"` @0x14700000; `"google,gs101-dwusb3"` @0x11110000; `"google,gs101-wdt"`; 8 pinctrl nodes; cmu top/peric0/peric1/hsi0/hsi2/apm/dpu. Header: "Copyright 2019-2023 Google LLC / Copyright 2023 Linaro Ltd" | [torvalds/linux master gs101.dtsi (GitHub mirror)](https://raw.githubusercontent.com/torvalds/linux/master/arch/arm64/boot/dts/exynos/google/gs101.dtsi) | master as fetched 18 Dec 2026; git.kernel.org gave 403 | A (DT content) | A DT node is not proof that the driver works on the device |
| Q19-04 | The first Pixel 6 (Oriole) board DT was posted with a serial earlycon and was tested by booting a busybox initramfs to a shell | "Add initial board support for the Pixel 6 phone code named Oriole. This has been tested with a minimal busybox initramfs and boots to a shell." bootargs: `earlycon=exynos4210,mmio32,0x10A00000 console=ttySAC0` | [[PATCH v2 18/20] arm64: dts: google: Add initial Oriole/pixel 6 board support — Peter Griffin (Linaro)](https://lists.infradead.org/pipermail/linux-arm-kernel/2023-October/873290.html) | 10 Oct 2023 (v2) | A (posted patch) | v1 date not verified; Pixel 6 (oriole), not 6 Pro (raven) |
| Q19-05 | Linux 6.8 (released 10 Mar 2024) added GS101 SoC and Oriole/Pixel 6 board DT support | "Google gs101 (Tensor G1), the chip used in a number of Pixel phones, and Oriole/Pixel6 board"; commits 6a5713fc7853c3998c706cb809c5d9fd1c6acaa5, 796bb2d3a16c1e786ed51183162783405b5c8f85 | [KernelNewbies – Linux 6.8](https://kernelnewbies.org/Linux_6.8) | release 10 Mar 2024 | A (KernelNewbies links the mainline commits; the commits themselves were not opened, because git.kernel.org returned 403) | Initial support only |
| Q19-06 | earlycon with no options uses the DT `/chosen` `stdout-path` (or ACPI SPCR); an `exynos4210` earlycon type exists | "the early console is determined by stdout-path property in device tree's chosen node or the ACPI SPCR table if supported by the platform"; options include `exynos4210,<addr>`, `pl011,<addr>`, `uart[8250],mmio32,<addr>` | [docs.kernel.org – kernel-parameters](https://docs.kernel.org/admin-guide/kernel-parameters.html) | as of 18 Dec 2026 | A | — |
| Q19-07 | The DT carries runtime config (`/chosen` bootargs, initrd) and is used for platform identification and device population | Three uses: platform identification, runtime configuration, device population; `/chosen` holds `bootargs`, `initrd-start`/`initrd-end` | [docs.kernel.org – Linux and the Device Tree (Grant Likely)](https://docs.kernel.org/devicetree/usage-model.html) | as of 18 Dec 2026 | A | Historic doc (older author address) but still in the tree |
| Q19-08 | UFS was declared functional upstream on Pixel 6 with a series posted 26 Apr 2024, depending on phy, clock and dts changes; tested by enumerating and mounting partitions | "With this series, plus the phy, clock and dts changes UFS is functional upstream for Pixel 6." "The SKhynix HN8T05BZGKX015 can be enumerated, partitions mounted etc." | [[PATCH v3 0/6] ufs-exynos support for Tensor GS101 — Peter Griffin](https://lists.infradead.org/pipermail/linux-arm-kernel/2024-April/924056.html) | 26 Apr 2024 | B (author's statement in cover letter) | Merge into 6.10 is only a search-snippet lead ("applied to 6.10/scsi-staging"); the release version is NOT verified |
| Q19-09 | Pixel 6/6 Pro simple-framebuffer DT support was applied 24 Jan 2025. The stock bootloader disables the DECON hardware trigger, so a workaround outside mainline is needed until real display support exists | Cover letter: the series enables simple framebuffer on Pixel 6 and 6 Pro; the bootloader "disables the decon hardware trigger" before handing over; the author's workaround lives in their Yocto BSP layer; patches split 6 and 6 Pro DTs (different resolutions); patchew shows it applied by Krzysztof Kozlowski on 24 Jan 2025 | [[PATCH v4 0/4] Google Pixel 6 (simple) framebuffer support — André Draszik (patchew)](https://patchew.org/linux/20250117-gs101-simplefb-v4-0-a5b90ca2f917@linaro.org) | v4 17 Jan 2025; applied 24 Jan 2025 | B (patchew archive) | Kernel release version not verified; the framebuffer does not update on screen without the out-of-tree trigger workaround (as summarized); no DRM/DPU driver verified |
| Q19-10 | Google/Linaro list the main GS101 upstreaming hurdles as integration with existing Exynos drivers and modularizing timers, clocks and regulators | "Integrating with existing Exynos drivers, Challenges of modularizing critical drivers like timers, clocks, and regulators, What's coming next upstream?" | [LPC 2025 – "Pixel 6 support upstream and on android-mainline", William McVicker](https://lpc.events/event/19/contributions/2124/) | 13 Dec 2025 | B (abstract only; the PDF returned 404) | Abstract, not a status report |
| Q19-11 | Google built Pixel 6 support on the android-mainline downstream branch to give upstream work an "in-tree user" | "One of the main problems with upstreaming Android-specific kernel features is the push back from upstream maintainers due to the 'lack of an in-tree user'…" | [LPC 2023 – "Pixel 6 support on android-mainline", McVicker (Google) & Griffin (Linaro)](https://lpc.events/event/17/contributions/1445/) | 13 Nov 2023 | B (abstract) | — |
| Q19-12 | Pixel 6 Pro (raven) is an officially documented target for building and flashing custom kernels, and the bootloader must be unlocked | Devices: "Pixel 6 (oriole) Pixel 6 Pro (raven)"; branch `android-gs-raviole-6.1-android16`, GKI `android14-6.1`; dev branch `gs-android16-6.12-gs101` / `android16-6.12`; "the kernel should be built using Kleaf"; `build_slider.sh`; `tools/bazel run //devices/google/raviole:raviole_upstream_dist`; flash `boot dtbo vendor_boot … vendor_dlkm`; "The bootloader needs to be unlocked before you can flash your device." | [source.android.com – Build Pixel kernels](https://source.android.com/docs/setup/build/building-pixel-kernels) | last-updated date not captured | A | Covers the Android/GKI kernel path, not booting a non-Linux kernel |
| Q19-13 | Android bootloaders load boot/vendor_boot/init_boot images, check the boot image header version, pick the A/B slot, decide on recovery, and verify code (AVB) | "check the boot image header version and parse the header accordingly"; loads "boot.img, vendor_boot.img, init_boot.img…"; "If A/B updates are used, determine the current slot to boot"; verified boot so that "all executed code comes from a trusted source" | [source.android.com – Bootloader overview](https://source.android.com/docs/core/architecture/bootloader) | date not shown | A (generic Android) | Pixel-specific bootloader behaviour (e.g., what an unlocked device accepts) NOT established |
| Q19-14 | Boot image header v3 (Android 11) moved the DTB out of boot into vendor_boot; v4 (Android 12) added `boot_signature` | "Android 11 updates the boot image header to version 3, which removes … Device tree blob (DTB)"; "Android 12 provides a boot_signature in the boot image header version 4" | [source.android.com – Boot image header](https://source.android.com/docs/core/architecture/bootloader/boot-image-header) | date not shown | A | Which header version the Pixel 6 Pro uses is NOT verified here |
| Q19-15 | Asahi's documented bring-up order on M1: documentation → m1n1 bootloader → serial via USB-PD (vdmtool, later macvdmtool) → CPU/MMU/AIC/timer/console → firmware framebuffer console → shell | (summarized from report) difficulties: WFI power-gating losing state; non-posted MMIO needing new `ioremap_np()`; custom AIC interrupt controller; FIQ-only timers; Samsung-UART variant. "things were moving so fast it was hard to call a cut-off point." | [Asahi Linux – Progress Report: January / February 2021](https://asahilinux.org/2021/03/progress-report-january-february-2021/) | published 11 Mar 2021 | A (maintainer blog) | No exact day for the first shell boot |
| Q19-16 | Asahi dated milestones | Jan/Feb 2021 report (11 Mar 2021); Sep 2021 report (6 Oct 2021): "usable as a basic Linux desktop (without GPU acceleration)"; Alpha 18 Mar 2022; M2 support Jul 2022; USB3 and suspend reported Nov 2022 (22 Nov 2022); "Apple GPU drivers now in Asahi Linux" 7 Dec 2022; Fedora Asahi Remix 2 Aug 2023; conformant OpenGL 4.6 14 Feb 2024 | [Asahi Linux blog index](https://asahilinux.org/blog/) | as fetched | A (dates of posts) | Post dates, not exact milestone dates |
| Q19-17 | The Asahi alpha did not have GPU acceleration, DisplayPort, Thunderbolt, Bluetooth, video codecs, Neural Engine, sleep or camera. The team is "a group of volunteers, and led by marcan as his primary job" | as quoted | [Asahi Linux – first Alpha Release](https://asahilinux.org/2022/03/asahi-linux-alpha-release/) | 18 Mar 2022 | A | Team size not stated |
| Q19-18 | The Linux kernel is GPL-2.0-only with the syscall note; individual files may carry other GPL-2.0-compatible licenses | "The Linux Kernel is provided under the terms of the GNU General Public License version 2 only (GPL-2.0)… with an explicit syscall exception" | [docs.kernel.org – Linux kernel licensing rules](https://docs.kernel.org/process/license-rules.html) | as of 18 Dec 2026 | A (fact) / H (implications for a non-GPL Rust kernel reusing driver code) | Legal application NOT assessed |
| Q19-19 | Rust in Linux is "Maintained" on arm64 (little endian only) | Table: `arm64` – Maintained – "Little Endian only" | [docs.kernel.org – Rust arch support](https://docs.kernel.org/rust/arch-support.html) | docs show kernel 7.4.0-rc7 | A | — |

Lead only, not opened (do not cite as evidence):
- Asahi project start: news reports (The Register, 7 Jan 2021) say a Patreon was launched in Dec 2020 and work began formally in Jan 2021. Primary source not opened.
- postmarketOS: search snippets show a `device-google-raven` package and a wiki page "Google Pixel 6 Pro (google-raven)". Both are blocked, see above.
- UFS series "applied to 6.10/scsi-staging" (LKML reply, not opened).

### Milestone table (with evidence)

Legend: Ev = ledger IDs. "Unverified" means no source opened in this scope. Durations for one developer: **НЕ ПОДТВЕРЖДЕНО** for every milestone (see the next section).

| # | Milestone | Prerequisites | Completion criteria (concrete) | HW/SW dependencies (GS101) | Debugging methods | Known blockers | External example (dated) | Verification | Ev |
|---|---|---|---|---|---|---|---|---|---|
| 1 | Build env & reproducible toolchain | Host machine; Android kernel manifest or mainline tree; for Rust, a target that matches arm64 LE | Reproducible build of the Pixel kernel via Kleaf (`build_slider.sh` / `raviole_upstream_dist`) produces boot/dtbo/vendor_boot/vendor_dlkm | Branches `android-gs-raviole-6.1-android16`, `gs-android16-6.12-gs101` | n/a | Unverified for a non-Linux kernel | Google official guide | Rebuild twice, compare artifacts (method = inference F) | Q19-12, Q19-19 |
| 2 | Boot chain & recoverability | Unlocked bootloader | Can flash a custom boot image and get back to stock (fastboot) | boot/vendor_boot/dtbo/init_boot; header v3/v4 put the DTB in vendor_boot; AVB; A/B slots | fastboot | Pixel-specific bootloader internals NOT documented in the sources opened (E/G) | Google official guide | Flash, boot, re-flash stock | Q19-12, Q19-13, Q19-14 |
| 3 | Minimal kernel boot | 1, 2; DT for the board | Kernel boots a minimal busybox initramfs to a shell | arm64 boot protocol (MMU off, DTB in x0, EL2 or EL1) | earlycon | — | Oriole DT v2: "boots to a shell" (10 Oct 2023); in Linux 6.8 (10 Mar 2024) | Shell prompt on the serial console | Q19-01, Q19-02, Q19-04, Q19-05 |
| 4 | Serial / debug path | Physical access to a UART | Early console output before driver init | `google,gs101-uart`, `earlycon=exynos4210,mmio32,0x10A00000` | earlycon, console=ttySAC0 | **How the UART is reached physically on Pixel 6/6 Pro (cable/adaptor/pads) is NOT FOUND (E); G** | Asahi got UART over USB-PD VDM (vdmtool) on M1, a different vendor, so this cannot transfer to Pixel | See output at the earlycon address | Q19-04, Q19-06, Q19-15 |
| 5 | MMU & interrupts | 3–4 | Own page tables enabled; GICv3 distributor/redistributor + timer IRQs firing | `arm,gic-v3` @0x10400000; Arm generic timer (GS101 timer/clock modularization noted as a hurdle) | earlycon prints, exception vectors dumping ESR/FAR (inference F) | Linux needs the firmware ICC_SRE setup; any FW quirks untested (G) | Asahi needed FIQ support and non-posted MMIO for M1 (a different SoC; it shows SoC quirks are real, not that GS101 has the same ones) | Timer tick + IRQ counters | Q19-02, Q19-03, Q19-10, Q19-15 |
| 6 | Display / framebuffer | 3; DT reserved-memory for the FB | Text console visible on panel | simple-framebuffer; DECON/DPU | — | Stock bootloader disables the DECON hardware trigger, so it needs an out-of-tree workaround; full DRM driver not verified | simplefb applied 24 Jan 2025 (~15 months after the Oct 2023 board DT); Asahi used the firmware FB in early 2021 | Console visible; framebuffer updates | Q19-09, Q19-15 |
| 7 | Touchscreen | I2C/SPI (USI), pinctrl, regulators | Input events from touch | Unverified (touch controller not identified in sources opened) | — | NOT FOUND (E) | — | — | — |
| 8 | Persistent storage | Clocks (CMU HSI2), UFS phy, DTS | Enumerate UFS, mount partitions | `google,gs101-ufs` @0x14700000 | — | Depended on phy + clock + dts series | "UFS is functional upstream for Pixel 6" (26 Apr 2024, ~6.5 months after the board DT) | Enumerate + mount (as in the cover letter) | Q19-03, Q19-08 |
| 9 | USB & basic debugging | Clocks, USB phy | Gadget (ACM/NCM/adb) usable for console/network | `google,gs101-dwusb3` @0x11110000 | — | Functional status NOT verified (C) | — | — | Q19-03 |
| 10 | Wi-Fi / networking | PCIe/SDIO?, firmware | — | NOT FOUND (E) | — | Firmware/legal (H) likely; not researched | — | — | — |
| 11 | Audio, GPU, camera, cellular | — | — | NOT FOUND (E) for GS101 mainline | — | — | For comparison only: Asahi GPU driver arrived 7 Dec 2022, ~23 months after the project start (Jan 2021, lead only) | — | Q19-16 |
| 12 | Suspend/resume & PM | Clocks, regulators, timers modular | — | — | — | LPC 2025 names timer/clock/regulator modularization as a hurdle | Asahi reported suspend in Nov 2022 (22 Nov 2022) | — | Q19-10, Q19-16 |
| 13 | Userspace + mobile UI | 6–9 at least | — | — | — | postmarketOS status NOT readable (blocked) | — | — | — |
| 14 | Security, updates, recovery | 2 | Signed images / A/B rollback / recovery path | AVB, A/B, recovery (generic Android) | — | Pixel-specific relocking with custom keys NOT verified here (E/G) | — | — | Q19-13 |
| 15 | Reliability / daily driver | All of the above | — | — | — | NOT FOUND (E) | Asahi: a basic desktop without GPU about 9 months after the start (Sep 2021 report), alpha 18 Mar 2022 | — | Q19-16, Q19-17 |

Order adaptation supported by evidence: both GS101 and Asahi put **serial earlycon + minimal shell first**, then firmware-provided framebuffer. On GS101, storage (UFS, Apr 2024) came before simplefb (Jan 2025) (Q19-04, Q19-08, Q19-09, Q19-15). On GS101, clocks/phy were prerequisites of UFS (Q19-08).

### Documented comparable timelines (dates from sources; intervals are plain arithmetic = class F)

| Project | Start anchor | Milestone → date | Interval (arithmetic) | Team (as sourced) | Ev |
|---|---|---|---|---|---|
| GS101/Pixel 6 mainline (Google + Linaro) | Oriole DT v2 posted 10 Oct 2023 (v1 date not verified) | in Linux 6.8 release 10 Mar 2024 | ~5 months from v2 posting to mainline release | Several engineers named (Griffin, Draszik – Linaro; McVicker – Google); headcount NOT stated | Q19-04, Q19-05 |
| same | 10 Oct 2023 | UFS "functional upstream" series 26 Apr 2024 | ~6.5 months | same | Q19-08 |
| same | 10 Oct 2023 | simplefb applied 24 Jan 2025 | ~15.5 months | same | Q19-09 |
| same | — | LPC 2025 (13 Dec 2025): still discussing "What's coming next upstream" | — | — | Q19-10 |
| Asahi Linux (Apple M1) | Formal start Jan 2021 (lead only) | Shell + FB console reported in Jan/Feb 2021 report (published 11 Mar 2021) | ≤ ~2 months (post-date bound) | "group of volunteers, … led by marcan as his primary job" | Q19-15, Q19-17 |
| same | same | Basic desktop without GPU (Sep 2021 report, 6 Oct 2021) | ~9 months | same | Q19-16 |
| same | same | Alpha 18 Mar 2022; GPU driver 7 Dec 2022; Fedora Asahi Remix 2 Aug 2023; conformant GL 4.6 14 Feb 2024 | ~14 / ~23 / ~31 / ~37 months | same | Q19-16 |

Important caveats: (1) The GS101 effort started from vendor downstream GPL sources and existing Exynos drivers (Q19-10). Asahi reverse-engineered undocumented hardware. (2) Neither is a single-developer project. (3) Neither wrote a new non-Linux kernel. **No documented single-developer GS101 or custom-kernel smartphone timeline was found (E).**

### Inferences (class F, labeled)
- F1 (custom Rust kernel vs Linux port): A non-Linux kernel cannot use the GS101 drivers that already exist in mainline (UART, CMU clocks, pinctrl, UFS + phy, DWC3 USB, GICv3, watchdog — Q19-03, Q19-08). Each of those must be written again or ported. Basis: Q19-03 lists the drivers that hardware requires; Linux driver code is GPL-2.0-only (Q19-18). Whether reading or translating that code makes a work derivative is **H — requires legal review**.
- F2: A custom kernel must still accept the Linux arm64 boot contract that the Pixel bootloader implements (DTB pointer in x0, MMU off, EL2/EL1), because the stock bootloader is built to boot Android/Linux images (Q19-01, Q19-02, Q19-12, Q19-13). Whether it would accept a non-Linux image in a boot.img is **G — requires device testing**.
- F3: For one developer, a realistic proof of concept is milestones 1–5 plus a simplefb console (6). Each of these has a documented upstream reference on GS101 (Q19-04…Q19-09). Milestones 7–15 have no GS101 mainline evidence in this scope, so a "daily driver" cannot be projected from the evidence. This is an analytical boundary, not a duration.
- F4 (engineering estimate request): no estimate is given. The only defensible anchors are the multi-person intervals above. Scaling them to one person would need assumptions (relative skill, part-time vs full-time, access to vendor sources) that no source supports.

### Gaps
- postmarketOS porting guide, mainlining guide, serial-debugging page and the Pixel 6 Pro device page could not be read (Anubis block after a redirect to wiki.nura.eco). Their content and the port status are **НЕ ПОДТВЕРЖДЕНО**.
- No dedicated Linaro blog post on Pixel 6 upstreaming was found. The LPC 2023 slides could not be parsed, and the LPC 2025 PDF returned 404.
- The physical UART access method for Pixel 6/6 Pro (USB-C debug accessory/SBU, test pads) is **НЕ НАЙДЕНО**.
- Merge release versions for the UFS series (6.10 is a lead) and for simplefb are not verified.
- USB gadget, touch, Wi-Fi, audio, GPU (Mali), camera, modem and PM status on GS101 mainline: not researched / **НЕ НАЙДЕНО** in this scope.
- The OnePlus 6 / SDM845 mainline timeline was not researched (time budget).
- The exception level at which the Pixel 6 bootloader enters the kernel, and whether the bootloader can be relocked with user keys: **НЕ НАЙДЕНО / G**.

---

## Q20 — Recommended learning resources (verified)

### Takeaway
Most core references were verified as live with an identifiable version: the Arm ARM (DDI 0487, latest issue confirmed only up to L.b via an Aug 2025 known-issues doc), Arm "Learn the architecture" guides, docs.kernel.org (built from 7.4.0-rc7 at fetch), the DT spec v0.4 (28 Jun 2023), UEFI 2.11 (Dec 2024, from search), seL4 17.0.0, OSTEP v1.10 (Nov 2023), MIT 6.1810 Fall 2026, the Pixel kernel build docs and Android boot docs. Some resources are historical or target other hardware: the ARM System Developer's Guide (2004, ARMv5E/v6), LDD3 (Linux 2.6.10), Writing an OS in Rust (x86_64 only), Stanford CS140e (archived, Winter 2018), and the Embedonomicon and Tock (microcontrollers).

### Resources table (Cited Findings)

| ID | Exact title | Author / publisher | URL | Latest verifiable edition / date | Audience & prerequisites | Topics relevant here | Level (basis) | Limitations / outdated | Class |
|---|---|---|---|---|---|---|---|---|---|
| Q20-01 | Arm Architecture Reference Manual for A-profile architecture (DDI 0487) | Arm Ltd. | https://developer.arm.com/documentation/ddi0487/latest/ (301 → support.arm.com/documentation/ddi0487/latest/) | Landing page title confirmed. The latest issue confirmed is **Issue L.b**, from Arm's "Known issues in Issue L.b" doc (PDF created 6 Aug 2025): https://documentation-service.arm.com/static/6894bc07e7f7ce6150e88fca. Whether a later issue exists by Dec 2026 is NOT verified | Architects, OS/firmware engineers; needs ARM assembly + OS basics | Exception levels, VMSA/page tables, system registers, GIC system-register interface, memory model | Advanced (normative specification; inference F from document type) | Very large (PDF not downloaded); reference, not tutorial | A (title) / C (issue) |
| Q20-02 | Learn the architecture – AArch64 Exception Model (102412); AArch64 Memory Management (101811); AArch64 ISA (102374); AArch64 Virtualization (102142); AArch64 Generic Timer (102379); GIC v3 and v4 overview (198123), LPIs (102923), virtualization (107627); TrustZone for AArch64 (102418) | Arm Ltd. | https://www.arm.com/architecture/learn-the-architecture/a-profile (index); e.g. https://developer.arm.com/documentation/102412/latest | Title of 102412 confirmed; issue/date of each guide NOT captured | Software developers new to AArch64 | Exactly milestones 3–5 (EL, MMU, GIC, timer) | Introductory → intermediate (Arm's "Learn the architecture" series is explanatory; inference) | Not GS101-specific; issue dates not verified | A (existence/titles) |
| Q20-03 | Cortex-X1 / Cortex-A76 / Cortex-A55 Technical Reference Manuals | Arm Ltd. | NOT opened | NOT verified | — | GS101 cores are confirmed as A55×4, A76×2, X1×2 by mainline DT (Q19-03) | — | — | E (TRMs) / A (core list) |
| Q20-04 | ARM System Developer's Guide: Designing and Optimizing System Software | Andrew Sloss, Dominic Symes, Chris Wright; Morgan Kaufmann/Elsevier | https://educate.elsevier.com/book/details/9781558608740 | Edition 1, "25 Mar 2004", 704 pp. (Elsevier page); ISBN 9781558608740 | Embedded ARM developers | ARM/Thumb ISA, exceptions/interrupts, caches, MMU (pre-v7), "ARMv5E Extensions", final chapter on "ARMv6, the latest change to the instruction set", XScale | Intermediate (inference) | **Historically valuable but outdated**: predates ARMv7, ARMv8-A and AArch64, so it does not cover the GS101 execution state. (O'Reilly and the search snippet list May 2004; Elsevier says 25 Mar 2004, a minor date conflict, D) | A/D |
| Q20-05 | Writing an OS in Rust (second edition) | Philipp Oppermann | https://os.phil-opp.com/ | "You are currently viewing the second edition"; the first edition is no longer updated; the latest post is "Async/Await"; the homepage shows 2026 status updates | Rust programmers new to OS dev | Freestanding binary, minimal kernel, interrupts, paging, heap, allocators, async | Introductory (step-by-step tutorial; inference) | **x86_64 only**, with no AArch64; the homepage says nothing about a third edition (status NOT verified) | A |
| Q20-06 | The Redox book | Redox OS project | https://doc.redox-os.org/book/ | **Fetch returned 403**, NOT verified | — | — | — | — | E |
| Q20-07 | The Asterinas Book | Asterinas project | https://asterinas.github.io/book/ | No version/date on the intro page | OS developers/contributors | Rust framekernel; "implements the Linux ABI in a safe and efficient way" | Intermediate–advanced (inference) | Supported architectures not stated on the page opened | A (existence) |
| Q20-08 | The Tock Book | Tock project | https://book.tockos.org/ | No version/date | Embedded devs | "first operating system to allow multiple untrusted applications to run concurrently on a microcontroller-based computer" | Intermediate | **Microcontrollers, not MMU-based application processors like GS101** | A |
| Q20-09 | The Embedonomicon | Rust Embedded WG | https://docs.rust-embedded.org/embedonomicon/ | No version/date captured | "two audiences": people bootstrapping bare-metal support for new architectures, and people curious about runtime crates; no Cortex-M knowledge or hardware needed | `#![no_std]`, linker scripts, memory layout, overridable defaults | Intermediate | Cortex-M examples (QEMU) | A |
| Q20-10 | The Rustonomicon | Rust project | NOT opened | NOT verified | — | — | — | — | E |
| Q20-11 | The Linux Kernel documentation (docs.kernel.org), incl. arm64 booting, devicetree usage model, kernel-parameters | Kernel community | https://docs.kernel.org/ ; https://docs.kernel.org/arch/arm64/booting.html ; https://docs.kernel.org/devicetree/usage-model.html | Pages built from **7.4.0-rc7** (shown on the Rust index at fetch); actively maintained | Kernel developers | Boot protocol, DT, earlycon | Intermediate–advanced | The usage-model doc is old (author Grant Likely) but still in the tree | A |
| Q20-12 | Rust for Linux docs: docs.kernel.org/rust (Quick Start, General Information, Coding Guidelines, Arch Support, Testing) + rust-for-linux.com hub | Kernel community / Rust-for-Linux project | https://docs.kernel.org/rust/index.html ; https://rust-for-linux.com/ | Kernel 7.4.0-rc7 docs; arm64 "Maintained", LE only; the hub lists mainline Rust drivers (Nova GPU, Android Binder, DRM panic QR, ASIX PHY) and out-of-tree ones (Apple AGX GPU, NVMe, PuzzleFS) | Kernel devs who know Rust | Rust in Linux; arm64 support | Intermediate–advanced | Neither page opened states an "experimental" status. The project's status history was not researched | A |
| Q20-13 | Devicetree Specification | devicetree.org | https://www.devicetree.org/specifications/ ; release https://github.com/devicetree-org/devicetree-specification/releases/tag/v0.4 | **v0.4, 28 Jun 2023** (older: v0.4-rc1 30 Nov 2021, v0.3 13 Feb 2020) | Firmware/OS devs | DTB format, standard nodes/properties | Intermediate | Bindings (e.g. google,gs101-*) live in the kernel tree, not the spec | A |
| Q20-14 | UEFI Specification 2.11 | UEFI Forum | https://uefi.org/specs/UEFI/2.11/ | 2.11 announced Dec 2024 (search: press release 17 Dec 2024; "published on December 16, 2024"). **uefi.org returned 403 to the fetch tool, so this was not opened.** A newer version by Dec 2026 was NOT verified | Firmware devs | Boot services, ARM64 bindings | Advanced | **Relevance to the Pixel 6 Pro is limited**: its boot path is the Android bootloader (Q19-12, Q19-13), not UEFI (inference F) | C |
| Q20-15 | seL4 documentation (tutorials, Reference Manual, API docs, Supported platforms, Verified configurations) | seL4 Foundation | https://docs.sel4.systems/ ; https://docs.sel4.systems/projects/sel4/verified-configurations.html | Current release listed: **seL4-17.0.0** (date not shown). AArch64 proofs: "C-level functional correctness, including fast path", "integrity and availability (access control)", "confidentiality (information flow)"; **no binary verification for AArch64** (AArch32 has it); listed AArch64 platforms include Raspberry Pi 4B, Jetson TX1/TX2, i.MX8M | Systems/security researchers | Capabilities, IPC, verified microkernel design | Advanced (inference: formal methods) | GS101 is not among the listed platforms in the summary seen; release date not captured | A |
| Q20-16 | Operating Systems: Three Easy Pieces | Remzi H. Arpaci-Dusseau & Andrea C. Arpaci-Dusseau (security chapters by Peter Reiher) | https://pages.cs.wisc.edu/~remzi/OSTEP/ | "version 1.10" (Nov 2023); "This book is and will always be free in PDF form" | Undergraduates | Virtualization, concurrency, persistence, security | Introductory (undergraduate textbook) | Not ARM-specific | A |
| Q20-17 | MIT 6.1810 Operating System Engineering | MIT PDOS | https://pdos.csail.mit.edu/6.1810/ | **Fall 2026** offering page live; xv6 book (RISC-V) https://mit-pdos.github.io/xv6-riscv-book/; CC BY 3.0 US | "an AUS subject intended for undergraduates, providing an introduction to operating systems" | xv6 kernel labs | Introductory–intermediate | **RISC-V, not ARM** | A |
| Q20-18 | CS140e: An Experimental Course on Operating Systems | Stanford (Sergio Benitez) | https://cs140e.sergio.bz/ | "archived version of Stanford's CS140e Winter 2018 course" | Students; required "a laptop natively running Linux, BSD, or OS X" | Rust OS on Raspberry Pi 3 (AArch64) | Intermediate | **Archived 2018**: expect toolchain bit-rot (inference) | A |
| Q20-19 | Linux Device Drivers, Third Edition | Jonathan Corbet, Alessandro Rubini, Greg Kroah-Hartman; O'Reilly | https://lwn.net/Kernel/LDD3/ | Covers kernel **2.6.10**; CC BY-SA 2.0; free PDFs (the publication year is not shown on the page; 2005 NOT verified here) | Driver developers | Char drivers, concurrency, interrupts, memory | Intermediate | **Outdated** (2.6.10-era APIs; no DT, no arm64) | A |
| Q20-20 | Android bootloader docs; Boot image header | Google / AOSP | https://source.android.com/docs/core/architecture/bootloader ; https://source.android.com/docs/core/architecture/bootloader/boot-image-header | Dates not shown; header v0–v4 documented | Bootloader/OEM engineers | boot/vendor_boot/init_boot, A/B, AVB, recovery, DTO | Intermediate | Generic; not Pixel-specific internals | A |
| Q20-21 | Build and flash a custom Pixel kernel for development | Google / AOSP | https://source.android.com/docs/setup/build/building-pixel-kernels | Date not captured; Pixel 6 Pro (raven) listed; `gs-android16-6.12-gs101` dev branch | Kernel devs with unlocked Pixels | Kleaf build, fastboot flashing, upstream dist target | Intermediate | Android/Linux path only | A |
| Q20-22 | Linux kernel GS101 sources/patches as a learning corpus | Linaro/Google engineers | gs101.dtsi (Q19-03); patch series Q19-04, Q19-08, Q19-09 | 2023–2025 | Advanced kernel devs | Real bring-up order on this SoC | Advanced | GPL-2.0 (Q19-18) | A |

### Inferences
- F5: For a Rust/custom kernel on GS101, the most directly relevant set is: Arm "Learn the architecture" (EL, MMU, GICv3, timer) → the Arm ARM for normative detail → docs.kernel.org arm64 booting + DT usage + earlycon → the GS101 patch series as a hardware reference → the Pixel kernel build and Android boot docs for the boot chain. This ordering is an inference from the topic coverage in Q20-01/02/11/20/21/22.
- F6: Phil-opp, OSTEP and MIT 6.1810 teach OS concepts but target x86_64/RISC-V. CS140e is the only course found that combines Rust and AArch64, and it is archived (2018).

### Gaps
- Arm ARM: whether Issue M (or later) exists by Dec 2026 is not verified. Per-guide issue dates for the "Learn the architecture" series were not captured.
- Cortex-X1/A76/A55 TRMs, the Rustonomicon, the Redox book (403), Arm SystemReady/BBR and Linaro blog posts were not verified.
- UEFI 2.11 was not opened directly (403). A newer UEFI or ACPI version was not checked.
- Phil-opp third-edition status was not verified (not mentioned on the homepage).
- seL4 17.0.0 release date was not captured.

### Sources actually opened (18 Dec 2026)
- https://docs.kernel.org/arch/arm64/booting.html
- https://docs.kernel.org/devicetree/usage-model.html
- https://docs.kernel.org/admin-guide/kernel-parameters.html
- https://docs.kernel.org/process/license-rules.html
- https://docs.kernel.org/rust/index.html
- https://docs.kernel.org/rust/arch-support.html
- https://raw.githubusercontent.com/torvalds/linux/master/arch/arm64/boot/dts/exynos/google/gs101.dtsi
- https://lists.infradead.org/pipermail/linux-arm-kernel/2023-October/873290.html
- https://lists.infradead.org/pipermail/linux-arm-kernel/2024-April/924056.html
- https://patchew.org/linux/20250117-gs101-simplefb-v4-0-a5b90ca2f917@linaro.org
- https://kernelnewbies.org/Linux_6.8
- https://lpc.events/event/17/contributions/1445/
- https://lpc.events/event/19/contributions/2124/
- https://source.android.com/docs/setup/build/building-pixel-kernels
- https://source.android.com/docs/core/architecture/bootloader
- https://source.android.com/docs/core/architecture/bootloader/boot-image-header
- https://asahilinux.org/blog/
- https://asahilinux.org/2021/03/progress-report-january-february-2021/
- https://asahilinux.org/2022/03/asahi-linux-alpha-release/
- https://support.arm.com/documentation/ddi0487/latest/ (title only)
- https://documentation-service.arm.com/static/6894bc07e7f7ce6150e88fca (Known issues in Issue L.b)
- https://support.arm.com/documentation/102412/latest/ (title only)
- https://www.arm.com/architecture/learn-the-architecture/a-profile
- https://os.phil-opp.com/
- https://asterinas.github.io/book/
- https://book.tockos.org/
- https://docs.rust-embedded.org/embedonomicon/
- https://rust-for-linux.com/
- https://www.devicetree.org/specifications/
- https://docs.sel4.systems/ ; https://docs.sel4.systems/projects/sel4/verified-configurations.html
- https://pages.cs.wisc.edu/~remzi/OSTEP/
- https://pdos.csail.mit.edu/6.1810/
- https://cs140e.sergio.bz/
- https://lwn.net/Kernel/LDD3/
- https://educate.elsevier.com/book/details/9781558608740

Attempted but failed: wiki.postmarketos.org (→ wiki.nura.eco, Anubis block); pkgs.postmarketos.org (→ pkgs.nura.eco, not followed); lore.kernel.org (403); git.kernel.org (403); phoronix.com (403); uefi.org/specifications (403); doc.redox-os.org (403); lpc.events event 19 contribution.pdf (404); LPC2023_p21mainline.pdf (unparseable); asahilinux.org/2021/01/progress-report-january-2021/ (404).
