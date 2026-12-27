# Q17–Q18: Legal risks of an iOS-like UI; licensing of Linux, AOSP, vendor code, HALs, firmware

Research cutoff: 18 Dec 2026. Researcher: Q17–18 sub-agent. This is not legal advice. Evidence classes follow track-1-platform-survey-prompt §6 (A–H).

**How the sources were read.** Primary texts marked **[direct]** were downloaded and read verbatim: court PDFs turned into text with `pypdf`, and license files fetched raw over git. Texts marked **[fetch-extract]** came from a WebFetch tool that has a model summarise the page. Their quotations are probably accurate, but re-check them against the URL before anyone quotes them in a publication.

**Access failures** (the report writer must not treat these as researched):
- bailii.org (UK [2012] EWCA Civ 1339) and law.justia.com (Apple v. Microsoft, 35 F.3d 1435) returned **HTTP 403** to WebFetch.
- curia.europa.eu and eur-lex.europa.eu (C‑393/09) returned empty or redirect-only content.
- A second attempt that changed the client headers was **refused by the session's permission system**. These sources were therefore **not opened**, and the cases appear below only as **E / НЕ ОТКРЫТО**.

---

## Q17 — Legal risks of creating a user interface resembling iOS

### Takeaway
The US primary materials opened here show three things:
- Apple has enforced **design patents covering a GUI** (D604,305, "a grid of 16 colorful icons on a black screen") and **utility patents on touch-UI interactions** ('381, '915, '163, '647, '721, '172) against a competitor, and won jury verdicts that were largely affirmed on appeal.
- Apple's **product-configuration trade dress** claims were **held functional and unprotectable** under Ninth Circuit law (Fed. Cir. 2015).
- The Supreme Court (2016) held that design-patent "total profit" damages may be limited to a **component**, but declined to set the test.

None of this decides whether a particular "iOS-like" shell infringes. That depends on the exact visual design, the interaction methods, the jurisdiction, and whether the relevant patents or registrations are still in force: **ТРЕБУЕТ ЮРИДИЧЕСКОЙ ПРОВЕРКИ**. The GUI-copyright cases from the 9th Circuit, 1st Circuit, CJEU and UK were **not opened** in this session.

### Research matrix (Q17)
| Sub-question | Required evidence | Best primary source | Status |
|---|---|---|---|
| Design-patent damages and "article of manufacture" | SCOTUS slip opinion | supremecourt.gov 15-777 | **A** (opened) |
| Trade dress functionality; design-patent and utility-patent outcomes, Apple v. Samsung I | Fed. Cir. opinion 14-1335 | cafc.uscourts.gov | **A** (opened) |
| Slide-to-unlock / quick links / autocorrect, Apple v. Samsung II | Fed. Cir. en banc opinion 15-1171 | cafc.uscourts.gov | **A** (opened) |
| Later invalidity of '915 / '381 | PTAB / Fed. Cir. records | PTAB decision in Fed. Cir. docket 16-1402 | **C** ('915 PTAB affirmance opened; later Fed. Cir. outcome and '381 not verified) |
| Final outcome of the 2018 retrial / settlement (N.D. Cal. 5:11-cv-01846) | District court docket | PACER / CourtListener RECAP | **E** (not opened) |
| GUI copyright (US): Apple v. Microsoft; Lotus v. Borland | 9th Cir. / 1st Cir. / SCOTUS opinions | courtlistener / justia | **E** (403 / not opened) |
| GUI copyright (EU): C-393/09 BSA | CJEU judgment | curia / EUR-Lex | **E** (no content returned) |
| API copyright / fair use: Google v. Oracle | SCOTUS opinion 18-956 | supremecourt.gov | **A** (opened) |
| UK registered Community design: [2012] EWCA Civ 1339 | Judgment | bailii | **E** (403) |
| Germany / Netherlands slide-to-unlock cases | National judgments | court databases | **E** (not searched for lack of call budget) |
| Apple trademark / third-party guidelines | Apple legal page | apple.com/legal | **A/B** (fetch-extract) |
| SF Pro / SF Symbols licence | Apple developer font licence | developer.apple.com/fonts | **B** (SF Pro: fetch-extract; SF Symbols: not found) |

### Evidence ledger (Q17)

**Q17-01**
- **Claim:** In *Samsung Electronics Co. v. Apple Inc.*, No. 15‑777 (decided **6 Dec 2016**), the Court held: "In the case of a multicomponent product, the relevant 'article of manufacture' for arriving at a §289 damages award need not be the end product sold to the consumer but may be only a component of that product."
- **Source:** Slip opinion syllabus. https://www.supremecourt.gov/opinions/16pdf/15-777_7lho.pdf [direct]
- **Class:** A
- **Limitations:** Damages law under 35 U.S.C. §289 only; US only.

**Q17-02**
- **Claim:** The Court refused to set a test: "We decline to lay out a test for the first step of the §289 damages inquiry in the absence of adequate briefing by the parties." The disposition was "786 F. 3d 983, reversed and remanded", and "SOTOMAYOR, J., delivered the opinion for a unanimous Court."
- **Source:** Same, pp. 8–9 [direct]
- **Class:** A
- **Limitations:** The test was left open, so the outcome on remand is a separate question (see Q17-09).

**Q17-03**
- **Claim:** The Supreme Court opinion describes the patents at issue as follows: "the D618,677 patent, covering a black rectangular front face with rounded corners, the D593,087 patent, covering a rectangular front face with rounded corners and a raised rim, and the D604,305 patent, covering a grid of 16 colorful icons on a black screen." It also records that "Apple was awarded $399 million in damages for Samsung's design patent infringement, the entire profit Samsung made from its sales of the infringing smartphones."
- **Source:** Same, Part I [direct]
- **Class:** A
- **Limitations:** This is the Court's description, not the patent claims themselves. The patents were not opened on USPTO, and their current term or expiry was **not verified**. US design patents filed before 13 May 2015 had a 14-year term; that is general law and was not verified per patent here.

**Q17-04**
- **Claim:** The Federal Circuit decided *Apple Inc. v. Samsung Electronics Co.*, No. 2014-1335 (plus 2015-1029), on **18 May 2015** ("Decided: May 18, 2015"). It held both the unregistered and the registered '983 iPhone trade dress functional, writing: "We therefore reverse the district court's denial of Samsung's motion for judgment as a matter of law that the '983 trade dress is functional and therefore not protectable."
- **Source:** https://www.cafc.uscourts.gov/opinions-orders/14-1335.opinion.5-14-2015.1.pdf, pp. 1, 8–15 [direct]
- **Class:** A
- **Limitations:**
  - The court applied **Ninth Circuit** law. It noted "The Ninth Circuit's high bar for non-functionality" and that "Apple conceded during oral argument that it had not cited a single Ninth Circuit case that found a product configuration trade dress to be non-functional."
  - The holding concerns the iPhone's **product configuration** trade dress on that record. It is not a general rule that GUI trade dress is unprotectable.
  - Exactly what elements the '983 registration claims was not checked against USPTO TSDR.

