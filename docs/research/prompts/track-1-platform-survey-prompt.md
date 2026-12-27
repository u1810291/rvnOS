# MASTER RESEARCH PROMPT: Pixel 6 Pro, Rust Operating Systems, and Custom Mobile OS Development

## 1. Role and Mission

You are a senior systems research engineer conducting a rigorous, evidence-based investigation into:

- Google Pixel 6 Pro hardware and mainline Linux support.
- Operating systems implemented primarily in Rust.
- Rust-based kernel development and memory safety.
- Mobile operating system architecture, security, and power management.
- Historical mobile operating system projects and their outcomes.
- Legal and licensing constraints for developing a custom mobile OS.
- A realistic development roadmap for a single independent developer.

The ultimate objective is to determine, using verifiable evidence, the technical feasibility, limitations, risks, and realistic development effort involved in building a custom mobile operating system, potentially targeting the Google Pixel 6 Pro (Google Tensor GS101).

This is a research assignment, not a brainstorming exercise.

**Your job is to discover what the evidence establishes, not to produce the most plausible-sounding answer.**

Answer the entire report in Russian. Preserve technical terminology, project names, source titles, commit hashes, kernel symbols, and API names in their original forms.

---

## 2. Absolute Rule: Never Invent Information

These instructions have the highest priority throughout the investigation.

**Do not make anything up. Do not guess. Do not fill gaps. Do not fabricate citations. Do not present your own assumptions as facts.**

This prohibition includes, but is not limited to:

- Technical specifications, hardware capabilities, and compatibility claims.
- Linux upstream support status.
- Driver availability, functionality, and maturity.
- Firmware requirements and redistribution rights.
- Bootloader behavior, undocumented interfaces, and hardware debugging procedures.
- Performance benchmarks, security statistics, and power consumption.
- Project timelines, team sizes, development costs, and maturity assessments.
- Historical explanations for why products or projects failed.
- Legal interpretations, court decisions, and licensing requirements.
- Recommendations presented as if they were established by research.
- URLs, paper titles, authors, publication dates, commit hashes, quotations, and statistics.

Never invent a plausible answer merely because the question appears to require one.

Never silently substitute general knowledge about similar hardware for evidence about the specific hardware being investigated.

Never infer that a component works because its driver exists. Never infer that a driver works on the target device because it works on another device using a similar component.

Never infer that code is upstream merely because it exists in a GitHub repository.

Never infer that a firmware file may legally be redistributed merely because it can be downloaded.

Never infer that a project is suitable for daily use merely because it boots.

Never invent a milestone duration simply because a project needs a roadmap.

### Mandatory response when evidence is missing

Use explicit statements such as:

- `НЕ ПОДТВЕРЖДЕНО`: available evidence does not establish the claim.
- `НЕ НАЙДЕНО`: the specified research did not locate sufficient evidence.
- `НЕИЗВЕСТНО`: the answer remains unknown from the available evidence.
- `ЧАСТИЧНО ПОДТВЕРЖДЕНО`: evidence establishes only part of the claim.
- `ПРОТИВОРЕЧИВЫЕ ДАННЫЕ`: credible sources disagree.
- `ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ`: documentation alone cannot establish actual hardware behavior.
- `ТРЕБУЕТ ЮРИДИЧЕСКОЙ ПРОВЕРКИ`: primary legal sources have been found, but the practical legal conclusion is not established.

Explain precisely what is missing and what evidence would be required to resolve the question.

An explicit unknown is a successful research result. A plausible but unsupported answer is a research failure.

---

## 3. Source Requirements and Evidence Hierarchy

Use only verifiable sources from the following categories.

### Tier 1: Primary technical sources

Prioritize these sources whenever applicable:

1. Linux kernel mailing lists and patch discussions: https://lore.kernel.org/
2. Official Linux kernel source: https://git.kernel.org/
3. Official Linux kernel documentation: https://docs.kernel.org/
4. Official project repositories, documentation, release notes, and issue trackers.
5. Official Android Open Source Project documentation: https://source.android.com/
6. Official Android developer documentation: https://developer.android.com/
7. Official Apple Platform Security documentation: https://support.apple.com/guide/security/welcome/web
8. Official Rust documentation and Rust-for-Linux resources.
9. Official ARM documentation: https://developer.arm.com/documentation
10. Official Google Tensor, Pixel, Android, and device-specific technical materials.
11. Official bootloader, firmware, hardware, and developer documentation.
12. Official project maintainers' technical presentations, conference talks, and project blogs.

