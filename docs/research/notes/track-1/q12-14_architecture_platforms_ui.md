# Q12–Q14: Kernel architecture evidence, iOS/Android security and power, open-source mobile UI stacks

Research cutoff: 18 Dec 2026 (all fetches made on this date). Evidence classes A–H follow track-1-platform-survey-prompt §6.
Method notes:
- Pages were fetched with curl and the HTML was stripped to text. Passages marked "verbatim" were copied from that text. Some pages were read through WebFetch, which summarises with a model; that is marked "(WebFetch summary)" and should be re-checked before quoting.
- Repository language shares come from the GitLab `/languages` API (percent of bytes, Linguist-style, default branch) and the GitHub `/languages` API (raw bytes). Both were queried on 2026-12-18. Caveats: these figures count bytes, not logical LOC. They include tests, build files and vendored code. They cover a single repository, not the whole product. They do not say how much code is `unsafe` or generated.
- The GitHub MCP connector was unavailable, and unauthenticated GitHub code search returned 401.

---

## Q12. Microkernels vs monolithic kernels (seL4, Zircon, XNU, Linux)

### Takeaway
Hard measurements exist only for **seL4 microbenchmarks**: IPC, notification and IRQ costs in cycles on named boards, from sel4bench, with the page generated 2026-12-17. There is also one **historical macro-comparison**: L4Linux against native Linux, about 5% lower AIM throughput, Pentium era, 1997. No primary source found compares seL4, Zircon, XNU and Linux under the same workload. No power or memory-footprint measurement for any of them on mobile hardware was found. Zircon, DriverKit and Fuchsia DFv2 are documented only architecturally, without performance data. The security case for microkernels has one quantitative study (Biggs et al. 2018, a CVE analysis). That study models what *would* happen; it does not measure deployed systems.

### Research matrix (condensed)
| Sub-question | Best source | Status |
|---|---|---|
| seL4 IPC / ctx-switch numbers | sel4.systems/performance.html (sel4bench) | A (vendor-published, reproducible setup) |
| seL4 verified configs incl. AArch64 | docs.sel4.systems verified-configurations | A (WebFetch summary) |
| seL4 seminal papers | trustworthy.systems abstracts | SOSP'09 A; SOSP'13 and TOCS'14 E (not opened) |
| Zircon architecture, language, perf | fuchsia.dev | architecture A; language E on pages read; perf E |
| XNU hybrid design | apple-oss-distributions/xnu README | A |
| DriverKit userspace drivers | developer.apple.com DriverKit JSON | A |
| L4Linux vs Linux overhead | TU Dresden SOSP'97 HTML | A (historical, x86 Pentium) |
| CVE-based security comparison | Biggs, Lee, Heiser 2018 abstract | C (abstract only) |
| Power and memory footprint on mobile | — | E / G |
| OKL4 on phones | Heiser 2009 white paper abstract; OK Labs press release | B (vendor sources) |

### Cited Findings