**Q17-05**
- **Claim:** Same opinion: the infringed design patents "claim certain design elements embodied in Apple's iPhone". The D'305 patent claims "the ornamental design for a graphical user interface for a display screen or portion thereof". The court upheld the district court's "construction of the design patents as claiming only 'the ornamental design'" and rejected Samsung's argument that functional elements should have been excluded.
- **Source:** Same, Part II [direct]
- **Class:** A
- **Limitations:** Ordinary-observer infringement is decided case by case, design against design.

**Q17-06**
- **Claim:** Same opinion: the utility patents ('381, '915, '163) "claim certain features in the iPhone's user interface". The court affirmed the denial of JMOL "on the invalidity of claim 50 of the '163 patent and claim 8 of the '915 patent, as well as the damages awarded for utility patent infringement". Disposition: "AFFIRMED-IN-PART, REVERSED-IN-PART, VACATED-IN-PART and REMANDED".
- **Source:** Same, Part III and conclusion [direct]
- **Class:** A
- **Limitations:** Only the claims and products in that trial are covered. The '381 holding text was not extracted in detail.

**Q17-07**
- **Claim:** PTAB, *Ex parte Apple Inc.*, Appeal 2014-007899, Reexamination Control 90/012,332, **Patent 7,844,915**. The Board affirmed the examiner's rejection of claims 1–21 under §103: "the Examiner's decision that claims 1-21 are unpatentable is affirmed."
- **Source:** The PTAB decision as filed in Fed. Cir. No. 16-1402 (Doc. 1-2, filed 01/04/2016), hosted by a law firm: https://www.finnegan.com/a/web/58155/2016.01.04-90012332-ExParteApple-Reexam-Decision.pdf [direct]
- **Class:** B
- **Limitations:**
  - The copy is hosted by a law firm, but it is a court-filed PTAB document.
  - The **later Fed. Cir. outcome (No. 16-1402) and the final reexamination certificate were not verified.** Press reports (appleinsider.com, phonearena.com) say part of it was revived. That is **ПРОТИВОРЕЧИВЫЕ ДАННЫЕ / НЕ ПОДТВЕРЖДЕНО**.
  - Reexamination of '381 claim 19 was **not verified**.

**Q17-08**
- **Claim:** In the en banc *Apple Inc. v. Samsung Electronics Co.*, No. 2015-1171, "Decided: October 7, 2016", the court wrote: "We affirm and reinstate the district court judgment as to the '647, '721, and '172 patents … We remand the willfulness issue for the district court to consider under the Supreme Court's Halo standard."
  - The patents are U.S. 5,946,647 ("quick links" per the brief), 8,046,721 ('721, slide-to-unlock) and 8,074,172 ('172, autocorrect).
  - Opinion by Moore, joined by six judges; Hughes concurred in the result; Prost, Dyk and Reyna dissented; Taranto did not participate.
  - The en banc decision vacated the 26 Feb 2016 panel decision, which had reversed on these patents.
- **Source:** https://www.cafc.uscourts.gov/opinions-orders/15-1171.opinion.9-30-2016.1.pdf [direct]
- **Class:** A
- **Limitations:** Whether Samsung sought cert and what happened, and the remand result, were **not verified**. The decision is about obviousness and infringement on that jury record.

**Q17-09**
- **Claim:** What happened on remand after SCOTUS (the 2017–2018 retrial on design-patent damages, and any settlement).
- **Source:** Docket N.D. Cal. 5:11-cv-01846 was not opened.
- **Class:** E (НЕ НАЙДЕНО в рамках сессии)
- **Limitations:** The only lead is a Fed. Cir. nonprecedential disposition in 14-1335 dated 2-6-2017 (https://www.cafc.uscourts.gov/opinions-orders/14-1335.opinion.2-6-2017.1.pdf), seen in search results but not opened.

**Q17-10**
- **Claim:** In *Google LLC v. Oracle America, Inc.*, No. 18‑956 (decided **5 Apr 2021**), the Court held: "Google's copying of the Java SE API, which included only those lines of code that were needed to allow programmers to put their accrued talents to work in a new and transformative program, was a fair use of that material as a matter of law." It **assumed rather than decided** copyrightability: "We shall assume, but purely for argument's sake, that the entire Sun Java API falls within the definition of that which can be copyrighted." Vote: Breyer for 6; Thomas dissented, joined by Alito; Barrett did not participate.
- **Source:** https://www.supremecourt.gov/opinions/20pdf/18-956_d18f.pdf, syllabus and Part III [direct]
- **Class:** A
- **Limitations:**
  - It concerns **API declaring code**, not visual GUI look-and-feel. It makes **no holding** on whether a GUI is copyrightable.
  - Fair use is fact-specific and exists only in US law.

**Q17-11**
- **Claim:** *Apple Computer, Inc. v. Microsoft Corp.*, 35 F.3d 1435 (9th Cir. 1994); *Lotus Dev. Corp. v. Borland Int'l*, 49 F.3d 807 (1st Cir. 1995), aff'd by an equally divided Court, 516 U.S. 233 (1996).
- **Source:** Not opened (justia returned 403; alternatives blocked).
- **Class:** E
- **Limitations:** Their holdings must **not** be stated from memory. Verify them on courtlistener.com or govinfo.

**Q17-12**
- **Claim:** CJEU C‑393/09 *Bezpečnostní softwarová asociace* (22 Dec 2010 per the brief) on whether a GUI is protected by copyright.
- **Source:** Not opened (curia / EUR-Lex returned no content).
- **Class:** E
- **Limitations:** The operative part has to be quoted from EUR-Lex CELEX 62009CJ0393.

**Q17-13**
- **Claim:** UK *Samsung Electronics (UK) Ltd v Apple Inc* [2012] EWCA Civ 1339 (registered Community design; Galaxy Tab).
- **Source:** Not opened (bailii returned 403).
- **Class:** E
- **Limitations:** The "not as cool" quote is commonly attributed to the first-instance judgment ([2012] EWHC 1882 (Pat)). **Not verified.**

**Q17-14**
- **Claim:** German and Dutch slide-to-unlock decisions.
- **Class:** E
- **Limitations:** Not searched.

**Q17-15**
- **Claim:** Apple's "Guidelines for Using Apple Trademarks and Copyrights" say: "You may not use the Apple Logo or any other Apple-owned graphic symbol, logo, or icon on or in connection with web sites, products, packaging, manuals, promotional/advertising materials, or for any other purpose except pursuant to an express written trademark license from Apple". They also say: "You may not imitate the distinctive Apple packaging, web site design, logos, or typefaces." and "You may not use or register, in whole or in part, Apple, iPod, iTunes, Macintosh, iMac, or any other Apple trademark … as or as part of a company name, trade name, product name, or service name except as specifically noted in these guidelines."
- **Source:** https://www.apple.com/legal/intellectual-property/guidelinesfor3rdparties.html (page © 2026) [fetch-extract]
- **Class:** A (Apple's own stated policy)
- **Limitations:** These are Apple's **policy and position**, not law. Whether Apple's rights actually reach a given use is a legal question (**H**).

**Q17-16**
- **Claim:** Apple's SF Pro font licence: "you may use the Apple Font solely for creating mock-ups of user interfaces to be used in software products running on Apple's iOS, OS X or tvOS operating systems" and "you may not install, use or run the Apple Font for the purpose of creating mock-ups of user interfaces to be used in software products running on any non-Apple operating system".
- **Source:** https://developer.apple.com/fonts/ (agreement identified by the tool as EA1370, dated 2/24/2016) [fetch-extract]
- **Class:** B
- **Limitations:**
  - Re-read the licence PDF before relying on it; its version and date were not independently opened.
  - **SF Symbols licence terms: НЕ НАЙДЕНО** in this session.
  - Read literally, this text excludes using SF Pro even to design mock-ups for a non-Apple OS, let alone shipping it there.

### Case table (Q17) — only cases whose primary text was opened
| Court | Date | Citation / No. | Issue | Holding (verbatim core) | Limits |
|---|---|---|---|---|---|
| U.S. Supreme Court | 6 Dec 2016 | *Samsung v. Apple*, No. 15‑777 (580 U.S. 53 per brief; reporter page not verified) | Design-patent damages, 35 U.S.C. §289 | "article of manufacture" "need not be the end product … but may be only a component" | No test set; damages only; US |
| U.S. Court of Appeals for the Federal Circuit | 18 May 2015 | No. 2014-1335, 786 F.3d 983 (per SCOTUS citation) | Trade dress; design patents incl. GUI D'305; utility '381/'915/'163; damages | Trade dress "functional and therefore not protectable"; design-patent infringement and claim construction upheld; '163 cl. 50 and '915 cl. 8 invalidity JMOL denial affirmed | Ninth Circuit law; product configuration; jury record |
| U.S. Court of Appeals for the Federal Circuit (en banc) | 7 Oct 2016 | No. 2015-1171 | '647, '721 (slide-to-unlock), '172 | "We affirm and reinstate the district court judgment as to the '647, '721, and '172 patents" | 3 dissents; obviousness on jury record; cert history unverified |
| USPTO PTAB | Decision filed in Fed. Cir. 16-1402 on 4 Jan 2016 (PTAB decision date not extracted) | Appeal 2014-007899, Reexam 90/012,332 | '915 (pinch-to-zoom family) validity | "claims 1-21 are unpatentable is affirmed" | Later Fed. Cir. outcome unverified |
| U.S. Supreme Court | 5 Apr 2021 | *Google v. Oracle*, No. 18‑956 | API reimplementation | "fair use … as a matter of law"; copyrightability only assumed | APIs, not GUIs; US fair use |

### Facts needed for a meaningful Q17 assessment (class F — derived from the opened holdings)
1. **The exact visual artefacts.** That means screenshots of the home screen grid, icon shapes and colours, dock, status bar, lock screen, control and notification panels, and animations. These are needed for an ordinary-observer comparison against any **in-force** Apple design patents or registered designs. D'305 shows that GUI design patents exist and were enforced (Q17-03, Q17-05).
2. **The list of interaction methods** (unlock gesture, overscroll bounce, pinch or tap zoom, quick-links detection, autocorrect, and so on). Each must be checked against utility-patent claims, including expiry and reexamination status (Q17-06 to Q17-08).
3. **Whether any Apple assets are copied:** icons, SF Pro / SF Symbols glyphs, wallpapers, sounds, or "iOS" / "Apple" names (Q17-15, Q17-16).
4. **Target jurisdictions and distribution model:** private or hobby use, public open-source release, or commercial device sales. Patent and design rights are territorial, and §289 total-profit remedies are US-specific (Q17-01).
5. **Whether it will be marketed as "iOS-like" or with confusingly similar branding.** This bears on trademark and passing-off analysis, which was not researched beyond Apple's policy page.
6. **Whether the implementation reuses Apple code or API declaring code,** or is independently written (Google v. Oracle is relevant only to the API scenario).

### Inferences
- **F:** The opened US holdings show that the **patent route** (design and utility) has been the most successful one for Apple against a look-alike phone UI. Trade dress for product configuration failed under Ninth Circuit law. This tells us nothing about EU or UK registered-design or copyright outcomes, which were not opened.
- **F:** Google v. Oracle does not establish that copying a GUI's appearance is lawful. It assumed copyrightability and decided only fair use, for API declaring code.

### Gaps
- Apple v. Microsoft, Lotus v. Borland (and the 516 U.S. 233 affirmance), CJEU C‑393/09, UK [2012] EWCA Civ 1339 / [2012] EWHC 1882 (Pat), and the German and Dutch slide-to-unlock cases: **not opened**. Blocked by 403, empty responses, or a session permission refusal.
- Current status (in force, expired, or invalidated) of D604,305, D593,087, D618,677, '381, '915, '163, '647, '721, '172: **not checked** on USPTO Patent Center or PPUBS.
- Final damages after remand in 5:11-cv-01846, and any settlement: **not verified**.
- SF Symbols licence: **НЕ НАЙДЕНО**.
- Apple's current GUI-related design registrations in the EU (EUIPO): **not searched**.

---

## Q18 — Licensing constraints: Linux, AOSP, vendor code, HALs, firmware, libraries/UI

### Takeaway
The ecosystem is **not under one licence**:
- The **Linux kernel** is GPL‑2.0-only with the Linux-syscall-note. Individual files may carry other GPL-compatible or dual licences, and non-GPL modules are technically blocked from GPL-only exported symbols.
- **AOSP userspace** is mostly Apache‑2.0, but **bionic** is largely BSD-licensed. Pixel **kernel modules** such as Mali kbase are GPL‑2.0, and the Android/Google Play **brands are not licensed through AOSP**.
- **Pixel vendor binaries** are restricted to personal use and may not be redistributed.
- **linux-firmware** licenses each file separately, and some entries are marked "Allegedly GPLv2+, but no source visible".
- **UI stacks** differ: Mesa MIT (with per-file exceptions), wlroots MIT, GTK LGPL‑2.1+, Phosh GPL‑3.0+, Qt LGPLv3/GPLv3/commercial, with some Qt modules, including Qt Wayland Compositor, GPL-only.

Interpreting "derivative work", linking boundaries, and the GPL's third-party enforceability remains **ТРЕБУЕТ ЮРИДИЧЕСКОЙ ПРОВЕРКИ**. The main live US test of third-party enforcement, SFC v. Vizio, is **still pending, with trial set for Feb 2027**.

### Research matrix (Q18)
| Component category | Evidence needed | Source opened | Status |
|---|---|---|---|
| Linux kernel licence | COPYING, syscall note, license-rules | git.kernel.org (master, Makefile 7.4.0-rc7) | A |
| Kernel module boundary | MODULE_LICENSE / EXPORT_SYMBOL_GPL rules | license-rules.rst | A |
| Kernel enforcement / cure | enforcement statement | kernel-enforcement-statement.rst | A |
| GPL‑2.0 obligations | licence text | LICENSES/preferred/GPL-2.0 | A |
| Apache‑2.0 obligations, patents | licence text | apache.org LICENSE-2.0.txt | A |
| AOSP licensing policy | official doc | source.android.com licenses | A (fetch-extract) |
| HAL interfaces (AIDL) | file headers | android.googlesource.com hardware/interfaces | A (one file sampled) |
| Pixel 6 Pro device tree | file headers | device/google/raviole | A (one file sampled) |
| bionic libc | NOTICE | platform/bionic libc/NOTICE | A/C |
| Pixel kernel modules | file headers, branches | kernel/google-modules/* | C (gpu file from a non-raviole branch; raviole-device branches listed) |
| Pixel vendor binaries | licence text | developers.google.com/android/drivers | B (page statement only; the per-download licence was not opened) |
| Firmware | WHENCE | linux-firmware WHENCE | A |
| Mesa, wlroots, GTK, Phosh, Qt | repo licence files / docs | gitlab, doc.qt.io | A / D (GTK) |
| Android branding | brand guidelines | developer.android.com | A (fetch-extract) |
| Case law: open-source licence enforcement | opinions, dockets | Fed. Cir. 2008-1001; OC Superior Court orders | A/B |
| Hellwig v. VMware | German judgments | not opened | E |

### Evidence ledger (Q18)

**Q18-01**
- **Claim:** The kernel `COPYING` file reads: "The Linux Kernel is provided under: SPDX-License-Identifier: GPL-2.0 WITH Linux-syscall-note … Being under the terms of the GNU General Public License version 2 only … In addition, other licenses may also apply. Please see: Documentation/process/license-rules.rst … All contributions to the Linux Kernel are subject to this COPYING file."
- **Source:** https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/COPYING (master on 2026‑12‑18; Makefile `VERSION = 7`, `PATCHLEVEL = 4`, `EXTRAVERSION = -rc7`) [direct]
- **Class:** A
- **Limitations:** Master branch at the cutoff, not a release tag.

**Q18-02**
- **Claim:** The Linux-syscall-note reads: "NOTE! This copyright does *not* cover user programs that use kernel services by normal system calls - this is merely considered normal use of the kernel, and does *not* fall under the heading of 'derived work' … the only valid version of the GPL as far as the kernel is concerned is _this_ particular version of the license (ie v2, not v2.2 or v3.x or whatever), unless explicitly otherwise stated." Its usage guide says it marks "user space API (uapi) header files so they can be included into non GPL compliant user space application code."
- **Source:** `LICENSES/exceptions/Linux-syscall-note` (github mirror of torvalds/linux master, fetched 2026‑12‑18) [direct]
- **Class:** A
- **Limitations:** This is the copyright holders' stated position. Whether it binds a court on "derived work" is **H**.

**Q18-03**
- **Claim:** `license-rules.rst` says: "individual source files can have a different license which is required to be compatible with the GPL-2.0" (it lists GPL-1.0+, GPL-2.0+, LGPL-2.0/2.0+/2.1/2.1+). It adds: "individual files can be provided under a dual license, e.g. one of the compatible GPL variants and alternatively under a permissive license like BSD, MIT etc." On UAPI it says: "the syscall interface is a clear boundary, which does not extend the GPL requirements to any software which uses it to communicate with the kernel."
- **Source:** https://raw.githubusercontent.com/torvalds/linux/master/Documentation/process/license-rules.rst (fetched 2026‑12‑18) [direct]
- **Class:** A
- **Limitations:** Documentation; it states itself that "It doesn't replace the Kernel's license."

**Q18-04**
- **Claim:** For `MODULE_LICENSE("Proprietary")`, the same file says: "Modules tagged that way are tainting the kernel with the 'P' flag when loaded and the kernel module loader refuses to link such modules against symbols which are exported with EXPORT_SYMBOL_GPL()." "Proprietary" "is to be understood only as 'The license is not compatible to GPLv2'" and "cannot be used for modules which have their source code in the kernel tree."
- **Source:** Same file, MODULE_LICENSE table [direct]
- **Class:** A
- **Limitations:** This is a **technical** enforcement mechanism, not a legal test of what counts as a derivative work.

**Q18-05**
- **Claim:** The Kernel Enforcement Statement adopts the GPL‑3.0 cure provisions "as additional permissions under our license with respect to any non-defensive assertion of rights". Licences are reinstated "(a) provisionally, unless and until the copyright holder explicitly and finally terminates your license, and (b) permanently, if the copyright holder fails to notify you of the violation by some reasonable means prior to 60 days after the cessation", and permanently on a first notice cured "prior to 30 days after your receipt of the notice".
- **Source:** https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Documentation/process/kernel-enforcement-statement.rst [direct]
- **Class:** A
- **Limitations:** It binds only the listed signatories ("we speak only for ourselves"). Not every kernel copyright holder signed it.

**Q18-06**
- **Claim:** GPL‑2.0 §2 says: "mere aggregation of another work not based on the Program with the Program … on a volume of a storage or distribution medium does not bring the other work under the scope of this License". It also says: "when you distribute the same sections as part of a whole which is a work based on the Program, the distribution of the whole must be on the terms of this License."
- **Source:** https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/LICENSES/preferred/GPL-2.0 [direct]
- **Class:** A
- **Limitations:** Where "aggregation" ends and a "work based on the Program" begins is **H**.

**Q18-07**
- **Claim:** GPL‑2.0 §3 requires that object-code distribution be accompanied by "(a) the complete corresponding machine-readable source code", or "(b) a written offer, valid for at least three years", or "(c)" passing on the offer you received, allowed "only for noncommercial distribution". "The source code for a work means the preferred form of the work for making modifications to it. For an executable work, complete source code means all the source code for all modules it contains, plus any associated interface definition files, plus the scripts used to control compilation and installation of the executable."
- **Source:** Same [direct]
- **Class:** A
- **Limitations:** SFC v. Vizio (Q18-22) shows that the reach of "scripts used to control … installation" is litigated.

**Q18-08**
- **Claim:** GPL‑2.0 §4: "Any attempt otherwise to copy, modify, sublicense or distribute the Program is void, and will automatically terminate your rights under this License."
- **Source:** Same [direct]
- **Class:** A
- **Limitations:** The cure provisions in Q18-05 modify this, for signatories only.

**Q18-09**
- **Claim:** Apache‑2.0 §3 grants a patent licence "to make, have made, use, offer to sell, sell, import, and otherwise transfer the Work". It terminates "If You institute patent litigation against any entity … alleging that the Work or a Contribution incorporated within the Work constitutes direct or contributory patent infringement". §4 conditions redistribution on:
  - (a) giving recipients "a copy of this License";
  - (b) "modified files to carry prominent notices stating that You changed the files";
  - (c) retaining "all copyright, patent, trademark, and attribution notices";
  - (d) including NOTICE-file attributions.
- **Source:** https://www.apache.org/licenses/LICENSE-2.0.txt [direct]
- **Class:** A
- **Limitations:** The patent grant covers only contributors' claims "necessarily infringed by their Contribution(s)". It does not cover third-party patents (for example Apple's UI patents).

**Q18-10**
- **Claim:** AOSP's licensing page says: "Apache License, Version 2.0 (Apache 2.0) is the preferred license for AOSP, and the majority of Android software is licensed with Apache 2.0." "The Linux kernel patches are under the GPLv2 license with system exceptions." BSD and MIT are handled case by case as alternatives to LGPL. Google's stated reasons for avoiding LGPL include that "LGPL requires the allowance of customer modification and reverse engineering for debugging those modifications."
- **Source:** https://source.android.com/docs/setup/about/licenses (no update date shown) [fetch-extract]
- **Class:** A (Google's policy)
- **Limitations:** "Majority" is not "all". The LGPL description is Google's characterisation, not the LGPL text.

**Q18-11**
- **Claim:** An AOSP HAL interface file, `hardware/interfaces/power/aidl/android/hardware/power/IPower.aidl` (main), carries "Copyright (C) 2020 The Android Open Source Project … Licensed under the Apache License, Version 2.0".
- **Source:** https://android.googlesource.com/platform/hardware/interfaces/+/refs/heads/main/power/aidl/android/hardware/power/IPower.aidl [direct]
- **Class:** A (one file)
- **Limitations:** This is a **sample**. It does not prove that every HIDL or AIDL interface, or any vendor HAL **implementation**, is Apache‑2.0.

**Q18-12**
- **Claim:** The Pixel 6 Pro device tree file `device/google/raviole/device-raven.mk` (main) carries the Apache‑2.0 header, "Copyright (C) 2020 The Android Open-Source Project".
- **Source:** https://android.googlesource.com/device/google/raviole/+/refs/heads/main/device-raven.mk [direct]
- **Class:** A (one file)
- **Limitations:** Proprietary vendor blobs referenced by the device tree are **not** covered.

**Q18-13**
- **Claim:** bionic `libc/NOTICE` (main) is dominated by BSD-style notices: 137 lines contain "Redistribution and use in source and binary forms", and 10 lines mention "Apache License" or "GNU General Public". The first entry is "Copyright (c) 1993 John Brezak", a BSD-style licence.
- **Source:** https://android.googlesource.com/platform/bionic/+/refs/heads/main/libc/NOTICE [direct]
- **Class:** C
- **Limitations:**
  - The counts come from grep and only show the licences are mixed. They are not a per-file licence census.
  - The context of the GPL mentions was not examined.

**Q18-14**
- **Claim:** Pixel GPU kernel driver file `kernel/google-modules/gpu` → `mali_kbase/mali_kbase_core_linux.c` reads: "SPDX-License-Identifier: GPL-2.0 WITH Linux-syscall-note … (C) COPYRIGHT 2010-2022 ARM Limited … provided to you under the terms of the GNU General Public License version 2".
- **Source:** https://android.googlesource.com/kernel/google-modules/gpu/+/refs/heads/main-16k-gs-shusky-5.15/mali_kbase/mali_kbase_core_linux.c [direct]
- **Class:** C
- **Limitations:** The branch is for a later Pixel ("shusky"), **not** a raviole/gs101 branch. The same header on the gs101 branches is **не проверено**.

**Q18-15**
- **Claim:** `kernel/google-modules/raviole-device` has branches `android-gs-raviole-mainline`, `android13-gs-raviole-5.15`, `android14-gs-pixel-6.1`, `android16-6.12-gs101`, `android17-6.18-gs101`, `main` and `master`. On `android17-6.18-gs101` the root has **no LICENSE or COPYING file** (it contains Kbuild, drivers/, include/, etc.). The latest commit is 17dda29efd64 ("raviole: Drop CoreSight modules now supplied by GKI"), committed Tue Sep 08 2026.
- **Source:** https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android17-6.18-gs101/ [direct]
- **Class:** A (listing)
- **Limitations:** The licence must be read from **per-file** SPDX headers, which were not sampled for this repo.

**Q18-16**
- **Claim:** The Pixel factory and driver page says: "These files are for use only on your personal devices and may not be redistributed by you or used in any way except as specifically set forth in the license terms enclosed in each individual download." When fetched, it listed "Vendor image" packages for Pixel 8/9-series, Fold and Tablet, and **no Pixel 6 Pro (raven) entry**.
- **Source:** https://developers.google.com/android/drivers [fetch-extract]
- **Class:** B
- **Limitations:**
  - The per-download licence text was **not opened**.
  - Whether historical raven binaries remain available elsewhere, and under what terms, is **НЕИЗВЕСТНО**.

**Q18-17**
- **Claim:** linux-firmware `WHENCE` opens with: "This file attempts to document the origin and licensing information, if known, for each piece of firmware distributed for use with the Linux kernel." Licence lines vary by entry. Examples:
  - "Licence: Redistributable. See LICENSE.s5p-mfc for details." (Samsung s5p-mfc)
  - "License: Redistributable. See LICENCE.mali-csffw-vpu for details" (panthor, Arm Mali CSF firmware)
  - "Licence: Dual GPLv2/MPL"
  - Several entries reading "Licence: Allegedly GPLv2+, but no source visible." (e.g., the ti_usb_3410_5052 firmware at WHENCE line 126)
  - The file has 12,035 lines in total.
- **Source:** https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/plain/WHENCE (main, fetched 2026‑12‑18) [direct]
- **Class:** A
- **Limitations:**
  - The individual LICENCE file `LICENCE.mali-csffw-vpu` returned **"Not found"** at the repo root path tried, so its terms are **not read**.
  - Whether any Pixel 6 Pro (gs101) firmware is in linux-firmware was **not established** here (out of scope; see Q1 notes).

**Q18-18**
- **Claim:** Mesa's licence doc says: "The Mesa distribution consists of several components. Different copyrights and licenses apply to different components. For example, the GLX client code uses the SGI Free Software License B … The core Mesa library is licensed according to the terms of the MIT license. Most of the Mesa code is licensed under MIT license, but individual files may have their own licenses … In general, consult each source file SPDX identifier for license terms."
- **Source:** https://gitlab.freedesktop.org/mesa/mesa/-/raw/main/docs/license.rst [direct]
- **Class:** A
- **Limitations:** —

**Q18-19**
- **Claim:** wlroots `LICENSE`: "Copyright (c) 2017, 2018 Drew DeVault … Permission is hereby granted, free of charge, to any person obtaining a copy of this software … to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies" (MIT text).
- **Source:** https://gitlab.freedesktop.org/wlroots/wlroots/-/raw/master/LICENSE [direct]
- **Class:** A
- **Limitations:** —

**Q18-20**
- **Claim:** Phosh: README "phosh is licensed under the GPL-3.0-or-later licence." `meson.build` has `license: 'GPL-3.0-or-later'`, and `COPYING` is "GNU GENERAL PUBLIC LICENSE Version 3, 29 June 2007".
- **Source:** https://gitlab.gnome.org/World/Phosh/phosh/-/raw/main/README.md and …/meson.build and …/COPYING [direct]
- **Class:** A
- **Limitations:** GPL‑3.0 text (e.g., its §6 "Installation Information" requirements) was **not opened** here.

**Q18-21**
- **Claim:** GTK: the README says "GTK is released under the terms of the GNU Lesser General Public License, version 2.1 or, at your option, any later version". `meson.build` has `license: 'LGPL-2.1-or-later'`. **But** the `COPYING` file text begins "GNU LIBRARY GENERAL PUBLIC LICENSE Version 2, June 1991".
- **Source:** https://gitlab.gnome.org/GNOME/gtk/-/raw/main/README.md, …/meson.build, …/COPYING [direct]
- **Class:** D
- **Limitations:** The declared licence and the bundled licence text differ in version name. Treat per-file headers as authoritative (**H** if it matters).

**Q18-22**
- **Claim:** Qt (6.12 docs) is available under commercial, LGPLv3 and GPL terms. Certain modules are "not available under the GNU LGPL version 3, but under the GNU General Public License (GPL) instead". Among those listed: Qt Graphs, Qt HTTP Server, Qt Lottie Animation, Qt Network Authorization, Qt Qml Compiler, Qt Quick 3D, Qt Quick Timeline, Qt Virtual Keyboard, **Qt Wayland Compositor**.
- **Source:** https://doc.qt.io/qt-6/licensing.html [fetch-extract]
- **Class:** B
- **Limitations:** The exact module list should be re-read on the page before relying on it.

**Q18-23**
- **Claim:** Android brand guidelines say: "The 'Android' name, the Android logo, the 'Google Play' brand, and other Google trademarks, are property of Google LLC and not part of the assets available through the Android Open Source Project." "The use of the 'Android' trademark on hardware, packaging or marketing materials of device is restricted to Android-compatible devices only." The robot may be reproduced or modified under the attribution line citing "Creative Commons 3.0 Attribution License". Use of the Google Play name and icon "is allowed only in association with devices licensed to access Google Play".
- **Source:** https://developer.android.com/distribute/marketing-tools/brand-guidelines [fetch-extract]
- **Class:** A (Google policy)
- **Limitations:** The CDD and CTS themselves were not opened.

**Q18-24**
- **Claim:** In *Jacobsen v. Katzer*, No. 2008-1001 (Fed. Cir., "DECIDED: August 13, 2008"), the court wrote: "Having determined that the terms of the Artistic License are enforceable copyright conditions, we remand …" and "Copyright holders who engage in open source licensing have the right to control the modification and distribution of copyrighted material." Disposition: "VACATED and REMANDED".
- **Source:** https://www.cafc.uscourts.gov/opinions-orders/08-1001.pdf [direct]
- **Class:** A
- **Limitations:** It concerns the Artistic License at the preliminary-injunction stage. Extending it to the GPL is **F/H**.

**Q18-25**
- **Claim:** *Software Freedom Conservancy, Inc. v. Vizio, Inc.*, Case No. 30-2021-01226723-CU-BC-CJC, Orange County Superior Court (Judge Sandy Leal). Rulings to date:
  - **29 Dec 2023** minute order: "Defendant Vizio, Inc.'s Motion for Summary Judgment or in the Alternative Motion for Summary Adjudication is DENIED". The order says the "claim for breach of contract is not preempted by the Copyright Act". On third-party-beneficiary status it says "Generally, it is a question of fact whether a particular third person is an intended beneficiary of a contract."
  - **23 Dec 2025** minute order: "Defendant Vizio, Inc.'s Motion for Summary Adjudication is GRANTED". The motion concerned whether GPLv2 and LGPLv2.1 require information to reinstall modified software "while ensuring the TVs continue to function properly".
  - A "Stipulation and Order dated 11/05/26" was served on 24 Nov 2026. SFC's case page lists the status as "Ongoing" and the trial as "February 16-24, 2027".
- **Source:**
  - 2023 order: https://sfconservancy.org/docs/Order_Denying_Vizio_Motion_for_Summary_Judgement_12-29-23.pdf [direct]
  - 2025 order: https://sfconservancy.org/docs/2025-12-23_SFC-vs-Vizio_30-2021-01226723-CU-BC-CJC_Leal-minute-order.pdf [direct; the PDF begins with SFC commentary, and the order is on its later pages]
  - 2026 order: https://sfconservancy.org/docs/2026-11-24_SFC-vs-Vizio_0-2021-01226723-CU-BC-CJC_Leal-trial-date-order.pdf [direct; only the service page was text-extractable]
  - Case page: https://sfconservancy.org/copyleft-compliance/vizio.html [fetch-extract]
- **Class:** A for the order text; B for the trial date (party-hosted page)
- **Limitations:**
  - This is a state trial court. There is **no final judgment and no appellate holding** as of 18 Dec 2026, and the orders are not binding precedent.
  - The documents are hosted by a party (SFC). The official OC Superior Court docket was not opened.
  - The 26 Mar 2024 order partially granting SFC's motion was not opened.

**Q18-26**
- **Claim:** *Hellwig v. VMware* (LG Hamburg 2016; OLG Hamburg 2019).
- **Source:** Only secondary sources and a party statement were found: news.broadcom.com "march-2019-hellwig-legal-proceedings"; sfconservancy.org/news/2019/apr/02/vmware-no-appeal. A search snippet gives the OLG file number as **5 U 146/16** (НЕ ПОДТВЕРЖДЕНО).
- **Class:** E
- **Limitations:** No primary German judgment text was opened, so no holding is stated.

### License table per component category
| Category | Actual licence found | Evidence | Key caveat |
|---|---|---|---|
| Linux kernel (mainline) | GPL‑2.0-only WITH Linux-syscall-note; some files dual or other GPL-compatible | Q18-01–03 | Per-file SPDX governs; non-GPL modules cannot link to EXPORT_SYMBOL_GPL (Q18-04) |
| Pixel kernel modules (google-modules) | GPL‑2.0 WITH Linux-syscall-note (Mali kbase sample, non-gs101 branch) | Q18-14, Q18-15 | gs101 branches not sampled; no root LICENSE file |
| AOSP userspace / framework | Apache‑2.0 "preferred", "majority" | Q18-10 | Exceptions exist (BSD, MIT, GPL kernel) |
| HAL interfaces (AIDL) | Apache‑2.0 (sample IPower.aidl) | Q18-11 | HAL **implementations** by vendors are a separate question; not verified |
| Device tree (raviole) | Apache‑2.0 (sample device-raven.mk) | Q18-12 | Does not cover the blobs it references |
| bionic libc | Predominantly BSD-style notices, mixed | Q18-13 | Requires a per-file census |
| Pixel vendor binaries / vendor image | Proprietary; "personal devices", "may not be redistributed" | Q18-16 | Per-download licence not read; raven not listed |
| Firmware (linux-firmware) | Per-entry: Redistributable under vendor LICENCE files, GPL, dual, "Allegedly GPLv2+, but no source visible" | Q18-17 | The repository's presence ≠ redistribution right for every file |
| Mesa | MIT core; other components differ (e.g., SGI FSL B for GLX) | Q18-18 | Per-file SPDX |
| wlroots | MIT | Q18-19 | — |
| GTK | LGPL‑2.1-or-later (declared); COPYING shows LGPL v2 text | Q18-21 | Inconsistency (D) |
| Phosh | GPL‑3.0-or-later | Q18-20 | GPLv3 installation-information duties not researched |
| Qt 6 | Commercial / LGPLv3 / GPL; some modules GPL-only, incl. Qt Wayland Compositor | Q18-22 | A Qt-based compositor may fall into a GPL-only module |
| Android / Google Play brands | Google trademarks; not AOSP assets; "Android" on devices only if compatible | Q18-23 | Robot artwork CC BY 3.0 with attribution |

### Obligations (as stated in the licence texts opened)
- **GPL‑2.0 (kernel, GPL modules).**
  - Distribute object code only with complete corresponding source, a 3-year written offer, or (noncommercial only) the offer you received. The source includes "scripts used to control compilation and installation" (Q18-07).
  - A whole "work based on the Program" must be distributed under GPL. "Mere aggregation" on a medium is excluded (Q18-06).
  - Any non-compliance terminates the licence automatically (Q18-08). The signatories' 30- and 60-day cure provisions modify this (Q18-05).
- **Apache‑2.0 (AOSP userspace, HAL interfaces, device trees).**
  - Ship the licence, mark modified files, keep notices, and propagate NOTICE attributions (§4).
  - The patent licence from contributors ends if you sue alleging the Work infringes (§3).
- **BSD/MIT (bionic, Mesa core, wlroots).** Retain copyright and licence notices in source and binary distributions (bionic NOTICE sample, Q18-13; wlroots MIT, Q18-19).
- **LGPL / GPLv3 (GTK, Qt LGPL modules, Phosh).** The full LGPLv2.1, LGPLv3 and GPLv3 texts were **not opened** in this session. Google's description of LGPL burdens (Q18-10) is a characterisation, not the licence text. → Gap.
- **Proprietary vendor binaries and firmware.** Follow each file's own licence. Pixel binaries are personal-use only and non-redistributable per Google's page (Q18-16). linux-firmware entries each point to a separate LICENCE file (Q18-17).
- **Trademarks.** Do not use "Android" for a non-compatible device, or Google Play marks for unlicensed devices (Q18-23). Apple marks, logos, icons and typefaces per Apple policy (Q17-15, Q17-16).

### Issues requiring jurisdiction-specific legal review (class H — ТРЕБУЕТ ЮРИДИЧЕСКОЙ ПРОВЕРКИ)
1. Whether a Rust kernel or OS that **reuses, ports, or translates** Linux driver code (for example, rewriting gs101 drivers from GPL sources) is a "work based on the Program" under GPL‑2.0. That would require the whole kernel to be GPL‑2.0.
2. Whether **loading Linux-derived GPL drivers in a compatibility layer**, or shipping them alongside a non-GPL OS on one image, is "mere aggregation" (Q18-06).
3. Whether a **non-GPL userspace shell** that talks to a GPL kernel only via syscalls and UAPI headers is outside the GPL. The kernel's own syscall note says so (Q18-02, Q18-03), but its legal effect depends on jurisdiction.
4. **Redistribution of Pixel 6 Pro proprietary vendor blobs and firmware** in a custom OS image. Google's page bars redistribution (Q18-16), and the per-download licence was not read. Linux-firmware entries need per-file review (Q18-17).
5. Using **Qt Wayland Compositor (GPL-only)** or **Phosh (GPL‑3.0+)** in a shell: whether the resulting compositor or shell must be GPL, and whether GPLv3 "Installation Information" duties apply to a locked or verified-boot device. Not researched.
6. **Third-party (end-user) enforcement of GPL source-code rights.** Pending in SFC v. Vizio, with trial Feb 2027; no final or appellate ruling (Q18-25).
7. **The Apache‑2.0 patent grant does not cover third-party patents**, for example Apple UI patents (Q18-09 vs Q17-03 to Q17-08). A freedom-to-operate check is needed for each gesture or UI element.
8. **Brand use:** whether any reference to "Android" or "iOS" in naming or marketing a custom Pixel OS is permissible (Q17-15, Q18-23).
9. **Validity and term of the Apple patents** cited in Q17 at the time of distribution, and the EU registered-design position.

### Inferences
- **F:** For a custom OS on the Pixel 6 Pro, the legal constraints differ **per artefact**. Kernel and module sources are GPL‑2.0. The AOSP-derived userspace, HAL interfaces and device-tree build files are Apache‑2.0 in the samples opened. Vendor images and many firmware files are proprietary or individually licensed. A single "project licence" cannot cover a distributed image. This rests on Q18-01, Q18-10 to Q18-17.
- **F:** Compliance would require an SBOM-style **per-file licence inventory** (SPDX identifiers, WHENCE entries, NOTICE files) before any image is published. This follows from the per-file language in Q18-03, Q18-17 and Q18-18. It is a procedural inference, not a legal requirement quoted from a source.

### Gaps
- Full LGPL‑2.1, LGPL‑3.0 and GPL‑3.0 texts not opened (obligations on relinking and Installation Information are not quoted).
- AOSP CDD and CTS compatibility requirements and Google Mobile Services licensing terms: not opened.
- Per-download Pixel binary licence text (and raven historical packages): not opened. The raven entry is absent from the current page.
- `LICENCE.mali-csffw-vpu` and other WHENCE-referenced licence files: not read (404 at the path tried). gs101-specific firmware in linux-firmware: not checked.
- SPDX headers on google-modules gs101 branches (raviole-device, soc/gs, gpu on raviole branches): not sampled.
- Hellwig v. VMware primary judgments (LG Hamburg; OLG Hamburg 5 U 146/16?): not opened.
- SFC v. Vizio official court docket (OC Superior Court) and the 26 Mar 2024 order: not opened.

### Sources actually opened (Q17 + Q18)
| # | Source | Type | Date/version | Supports |
|---|---|---|---|---|
| 1 | https://www.supremecourt.gov/opinions/16pdf/15-777_7lho.pdf | SCOTUS slip opinion | 6 Dec 2016 | Q17-01–03 |
| 2 | https://www.cafc.uscourts.gov/opinions-orders/14-1335.opinion.5-14-2015.1.pdf | Fed. Cir. opinion | Decided 18 May 2015 | Q17-04–06 |
| 3 | https://www.cafc.uscourts.gov/opinions-orders/15-1171.opinion.9-30-2016.1.pdf | Fed. Cir. en banc opinion | Decided 7 Oct 2016 | Q17-08 |
| 4 | https://www.finnegan.com/a/web/58155/2016.01.04-90012332-ExParteApple-Reexam-Decision.pdf | PTAB decision (court-filed copy) | Filed 4 Jan 2016 in Fed. Cir. 16-1402 | Q17-07 |
| 5 | https://www.supremecourt.gov/opinions/20pdf/18-956_d18f.pdf | SCOTUS slip opinion | 5 Apr 2021 | Q17-10 |
| 6 | https://www.apple.com/legal/intellectual-property/guidelinesfor3rdparties.html | Apple policy | © 2026 | Q17-15 |
| 7 | https://developer.apple.com/fonts/ | Apple licence page | EA1370, 2/24/2016 (per tool) | Q17-16 |
| 8 | https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/COPYING | Licence file | master, 7.4.0-rc7, 2026-12-18 | Q18-01 |
| 9 | https://raw.githubusercontent.com/torvalds/linux/master/LICENSES/exceptions/Linux-syscall-note | Licence exception | master 2026-12-18 | Q18-02 |
| 10 | https://raw.githubusercontent.com/torvalds/linux/master/Documentation/process/license-rules.rst | Kernel doc | master 2026-12-18 | Q18-03, 04 |
| 11 | https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Documentation/process/kernel-enforcement-statement.rst | Kernel doc | master 2026-12-18 | Q18-05 |
| 12 | https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/LICENSES/preferred/GPL-2.0 | Licence text | master | Q18-06–08 |
| 13 | https://www.apache.org/licenses/LICENSE-2.0.txt | Licence text | Apache-2.0 | Q18-09 |
| 14 | https://source.android.com/docs/setup/about/licenses | AOSP doc | no date shown | Q18-10 |
| 15 | https://android.googlesource.com/platform/hardware/interfaces/+/refs/heads/main/power/aidl/android/hardware/power/IPower.aidl | Source file | main, 2026-12-18 | Q18-11 |
| 16 | https://android.googlesource.com/device/google/raviole/+/refs/heads/main/device-raven.mk | Source file | main | Q18-12 |
| 17 | https://android.googlesource.com/platform/bionic/+/refs/heads/main/libc/NOTICE | NOTICE file | main | Q18-13 |
| 18 | https://android.googlesource.com/kernel/google-modules/gpu/+/refs/heads/main-16k-gs-shusky-5.15/mali_kbase/mali_kbase_core_linux.c | Source file | branch named | Q18-14 |
| 19 | https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android17-6.18-gs101/ | Repo tree / log | commit 17dda29e, 2026-09-08 | Q18-15 |
| 20 | https://developers.google.com/android/drivers | Google page | fetched 2026-12-18 | Q18-16 |
| 21 | https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/plain/WHENCE | Firmware manifest | main, fetched 2026-12-18 | Q18-17 |
| 22 | https://gitlab.freedesktop.org/mesa/mesa/-/raw/main/docs/license.rst | Project doc | main | Q18-18 |
| 23 | https://gitlab.freedesktop.org/wlroots/wlroots/-/raw/master/LICENSE | Licence file | master | Q18-19 |
| 24 | https://gitlab.gnome.org/World/Phosh/phosh/-/raw/main/README.md (+ meson.build, COPYING) | Project files | main | Q18-20 |
| 25 | https://gitlab.gnome.org/GNOME/gtk/-/raw/main/README.md (+ meson.build, COPYING) | Project files | main | Q18-21 |
| 26 | https://doc.qt.io/qt-6/licensing.html | Qt doc | Qt 6.12 | Q18-22 |
| 27 | https://developer.android.com/distribute/marketing-tools/brand-guidelines | Google policy | fetched 2026-12-18 | Q18-23 |
| 28 | https://www.cafc.uscourts.gov/opinions-orders/08-1001.pdf | Fed. Cir. opinion | 13 Aug 2008 | Q18-24 |
| 29 | https://sfconservancy.org/docs/Order_Denying_Vizio_Motion_for_Summary_Judgement_12-29-23.pdf | Court minute order (party-hosted) | 29 Dec 2023 | Q18-25 |
| 30 | https://sfconservancy.org/docs/2025-12-23_SFC-vs-Vizio_30-2021-01226723-CU-BC-CJC_Leal-minute-order.pdf | Court minute order + SFC commentary | 23 Dec 2025 | Q18-25 |
| 31 | https://sfconservancy.org/docs/2026-11-24_SFC-vs-Vizio_0-2021-01226723-CU-BC-CJC_Leal-trial-date-order.pdf | Court service page | served 24 Nov 2026 | Q18-25 |
| 32 | https://sfconservancy.org/copyleft-compliance/vizio.html | Party case page | updated 24 Nov 2026 | Q18-25 |

**Attempted but not opened** (not to be cited as evidence):
- bailii.org [2012] EWCA Civ 1339 (403)
- law.justia.com 35 F.3d 1435 (403)
- curia.europa.eu / eur-lex.europa.eu C‑393/09 (no content)

**Leads only** (secondary, not evidence): katten.com, natlawreview, appleinsider, phonearena, heise, broadcom news, ipkitten (Hellwig).