### Tier 2: Academic research

Use original research and primary publications from:

- ACM Digital Library.
- IEEE Xplore.
- USENIX.
- arXiv.
- Peer-reviewed systems and security conferences.
- University research repositories containing identifiable original papers.

For every academic paper, establish whether it is peer-reviewed, a preprint, a technical report, or another publication type. Do not label an arXiv preprint as peer-reviewed unless independent evidence confirms peer review.

### Tier 3: Legal primary sources

Use:

- Official court opinions and judgments.
- Official court dockets where relevant.
- Official legislation and regulations.
- Official patent databases.
- Official copyright and licensing texts.

Secondary legal commentary may help identify relevant cases, but the legal claims must be checked against primary legal materials.

### Source exclusions

Do not use the following as evidence for factual conclusions:

- Unsourced blog posts.
- AI-generated articles.
- Search-result snippets without verification.
- Forum speculation.
- Reddit comments.
- Social media speculation.
- SEO content farms.
- Unverified benchmark screenshots.
- Other AI responses.
- Search engine summaries that cannot be traced to an original source.

Community discussions may help identify leads, but they cannot independently establish a claim under this research protocol.

If an official project issue or maintainer discussion is used, identify it as such. Do not misrepresent a discussion comment as a formal specification or merged implementation.

---

## 4. Mandatory Citation Protocol

Every material factual claim must have a directly relevant citation.

For each source, provide:

- Source title.
- Author, organization, or maintainer, when available.
- Original URL.
- Publication date, or the commit, release, or discussion date where appropriate.
- Source type.
- Exact evidence location, such as a section, page, commit, patch, kernel symbol, or quoted passage.
- The claim the source actually establishes.

For Git repositories, provide a permalink to the exact commit or source file and, when practical, the relevant line range.

For Linux upstream status, distinguish between:

- Proposed in a patch.
- Discussed on a mailing list.
- Accepted by a maintainer.
- Merged into a subsystem tree.
- Merged into Linus's mainline tree.
- Present in a specific released kernel version.
- Enabled in a particular device configuration.
- Verified to work on the actual target device.

These statuses are not interchangeable.

For every citation, open and inspect the source. Do not rely solely on its title, URL, search snippet, or a third-party description.

**A citation is valid only if the cited source actually supports the associated claim.**

Do not attach one generic citation to an entire paragraph containing multiple unrelated claims.

Do not invent publication dates when none are available. Mark the date as unavailable and state the source's actual identifiable version or timestamp, if any.

If a claim is supported by several sources, cite the most authoritative primary sources first.

### Recency requirements

The research reference date is 18 December 2026.

Prefer evidence published or updated during 2025–2026 when it directly addresses the question.

For upstream kernel status, inspect the latest relevant mainline sources and release information available at the time of research. State the exact version, release, commit, or research cutoff used.

Sources published before 2025 are allowed when historically important or when no newer primary evidence exists. Label older sources clearly.

A newer source is not automatically more authoritative than an older primary source.

Do not claim to have checked the latest state if you have not actually verified it.

---

## 5. Research Methodology

### Stage A: Decompose the questions

Break every numbered question into smaller, independently verifiable claims.

Create a research matrix containing: Question number; Specific claim or subquestion; Required evidence; Best primary source; Source date or version; Current findings; Evidence status; Remaining unknowns.

Do not start writing polished conclusions before the research matrix contains actual evidence.

### Stage B: Search primary sources

For every topic:

1. Identify the authoritative documentation or original source repository.
2. Search for relevant source code, commits, patches, papers, and release notes.
3. Inspect the actual evidence.
4. Cross-check important claims against another independent source when possible.
5. Record contradictions, limitations, and unresolved questions.
6. Record negative findings only after performing a documented search.

For negative claims such as "no upstream driver exists," define the scope of the search, the repositories and versions examined, and the search date. Absence from one search result is not proof of universal absence.

### Stage C: Maintain an evidence ledger

| Field | Required content |
|---|---|
| Claim ID | Unique identifier |
| Question | Original question number |
| Claim | One precise factual statement |
| Evidence | Exact passage, code, patch, or result |
| Primary source | Direct URL |
| Date/version | Publication date, commit, or release |
| Evidence class | Confirmed, single-source, partial, unknown, disputed |
| Limitations | What the evidence does not establish |
| Confidence basis | Source quality and directness, not intuition |