**seL4: measured microbenchmarks**
- Q12-01 [A, vendor-published]. The seL4 site says its numbers come from "the publicly available sel4bench repository" and are "reported as mean and standard deviation". It defines "IPC call: Time in cycles for invoking a server in a different address space on the same core." It also states "Unless otherwise stated, the client has the FPU enabled, whereas the server has the FPU disabled." Per the WebFetch summary, the page was "Generated 2026-12-17 for sel4bench-manifest 25325fc6". — [seL4 Performance](https://sel4.systems/performance.html)
- Q12-02 [A]. **Default config**, cycles, mean (std dev). Copied verbatim from the page table:
  - Armv7a A9/i.MX6/Sabre @1.0 GHz: IPC call 372 (2), reply 354 (2), Notify 943 (11), IRQ invoke 731 (20)
  - x86_64 i7-4770 Haswell @3.4 GHz: 791 (8) / 653 (1) / 1540 (12) / 1757 (49)
  - x86_64 i7-6700 Skylake @3.4 GHz, "without meltdown mitigation": 741 (22) / 598 (4) / 754 (4) / 1698 (61)
  - **Armv8a A57/Tx1/Jetson @1.9 GHz: 419 (0) / 431 (0) / 1068 (15) / 879 (4)**
  - RV64IMAC U54-MC/SiFive Freedom U540/Hifive @1.5 GHz: 697 (35) / 776 (111) / 1180 (4) / 982 (65)
  — [seL4 Performance](https://sel4.systems/performance.html)
- Q12-03 [A]. **MCS config**, same order. A9 355 (2) / 391 (3) / 1298 (24) / 992 (19). Haswell 797 (6) / 665 (8) / 1807 (17) / 2029 (49). Skylake 772 (31) / 673 (2) / 1085 (11) / 2006 (63). **A57 TX1 433 (0) / 448 (0) / 1183 (7) / 1032 (16)**. U540 740 (69) / 838 (49) / 3971 (83) / 3419 (307). — [seL4 Performance](https://sel4.systems/performance.html)
- Q12-04 [A]. Build environment: "trustworthy-systems/sel4 docker image", GNU GCC 14.2.0. The AArch64 build command is `init-build.sh -DFASTPATH=TRUE -DHARDWARE=TRUE -DFAULT=TRUE -DITERATIONS=5 -DAARCH64=TRUE -DPLATFORM=tx1`. The RISC-V build uses `-DHARDWARE=FALSE -DFAULT=FALSE`, so its benchmark set differs. — [seL4 Performance](https://sel4.systems/performance.html)
- Q12-05 [B, vendor claim]. The page claims seL4 "outperforms any microkernels by a factor of 2 to 10 times on key benchmarks". It also admits "independent performance comparisons are scarce". It says IPC costs "are on the order of normal function calls in monolithic systems". No comparison data for the second claim is given on the page. — [seL4 Performance](https://sel4.systems/performance.html)
- Q12-06 [E]. The published table has **no Cortex-A53/A55/A76/X1-class (phone-class) platform**. The only Armv8 entry is a Cortex-A57 on Jetson TX1. — [seL4 Performance](https://sel4.systems/performance.html)

**seL4: verification scope (WebFetch summary of the official doc; re-verify exact wording)**
- Q12-07 [A]. **AArch64**: "C-level functional correctness, including fast path" plus integrity and confidentiality proofs. Listed platforms: MaaXBoard, Odroid-C2/C4, ROCKPro64, Raspberry Pi 4B/5B, Rock3b, STM32MP25 EV1, TQMa8XQP, TX1/TX2, Ultra96v2, Zynq ZCU102/106, i.MX8M Mini/Plus/Quad, i.MX93 EVK. No binary-correctness proof is listed for AArch64; that proof is listed for AArch32 `ARM` only. — [seL4 verified configurations](https://docs.sel4.systems/projects/sel4/verified-configurations.html)
- Q12-08 [A]. AArch32 `ARM` has functional correctness (with fast path), integrity, confidentiality and binary correctness. `ARM_HYP` has functional correctness only. RISCV64 has functional correctness without fast path, plus integrity and confidentiality. X64 has functional correctness without fast path. "MCS verification remains in progress." — same source
- Q12-09 [A]. Limitation, quoted in the summary: "none of our verified configurations take into account address translation for devices (System MMU or IOMMU), debug/profiling/printing interfaces, or the kernel startup at boot." — same source
- Q12-10 [A]. SOSP 2009 paper: "seL4: Formal Verification of an OS Kernel", Klein, Elphinstone, Heiser, Andronick, Cock, Derrin, Elkaduwe, Engelhardt, Kolanski, Norrish, Sewell, Tuch, Winwood. ACM SOSP 2009, pp. 207–220, DOI 10.1145/1629575.1629596, peer-reviewed. Abstract: "We assume correctness of compiler, assembly code, and hardware … this is the first formal proof of functional correctness of a complete, general-purpose operating-system kernel." — [Trustworthy Systems abstract](https://trustworthy.systems/publications/papers/Klein_EHACDEEKNSTW_09.abstract); DOI from [doi.org](https://doi.org/10.1145/1629575.1629596)

**Historical microkernel vs monolithic measurement**
- Q12-11 [A, historical, x86]. Härtig, Hohmuth, Liedtke, Schönberg, Wolter, "The Performance of µ-Kernel-Based Systems". The URL path is /pubs/sosp97/; the page shows title and authors, but the venue was not separately confirmed in the text read. Quote: "For L4Linux, the AIM benchmarks report a maximum throughput which is only 5% lower than that of native Linux. The corresponding penalty is 5 times higher for a co-located in-kernel version of MkLinux, and 7 times higher for a user-level version of MkLinux." The platform is an Intel Pentium (the paper discusses a "Pentium-specific … small-address-space optimization"), and L4 was also reimplemented on an Alpha 21164. The exact clock and RAM were not extracted. — [TU Dresden HTML version](https://os.inf.tu-dresden.de/pubs/sosp97/)

**Security: CVE-based argument**
- Q12-12 [C, abstract only]. Biggs, Lee, Heiser, "The jury is in: Monolithic OS design is flawed". BibTeX `@inproceedings`, address Korea. The brief names the venue as APSys 2018; the abstract page confirms only the 2018 inproceedings in Korea. Quote: "a study of critical Linux CVEs, where we examine whether they would be prevented or mitigated by a microkernel-based design. We find that almost all exploits are at least mitigated to less than critical severity, and 40% completely eliminated by an OS design based on a verified microkernel, such as seL4." The full PDF could not be text-extracted (no poppler on the machine), so the dataset size, time window and classification method are **not recorded here**. — [Trustworthy Systems abstract](https://trustworthy.systems/publications/abstracts/Biggs_LH_18.abstract)

**Zircon (Fuchsia)**
- Q12-13 [A]. Verbatim: "Although Zircon applies many of the concepts popularized by microkernels, it does not strive to be minimal. Instead, the microkernel-like architecture of Zircon enables Fuchsia to reduce the amount of trusted code running in the system to a few core functions…" (page "Last updated 2026-12-14 UTC"). — [fuchsia.dev Zircon intro](https://fuchsia.dev/fuchsia-src/get-started/learn/intro/zircon)
- Q12-14 [A]. "Zircon is composed of a kernel as well as a small set of userspace services, drivers, and libraries…". It provides "syscalls to manage processes, threads, virtual memory, inter-process communication, waiting on object state changes, and locking (via futexes)". "Zircon syscalls are generally non-blocking." (WebFetch summary) — [fuchsia.dev kernel concepts](https://fuchsia.dev/fuchsia-src/concepts/kernel)
- Q12-15 [A]. DFv2: "Every driver lives in a driver host, which runs as a Fuchsia component … Driver hosts provide isolation between drivers"; "Each driver host is a process, meaning it has its own address space". The driver framework "has not achieved ABI stability yet" (WebFetch summary; page Last updated 2026-12-14). The doc navigation includes "Driver Rust rubric" and "Rubric for display drivers written in Rust", which shows Rust driver guidance exists. Which drivers actually ship in Rust was not established. — [fuchsia.dev DFv2](https://fuchsia.dev/fuchsia-src/concepts/drivers/driver_framework)
- Q12-16 [E]. None of the fuchsia.dev pages read state Zircon's implementation language. Neither the pages read nor the documented search turned up a published Zircon performance or power benchmark.

**XNU / DriverKit**
- Q12-17 [A]. "XNU is a hybrid kernel combining the Mach kernel developed at Carnegie Mellon University with components from FreeBSD and a C++ API for writing drivers called IOKit. XNU runs on x86_64 and ARM64…" The source tree lists `osfmk` (Mach), `bsd`, `libkern` (C++ IOKit) and `security` (MAC policy). — [apple-oss-distributions/xnu README](https://github.com/apple-oss-distributions/xnu/blob/main/README.md)
- Q12-18 [A]. DriverKit: "Develop device drivers that run in user space … The drivers you build with DriverKit run in user space, rather than as kernel extensions, which improves system stability and security." The base framework is available "in macOS for Apple silicon and Intel-based Mac computers, and in iPadOS for devices with an M-series chip". iPhone is not listed. — [Apple DriverKit docs](https://developer.apple.com/documentation/driverkit)

**Mobile deployment of an L4-family kernel**
- Q12-19 [B, vendor white paper]. Gernot Heiser (Open Kernel Labs/UNSW), "The Motorola Evoke QA4: A Case Study in Mobile Virtualization", White Paper, July 2009: "The Motorola Evoke is the world's first mobile phone that uses virtualization. It is implemented using OKL4." — [Trustworthy Systems abstract](https://trustworthy.systems/publications/papers/Heiser_09:WP:evoke.abstract)
- Q12-20 [B, press release]. OK Labs press release, 30 Mar 2009, titled "Open Kernel Labs Enables World's First Virtualized Smartphone…". Only the title and intro were read. Shipment-volume claims such as "hundreds of millions of handsets" appear only in search snippets and secondary pages; they were **not verified in primary text**. — [GlobeNewswire](https://rss.globenewswire.com/news-release/2009/03/30/1484381/0/en/Open-Kernel-Labs-Enables-World-s-First-Virtualized-Smartphone-With-Market-Leading-Mobile-Virtualization-Solution.html)

### Inferences (class F)
- F-Q12-a. The seL4 cycle counts are **microbenchmarks of single kernel paths**, not system throughput. The L4Linux 5% figure (Q12-11) is the only macro number found, and it comes from 1997 x86 hardware and a different L4 kernel. Neither can be used to predict the overhead of a microkernel-based phone OS on a Tensor GS101 (Cortex-X1/A76/A55). That would be class G, requiring a device experiment.
- F-Q12-b. seL4's AArch64 proofs cover functional correctness, integrity and confidentiality on listed boards only. They exclude SMMU/IOMMU, boot code and debug interfaces (Q12-09). GS101 is not on the verified-platform list (Q12-07). A port to Pixel 6 Pro would therefore run outside any verified configuration until someone does new proof work.
- F-Q12-c. Biggs et al. (Q12-12) argue about which CVEs a microkernel design would prevent or mitigate. It is not a measurement of deployed microkernel systems, so it supports "a smaller TCB can reduce the impact of certain bug classes". It does not support "microkernels are automatically more secure".
- F-Q12-d. Zircon calls itself "microkernel-like" and "not minimal". XNU calls itself a "hybrid". DriverKit moves some driver classes to user space on macOS and iPadOS only. The commercial mobile kernels therefore sit on a spectrum rather than a clean "micro vs monolithic" split.

### Gaps
- E: no primary source compares seL4, Zircon, XNU and Linux side by side on the same hardware and workload.
- E/G: no published power-consumption or memory-footprint measurement for seL4, Zircon or XNU on phone hardware was found.
- E: no Zircon or Fuchsia performance numbers in the fuchsia.dev pages read.
- Not opened (titles from the brief, not verified this session): "From L3 to seL4: What Have We Learnt in 20 Years of L4 Microkernels?" (SOSP 2013) and "Comprehensive Formal Verification of an OS Microkernel" (TOCS 2014). The guessed trustworthy.systems URLs returned 404.
- Biggs et al. full methodology (dataset size, period, criteria) not extracted.
- seL4 AArch64 binary-correctness status: the doc summary lists it only for AArch32 `ARM`; re-check the raw page wording.

---

## Q13. iOS and Android: security and power management (official docs)

### Takeaway
Both platforms document a hardware-rooted verified boot chain, per-app sandboxing, mandatory app signing and hardware-backed key storage.
- **Apple** documents these in the Apple Platform Security guide, edition "August 2026": Boot ROM → iBoot → kernel, the Secure Enclave, sandbox plus signed entitlements, and mandatory Apple-issued code signing. Apple's background execution is exposed as app-level frameworks (BackgroundTasks). No kernel-level power-management architecture is publicly documented.
- **Android** documents the kernel and OS mechanisms in AOSP: UID-based DAC sandbox plus SELinux MAC, AVB chain of trust, TEE-backed Keystore, and battery accounting via power profiles. App-level policies (Doze, App Standby Buckets, background execution limits) are documented on developer.android.com.

Apple's internal implementation (XNU scheduler and power policy, Secure Enclave firmware) is proprietary beyond what the guide describes.

### Cited Findings

**Apple (Apple Platform Security, edition shown as "August 2026")**
- Q13-01 [A]. Guide edition header reads "Apple Platform Security August 2026". — [Document revision history page](https://support.apple.com/guide/security/document-revision-history-sec0b5e0a5e6/web)
- Q13-02 [A] Secure boot (iPhone/iPad): "Application Processor immediately executes code from read-only memory referred to as Boot ROM. This immutable code, known as the hardware root of trust… contains the Apple Root certificate authority (CA) public key—used to verify that the iBoot bootloader is signed by Apple… When the iBoot finishes its tasks, it verifies and runs the iOS or iPadOS kernel." On A9 and earlier there is an extra LLB stage. A failed verification leads to DFU or Recovery mode. — [Boot process for iPhone and iPad](https://support.apple.com/guide/security/boot-process-for-iphone-and-ipad-devices-secb3000f149/web)
- Q13-03 [A] Secure Enclave: "a dedicated secure subsystem integrated into Apple (SoC)… isolated from the main processor… designed to keep sensitive user data secure even when the Application Processor kernel becomes compromised. It follows the same design principles as the SoC does—a Boot ROM to establish a hardware root…" — [Secure Enclave](https://support.apple.com/guide/security/secure-enclave-sec59b0b31ff/web)
- Q13-04 [A] Sandbox, entitlements and ASLR: "All third-party apps are sandboxed… Each app has a unique home directory for its files, which is randomly assigned when the app is installed." "Entitlements are key-value pairs that are signed in to an app and allow authentication beyond runtime factors, like UNIX user ID. Since entitlements are digitally signed, they can't be changed." The page also says "system partition is mounted as read-only". — [Security of runtime process](https://support.apple.com/guide/security/security-of-runtime-process-sec15bfe098e/web)
- Q13-05 [A] Code signing: "these operating systems require that all executable code be signed using an Apple-issued certificate… Mandatory code signing extends the concept of chain of trust from the operating system to apps and helps prevent third-party apps from loading unsigned code resources or using self-modifying code." — [App code signing process](https://support.apple.com/guide/security/app-code-signing-process-sec7c917bf14/web)
- Q13-06 [A, app-level API] BackgroundTasks: "keep your app content up to date and run tasks requiring minutes to complete even if your app is in the background… register launch handlers for framework-provided tasks and schedule the tasks as needed." — [Apple BackgroundTasks docs](https://developer.apple.com/documentation/backgroundtasks)
- Q13-07 [A]. The guide's table of contents, as seen in the page navigation, also lists "Memory safe iBoot implementation", "Signed system volume security", "Background Security Improvements", "BlastDoor for Messages and IDS" and "Lockdown Mode security". These are not analysed here. — [Apple Platform Security TOC](https://support.apple.com/guide/security/boot-process-for-iphone-and-ipad-devices-secb3000f149/web)

**Android (AOSP and developer docs)**
- Q13-08 [A] Sandbox: "Android assigns a unique user ID (UID) to each Android app and runs it in its own process. Android uses the UID to set up a kernel-level Application Sandbox." History: "In Android 5.0, SELinux provided mandatory access control (MAC) separation between the system and apps. However, all third-party apps ran within the same SELinux context so inter-app isolation was primarily enforced by UID DAC. In Android 6.0, the SELinux sandbox was extended to isolate apps across the per-physical-user boundary." Apps with targetSdkVersion >= 24 had home-directory permissions changed from 751 to 700. Page last updated 2026-12-16. — [AOSP Application Sandbox](https://source.android.com/docs/security/app-sandbox)
- Q13-09 [A] Verified Boot: "Verified Boot strives to ensure all executed code comes from a trusted source (usually device OEMs)… It establishes a full chain of trust, starting from a hardware-protected root of trust to the bootloader, to the boot partition and other verified partitions including system, vendor, and optionally oem partitions." Last updated 2026-09-30. — [AOSP Verified Boot](https://source.android.com/docs/security/features/verifiedboot)
- Q13-10 [A] Hardware-backed Keystore: "The availability of a Trusted Execution Environment (TEE) in a system on a chip (SoC) offers an opportunity for Android devices to provide hardware-backed, strong security services…" Version binding "binds keys to the operating system and patch level version… an attacker who discovers a weakness in an old version… can't roll a device back". — [AOSP Hardware-backed Keystore](https://source.android.com/docs/security/features/keystore)
- Q13-11 [A] App signing: "Android supports three app signing schemes: v1 scheme: based on JAR signing; v2 scheme: APK Signature Scheme v2, which was introduced in Android 7.0; v3 scheme: APK Signature Scheme v3, which was introduced in Android 9." (The v4 scheme is not on this page and was not checked.) — [AOSP Application signing](https://source.android.com/docs/security/features/apksigning)
- Q13-12 [A, OS policy affecting all apps] Doze and App Standby: "Doze reduces battery consumption by deferring background CPU and network activity for apps when the device is unused for long periods of time. App Standby defers background network activity for apps with no recent user activity." During maintenance windows "the system runs all pending syncs, jobs, and alarms, and lets apps access the network… Over time, the system schedules maintenance windows less frequently". These policies apply to "all apps running on Android 6.0 or higher, regardless of whether they are specifically targeting API level 23." Last updated 2026-10-22. — [Optimize for Doze and App Standby](https://developer.android.com/training/monitoring-device-state/doze-standby)
- Q13-13 [A] App Standby Buckets: "Android 9 (API level 28) and later… each app is placed in one of five priority buckets. The system limits the device resources available to each app based on which bucket the app is in." Last updated 2026-12-16. — [App Standby Buckets](https://developer.android.com/topic/performance/appstandby)
- Q13-14 [A] Background execution limits (Android 8.0): "Background Service Limitations: While an app is idle, there are limits to its use of background services. This does not apply to foreground services… Broadcast Limitations: With limited exceptions, apps cannot use their manifest to register for implicit broadcasts." — [Background Execution Limits](https://developer.android.com/about/versions/oreo/background)
- Q13-15 [A] Platform power accounting: "Battery use information is derived from battery use statistics and power profile values… As components (Wi-Fi chipset, cellular radio, Bluetooth, GPS, display, CPU) change states… the controlling service reports…". Last updated 2026-12-16. Note: this page (source.android.com/docs/core/power) is titled "Power profiles for Android". It describes accounting, not CPU DVFS or suspend policy. — [AOSP Power profiles](https://source.android.com/docs/core/power)

### Comparison table (documented mechanisms only)
| Mechanism | iOS (Apple Platform Security, Aug 2026) | Android (AOSP / d.android.com, 2026) | Layer |
|---|---|---|---|
| Boot chain | Boot ROM (Apple Root CA) → [LLB] → iBoot → kernel (Q13-02) | HW root of trust → bootloader → boot/system/vendor partitions, AVB (Q13-09) | OS / firmware |
| Isolated security processor | Secure Enclave, own Boot ROM (Q13-03) | TEE-backed Keystore (Q13-10); StrongBox not checked this session | HW + OS |
| App isolation | Sandbox, random home dir, signed entitlements (Q13-04) | Per-app UID (DAC) + SELinux MAC (Q13-08) | Kernel + OS |
| App signing | Apple-issued certificate mandatory for all executable code (Q13-05) | APK v1/v2/v3 schemes, developer-held keys (Q13-11) | OS policy |
| Background execution | BackgroundTasks framework, app-level API (Q13-06) | Doze, App Standby, Buckets, bg-service limits (Q13-12–14) | OS policy + app API |
| Kernel CPU power management | Not publicly documented (E) | Not covered by pages read; power profiles are accounting only (Q13-15) | Kernel |

### Inferences (class F)
- F-Q13-a. A key difference in trust model shows up in the docs. On iOS, code-signing trust ends in an Apple-issued certificate (Q13-05). On Android, the APK signature-scheme docs do not require a Google-issued certificate (Q13-11). That page does not address distribution-channel policy.
- F-Q13-b. Android's documented power controls (Doze, buckets, bg limits) are **OS scheduling policy over app work**, not kernel DVFS. Neither vendor's pages read here document CPU-governor-level behavior, so a kernel-level comparison is not supported.

### Gaps
- Not fetched this session: Apple app-lifecycle docs (UIApplication states / scene lifecycle), Apple Data Protection classes, Android runtime permissions model, StrongBox (developer.android.com keystore page), Android suspend/wakelock architecture, APK Signature Scheme v4.
- E/proprietary: Apple publishes no XNU power-management or scheduler policy for iOS in the guide pages read. Pixel- or Tensor-specific power policy (kernel governors, vendor HALs) is outside the AOSP pages read.

---

## Q14. Open-source mobile UI stacks

### Takeaway
None of the major shells is written primarily in Rust.
- **Phosh** is C on GTK3 with the **phoc** wlroots-based compositor (C), release 0.59.0 on 2026-11-15.
- **Plasma Mobile** is QML/C++ on **KWin**, v6.8.4 on 2026-12-01.
- **Lomiri** is QML/C++ on Qt5 with **Mir** via qtmir, 0.6.2 on 2026-09-08.
- **Sxmo** is shell scripts on sway (Wayland) or dwm (X11).

Rust appears in only two places:
1. **Squeekboard** (Phosh's on-screen keyboard), 68% Rust by bytes. Its repository now describes it as "unmaintained", and Phosh's newer OSK **Stevia** is about 92% C.
2. **Mir**, which has a Cargo workspace with Rust crates (`evdev-rs` input platform, `wayland_rs` frontend). Mir is Lomiri's compositor library, so this is Rust inside the display-server layer, but not in the shell itself.

### Cited Findings

**Phosh stack (GNOME GitLab, World/Phosh)**
- Q14-01 [A] Phosh languages: C 94.78%, Meson 2.59, Python 0.94, CSS 0.84, Shell 0.59. Latest tag v0.59.0, committed 2026-11-15. Release notes 0.59.0 (released_at 2026-11-15) list new quick settings, a camera indicator, "Move thumbnail overlay composition to phoc", and 8 contributors. — [GitLab API phosh/languages](https://gitlab.gnome.org/api/v4/projects/World%2FPhosh%2Fphosh/languages); [phosh releases](https://gitlab.gnome.org/World/Phosh/phosh/-/releases)
- Q14-02 [A] Toolkit: Phosh `meson.build` (main) declares `dependency('gtk+-3.0', version: '>=3.22')`, plus `gtk+-wayland-3.0`, `gnome-desktop-3.0`, `gcr-3` and `libnm`. **The shell is GTK3, not GTK4/libadwaita**, despite a common assumption (including in the brief). — [phosh meson.build](https://gitlab.gnome.org/World/Phosh/phosh/-/blob/main/meson.build)
- Q14-03 [A] Compositor: phoc README says "[wlroots] based Phone compositor as used on the Librem5". It can embed wlroots via `-Dembed-wlroots=enabled`. Languages: C 97.14%. Tag v0.59.0 on 2026-11-15. — [phoc README](https://gitlab.gnome.org/World/Phosh/phoc/-/blob/main/README.md); [API](https://gitlab.gnome.org/api/v4/projects/World%2FPhosh%2Fphoc/languages)
- Q14-04 [A] Squeekboard: README says "the on-screen-keyboard input-method for Phosh… It squeaks because some Rust got inside." Languages: **Rust 68.46%**, C 25.58%. Last tags v1.43.1 (2024-11-24) and v1.43.0 (2024-11-15). The project description via API reads "**This software is unmaintained.**" Last activity was 2026-12-04. — [squeekboard README](https://gitlab.gnome.org/World/Phosh/squeekboard/-/blob/main/README.md); [API project](https://gitlab.gnome.org/api/v4/projects/World%2FPhosh%2Fsqueekboard)
- Q14-05 [A] Stevia (`World/Phosh/stevia`, tag message "phosh-osk-stevia v0.59.0"): C 91.76%, Meson 3.36, Python 2.66. Stevia has a release in step with Phosh 0.59. Whether Stevia is the *default* OSK was **not** confirmed from a primary statement. — [API stevia/languages](https://gitlab.gnome.org/api/v4/projects/World%2FPhosh%2Fstevia/languages)
- Q14-06 [A] Related: phosh-mobile-settings is C 94.6% (v0.59.0, 2026-11-15). GNOME Calls (telephony UI) is C 95.33% (v51.1, 2026-10-12). — [API phosh-mobile-settings](https://gitlab.gnome.org/api/v4/projects/World%2FPhosh%2Fphosh-mobile-settings/languages); [API calls](https://gitlab.gnome.org/api/v4/projects/GNOME%2Fcalls/languages)

**Plasma Mobile (KDE Invent)**
- Q14-07 [A] plasma/plasma-mobile languages: QML 52.22%, C++ 43.56, CMake 2.94. Latest tags v6.8.4 (2026-12-01) and v6.8.3 (2026-11-10). — [API plasma-mobile](https://invent.kde.org/api/v4/projects/plasma%2Fplasma-mobile/languages)
- Q14-08 [A] Compositor and telephony: plasma-mobile.org says "KWin is KDE's battle-tested window manager which implements Wayland… ModemManager provides telephony and PulseAudio/PipeWire drives the Plasma Mobile sound system." The site's latest news item seen was dated December 5, 2025. — [plasma-mobile.org](https://plasma-mobile.org/)
- Q14-09 [A] KWin: C++ 94.48%, QML 2.84; v6.8.4 on 2026-12-01. Spacebar (SMS): C++ 63.03 / QML 34.25. plasma-dialer: C++ 63.79 / QML 28.65. Both are v6.8.4. — [API kwin](https://invent.kde.org/api/v4/projects/plasma%2Fkwin/languages); [API spacebar](https://invent.kde.org/api/v4/projects/plasma-mobile%2Fspacebar/languages); [API plasma-dialer](https://invent.kde.org/api/v4/projects/plasma-mobile%2Fplasma-dialer/languages)

**Lomiri / Ubuntu Touch (GitLab ubports)**
- Q14-10 [A] Lomiri README: "This repository contains the new version of Lomiri which powers Ubuntu Touch… Unity8 has been renamed to Lomiri in Ubuntu Touch based on Ubuntu 20.04 and higher." Languages: QML 53.24%, C++ 40.86. Tags 0.6.2 (2026-09-08) and 0.6.1 (2026-08-13). — [lomiri README](https://gitlab.com/ubports/development/core/lomiri/-/blob/main/README.md); [API](https://gitlab.com/api/v4/projects/ubports%2Fdevelopment%2Fcore%2Flomiri/languages)
- Q14-11 [A] Compositor and toolkit: `debian/control` (main) references `libqt5mir2server-dev`, `libmiral-dev`, `libmiroil-dev`, `lomiri-qt5-mir2`, `lomiri-system-compositor` and `lomiri-keyboard`. qtmir README: "qtmir allows a shell written in Qt to function as a window manager by running a Mir server and implementing the Qt Platform Abstraction (QPA) API. It is currently compatible with both Mir 1 and Mir 2". qtmir is C++ 98.17%. lomiri-ui-toolkit is C++ 38.87 / QML 37.32 / C 21.93, tag 1.3.5909 (2026-10-09). — [lomiri debian/control](https://gitlab.com/ubports/development/core/lomiri/-/blob/main/debian/control); [qtmir README](https://gitlab.com/ubports/development/core/qtmir/-/blob/main/README.md)
- Q14-12 [A] Mir (canonical/mir): GitHub languages in bytes are C++ 9,844,945, C 346,435, **Rust 288,540**, CMake 227,212. Root `Cargo.toml` workspace members are `"src/platforms/evdev-rs"` and `"src/server/frontend_wayland/wayland_rs"`, with `rust-version = "1.82.0"`, and it depends on `cxx`, `wayland-server` and `input`. Latest release v2.32.0 on 2026-12-03. — [mir Cargo.toml](https://github.com/canonical/mir/blob/main/Cargo.toml); [GitHub API languages](https://api.github.com/repos/canonical/mir/languages)

**Sxmo (sourcehut)**
- Q14-13 [A] sxmo.org: "a minimalist environment for Linux mobile devices… a simple menu-based interface on a tiling window manager (e.g. sway)… Sxmo supports both wayland as well as Xorg (legacy)". Features include "Modem, call/texting functionality", "Phone calls and text messages are routed through shell scripts" (user quote) and "Bind certain scripts to gestures using lisgd". It "Runs on traditional Linux distributions like Alpine Linux and nura". The site refers to "postmarketOS (now called nura)" and names OnePlus 6 and Poco F1 as devices. — [sxmo.org](https://sxmo.org/)
- Q14-14 [C] The sxmo-utils refs page lists tags 1.18.1, 1.18.0 and 1.16.3. The parsed HTML did not pair dates with tags unambiguously: dates 2026-11-26, 2025-11-22 and 2025-11-07 appear near them. A WebFetch retry got HTTP 502. — [sxmo-utils refs](https://git.sr.ht/~mil/sxmo-utils/refs)

**Others**
- Q14-15 [A] Maliit keyboard (maliit/keyboard): QML 997,863 bytes and C++ 509,466. Last release 2.3.1 on 2022-07-21; last push 2024-09-04. — [GitHub API](https://api.github.com/repos/maliit/keyboard)
- Q14-16 [A] SailfishOS lipstick (sailfishos/lipstick, the open-source home-screen library): C++ 1,012,192 bytes and QML 2,185. Last push 2026-12-16. There are no GitHub releases. — [GitHub API](https://api.github.com/repos/sailfishos/lipstick)
- Q14-17 [A] Cutie Shell (github cutie-shell/cutie-shell): QML 190,135 and C++ 14,085. **archived: True**, last push 2023-11-10. Whether development moved elsewhere was not checked. — [GitHub API](https://api.github.com/repos/cutie-shell/cutie-shell)

### Summary table
| Shell | Main languages (bytes, repo API 2026-12-18) | Compositor | Toolkit | OSK | Telephony (evidence) | Latest release | Rust in core? |
|---|---|---|---|---|---|---|---|
| Phosh | C 94.8% | phoc (wlroots, C 97.1%) | GTK3 (meson) | Squeekboard (Rust 68%, "unmaintained") / Stevia (C 92%) | GNOME Calls (C); ModemManager not verified this session | 0.59.0, 2026-11-15 | No in shell/compositor; yes in legacy OSK |
| Plasma Mobile | QML 52% / C++ 44% | KWin (C++ 94%) | Qt/QML (Kirigami not verified this session) | Maliit (not verified as default) | ModemManager (site); Spacebar, plasma-dialer | 6.8.4, 2026-12-01 | Not found |
| Lomiri (Ubuntu Touch) | QML 53% / C++ 41% | Mir via qtmir (Qt5 QPA) | Qt5 + lomiri-ui-toolkit | lomiri-keyboard (pkg) | oFono not verified this session | 0.6.2, 2026-09-08 | Shell no; Mir upstream has Rust crates (version used by UT unverified) |
| Sxmo | Shell scripts (site); no API language stats | sway (Wayland) / dwm (Xorg legacy) | menu-based (bemenu/dmenu not verified) | not checked | "Modem, call/texting" via scripts | 1.18.x (date ambiguous) | Not found |
| SailfishOS lipstick | C++ | (lipstick is a library; compositor not verified) | Qt/QML (Silica proprietary, not verified) | — | — | no GH releases; active 2026-12 | Not found |
| Cutie Shell | QML / C++ | not checked | Qt/QML | — | — | archived 2023 | No |

### Inferences (class F)
- F-Q14-a. Squeekboard was the only Rust-majority core component found, and it is marked unmaintained. Phosh 0.59 is accompanied by a C-majority OSK (Stevia). In the Phosh stack, Rust usage in core components is therefore shrinking, not growing. Whether Stevia replaced Squeekboard by default still needs a primary statement (release notes or distro packaging).
- F-Q14-b. Mir's Rust crates (input platform and Wayland frontend) are in the compositor library used by Lomiri via qtmir. That is Rust in a "core" layer, but only for upstream Mir 2.32. Ubuntu Touch may ship an older Mir 2.x, and `debian/control` alone does not show whether those crates are in the shipped build.
- F-Q14-c. For a Rust-OS project, every surveyed shell sits on a Linux and Wayland userspace (wlroots, KWin or Mir; GTK or Qt). Reusing any of them implies providing a Linux-compatible userspace ABI and DRM/KMS, input and modem stacks. This is a reasoning step from the architecture facts above; compatibility layers were not researched.

### Gaps
- Not verified this session: Phosh telephony dependencies (ModemManager, feedbackd), Lomiri/Ubuntu Touch telephony (oFono), Plasma Mobile use of Kirigami and Maliit, Sxmo's menu tool and sway/dwm versions, Sxmo release dates, the SailfishOS compositor and the proprietary/closed status of Silica, GNOME Shell mobile branch status, distro and device lists (postmarketOS/"nura", Mobian, Ubuntu Touch device list).
- Language shares are by bytes per repo. They exclude dependencies (wlroots, Qt, GTK) and do not count unsafe or generated code.

### Sources actually opened (all questions)
- https://sel4.systems/performance.html (raw text, generated 2026-12-17)
- https://docs.sel4.systems/projects/sel4/verified-configurations.html (WebFetch summary)
- https://trustworthy.systems/publications/papers/Klein_EHACDEEKNSTW_09.abstract
- https://trustworthy.systems/publications/abstracts/Biggs_LH_18.abstract
- https://trustworthy.systems/publications/papers/Heiser_09:WP:evoke.abstract
- https://rss.globenewswire.com/news-release/2009/03/30/1484381/0/en/Open-Kernel-Labs-Enables-World-s-First-Virtualized-Smartphone-With-Market-Leading-Mobile-Virtualization-Solution.html (title/intro only)
- https://os.inf.tu-dresden.de/pubs/sosp97/
- https://fuchsia.dev/fuchsia-src/get-started/learn/intro/zircon ; https://fuchsia.dev/fuchsia-src/concepts/kernel ; https://fuchsia.dev/fuchsia-src/concepts/drivers/driver_framework
- https://raw.githubusercontent.com/apple-oss-distributions/xnu/main/README.md
- https://developer.apple.com/tutorials/data/documentation/driverkit.json ; https://developer.apple.com/tutorials/data/documentation/backgroundtasks.json
- support.apple.com/guide/security: secb3000f149, sec59b0b31ff, sec15bfe098e, sec7c917bf14, sec0b5e0a5e6
- source.android.com: /docs/security/app-sandbox, /docs/security/features/verifiedboot, /docs/security/features/keystore, /docs/security/features/apksigning, /docs/core/power
- developer.android.com: /training/monitoring-device-state/doze-standby, /topic/performance/appstandby, /about/versions/oreo/background
- GitLab APIs (gitlab.gnome.org, invent.kde.org, gitlab.com) for phosh, phoc, squeekboard, stevia, phosh-mobile-settings, calls, plasma-mobile, kwin, spacebar, plasma-dialer, lomiri, lomiri-ui-toolkit, qtmir; READMEs of phosh, phoc, squeekboard, lomiri, qtmir, plasma-mobile; phosh meson.build; lomiri debian/control; phosh release 0.59.0
- GitHub APIs: maliit/keyboard, sailfishos/lipstick, cutie-shell/cutie-shell, canonical/mir; mir Cargo.toml
- https://sxmo.org/ ; https://git.sr.ht/~mil/sxmo-utils/refs ; https://plasma-mobile.org/
