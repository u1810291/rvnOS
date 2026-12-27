# Q9–Q11: Rust OS papers, Rust-for-Linux mainline status, Rust vs C/C++ memory-safety data

Final version (v2), reference date 2026-12-18. Language: English; verbatim quotes kept in the original.

**Mainline snapshot inspected:** torvalds/linux `master` = commit `21eda3ea57c561749b61dfd15776c6da0dd9dc74` (committer date 2026-12-18T18:02:07Z, "Merge tag 'fuse-fixes-7.4-final'"). Top-level Makefile: `VERSION = 7`, `PATCHLEVEL = 4`, `SUBLEVEL = 0`, `EXTRAVERSION = -rc7` ([Makefile, git.kernel.org](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Makefile)). The same hash was the top of git.kernel.org `log` and of the GitHub mirror (`api.github.com/repos/torvalds/linux/commits/master`).

**How things were checked (so the writer knows what each claim rests on):**
- **"First release containing file":** HTTP 200 vs 404 checks on `https://raw.githubusercontent.com/torvalds/linux/<tag>/<path>`, using binary search over tags v6.1…v7.3 plus `master`. Non-monotonic paths (renames) were checked tag by tag. git.kernel.org `/plain/` was used first but began rate-limiting (HTTP 000/503) partway through, so the release-boundary data comes from the GitHub mirror of torvalds/linux. This method proves that a file is present in a tagged release. It does not prove when the file was merged.
- **Commit hashes and messages:** read from the GitHub mirror with authenticated `gh api repos/torvalds/linux/commits?path=…` and `…/commits/<sha>`. These are the same objects as torvalds/linux on kernel.org, but I read them through the mirror, not through git.kernel.org. Commit dates below are **author dates**. The merge into mainline happens later and is bracketed by the tag probes.
- **List of `.rs` files:** GitHub tree API `git/trees/master:drivers?recursive=1` returned 40,718 entries with `truncated: false`.
- **Papers:** each was checked against at least one of: the Crossref record for the DOI, the USENIX landing page, the author-hosted PDF, or the arXiv API. PDFs that were read in full text (with pypdf): ATC'24 RfL, ATC'25 Asterinas, OSDI'20 Theseus, OSDI'20 RedLeaf, SOSP'25 Atmosphere, ACSAC'24 RfL security. For the other papers I checked metadata only and did not read the content (marked below).
- **Google posts:** the full post body was downloaded with curl and the HTML stripped. The quotes below are verbatim.

---

## 1. Research matrix

| Q | Sub-question | Status | Main evidence |
|---|---|---|---|
| Q9 | Bibliographic verification of the candidate papers | 13 confirmed (Crossref/USENIX/PDF). The TOSEM paper is only partly confirmed (the DOI resolves, but Crossref metadata could not be read). | §3 |
| Q9 | Methods and results of the Rust OS papers | Extracted for Theseus, RedLeaf, ATC'24 RfL, ACSAC'24 RfL, Asterinas, Atmosphere. **Not extracted** (metadata only) for Tock, APSys'17, HotOS'17, OOPSLA'20, ICSE'20, PLDI'20, RustBelt, Verus. | §3 |
| Q9 | Papers from 2025–2026 | Asterinas (ATC'25), Atmosphere (SOSP'25), and two arXiv preprints from 2026 (FerroLens; Agentic soundness bugs) | §3 |
| Q10 | Rust drivers in mainline, with versions and paths | 13 components verified at v7.4-rc7 | §4 |
| Q10 | Experimental label | Removed: commit 9fa7153c31a3, section present in v6.19 and absent from v7.0 | Q10-08 |
| Q10 | Limitations (architectures, toolchain, Kconfig) | Verified at v7.4-rc7 | Q10-10..15 |
| Q10 | Tyr / GS101 | The Tyr Kconfig explicitly excludes Mali-G78 (not a CSF GPU) | Q10-06 |
| Q11 | Google Android metrics for 2022, 2024, 2025 | All three posts read in full | §5 |
| Q11 | Chromium 70% | Page read | Q11-09 |
| Q11 | MSRC 70% | **НЕ ПОДТВЕРЖДЕНО**: the old URLs redirect to the MSRC blog index | Q11-10 |

---

## 2. Evidence ledger

Evidence classes follow track-1-platform-survey-prompt §6: A = confirmed, B = single source, C = partial, D = conflicting, E = not found, F = inference, G = needs experiment, H = legal.

### Q9: Papers (detail in §3)