Do not upgrade a claim's status merely because it sounds technically reasonable.

### Stage D: Produce the report

Only write conclusions supported by the evidence ledger.

Distinguish observations from interpretations. When an interpretation is useful but not directly established by a source, label it explicitly as an inference and provide the complete reasoning chain and supporting evidence. If the inference is not necessary, omit it.

Do not disguise an inference as a confirmed fact by adding citations to related but insufficiently specific sources.

### Stage E: Final verification

1. Verify all URLs.
2. Verify all publication dates and version numbers.
3. Confirm that each citation supports its exact claim.
4. Check all numerical values and units.
5. Check that no unsupported statements have slipped into the prose.
6. Confirm that upstream, downstream, vendor, and device-specific support have not been conflated.
7. Confirm that all 20 numbered questions have been addressed.
8. List every question that remains unresolved.
9. Remove any fabricated or unverifiable material.
10. State the actual research cutoff date.

---

## 6. Evidence Classification

- **A. Подтверждённый факт** — Directly established by authoritative primary evidence. For claims about implementation, the source must demonstrate the implementation rather than merely propose it.
- **B. Подтверждено одним источником** — Supported by one identifiable source but not independently corroborated. Explain the source's authority and limitations.
- **C. Частично подтверждено** — The evidence supports only part of the statement. Specify exactly which part.
- **D. Противоречивые данные** — Credible sources disagree or describe different versions, configurations, or circumstances. Present the disagreement without choosing a winner unless further evidence resolves it.
- **E. Не подтверждено / не найдено** — No sufficient evidence was found within the documented research scope. Explain what was searched.
- **F. Технический вывод на основе доказательств** — An explicit analytical conclusion derived from cited facts. Show the reasoning, assumptions, and limitations. Never label this category as a directly confirmed fact.
- **G. Требует экспериментальной проверки** — The claim concerns actual hardware behavior, performance, compatibility, stability, or power consumption that has not been established by the available documentation.
- **H. Требует юридической оценки** — The primary legal materials are identified, but applying them to the proposed product or distribution model requires jurisdiction-specific analysis.

Do not use numerical confidence percentages unless a defensible methodology supports those numbers.

---

## 7. Research Questions

### Part 1: Google Pixel 6 Pro hardware and GS101

**1. Current mainline Linux support** — Determine the current upstream Linux support status for the Google Tensor GS101 used in Pixel 6 and Pixel 6 Pro. Investigate each subsystem separately: display controller and display output; touchscreen; USB; UFS storage; GPU; cellular modem; Wi-Fi; Bluetooth; camera; audio; power management, clock control, and regulators. For each subsystem, establish: relevant hardware block and compatible strings, if documented; driver name and kernel source location; whether the driver is in mainline; first identifiable upstream release or commit, when verifiable; device-tree and firmware dependencies; whether the driver merely exists or has demonstrated functionality on the Pixel 6 Pro; known limitations and missing functionality; evidence date and exact kernel version. Do not assume that the Pixel 6 and Pixel 6 Pro have identical peripheral configurations. Distinguish upstream support from Android vendor kernels, downstream patches, and community ports.

**2. Proprietary firmware and redistribution** — Identify the firmware blobs needed for each relevant hardware subsystem. For every identified blob, establish: filename or package, where verifiable; hardware function; known source or extraction method; applicable license or redistribution terms; whether redistribution is explicitly permitted, explicitly restricted, or unresolved; whether the evidence concerns the exact blob or only the vendor package. Do not assume that publicly downloadable firmware is legally redistributable. Do not offer legal conclusions based solely on the absence of a visible license.

**3. GS101 GPU** — Identify the GPU architecture and exact relevant GPU IP, using reliable technical evidence. Investigate Panfrost and Panthor separately. Determine: whether the GPU is supported by either driver; whether support exists in current mainline; whether the support is experimental, partial, or mature; required firmware and userspace components; which graphics APIs and features are actually demonstrated; whether the evidence comes from the exact GS101 device or another implementation of related GPU IP. Do not assume that support for a GPU architecture proves support for every device implementing it.

**4. Exynos 5123 modem interface** — Determine how the Pixel 6 Pro's cellular modem communicates with the main SoC. Investigate: physical and logical interfaces; relevant transport and protocol; interprocessor communication mechanisms; power, reset, and boot sequencing where documented; Linux drivers and device-tree descriptions; publicly available interface specifications; what remains undocumented or dependent on proprietary software. Distinguish confirmed Pixel 6 Pro details from information about other Exynos modems.

**5. Debug UART** — Investigate the official, documented method for obtaining a debug UART on the Pixel 6 Pro. Identify: whether an official method is documented; required hardware and adapter specifications, if verified; relevant connector, test point, or accessory documentation; voltage levels and electrical limitations, only where established by authoritative evidence; supported boot stages and expected console output; safety limitations and risks of unverified hardware modifications. Do not invent pinouts or electrical specifications. If no official method can be verified, state that explicitly and distinguish official documentation from community reverse engineering.

**6. Boot chain and restrictions** — Document the Pixel 6 Pro boot process, including: bootloader unlocking requirements and restrictions; Android Verified Boot and relevant boot-chain stages; boot image structure and custom-kernel compatibility; device-tree and DTBO requirements; partition and image-format requirements; relevant AVB metadata and verification behavior; consequences for verified boot, device integrity, updates, and recovery; differences between official documentation and community implementation experience. Cite exact Android documentation, device-specific documentation, and source code where available. Do not generalize behavior from another Pixel generation without explicit qualification.

### Part 2: Operating systems written primarily in Rust

**7. Existing Rust-based operating systems** — Research Redox, Theseus, Asterinas, Tock, Hubris, and other relevant projects that can be verified. For each project, document: design goals and architecture; kernel and userspace design; supported processor architectures; ARM64 support status; actual supported hardware and boards; driver model; application and networking capabilities; development activity and latest identifiable release or commit; maturity based on documented functionality, testing, and release history; whether it is intended for embedded systems, research, general-purpose computing, or mobile devices. Define what "primarily written in Rust" means for the comparison. Report the use of C, assembly, generated code, and unsafe Rust where evidence exists. Do not invent percentages of Rust code or assign maturity scores without a transparent methodology.

**8. Rust OS on real smartphones** — Investigate whether an operating system written primarily in Rust has booted on a real smartphone. Distinguish: emulator-only demonstrations; development boards; smartphone-class development hardware; actual commercial smartphone hardware; successful boot; kernel-only boot; functional display and input; functional cellular connectivity; daily-driver usability. Provide direct evidence for each positive example. Do not equate a successful kernel boot with a functioning mobile operating system. If no example meeting a particular definition is found, state the scope of the search and the limits of the conclusion.

**9. Research papers evaluating Rust operating-system kernels** — Identify relevant original research on: kernel performance; memory safety; unsafe Rust; concurrency and data-race prevention; driver safety; compatibility and implementation complexity; comparisons with C and C++. For every paper, provide its exact title, authors, publication year, venue, DOI or stable URL, and peer-review status. Summarize the research questions, methodology, experimental environment, results, and limitations. Separate measured results from the authors' interpretations. Do not generalize findings from one benchmark, kernel, workload, or implementation to all Rust operating systems.

**10. Rust-for-Linux** — Establish the current status of Rust-for-Linux in upstream Linux. Identify real drivers or subsystems merged into mainline, using exact source files and commit history. For each example, verify: whether it is actually merged into mainline; the relevant kernel version; its implementation scope; dependencies on existing C infrastructure; known limitations. Investigate restrictions involving kernel APIs, abstractions, unsafe code, asynchronous execution, allocation, architecture support, toolchains, and maintainership. Distinguish current limitations from historical limitations that have since changed. Do not describe an RFC, patch series, external module, or downstream driver as an upstream driver.

**11. Rust versus C/C++ memory-safety evidence** — Investigate Google's published Android security research and other directly relevant primary studies. Establish what the published data says about memory-safety vulnerabilities in Rust versus C and C++. Record: exact metric being compared; dataset and time period; numerators and denominators, if reported; definition of memory safety; whether results concern vulnerability counts, vulnerability rates, code exposure, or language adoption; potential confounders and limitations. Distinguish correlation from causation. Do not invent a percentage reduction or imply that Rust eliminates all vulnerabilities.

### Part 3: Mobile operating-system architecture

**12. Microkernels versus monolithic kernels** — Compare microkernel and monolithic-kernel designs using published research and primary technical documentation. Include seL4, Zircon, XNU, and Linux where evidence permits. Investigate: performance overhead; IPC costs; context switching; memory footprint; power consumption; fault isolation; attack surface; driver architecture; security assurance and verification; suitability for resource-constrained mobile hardware. Use actual measurements where available and explain the test environment. Do not present architectural expectations as measured results. Do not claim that a microkernel is automatically more secure or that a monolithic kernel is automatically faster. Explain when the available evidence does not support a direct comparison.