| ID | Claim | Evidence | Source | Class |
|---|---|---|---|---|
| Q9-01 | Theseus is a peer-reviewed OSDI 2020 paper (Boos, Liyanage, Ijaz, Zhong). It reports about 38,000 lines of from-scratch Rust and "72 unsafe code blocks or statements across 21 crates". | USENIX landing page and PDF text | [USENIX](https://www.usenix.org/conference/osdi20/presentation/boos) | A (bibliography); B (numbers are self-reported) |
| Q9-02 | RedLeaf is a peer-reviewed OSDI 2020 paper. Its Rust NVMe driver measured 453K IOPS vs SPDK's 454K (batch 32) on a CloudLab d430 node. | PDF §5 | [USENIX](https://www.usenix.org/conference/osdi20/presentation/narayanan-vikram) | A / B |
| Q9-03 | Tock is a peer-reviewed SOSP 2017 paper, DOI 10.1145/3132747.3132786. | Crossref | [doi](https://doi.org/10.1145/3132747.3132786) | A (metadata only) |
| Q9-04 | "The Case for Writing a Kernel in Rust" is in APSys 2017, DOI 10.1145/3124680.3124717. | Crossref | [doi](https://doi.org/10.1145/3124680.3124717) | A (metadata only) |
| Q9-05 | The HotOS 2017 paper is registered in Crossref under the title "System Programming in Rust" (the subtitle "Beyond Safety" is not in the Crossref title field), DOI 10.1145/3102980.3103006. | Crossref | [doi](https://doi.org/10.1145/3102980.3103006) | A (metadata) / C (exact subtitle) |
| Q9-06 | "How do programmers use unsafe Rust?" is in PACMPL (published 2020-11-13; the OOPSLA 2020 issue), DOI 10.1145/3428204. | Crossref | [doi](https://doi.org/10.1145/3428204) | A (metadata); the OOPSLA issue mapping is C |
| Q9-07 | "Is Rust used safely by software developers?" is in ICSE 2020, DOI 10.1145/3377811.3380413. | Crossref | [doi](https://doi.org/10.1145/3377811.3380413) | A (metadata) |
| Q9-08 | "Understanding memory and thread safety practices and issues in real-world Rust programs" is in PLDI 2020, DOI 10.1145/3385412.3386036. | Crossref | [doi](https://doi.org/10.1145/3385412.3386036) | A (metadata) |
| Q9-09 | "Memory-Safety Challenge Considered Solved? An In-Depth Study with All Rust CVEs" (Xu, Chen, Sun, Zhou, Lyu) is arXiv:2003.03296 (v1 2020-03-06; versions up to v6). TOSEM publication is **partly confirmed**: DOI 10.1145/3466642 resolves (HTTP 302 to dl.acm.org), but Crossref metadata could not be read because of rate limiting, and the arXiv record has no journal_ref. | arXiv abs metadata; doi.org redirect | [arXiv](https://arxiv.org/abs/2003.03296) | C |
| Q9-10 | RustBelt is in PACMPL (dated 2017-12-27; the POPL 2018 issue), DOI 10.1145/3158154. | Crossref | [doi](https://doi.org/10.1145/3158154) | A (metadata) |
| Q9-11 | "An Empirical Study of Rust-for-Linux: The Success, Dissatisfaction, and Compromise" is a peer-reviewed USENIX ATC 2024 paper (Hongyu Li, Liwei Guo, Yexuan Yang, Shangguang Wang, Mengwei Xu). It finds that Rust drivers do not automatically match C performance (the Rust e1000 driver is "significantly slower because it lacks advanced features such as prefetch"). | PDF text | [USENIX](https://www.usenix.org/conference/atc24/presentation/li-hongyu) | A / B |
| Q9-12 | ACSAC 2024: "Rust for Linux: Understanding the Security Impact of Rust in the Linux Kernel" (Zhaofeng Li, Narayanan, Chen, Zhang, Burtsev). Of 240 driver vulnerabilities from the last 4 years, "82 could be automatically eliminated by Rust, 113 require specific programming idioms and developer's involvement, and 45 remain unaffected". | Author-hosted PDF. The venue comes from the file name "2024-acsac-rfl" and the project site; I did not read the ACSAC proceedings page. | [PDF](https://mars-research.github.io/doc/2024-acsac-rfl.pdf) | B (venue C) |
| Q9-13 | Asterinas is a peer-reviewed USENIX ATC 2025 paper. The **published title** is "ASTERINAS: A Linux ABI-Compatible, Rust-Based Framekernel OS with a Small and Sound TCB", which differs from the brief's guess. Results: LMbench 1.08 normalized vs Linux 5.15; Nginx 1.17; Redis 1.31; SQLite 0.85; TCB 14.0% of the codebase. Everything was measured in QEMU/KVM with SMP=1. | PDF | [USENIX](https://www.usenix.org/conference/atc25/presentation/peng-yuke) | A / B |
| Q9-14 | Atmosphere is a peer-reviewed SOSP 2025 paper, DOI 10.1145/3731569.3764821: 6K lines of executable code, less than 2.5 person-years of effort, proof-to-code ratio 3.32:1. | Crossref plus author PDF | [doi](https://doi.org/10.1145/3731569.3764821), [PDF](https://mars-research.github.io/doc/2025-sosp-atmo.pdf) | A. The ratio is D: a search-engine summary said "7.5:1", but the author PDF says 3.32:1. I use the PDF. |
| Q9-15 | Verus is in SOSP 2024, DOI 10.1145/3694715.3695952 (Lattuada et al.). | Crossref | [doi](https://doi.org/10.1145/3694715.3695952) | A (metadata only) |
| Q9-16 | FerroLens (arXiv:2612.15912, 2026-12-09) is a **preprint, not peer-reviewed**. It claims "391 flawed comments" in Rust-for-Linux safety comments and "26 soundness bugs in the kernel". | arXiv API | [arXiv](https://arxiv.org/abs/2612.15912) | B (preprint) |
| Q9-17 | "Agentic Discovery of Soundness Bugs in Safe Rust Bindings" (arXiv:2611.31813v2, Momeu & Sen) is a **preprint**. It applied LLM agents to bindings, including the Linux kernel Rust abstractions, and reports 213 UB bugs across all crates. A per-kernel breakdown was not extracted. | arXiv API | [arXiv](https://arxiv.org/abs/2611.31813) | B (preprint); kernel-specific count E |
| Q9-18 | "Rusty Linux: Advances in Rust for Linux Kernel Development" (Panter, Eisty) is ESEM 2024 (Emerging Results track), DOI 10.1145/3674805.3690756. | Crossref; arXiv comment | [doi](https://doi.org/10.1145/3674805.3690756), [arXiv](https://arxiv.org/abs/2407.18431) | A (metadata only) |

### Q10: Rust-for-Linux

| ID | Claim | Evidence | Source | Class |
|---|---|---|---|---|
| Q10-01 | Rust core support first appears in v6.1. `rust/kernel/lib.rs` returns 404 at v6.0 and 200 at v6.1. | Tag probes | [v6.1 lib.rs](https://raw.githubusercontent.com/torvalds/linux/v6.1/rust/kernel/lib.rs) | A |
| Q10-02 | Asix AX88796B Rust PHY driver, `drivers/net/phy/ax88796b_rust.rs`: first in v6.8. First commit `cbe0e4150896` "net: phy: add Rust Asix PHY driver" (2023-12-13). Kconfig `AX88796B_RUST_PHY`: "Rust reference driver for Asix PHYs… The features are equivalent". It `depends on RUST_PHYLIB_ABSTRACTIONS && AX88796B_PHY`, and the C driver remains. | Probes, commit, Kconfig | [Kconfig](https://raw.githubusercontent.com/torvalds/linux/master/drivers/net/phy/Kconfig) | A |
| Q10-03 | QT2025 PHY, `drivers/net/phy/qt2025.rs`: first in v6.12. Commit `fd3eaad826da` (2024-08-28). | Probes, commit | [file](https://raw.githubusercontent.com/torvalds/linux/master/drivers/net/phy/qt2025.rs) | A |
| Q10-04 | DRM panic QR code: `drivers/gpu/drm/drm_panic_qr.rs` exists from v6.12 through v7.3. In master (7.4-rc7) the file is `drivers/gpu/drm/drm_panic_helper_qr.rs`, and the old name returns 404. First commit `cb5164ac43d0` "drm/panic: Add a QR code panic screen" (2024-08-22). Kconfig `DRM_PANIC_SCREEN_QR_CODE` "depends on DRM_PANIC && RUST". | Probes, Kconfig | [drm Kconfig](https://raw.githubusercontent.com/torvalds/linux/master/drivers/gpu/drm/Kconfig) | A |
| Q10-05 | rnull: `drivers/block/rnull.rs` exists from v6.11 through v6.17 (first commit `bc5b533b91ef` 2024-06-11). It was moved to `drivers/block/rnull/` (commit `edd8650691c3`, 2025-09-02) and appears in v6.18. The Kconfig title still says "(Experimental)". | Probes, commits, Kconfig | [rnull Kconfig](https://raw.githubusercontent.com/torvalds/linux/master/drivers/block/rnull/Kconfig) | A |
| Q10-06 | Tyr, `drivers/gpu/drm/tyr/`: first in v6.18 (absent in v6.17). Intro commit `cf4fd52e3236` (Daniel Almeida, 2025-09-10) "is a port of Panthor and therefore exposes Panthor's uAPI". The initial version "cannot boot the MCU and thus, cannot do much for the moment". Later commits `f2dc32d5a133` (VM support) and `44e7e7f7cffb` "add Microcontroller Unit (MCU) booting" are dated 2026-07-28. The Kconfig in master says it "may not be functional" and: "Note that the Mali-G68 and Mali-G78, while Valhall architecture, will be supported with the panfrost driver as they are not CSF GPUs." | Commits, Kconfig | [Tyr Kconfig](https://raw.githubusercontent.com/torvalds/linux/master/drivers/gpu/drm/tyr/Kconfig) | A |
| Q10-07 | Rust Binder, `drivers/android/binder/` (20 .rs files): first in v6.18. Commit `eafedbc7c050` (Alice Ryhl, 2025-09-19). The **C binder was removed** in the 7.4 cycle by commit `fd2bc059ed46` "binder: rm -f binder.c" (Carlos Llamas, 2026-09-12): binder.c returns 200 at v7.3 and 404 at master. | Probes, commits | [commit fd2bc059](https://github.com/torvalds/linux/commit/fd2bc059ed466bdd95347a4f7891d150d94e7de2) (mirror) | A |
| Q10-08 | The "experimental" status was formally ended. Commit `9fa7153c31a3` "rust: conclude the Rust experiment" (Miguel Ojeda, authored 2025-12-13) removed "The Rust experiment" section from Documentation/rust/index.rst and edited Documentation/process/programming-language.rst. The section is present at v6.19 and absent at v7.0 (it landed through merge `a9aabb3b839a` "rust-6.20-7.0"). The commit text also says: "certain combinations (such as the mixed GCC+LLVM builds and the upcoming GCC support) are still quite experimental". | Commit, probes | [patch msgid](https://patch.msgid.link/20251213000042.23072-1-ojeda@kernel.org); [LWN 1050174](https://lwn.net/Articles/1050174/) | A |
| Q10-09 | nova-core, `drivers/gpu/nova-core/`: first in v6.15 (stub commit `54e6baf123fd` 2025-03-06). nova-drm, `drivers/gpu/drm/nova/`: first in v6.16. Both Kconfigs say "work in progress and may not be functional". Both depend on 64BIT, PCI and !CPU_BIG_ENDIAN. | Probes, Kconfig | [nova-core Kconfig](https://raw.githubusercontent.com/torvalds/linux/master/drivers/gpu/nova-core/Kconfig) | A |
| Q10-10 | `drivers/cpufreq/rcpufreq_dt.rs` is first in v6.16 (commit `06149d8f2216`, author date 2024-02-01). `drivers/pwm/pwm_th1520.rs` is first in v6.19 (commit `e03724aac758`, 2025-10-16). | Probes | — | A |
| Q10-11 | Documentation/rust/arch-support.rst at 7.4-rc7 lists arm (ARMv7 LE only), arm64 ("Maintained", "Little Endian only"), loongarch, riscv (riscv64 and LLVM/Clang only), s390 (CONFIG_EXPOLINE must be disabled), um and x86 (x86_64 only). | Doc file | [arch-support.rst](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Documentation/rust/arch-support.rst) | A |
| Q10-12 | arch/powerpc/Kconfig in master has `select HAVE_RUST if PPC32` and `select HAVE_RUST if PPC64 && CPU_LITTLE_ENDIAN`, but arch-support.rst does not mention powerpc. The documentation appears to lag the code. arm: `HAVE_RUST if CPU_LITTLE_ENDIAN && CPU_32v7 && !KASAN`. loongarch: `if !KASAN`. riscv: `if RUSTC_SUPPORTS_RISCV && CC_IS_CLANG`. | arch Kconfigs vs the doc | [powerpc Kconfig](https://raw.githubusercontent.com/torvalds/linux/master/arch/powerpc/Kconfig) | D (doc vs code) |
| Q10-13 | Minimum toolchain at 7.4-rc7: rustc 1.85.0 and bindgen 0.71.1 (changes.rst; scripts/min-tool-version.sh). s390 needs rustc 1.96.0. This matches the plan reported from the 2025 Maintainers Summit to track Debian stable's rustc (1.85). | Doc and script | [changes.rst](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Documentation/process/changes.rst), [LWN](https://lwn.net/Articles/1050174/) | A |
| Q10-14 | `config RUST` cannot be combined with RANDSTRUCT or GCC_PLUGIN_RANDSTRUCT. It needs !MODVERSIONS or GENDWARFKSYMS, !DEBUG_INFO_BTF or (PAHOLE_HAS_LANG_EXCLUDE && !LTO), !CFI or HAVE_CFI_ICALL_NORMALIZE_INTEGERS_RUSTC, !KASAN or CC_IS_CLANG, and for KASAN_SW_TAGS rustc ≥ 1.96. | init/Kconfig | [init/Kconfig](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/init/Kconfig) | A |
| Q10-15 | The kernel crate still relies on unstable Rust features: `unsigned_is_multiple_of`, `generic_arg_infer`, `arbitrary_self_types`, `derive_coerce_pointee`, `used_with_arg`, and conditionally `file_with_nul`. | rust/kernel/lib.rs | [lib.rs](https://raw.githubusercontent.com/torvalds/linux/master/rust/kernel/lib.rs) | A |
| Q10-16 | Quick-start says building with GCC "is very experimental". | quick-start.rst line 345 | [quick-start.rst](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Documentation/rust/quick-start.rst) | A |
| Q10-17 | The DMA controversy. Linus Torvalds wrote on 2025-02-20 in the "Re: Rust kernel policy" thread: "The fact is, the pull request you objected to DID NOT TOUCH THE DMA LAYER AT ALL." and "if you as a maintainer feel that you control who or what can use your code, YOU ARE WRONG." In master, the MAINTAINERS entry "DMA MAPPING HELPERS" lists only M: Marek Szyprowski (R: Robin Murphy). `rust/kernel/dma.rs` is first in v6.15. | LKML archive mirror (lkml.iu.edu, **not lore**); MAINTAINERS | [lkml.iu.edu](https://lkml.iu.edu/hypermail/linux/kernel/2502.2/08504.html) | A (email text); C (the reason for the maintainer change is not established from primary sources) |
| Q10-18 | At the 2025 Maintainers Summit, as reported by LWN on 2025-12-13: Ojeda said "Android 16 systems running the 6.12 kernel are shipping with the Rust-written ashmem module". Bergmann worried that Rust "doesn't work on architectures that nobody uses". Airlie said core-kernel dependencies on Rust "shouldn't happen for another year or two". | LWN (secondary source) | [LWN 1050174](https://lwn.net/Articles/1050174/) | B. ashmem is an Android Common Kernel module, **not a mainline driver**. |
| Q10-19 | The Rust Binder commit says Rust binder "passes all tests that validate the correctness of Binder in AOSP… We have performed this both on the Cuttlefish Android emulator device, and on a Pixel 6 Pro." Size: Rust 5.5 kLOC vs C 5.8 kLOC under the stated exclusions. binderfs stays in C. | Commit message | commit `eafedbc7c050` | B (self-reported by the developers) |
| Q10-20 | In the C-binder removal commit, Rust binder is described as "achieving full feature parity but also proving that it can match and often beat the performance of the C counterpart". | Commit message | commit `fd2bc059ed46` | B (no benchmark data in the commit; the old numbers are in the RFC: lore 20231101-rust-binder-v1-0-08ba9197f637@google.com, **not opened**) |

### Q11: Memory safety (detail in §5)

| ID | Claim | Source | Class |
|---|---|---|---|
| Q11-01 | Android memory-safety vulnerabilities fell from 223 (2019) to 85 (2022) and from 76% to 35% of Android's total. | [Dec 2022 post](https://security.googleblog.com/2022/12/memory-safe-languages-in-android-13.html) | B (Google's own data) |
| Q11-02 | The same post gives a second figure, "36%", for 2022 ("despite only representing 36% of vulnerabilities"). This is an internal inconsistency (35% vs 36%). | same | D (minor) |
| Q11-03 | The share went from 76% (2019) to 24% (2024). The 2024 count was extrapolated: "represented as 36, but currently at 27 after the September security bulletin". | [Sep 2024 post](https://security.googleblog.com/2024/09/eliminating-memory-safety-vulnerabilities-Android.html) | B |
| Q11-04 | In 2025, memory-safety vulnerabilities fell "below 20% of total vulnerabilities for the first time". The data is not final ("very likely close to final"). | [Nov 2025 post](https://security.googleblog.com/2025/11/rust-in-android-move-fast-fix-things.html) | B |
| Q11-05 | Rust density "0.2 vuln per 1 million lines" is based on one near-miss (CVE-2025-48530, CrabbyAVIF, never shipped) in "roughly 5 million lines". C/C++ is described as "closer to 1,000 memory safety vulnerabilities per MLOC", which gives the claimed ">1000x reduction". | Nov 2025 | B. The method is limited (n = 1); see §5. |
| Q11-06 | Rust changes have a rollback rate "~4x lower than C++" (medium and large changes), spend "about 25% less time in code review", and need "about 20% fewer revisions". In 2024 the rollback rate was given as "less than half that of C++". | Nov 2025; Sep 2024 | B |
| Q11-07 | "To date, there have been zero memory safety vulnerabilities discovered in Android's Rust code" (Dec 2022), with about 1.5 million lines of Rust in AOSP. About 21% of new native code in Android 13 was Rust. | Dec 2022 | B |
| Q11-08 | Google writes: "Android's 6.12 Linux kernel is our first kernel with Rust support enabled and our first production Rust driver." | Nov 2025 | B (the driver is not named in the post) |
| Q11-09 | Chromium: "Around 70% of our high severity security bugs are memory unsafety problems… Half of those are use-after-free bugs. (Analysis based on 912 high or critical severity security bugs since 2015, affecting the Stable channel.)" | [chromium.org](https://www.chromium.org/Home/chromium-security/memory-safety/) | B (the page date and end of the analysis window are not given) |
| Q11-10 | MSRC "~70% of CVEs" (2019): **НЕ ПОДТВЕРЖДЕНО in this session**. Both msrc.microsoft.com/blog/2019/07/… URLs redirect (301) to the MSRC blog index. The ACSAC'24 paper cites `msrc.microsoft.com/blog/2019/07/we-need-a-safer-systems-programming-language/`, which proves only that the post was cited. | — | E |

---

## 3. Paper table (Q9)

**Peer-review status.** All entries are peer-reviewed conference or journal papers unless marked otherwise. USENIX papers have no DOI, so the stable URL is the USENIX page.

| # | Title (exact as published) | Authors | Venue / year | DOI / stable URL | Status | Content read? |
|---|---|---|---|---|---|---|
| 1 | Theseus: an Experiment in Operating System Structure and State Management | Kevin Boos, Namitha Liyanage, Ramla Ijaz, Lin Zhong | OSDI 2020 | https://www.usenix.org/conference/osdi20/presentation/boos | Peer-reviewed | Yes (partial extraction) |
| 2 | RedLeaf: Isolation and Communication in a Safe Operating System | Vikram Narayanan, Tianjiao Huang, David Detweiler, Dan Appel, Zhaofeng Li, Gerd Zellweger, Anton Burtsev | OSDI 2020 | https://www.usenix.org/conference/osdi20/presentation/narayanan-vikram | Peer-reviewed | Yes (partial) |
| 3 | Multiprogramming a 64kB Computer Safely and Efficiently (Tock) | Amit Levy, Bradford Campbell, Branden Ghena, Daniel B. Giffin, Pat Pannuto, Prabal Dutta, Philip Levis | SOSP 2017 | 10.1145/3132747.3132786 | Peer-reviewed | No (metadata) |
| 4 | The Case for Writing a Kernel in Rust | Levy, Campbell, Ghena, Pannuto, Dutta, Levis | APSys 2017 (workshop) | 10.1145/3124680.3124717 | Peer-reviewed workshop | No |
| 5 | System Programming in Rust (the brief's subtitle "Beyond Safety" is not in the Crossref title) | Abhiram Balasubramanian, Marek S. Baranowski, Anton Burtsev, Aurojit Panda, Zvonimir Rakamarić, Leonid Ryzhyk | HotOS 2017 (workshop) | 10.1145/3102980.3103006 | Peer-reviewed workshop | No |
| 6 | How do programmers use unsafe Rust? | Vytautas Astrauskas, Christoph Matheja, Federico Poli, Peter Müller, Alexander J. Summers | PACMPL (OOPSLA) 2020 | 10.1145/3428204 | Peer-reviewed | No |
| 7 | Is Rust used safely by software developers? | Ana Nora Evans, Bradford Campbell, Mary Lou Soffa | ICSE 2020 | 10.1145/3377811.3380413 | Peer-reviewed | No |
| 8 | Understanding memory and thread safety practices and issues in real-world Rust programs | Boqin Qin, Yilun Chen, Zeming Yu, Linhai Song, Yiying Zhang | PLDI 2020 | 10.1145/3385412.3386036 | Peer-reviewed | No |
| 9 | Memory-Safety Challenge Considered Solved? An In-Depth Study with All Rust CVEs | Hui Xu, Zhuangbin Chen, Mingshen Sun, Yangfan Zhou, Michael Lyu | arXiv:2003.03296. TOSEM per DOI 10.1145/3466642 (resolves, metadata not confirmed). | https://arxiv.org/abs/2003.03296 | Preprint confirmed; journal version C | Abstract via search snippet only: "186 real-world bug reports… all existing Rust CVEs of memory-safety issues by 2020-12-31" (search snippet, not verified in the PDF) |
| 10 | RustBelt: securing the foundations of the Rust programming language | Ralf Jung, Jacques-Henri Jourdan, Robbert Krebbers, Derek Dreyer | PACMPL (POPL 2018) | 10.1145/3158154 | Peer-reviewed | No |
| 11 | An Empirical Study of Rust-for-Linux: The Success, Dissatisfaction, and Compromise | Hongyu Li, Liwei Guo, Yexuan Yang, Shangguang Wang, Mengwei Xu | USENIX ATC 2024 | https://www.usenix.org/conference/atc24/presentation/li-hongyu | Peer-reviewed | Yes |
| 12 | Rust for Linux: Understanding the Security Impact of Rust in the Linux Kernel | Zhaofeng Li, Vikram Narayanan, Xiangdong Chen, Jerry Zhang, Anton Burtsev | ACSAC 2024 (venue from the author site) | https://mars-research.github.io/doc/2024-acsac-rfl.pdf | Peer-reviewed (venue C) | Abstract |
| 13 | ASTERINAS: A Linux ABI-Compatible, Rust-Based Framekernel OS with a Small and Sound TCB | Yuke Peng, Hongliang Tian, Junyang Zhang, Ruihan Li, Chengjun Chen, Jianfeng Jiang, Jinyi Xian, Xiaolin Wang, Chenren Xu, Diyu Zhou, Yingwei Luo, Shoumeng Yan, Yinqian Zhang | USENIX ATC 2025 (also arXiv:2506.03876) | https://www.usenix.org/conference/atc25/presentation/peng-yuke | Peer-reviewed | Yes |
| 14 | Atmosphere: Practical Verified Kernels with Rust and Verus | Xiangdong Chen, Zhaofeng Li, Jerry Zhang, Vikram Narayanan, Anton Burtsev | SOSP 2025 | 10.1145/3731569.3764821 | Peer-reviewed | Yes (partial) |
| 15 | Verus: A Practical Foundation for Systems Verification | Andrea Lattuada, Travis Hance, Jay Bosamiya, … Bryan Parno (14 authors) | SOSP 2024 | 10.1145/3694715.3695952 | Peer-reviewed | No |
| 16 | Rusty Linux: Advances in Rust for Linux Kernel Development | Shane Panter, Nasir Eisty | ESEM 2024 (Emerging Results) | 10.1145/3674805.3690756 | Peer-reviewed (short/ER track) | No |
| 17 | FerroLens: Detecting Flawed Safety Comments and Resulting Soundness Bugs in Rust-for-Linux | Priya Govindasamy, Dylan Zueck, Yuan Tan, Joseph Bursey, Brian Kyle Le, Ardalan Amiri Sani, Chengyu Song, Zhiyun Qian | arXiv:2612.15912 (2026-12-09) | https://arxiv.org/abs/2612.15912 | **Preprint** | Abstract |
| 18 | Agentic Discovery of Soundness Bugs in Safe Rust Bindings | Marius Momeu, Koushik Sen | arXiv:2611.31813v2 (2026-11) | https://arxiv.org/abs/2611.31813 | **Preprint** | Abstract |

**Not found / not verified.** No separate Rust-for-Linux "driver safety" study was located beyond #11, #12, #17 and #18. A search-engine summary mentioned "an audit of Rust abstractions of the Linux kernel found 11 instances of undefined behavior… 8 ending in a KASAN report". **I could not trace this to a source (E).**

### Paper details: measured results kept separate from interpretation

**#1 Theseus (OSDI'20)**
- Research question: can OS modularity be redesigned to minimize "state spill" between components, while using Rust to move OS responsibilities to the compiler (the "intralingual" design)?
- Environment: "Intel NUC 6i7KYK with 4 (8 SMT) 2.6 GHz cores and 32 GB memory". Compared against Linux using LMBench microbenchmarks ported to Rust.
- Measured or self-reported: about 38,000 lines of from-scratch Rust, 900 lines of bootstrap assembly, 246 crates (176 first-party), "72 unsafe code blocks or statements across 21 crates, most of which are for port I/O or special register access". The individual LMBench numbers were **not extracted**.
- Authors' interpretation: many spill-free designs incur "mild overhead", while some perform better (for example MappedPages).
- Limitations stated by the authors: "Theseus is far less complete than commercial systems… currently lacks PO…" (the extracted text was cut off here, so the rest of the sentence was not read). Benefits require applications written in a safe language.

**#2 RedLeaf (OSDI'20)**
- Research question: can isolation rely on Rust type and memory safety instead of hardware address spaces?
- Environment: CloudLab c220g2 nodes (2× Intel E5-2660 v3, 10Gb X520 NIC) for networking, and a d430 node (2× E5-2630, 400GB Intel PCIe NVMe) for storage.
- Measured: the NVMe driver at batch size 32 reached 453K IOPS vs SPDK's 454K ("less than 1% slower"). Sequential write reached 255K IOPS against a device maximum of about 256K. For one comparison the authors note that C "benefits from a much lighter unsafe invocation of memcpy()". An experimental unsafe-Rust typecast reached "85-94% of the C's performance", but unsafe Rust is not allowed inside RedLeaf domains.
- Interpretation: Rust and fine-grained isolation are "practical". The ixgbe and NVMe drivers "match the performance of the fastest DPDK and SPDK equivalents".
- Limitations: research OS (Rv6 is a POSIX subset); x86 server hardware only.

**#11 ATC'24 empirical study of RfL**
- Research questions: what is the status of RfL, does it deliver safety without overhead, and how does it affect development?
- Method: 6 drivers (NVMe, null block, e1000, binder, gpio_pl061, semaphore). Several of these came from the RfL `rust` branch or out-of-tree code, **not mainline**, at the time of the study. The data covers hundreds of issues and PRs, thousands of commits and mails, and more than 12K Zulip discussions.
- Environment: "Intel i5-4590 with 4 cores… 32 GB DDR3, Samsung SSD 850 Evo, WD SN770, intel 82545 NIC". Binder was run on a Raspberry Pi 4B. Benchmarks: fio for NVMe and null block, ping latency for e1000 and binder.
- Measured:
  - Merged RfL code was 7.1% of RfL LoC, which is 0.125% of kernel code.
  - Average PR review time in Jan–Jul 2023 was 280 hours, "200× as long as 3 years ago".
  - Rust wrappers expand binary size by 33%.
  - The Rust e1000 driver is "significantly slower because it lacks advanced features such as prefetch".
  - Table 4 lists the bugs found in RfL, including soundness bugs. The authors found none from Syzbot or KernelCI.
- Interpretation: "Insight 7: with RFL, Linux becomes more 'securable' but still cannot be fully secure". "Insight 8: There is no free lunch for performance – it is the programmer that counts!". RfL is "bottlenecked by code review".
- Limitations: snapshot taken in 2023–24; most of the drivers studied were not upstream; x86 PC plus Raspberry Pi.

**#12 ACSAC'24 security impact of RfL**
- Research question: what fraction of the vulnerability classes typical of drivers would a Rust rewrite eliminate?
- Method: classification of 240 driver vulnerabilities from the last 4 years.
- Result: 82 eliminated automatically, 113 need specific idioms (integer-overflow checks, Drop, refcounting), 45 are unaffected (protocol and semantic errors).
- Limitation: an analytical classification, not a measurement on rewritten drivers.

**#13 Asterinas (ATC'25)**
- Research question: can a Linux-ABI-compatible general-purpose kernel be built almost entirely in safe Rust with a small, sound TCB? The proposed design is a "framekernel": an OSTD framework plus services written in safe Rust.
- Environment: Intel i7-10700, 32GB, Intel SSDPEKNW512GB. The host ran Ubuntu 22.04 (Linux 6.8.0) with QEMU 9.1.0. The baseline was Linux 5.15. Both kernels ran in QEMU/KVM VMs with SMP=1, q35, Icelake-Server CPU, and virtio-blk. Linux was run with mitigations=off and hugepages=0.
- Measured:
  - LMbench mean normalized score 1.08.
  - Nginx 1.17, Redis 1.31, SQLite 0.85 (relative to Linux; higher is better).
  - TCB is 14.0% of the codebase. The paper compares this with 43.8% for Tock, 62.4% for Theseus and 66.1% for RedLeaf, as measured by the authors.
  - Over 210 Linux syscalls supported.
  - Architectures: x86-64 (tier-1) and RISC-V (tier-2). **No ARM.**
- Interpretation: performance "on par with Linux".
- Limitations: single-vCPU VMs; Linux 5.15 with mitigations disabled as the baseline; no real-hardware drivers beyond virtio and USB HID; no ARM or mobile hardware.

**#14 Atmosphere (SOSP'25)**
- Research question: is full functional-correctness verification of a microkernel in Rust with Verus practical?
- Measured: 6K lines of executable code; less than 2.5 person-years of effort (1.5 years on verification); proof-to-code ratio 3.32:1; verification in under 20 s "on a modern laptop". The paper contrasts this with seL4, which needed 11 person-years.
- Environment: CloudLab c220g5 (2× Xeon Silver 4114), c220g2 nodes with X520 10Gb NICs, d430 with P3700 NVMe, and Ubuntu 20.04 with kernel 5.4.0 as the baseline.
- Limitations: microkernel for mixed-criticality systems; x86 servers.

**#3–#10 and #15–#16:** only the metadata was verified in this session. Their methods and results are **НЕ ИЗВЛЕЧЕНО**, and the report should not summarize their findings from memory.

---

## 4. Rust-for-Linux mainline drivers (Q10), verified at v7.4-rc7 (commit 21eda3ea57c5)

| Component | Path in master | First tagged release containing it | Earliest commit on path (author date) | Status text in Kconfig / notes | C dependencies (from Kconfig) |
|---|---|---|---|---|---|
| Rust core | rust/kernel/ (169 .rs files) | v6.1 | — | `config RUST` | LLVM/libclang (bindgen) |
| Asix AX88796B PHY | drivers/net/phy/ax88796b_rust.rs | v6.8 | cbe0e4150896 (2023-12-13) | "Rust reference driver… The features are equivalent". The C driver remains. | RUST_PHYLIB_ABSTRACTIONS && AX88796B_PHY |
| AMCC QT2025 PHY | drivers/net/phy/qt2025.rs | v6.12 | fd3eaad826da (2024-08-28) | — | phylib |
| DRM panic QR | drivers/gpu/drm/drm_panic_qr.rs (v6.12–v7.3), now drivers/gpu/drm/drm_panic_helper_qr.rs | v6.12 | cb5164ac43d0 (2024-08-22) | Optional panic screen | DRM_PANIC && RUST |
| KASAN Rust test | mm/kasan/kasan_test_rust.rs | v6.12 | — | Test code | — |
| rnull | drivers/block/rnull.rs (v6.11–v6.17), now drivers/block/rnull/ | v6.11 | bc5b533b91ef (2024-06-11) | "Rust null block driver (Experimental)" | RUST && CONFIGFS_FS |
| nova-core (NVIDIA GSP, Turing+) | drivers/gpu/nova-core/ | v6.15 | 54e6baf123fd (2025-03-06) | "work in progress and may not be functional" | 64BIT, PCI, !CPU_BIG_ENDIAN, AUXILIARY_BUS, GPU_BUDDY, RUST_FW_LOADER_ABSTRACTIONS |
| nova-drm | drivers/gpu/drm/nova/ | v6.16 | cdeaeb9dd762 (2025-04-24) | "work in progress and may not be functional" | DRM=y, NOVA_CORE |
| Rust cpufreq-dt | drivers/cpufreq/rcpufreq_dt.rs | v6.16 | 06149d8f2216 (2024-02-01) | — | HAVE_CLK && OF, PM_OPP |
| Tyr (Arm Mali CSF) | drivers/gpu/drm/tyr/ (12 .rs files) | v6.18 | cf4fd52e3236 (2025-09-10) | "work in progress and may not be functional". MCU boot commit dated 2026-07-28. | DRM=y, ARM/ARM64, MMU, COMMON_CLK, IOMMU_SUPPORT, IOMMU_IO_PGTABLE_LPAE, RUST_DRM_GEM_SHMEM_HELPER, RUST_DRM_GPUVM |
| Android Binder (Rust) | drivers/android/binder/ (20 .rs files) | v6.18 | eafedbc7c050 (2025-09-19) | **Only binder implementation since 7.4-rc** (C binder.c removed by fd2bc059ed46). binderfs is still C. | MMU, NET |
| find_bit Rust benchmark | lib/find_bit_benchmark_rust.rs | v6.18 | — | Benchmark | — |
| T-HEAD TH1520 PWM | drivers/pwm/pwm_th1520.rs | v6.19 | e03724aac758 (2025-10-16) | — | ARCH_THEAD, COMMON_CLK, RUST_PWM_ABSTRACTIONS |

**Not in mainline at 7.4-rc7:** there are no `.rs` files for Apple AGX/Asahi GPU, rnvme (Rust NVMe), the Rust e1000, Rust ext2 or puzzlefs. The complete list of `.rs` files under drivers/, fs/, kernel/ and net/ at master is exactly the set above. lib/ and mm/ each contain one test or benchmark file. The ACSAC'24 paper cites the rnvme branch as `github.com/metaspace/linux/tree/rnvme-v6.9-rc3`, which is out of tree. The ashmem Rust module that ships in Android 16 / 6.12 (LWN) is in the Android Common Kernel, **not mainline**.

**Tyr and GS101.** The Tyr Kconfig states that Mali-G68 and Mali-G78 "will be supported with the panfrost driver as they are not CSF GPUs".
- If GS101's GPU is a Mali-G78 (to be confirmed by the Q3 researcher; it was not sourced here), then Tyr is **not** the relevant driver for GS101 (class F, conditional).
- The Google Nov 2025 post mentions "our ongoing collaboration with Arm and Collabora on a Rust-based kernel-mode GPU driver". This matches the Tyr commit's statement that it is "a joint effort between Collabora, Arm and Google engineers" (F; the correspondence is inferred).

**Maintainership and policy.**
- Torvalds' email of 2025-02-20 (quoted in Q10-17) states the policy: C maintainers are not forced to take Rust code, but they cannot block Rust users of their interfaces.
- MAINTAINERS now lists only Marek Szyprowski for DMA MAPPING HELPERS. I did not find a primary source for why Christoph Hellwig left, so that is C.
- `rust/kernel/dma.rs` is first in v6.15.
- 2025 Maintainers Summit (LWN, secondary): the experiment was declared over; core-kernel dependencies on Rust were not expected "for another year or two" (Airlie). The minimum rustc version is to track Debian stable.

**Current vs historical limitations.**
- Historical, now changed:
  - The "experimental" label in Documentation/rust/index.rst. It was present through v6.19 and removed in v7.0.
  - The minimum rustc was 1.78 per LWN in Dec 2025. It is now 1.85.0.
  - Before 7.4, both C and Rust binder existed. Now only the Rust binder exists.
- Current:
  - Architecture and endianness restrictions (Q10-11, Q10-12).
  - Kconfig incompatibilities (Q10-14).
  - Unstable compiler features (Q10-15).
  - Building with GCC is very experimental (Q10-16).
  - Many drivers are WIP (nova, tyr).
  - Rust binder lacks module support at upstreaming time: "I also did not include the support for building Rust Binder as a module since that requires exporting a bunch of additional symbols on the C side". This was in the eafedbc7c050 message. Whether it still holds at 7.4 was not checked.

---

## 5. Memory-safety metrics (Q11)

| Metric | Value | Period | Dataset / definition | Numerator / denominator | Source |
|---|---|---|---|---|---|
| Count of Android memory-safety vulnerabilities | 223 → 85 | 2019 → 2022 | "vulnerabilities reported in the Android security bulletin, which includes critical/high severity vulnerabilities reported through our vulnerability rewards program (VRP) and vulnerabilities reported internally" | Counts given; total not given | Dec 2022 |
| Memory safety as % of Android vulnerabilities | 76% → 35% (also "36%" elsewhere in the same post) | 2019 → 2022 | Same | Percent only | Dec 2022 |
| Memory safety among critical vulnerabilities | 86%; 89% of remotely exploitable | 2022 | Bulletin | — | Dec 2022 |
| Memory safety among in-the-wild exploited | 78% | "Over the past few years" (not defined) | "confirmed exploited 'in-the-wild' vulnerabilities on Android devices" | — | Dec 2022 |
| Total bulletin vulnerabilities | "around 20 per month", steady | 4 years to 2022 | Bulletin | — | Dec 2022 |
| Rust share of new native code | ~21% | Android 13 | "new native code (C/C++/Rust)" | — | Dec 2022 |
| Rust LOC in AOSP | ~1.5M (2022); ~5M (2025) | — | Includes dependencies (2022) | — | Dec 2022; Nov 2025 |
| Memory-safety vulnerabilities in Android Rust | 0 (2022); 1 near-miss, CVE-2025-48530, never shipped (2025) | — | — | 1 / ~5 MLOC → "0.2 vuln per 1 million lines" | Nov 2025 |
| Historical C/C++ density | ">1/kLOC… in many of Android's C/C++ components (e.g. media, Bluetooth, NFC)" (2022); "closer to 1,000 memory safety vulnerabilities per MLOC" (2025) | Not specified | Not specified | Not given | Dec 2022; Nov 2025 |
| Claimed density reduction | "more than 1000x" | — | Ratio of the two rows above | — | Nov 2025 |
| Memory safety % | 24% | 2024 | Bulletin; 2024 extrapolated (36 projected, 27 actual as of the Sept bulletin) | 27 actual by Sept 2024 | Sep 2024 |
| Memory safety % | "below 20%" | 2025 (not final) | "first-party and third-party (open source) code changes to the Android platform across C, C++, Java, Kotlin, and Rust" | — | Nov 2025 |
| Code-age effect | 5-year-old code has 3.4x to 7.4x lower vulnerability density than new code | Model | Exponential lifetime model. 3.4x uses lifetimes from Alexopoulos et al. (USENIX Security '22); 7.4x uses lifetimes observed in Android and Chromium. | — | Sep 2024 |
| Rollback rate, Rust vs C++ | "less than half" (2024); "~4x lower" for medium and large changes (2025) | — | First-party Android platform changes; DORA rollback rate; Gerrit change sizes | Not given | Sep 2024; Nov 2025 |
| Code review time | ~25% less for Rust | 2025 | Same | — | Nov 2025 |
| Revisions per change | ~20% fewer for Rust | "consistent since 2023" | Same | — | Nov 2025 |
| Share of Rust code in `unsafe{}` | "approximately 4%" | 2025 | Android platform Rust | — | Nov 2025 |
| Chromium | ~70% of high-severity security bugs are memory unsafety; half of those are UAF | 912 high/critical bugs "since 2015", Stable channel | — | 912 is the denominator | chromium.org |
| Microsoft MSRC 70% | **НЕ ПОДТВЕРЖДЕНО** | — | — | — | URL redirects |

**Caveats stated by Google itself (verbatim):**
- "While correlation doesn't necessarily mean causation… Of course there may be other contributing factors or alternative explanations." (2022)
- The 2022 post also credits Scudo, HWASAN, GWP-ASan, KFENCE and fuzzing, saying these "alone do not account for the large shift".
- On non-memory-safety vulnerability counts: "Perhaps the total number of vulnerabilities found is primarily constrained by the total researcher time devoted to finding them." (2022)
- 2023 shows a rise in absolute count: "Vulnerability reports were unusually high that year". (2024, note 3)
- The 2024 simulation is a model, not data: "code base doubles every 6 years… average lifetime for vulnerabilities is 2.5 years… 10 years to transition".
- For unsafe Rust: "We don't know for sure why this is the case". (2025)

**Confounders and limitations (class F: my analysis of the cited facts, not established by the sources).**
1. **Counts, not rates.** The headline shares (76% → 24% → <20%) are the composition of bulletin vulnerabilities across all languages. They are not per-LOC rates by language. Java and Kotlin are included, so a falling share can also reflect growth in non-memory-safety reports.
2. **Selection and reporting.** The bulletin covers critical and high severity, VRP reports and internal findings. Changes in VRP payouts or researcher focus change what gets reported, and Google itself raises researcher-time effects.
3. **Code age.** Google's own model says vulnerability density falls with code age. Rust code is by definition newer, but new code should be *more* vulnerable under that model, which cuts in Rust's favour. The share trend is still confounded by C/C++ code aging and by the parallel hardening (Scudo, MTE-era tooling, fuzzing).
4. **The "1000x" compares unlike quantities.** The Rust figure is n = 1 near-miss (caught pre-release) over about 5 MLOC, which gives very wide statistical uncertainty. The C/C++ figure ("closer to 1,000 per MLOC") comes with no stated time window, component set or LOC base. No confidence interval is given. Discovery effort per LOC may differ between languages.
5. **Rollback and review metrics** come from internal Google data with no published numerators or denominators. The two rollback figures differ in definition: "less than half" overall in 2024 vs "~4x lower for medium and large changes" in 2025.
6. **None of these data are kernel-specific.** Google states the 6.12 kernel is its first with Rust enabled. Android memory-safety data cannot be transferred to Rust-for-Linux kernel drivers without separate evidence (Q9-12 and Q9-16 show that soundness bugs in RfL `unsafe` exist).

---

## 6. Unknowns / gaps

- **Exact merge commits.** I recorded the earliest path commits (author dates) and the tag bracket. The merge commits into torvalds/master were not extracted (for example, the merge that brought `fd2bc059ed46` into the 7.4 merge window).
- **lore.kernel.org.** Not accessed directly. Torvalds' email was read from the lkml.iu.edu mirror. The Rust binder RFC benchmark numbers (lore msgid 20231101-rust-binder-v1-0-08ba9197f637@google.com) were **not opened**.
- **Papers #3–#10 and #15–#16:** methods and results were not read. The TOSEM venue for #9 is unconfirmed.
- **MSRC 70%:** not verified, because the URL redirects. A Wayback Machine copy or the BlueHat IL 2019 slides would be needed.
- **Chromium page:** no date or analysis end date is given.
- **Whether Rust binder can be built as a module at 7.4:** not checked. `ANDROID_BINDER_IPC_RUST` is a `bool` in master, which suggests no module build (F).
- **Whether arm64 Rust works with KASAN_HW_TAGS / MTE configurations relevant to GS101:** not checked. Needs a Kconfig and device test (G).
- **GS101 GPU identity (needed for the Tyr vs Panfrost conclusion):** outside my scope; to be supplied by the Q3 researcher.
- **The "11 instances of UB in an audit of kernel Rust abstractions" claim:** seen only in a search summary; no source found (E).
- **docs.kernel.org rendering:** the coordinator noted it builds from 7.4.0-rc7. I verified the same content from the source file at commit 21eda3ea57c5, not from the rendered docs page.

---

## 7. Sources actually opened in this session

**Kernel (commit 21eda3ea57c5 / v7.4-rc7 unless a tag is given):**
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Makefile
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Documentation/rust/arch-support.rst
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Documentation/process/changes.rst
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/scripts/min-tool-version.sh
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Documentation/rust/index.rst
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Documentation/rust/quick-start.rst
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/init/Kconfig
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/MAINTAINERS
- https://raw.githubusercontent.com/torvalds/linux/{v6.0…v7.3,master}/… — tag probes for each path in §4; Kconfig files for drivers/android, gpu/nova-core, gpu/drm/nova, gpu/drm/tyr, gpu/drm, block/rnull, net/phy, cpufreq, pwm, and arch/*/Kconfig; rust/kernel/lib.rs; Documentation/rust/index.rst at v6.18, v6.19 and v7.0
- GitHub API (mirror of torvalds/linux): git/trees/master:drivers?recursive=1; commits for paths; commits fd2bc059ed46, cf4fd52e3236, eafedbc7c050, 9fa7153c31a3, a9aabb3b839a

**Mailing lists / LWN:**
- https://lkml.iu.edu/hypermail/linux/kernel/2502.2/08504.html (Torvalds, 2025-02-20)
- https://lwn.net/Articles/1050174/ (Corbet, "The state of the kernel Rust experiment", 2025-12-13)

**Papers:**
- https://www.usenix.org/conference/osdi20/presentation/boos, plus the PDF osdi20-boos.pdf
- https://www.usenix.org/conference/osdi20/presentation/narayanan-vikram, plus the PDF
- https://www.usenix.org/conference/atc24/presentation/li-hongyu, plus the PDF
- https://www.usenix.org/conference/atc25/presentation/peng-yuke, plus the PDF
- https://mars-research.github.io/doc/2025-sosp-atmo.pdf
- https://mars-research.github.io/doc/2024-acsac-rfl.pdf
- Crossref works API for: 10.1145/3132747.3132786, 3124680.3124717, 3102980.3103006, 3428204, 3377811.3380413, 3385412.3386036, 3158154, 3694715.3695952, 3731569.3764821, 3674805.3690756
- doi.org/10.1145/3466642 (redirect only)
- arXiv: abs/2003.03296 metadata; API for 2612.15912 and 2611.31813; arXiv search for "Rust for Linux"

**Memory-safety data:**
- https://security.googleblog.com/2022/12/memory-safe-languages-in-android-13.html (Jeff Vander Stoep)
- https://security.googleblog.com/2024/09/eliminating-memory-safety-vulnerabilities-Android.html (Jeff Vander Stoep, Alex Rebert; 2024-09-25)
- https://security.googleblog.com/2025/11/rust-in-android-move-fast-fix-things.html (Jeff Vander Stoep; dated Nov 13, 2025, rendered on blog.google)
- https://www.chromium.org/Home/chromium-security/memory-safety/
- msrc.microsoft.com/blog/2019/07/a-proactive-approach-to-more-secure-code/ and …/we-need-a-safer-systems-programming-language/: both redirect to the MSRC blog index, so no content was obtained