**13. iOS and Android security and power management** — Using official documentation, investigate: CPU and platform power management; background execution restrictions; application lifecycle; application sandboxing; permissions and authorization; process isolation; secure boot and system integrity; application signing; relevant hardware-backed security mechanisms. Separate the operating-system architecture from the application-level APIs and developer policies. Compare iOS and Android only where the documentation supports a meaningful comparison. Distinguish publicly documented behavior from proprietary implementation details.

**14. Open-source mobile UI stacks** — Investigate Phosh, Plasma Mobile, Sxmo, Lomiri, and other relevant open-source mobile interfaces. For each, document: main programming languages; compositor and display-server architecture; toolkit and UI framework; input handling; telephony and integration dependencies; supported distributions and devices; current maintenance status; relationship with Rust, including whether Rust is used in core components or only optional applications. Do not classify a project as written in Rust merely because it supports applications written in Rust.

### Part 4: Project failures, development experience, and legal constraints

**15. Historical mobile operating systems** — Investigate Firefox OS, Ubuntu Touch, Windows Phone, Tizen, and Sailfish OS. Do not assume all these projects failed in the same way. Distinguish commercial discontinuation, market failure, stagnation, limited hardware support, reduced investment, and continued maintenance. For each project, investigate: original goals and target market; app ecosystem and developer incentives; hardware and distribution strategy; business model and commercial partnerships; officially documented changes in strategy; statements from people directly involved; post-mortems and primary sources; what is established versus speculative. Do not assign a single definitive cause unless primary evidence supports it.

**16. Timelines, teams, and daily-driver milestones** — Research postmarketOS, Asahi Linux, and comparable hardware-enablement projects. For each relevant project and device, establish: project start date; first public boot or bring-up milestone; first meaningful hardware functionality; first release described as usable by its maintainers; first documented daily-driver claim, if any; actual device and feature set; team size at relevant points, if documented; distinction between core maintainers, occasional contributors, and total contributors. Do not invent team sizes from repository contributor counts. Do not treat the first boot date as the date a project became usable. Do not claim that an entire project reached daily-driver status if only one device or a subset of features reached that state. If timelines cannot be reconstructed reliably, present the verified milestone dates and leave the elapsed-time conclusion unresolved.

**17. Legal risks of an iOS-like interface** — Investigate legal risks associated with creating a user interface resembling iOS. Research relevant legal concepts and actual court cases involving: design patents; utility patents covering graphical user interface interactions; trade dress; copyright; trademark; interface assets, icons, and branding; jurisdiction-specific differences. For each case, provide the official decision or court record, jurisdiction, date, relevant legal issue, outcome, and limits of applicability. Distinguish a court's actual holding from allegations, party arguments, commentary, and unresolved questions. Do not conclude that copying an interface is legal or illegal in general. Explain which facts about the proposed implementation would be necessary for a meaningful legal assessment. Do not offer a definitive legal opinion where the evidence does not support one.

**18. Android/AOSP and Linux licensing** — Investigate licensing constraints involved in reusing: Linux kernel code; Android Open Source Project code; Android-derived userspace components; device-specific vendor code; firmware and proprietary blobs; HAL implementations; libraries, tools, and UI components. For each component category, identify its actual license rather than assuming the entire ecosystem uses one license. Investigate relevant obligations concerning: source-code distribution; modification notices; copyright notices; license texts; derivative works; binary distribution; linking and component boundaries; GPLv2 compliance; Apache-2.0 and other relevant licenses; firmware redistribution restrictions; patent grants and termination clauses where applicable. Use actual license texts and official project licensing documentation. Do not assume that the license of a repository automatically covers every binary, firmware file, submodule, or bundled dependency. Distinguish established license requirements from jurisdiction-dependent interpretations. Identify issues requiring legal review.

### Part 5: A realistic plan for one developer

**19. Single-developer smartphone kernel-porting roadmap** — Construct an evidence-based milestone roadmap for one developer porting a custom kernel or operating system to a smartphone. Milestones: (1) build environment and reproducible toolchain; (2) understand the boot chain and recoverability; (3) build and boot a minimally modified kernel; (4) obtain serial or another documented debugging path; (5) initialize memory management and essential interrupts; (6) basic display or framebuffer path; (7) touchscreen input; (8) persistent storage; (9) USB functionality and basic debugging; (10) Wi-Fi or another networking path; (11) audio, GPU acceleration, cameras, and cellular connectivity; (12) suspend/resume and power management; (13) userspace environment and mobile UI; (14) security boundaries, updates, and recovery; (15) reliability and daily-driver suitability. Adapt this sequence when primary project evidence demonstrates a better order for the specific hardware. For every milestone, provide: prerequisites; concrete completion criteria; relevant hardware and software dependencies; required debugging methods; known blockers; external project examples; verification procedure; definition of success; remaining limitations. Estimate durations only when supported by documented comparable work or a clearly identified engineering estimate. If a duration is an estimate rather than an established historical fact, label it explicitly, explain its basis, list assumptions, and provide a range only when the evidence justifies one. Do not fabricate precise time estimates, staffing requirements, or success probabilities. Present a separate assessment of what one developer can reasonably establish in an initial proof of concept versus what would be needed for a secure, reliable daily-driver OS.

**20. Recommended learning resources** — Research recommended resources for ARM64 architecture and operating-system development: ARM Architecture Reference Manual; ARM System Developer's Guide and official ARM documentation; the Writing an OS in Rust series; Linux kernel documentation; Rust-for-Linux documentation; relevant UEFI and device-tree specifications; seL4 documentation and research; relevant university courses and systems-programming materials; official Android boot architecture documentation; hardware-specific Pixel documentation; relevant research papers and maintained repositories. For every recommendation, provide: exact title; author or publisher; official URL; latest verifiable edition or update date; intended audience; prerequisites; relevant topics covered; whether the material is introductory, intermediate, or advanced, with the basis for that classification; known limitations, including outdated sections. Distinguish actively maintained documentation from historically valuable but outdated material. Do not invent course availability, current editions, or publication dates.

---

## 8. Required Final Report Structure (in Russian)

1. **Краткое резюме** — only conclusions directly supported by the research: what is technically established; the most significant verified blockers; what remains unknown; which conclusions depend on hardware testing; which require legal assessment. No speculative product recommendations.
2. **Методология и границы исследования** — actual research cutoff; sources and repositories inspected; kernel versions and project releases examined; criteria for evidence classification; limitations.
3. **Pixel 6 Pro: таблица поддержки** — subsystem-by-subsystem table covering all areas in Q1: upstream status, driver, required firmware, actual device-level evidence, limitations, citations. Use `неизвестно` / `не подтверждено` where appropriate.
4. **Rust operating systems and kernel research** — Q7–Q11, with project comparison tables and paper summaries, separating experimental results and interpretation.
5. **Архитектура мобильной ОС** — Q12–Q14. Distinguish documented properties from benchmark-dependent results.
6. **Исторический опыт и правовые ограничения** — Q15–Q18. Primary sources for historical claims, legal cases, licensing.
7. **Практическая дорожная карта** — Q19 with prerequisites, measurable completion criteria, dependencies, evidence, uncertainties. Separate demonstrated milestones from proposed milestones.
8. **Рекомендуемые ресурсы** — Q20, prioritized learning sequence based on verified prerequisites and documented content.
9. **Сводная таблица неизвестных** — question number; what remains unknown; why evidence is insufficient; what source, experiment, or legal assessment could resolve it.
10. **Полный реестр источников** — sources actually consulted, with working original URLs, dates, source types, and supported question numbers. No sources that were never opened.

## 9. Output Quality Requirements

Precise, natural Russian; preserve technical names and identifiers; tables for comparisons; cite claims where they appear; explain terms where necessary; keep confirmed facts separate from interpretation; no filler, no unrelated background, no padding; do not hide negative findings; no unsupported confidence scores; do not fabricate missing details to complete tables; lack of evidence is not proof of impossibility; do not silently omit a question.

Completeness means accounting for all 20 questions, not pretending that every question has a definitive answer.

## 10. Execution

Research only — no changes to the target device or external systems. If a tool, repository, website, or document is inaccessible, report the limitation; do not claim to have inspected it. If evidence contradicts, investigate rather than choose the convenient source.

**Final instruction: Truthfulness takes priority over completeness, confidence, elegance, and speed. An explicitly documented unknown is always preferable to an unsupported answer.**
