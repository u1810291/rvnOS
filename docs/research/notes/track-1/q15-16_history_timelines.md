# Q15–Q16: Historical mobile OS outcomes and hardware-enablement timelines (evidence notes)

Research cutoff: 18 December 2026. Language: English (project names, quotes and URLs verbatim).
Evidence classes follow ../../prompts/track-1-platform-survey-prompt.md §6 (A = confirmed primary; B = single source; C = partial; D = conflicting; E = not found; F = inference; G = needs device testing; H = legal).
"Opened" means the page/document text was actually retrieved during this session. Items backed only by a search-engine snippet are explicitly flagged **[snippet only]** and must not be cited as verified without re-opening.

Important context discovered during research: **postmarketOS was renamed "Nura" on 2026-09-27** and its domain moved to nura.eco. `postmarketos.org` now returns `301 → https://nura.eco/` (checked 2026-12-18 with `curl -I`). Old postmarketos.org blog URLs resolve to the same paths on nura.eco. Wiki is now wiki.nura.eco.

---

## Q15 — Historical mobile operating systems (Firefox OS, Ubuntu Touch, Windows Phone, Tizen, Sailfish OS)

### Takeaway
The five projects ended (or continued) in materially different ways: Firefox OS = vendor withdrawal from carrier-sold smartphones (Dec 2015), then end of all commercial development (July 2016) and code removal from mozilla-central; Ubuntu Touch = Canonical ended investment (April 2017) but the OS continues as a community/non-profit project (UBports, still releasing in 2026); Windows Phone/10 Mobile = officially "not a focus" (2017) and end of support 10 Dec 2019, preceded by a documented $7.5B Phone Hardware impairment in FY2015 citing missed sales/revenue goals; Tizen = phones (Z-series, India-first, entry-level) faded without a located official discontinuation notice, watches merged into Wear OS (May 2021), Tizen continues on TVs; Sailfish OS = never exited — Jolla went through a court-ordered restructuring driven (per Jolla) by Russian ownership issues (2023) and launched a new Jolla Phone with Sailfish OS 5 in Dec 2025. Primary sources give stated reasons (UX not competitive, market/community reception, low app-developer incentive due to small user base, ownership/structure), but none supports a single universal cause.

### Cited Findings

#### Research matrix (Q15)

| Sub-question | Best primary source located | Date | Finding | Status |
|---|---|---|---|---|
| Firefox OS original goals/target market | Mozilla press release "Mozilla Announces Global Expansion for Firefox OS" | 2013-02-24 | Operator-led, emerging-markets, HTML5/open-web apps; Snapdragon devices from Alcatel/LG/ZTE (Huawei later) | A |
| Firefox OS smartphone exit | Ari Jaaksi, Mozilla blog "Firefox OS Pivot to Connected Devices" | 2015-12-09 | Stop building/shipping smartphones through carrier partners | A |
| Firefox OS stated reason ("best user experience") | Only in press reports quoting Jaaksi at Mozlando | 2015-12-08 | Not found in the Mozilla blog text retrieved | E (primary) |
| Firefox OS end of all commercial development | Jaaksi & Bryant, mozilla.dev.fxos announcement | 2016-09-27 | Commercial dev stopped end of July 2016; B2G code to be removed from mozilla-central | A/C |
| Ubuntu phone goals | Jane Silber, ubuntu.com blog | 2013-01-02 | Single OS across devices; HTML5 + QML native apps; single store; phones targeted before end-2013 | A |
| Ubuntu end of phone/convergence investment | Mark Shuttleworth, ubuntu.com blog | 2017-04-05 | End investment in Unity8/phone/convergence; reasons: community saw "fragmentation not innovation", industry reluctance, focus on revenue areas | A |
| Ubuntu Touch continuation | UBports blog | 2019-04-12; 2026-05-07 | Foundation approved in Berlin (2019); 24.04-1.3 released (May 2026) | A |
| Windows 10 Mobile end of support | Microsoft Learn lifecycle announcement | orig. 2018-12-21 | End of support 2019-12-10; 1709 last release | A |
| Nokia/Phone Hardware write-down | Microsoft FY2015 Form 10-K (SEC EDGAR) | FY ended 2015-06-30 | $5.1B goodwill + $2.2B intangibles impairment ($7.5B goodwill and asset impairment total); up to 7,800 positions | A |
| Insider statement (Belfiore) | Tweets 2017-10-08 (social media, via Engadget) | 2017-10-08 | "building new features/hw aren't the focus" | B (social media) |
| Tizen phones | Samsung Newsroom (Z1, Z4) | 2015-01-14; 2017-05-12 | India-first, low-cost Tizen phones | B [snippet only] |
| Tizen watches → Wear OS | Google blog (Bjorn Kilburn) | 2021-05-18 | "bringing the best of Wear and Tizen into a single, unified platform" | A |
| Tizen on TVs | Samsung Newsroom IFA 2024 | 2024 | Tizen OS upgrades up to 7 years for TVs | B [snippet only] |
| Jolla restructuring | Jolla press release (PDF) | 2023-11-27 | Court-approved restructuring; business sold to entity of former management | A |
| Jolla Phone 2025 | Jolla press release (PDF) | 2025-12-08 | Sailfish OS 5; 2,000-unit minimum reached in <48 h; deliveries H1 2026 | A (company claim) |

#### Evidence ledger (Q15)

| ID | Claim | Evidence (verbatim where possible) | Primary source | Date | Class | Limitations |
|---|---|---|---|---|---|---|
| Q15-01 | Firefox OS launched as operator-backed, open-web smartphone platform with emerging-market emphasis | "Firefox OS smartphones are the first built entirely to open Web standards, enabling every feature to be developed as an HTML5 application"; operator quote: "especially in emerging markets"; 17 named operators + Telstra; Alcatel (TCL), LG, ZTE, Huawei later; Qualcomm Snapdragon; first markets Brazil, Colombia, Hungary, Mexico, Montenegro, Poland, Serbia, Spain, Venezuela | https://blog.mozilla.org/press/2013/02/firefox-os-expansion/ | 2013-02-24 | A | Press release = stated intentions, not outcomes |
| Q15-02 | Mozilla stopped building/shipping Firefox OS smartphones through carriers | "We will make space for this exploration by stopping our work to build and ship smartphones through carrier partners"; pivot to "connected devices" "as an open source project" | https://blog.mozilla.org/en/mozilla/firefox-os-pivot-to-connected-devices/ (also https://blog.mozilla.org/press/2015/12/firefox-os-pivot-to-connected-devices/) | 2015-12-09 (Ari Jaaksi) | A | The blog text retrieved gives no quantitative reason |
| Q15-03 | Stated reason "weren't able to offer the best user experience possible" | Quote appears only in press coverage of Mozlando (e.g., Engadget/eWeek/TNW, 2015-12-08) | Not found in Mozilla-hosted text retrieved | 2015-12-08 | E (as primary); B via press | Quote attributed to Jaaksi by press; primary transcript not located |
| Q15-04 | Connected Devices next steps; B2G stays open source | "Boot to Gecko (b2g) has been and will continue to be an open source operating system open to contribution." Projects: SmartTV (Panasonic), FoxLink, Vaani | https://blog.mozilla.org/futurereleases/2016/02/04/next-steps-for-connected-devices/ | 2016-02-04 (Ari Jaaksi) | A | — |
| Q15-05 | Mozilla ended all commercial Firefox OS development (end July 2016) and removed B2G code from mozilla-central | "as of the end of July 2016 have stopped all commercial development on Firefox OS"; Firefox OS TV to be "run by our commercial partner"; need to "remove all B2G-related code from mozilla-central" to enable "substantial new architectural changes in Gecko" | https://groups.google.com/g/mozilla.dev.fxos/c/FoAwifahNPY/m/my-groups (Ari Jaaksi & David Bryant) | 2016-09-27 | A (core quotes); C for "2.6 was final Mozilla release" (paraphrase from fetch summary, not verbatim-verified) | Retrieved via automated summary of the Google Groups page; re-verify exact wording before quoting at length |
| Q15-06 | Ubuntu phone original vision: convergence, HTML5 + QML native apps, single store | "we are able to use a single underlying OS across all the devices"; "Developers can re-purpose web applications for the phone"; "new QML-based Ubuntu SDK"; "Build once and upload once to the same single store, the Ubuntu Software Centre"; "aim to releasing phones before the end of 2013" | https://ubuntu.com/blog/2013/01/02/its-official-ubuntu-now-fits-phones | 2013-01-02 (Jane Silber) | A | "Superphone / entry-level" segment wording appears in a search snippet of a sister post (blog.ubuntu.com/2013/01/02/ubuntu-comes-to-the-phone-...) which was not opened → [snippet only] |
| Q15-07 | Canonical ended investment in Unity8, phone and convergence | "In the community, our efforts were seen fragmentation not innovation"; industry "better the devil you know"; focus on areas with "communities, customers, revenue and growth"; "markets, and community, ultimately decide which products grow and which disappear"; "personally, a very difficult decision"; GNOME default for 18.04 LTS | https://ubuntu.com/blog/growing-ubuntu-for-cloud-and-iot-rather-than-phone-and-convergence | 2017-04-05 (Mark Shuttleworth) | A (insider statement) | Text retrieved does not explicitly describe phone end-of-life logistics |
| Q15-08 | UBports continued Ubuntu Touch; foundation approved in Berlin | Timeline in post: 2017-04-05 Canonical discontinued Ubuntu Touch/Unity 8; 2017-06-28 UBports board began foundation process; "the local government in Berlin" accepted the request | https://ubports.com/blog/ubports-news-1/it-s-official-the-ubports-foundation-is-ready-for-launch-52 | 2019-04-12 | A | Foundation's staffing/budget not established here |
| Q15-09 | Ubuntu Touch still actively released in 2026 | "Ubuntu Touch 24.04-1.3" maintenance release; devices on 20.04 OTA-11 or earlier must update to OTA-12 first; 24.04-2.0 goal = newer QtWebEngine; storage constraint for Qt5+Qt6 on some devices; UBports = "a global non-profit" | https://ubports.com/blog/ubports-news-1/ubuntu-touch-24-04-1-3-release-and-updates-on-ubuntu-touch-24-04-2-0-3996 | 2026-05-07 | A | 24.04-2.0 actual release (mid-2026) known only from Phoronix snippet [snippet only]; 20.04 OTA-12 date (planned 2026-02-19) from GitLab tracking-issue snippet [snippet only] |
| Q15-10 | Windows 10 Mobile end of support | "Windows 10 Mobile, version 1709 (released October 2017) is the last release of Windows 10 Mobile and Microsoft will end support on December 10, 2019." Applies to Windows 10 Mobile and Mobile Enterprise | https://learn.microsoft.com/en-us/lifecycle/announcements/windows-10-mobile-end-of-support | Originally published 2018-12-21 (page updated 2022-06-16) | A | Lumia 640/640 XL 1703 EoS 2019-06-11 and "move to a supported Android or iOS device" are from search snippets of support.microsoft.com pages [snippet only] |
| Q15-11 | Microsoft FY2015 Phone Hardware impairment and restructuring | "we recorded a goodwill impairment charge of $5.1 billion, reducing Phone Hardware's goodwill from $5.4 billion to $116 million … as well as an impairment charge of $2.2 billion related to the write-down of Phone Hardware intangible assets"; "$7.5 billion of goodwill and asset impairment charges related to Phone Hardware"; "eliminate up to 7,800 positions in fiscal year 2016, primarily in our Phone Hardware business"; restructuring charges $780M for that plan; NDS acquired 2014-04-25 | https://www.sec.gov/Archives/edgar/data/789019/000119312515272806/d918813d10k.htm (Form 10-K, FY ended 2015-06-30) | FY2015 10-K (filing date not recorded) | A | The brief's "~$7.6B" is not what the 10-K states: the 10-K says $7.5B (goodwill $5.1B + intangibles $2.2B + other asset write-downs) |
| Q15-12 | Microsoft's own stated reason for the impairment | "In the second half of fiscal year 2015, Phone Hardware did not meet its sales volume and revenue goals, and the mix of units sold had lower margins than planned. These results, along with changes in the competitive marketplace and an evaluation of business priorities, led to a shift in strategic direction and reduced future revenue and profitability expectations" | same 10-K, Note on Goodwill | FY2015 | A (company-stated, audited filing) | Explains the impairment, not "why Windows Phone failed" generally |
| Q15-13 | Joe Belfiore (Microsoft CVP) said new features/hardware no longer a focus; cited app-developer economics | Tweet 1: "Of course we'll continue to support the platform.. bug fixes, security updates, etc. But building new features/hw aren't the focus." (https://twitter.com/joebelfiore/status/917071399541391360). Tweet 2 (paraphrased by Engadget): user base "too low for most companies to invest"; other coverage quotes "tried VERY HARD to incent app devs" (https://twitter.com/joebelfiore/status/917071857370595328) | **Social media post by person directly involved**, retrieved via Engadget article https://www.engadget.com/2017/10/08/microsoft-exec-says-windows-10-mobile-is-no-longer-a-focus/ | 2017-10-08 | B (insider, social media; tweets not opened directly) | Exact text of tweet 2 not verbatim-verified |
| Q15-14 | Tizen phones: Samsung Z1, first Tizen phone, India, low price | Launch 2015-01-14, INR 5,700; positioned for first-time smartphone buyers | https://news.samsung.com/global/samsung-unveils-the-samsung-z1-the-first-tizen-powered-smartphone-for-indian-consumers | 2015-01-14 | B [snippet only — page fetch timed out twice] | Must re-open |
| Q15-15 | Samsung Z4 (Tizen 3.0) announced; India first market | Announced 2017-05-12; sale in India from 2017-05-19, INR 5,790; showcased at Tizen Developer Conference 2017 | https://news.samsung.com/global/samsung-delivers-a-faster-smarter-and-simpler-user-experience-with-the-samsung-z4 | 2017-05-12 | B [snippet only — fetch timed out] | Must re-open |
| Q15-16 | Samsung watch platform merged into Wear OS | "Now, we're bringing the best of Wear and Tizen into a single, unified platform." | https://blog.google/products/wear-os/wear-io21/ (Bjorn Kilburn, GM Wear OS) | 2021-05-18 | A | Galaxy Watch4 as first "Wear OS Powered by Samsung" device only via Samsung newsroom snippets [snippet only] |
| Q15-17 | Tizen continues on Samsung TVs with up to 7 years of OS upgrades | IFA 2024 newsroom: Tizen OS upgrades for seven years for 2024 AI TVs; applies to products from 2023 | https://news.samsung.com/us/ifa-2024-samsung-showcases-power-of-ai-products-create-connected-world-for-all/ | 2024 (IFA) | B [snippet only — fetch timed out] | Must re-open |
| Q15-18 | No official Samsung statement ending Tizen smartphones was located | Searched news.samsung.com / tizen.org via WebSearch for Z-series and Tizen phone announcements | — | — | E | Absence in a limited search ≠ absence of a statement |
| Q15-19 | Jolla restructuring cause and outcome (company account) | "Russian ownership in Jolla's group structure became an immediate issue for employees and customers due to the Ukraine war, eventually leading the company to a corporate restructuring program starting in spring 2023. On November 24, 2023 the Pirkanmaa District Court decided on the restructuring program and obligated a complete sale of the business to another company."; new company "will continue developing and selling the Sailfish OS"; "over 10 million euros in funding" (Antti Saarnio); automotive business spun into Seafarix | https://jolla.com/content/uploads/2023/11/Former_leadership_buys_Jolla_Business_Pressrelease_271123_.pdf | 2023-11-27 | A (company statement) | The new entity name "Jollyboys Ltd" appears only in a forum snippet [snippet only]; funding claim is company-asserted |
| Q15-20 | Jolla Phone (2025) launch and pre-order traction (company claim) | "the minimum pre-order target of 2,000 units was reached in under 48 hours, and by Monday morning, orders had surpassed 2,500 units"; runs "Sailfish OS 5"; Android apps via "AppSupport"; second batch of 2,000 at €549, €99 deposit; "Deliveries begin in the first half of 2026"; EU, UK, Norway, Switzerland; MediaTek 5G platform, 12 GB/256 GB; final assembly Salo, Finland; "Jolla is a Finnish technology company founded in 2011 by former Nokia engineers building on the MeeGo operating system… Jolla launched its first smartphone in 2013." | https://jolla.com/content/uploads/2025/12/Jolla_Phone_Press_Release_8-12-2025_FINAL_EN.pdf (redirects to oldws.jolla.com; text extracted locally with PDFKit) | 2025-12-08 | A (that Jolla claims it); B for the figures | First-batch price €499 only in secondary press (GSMArena/Notebookcheck) [snippet only]; actual 2026 deliveries NOT verified |

#### Per-project timeline tables (Q15)

**Firefox OS (Mozilla)**

| Date | Event | Source | Class |
|---|---|---|---|
| 2013-02-24 | MWC press release: 18 operators, Alcatel/LG/ZTE/Huawei, Snapdragon, 9 first markets | Q15-01 | A |
| 2015-12-08/09 | Stop smartphones via carrier channels; pivot to Connected Devices | Q15-02/03 | A / E(reason) |
| 2016-02-04 | Connected Devices next steps; B2G remains open source | Q15-04 | A |
| end of July 2016 | All commercial Firefox OS development stopped | Q15-05 | A |
| 2016-09-27 | Announcement: B2G code to be removed from mozilla-central; TV to partner | Q15-05 | A |

Classification: commercial discontinuation by the vendor (smartphones 2015, all commercial work 2016) + handoff of code to community. Market-failure framing exists only in press/secondary reports.

**Ubuntu Touch (Canonical → UBports)**

| Date | Event | Source | Class |
|---|---|---|---|
| 2013-01-02 | Ubuntu for phones announced (convergence, HTML5/QML, single store) | Q15-06 | A |
| 2017-04-05 | Shuttleworth ends investment in Unity8/phone/convergence | Q15-07 | A |
| 2017-06-28 | UBports board begins foundation process | Q15-08 | A |
| 2019-04-12 | UBports Foundation approved (Berlin) | Q15-08 | A |
| 2026-05-07 | Ubuntu Touch 24.04-1.3 released | Q15-09 | A |
| mid-2026 | 24.04-2.0 released | Phoronix snippet | B [snippet only] |

Classification: reduced investment / commercial withdrawal by Canonical; continued community maintenance.

**Windows Phone / Windows 10 Mobile (Microsoft)**

| Date | Event | Source | Class |
|---|---|---|---|
| 2014-04-25 | Microsoft acquires substantially all of Nokia Devices & Services (NDS) | Q15-11 (10-K) | A |
| FY2015 Q4 (by 2015-06-30) | $7.5B Phone Hardware goodwill/asset impairment; up to 7,800 positions plan (June 2015) | Q15-11/12 | A |
| 2017-10 (Oct) | Windows 10 Mobile 1709 = last release | Q15-10 | A |
| 2017-10-08 | Belfiore: new features/hardware "aren't the focus" | Q15-13 | B (social media) |
| 2018-12-21 | End-of-support announcement published | Q15-10 | A |
| 2019-12-10 | End of support for all Windows 10 Mobile | Q15-10 | A |

Classification: market under-performance (company-stated: missed sales/revenue goals) → strategic shift → stagnation ("not the focus") → formal end of support.

**Tizen (Samsung)**

| Date | Event | Source | Class |
|---|---|---|---|
| 2015-01-14 | Samsung Z1 (first Tizen phone), India | Q15-14 | B [snippet] |
| 2017-05-12 | Samsung Z4 (Tizen 3.0), India first | Q15-15 | B [snippet] |
| 2021-05-18 | Wear + Tizen unified platform (Google I/O) | Q15-16 | A |
| 2024 (IFA) | Tizen TV OS upgrades up to 7 years | Q15-17 | B [snippet] |

Classification: phones — stagnation/no successor located (no official end notice found, E); wearables — platform consolidation into Wear OS; TVs — continued maintenance.

**Sailfish OS (Jolla)**

| Date | Event | Source | Class |
|---|---|---|---|
| 2011 | Jolla founded by former Nokia engineers building on MeeGo (company self-description) | Q15-20 | B |
| 2013 | First Jolla smartphone (company self-description) | Q15-20 | B |
| spring 2023 | Creditor-initiated restructuring (Pirkanmaa District Court) | Q15-19 | A |
| 2023-11-24 | Court approves restructuring; business sale required | Q15-19 | A |
| 2023-11-27 | Former management buys business; Seafarix spun off | Q15-19 | A |
| 2025-12-05/08 | New Jolla Phone (Sailfish OS 5); 2,000 pre-order minimum reached | Q15-20 | A (claim) |
| H1 2026 | Planned deliveries | Q15-20 | E (delivery not verified) |

Classification: continued (commercial niche) maintenance with corporate restructuring; not a discontinuation.

### Inferences
- F: The vendor-side primary sources fall into three different categories of stated cause: product/UX competitiveness (Mozilla, reported via press), ecosystem/market reception (Shuttleworth; Belfiore on developer incentives), and financial under-performance (Microsoft 10-K). Jolla's stated crisis cause is ownership/geopolitics, not market rejection. This supports the brief's warning against a single cause — each project's stated reasons differ, and they are statements by the companies, not independent post-mortems.
- F: For three of five (Ubuntu Touch, Sailfish OS, Tizen-on-TV) the OS code base continued after the mobile-phone commercial retreat, so "failed" is inaccurate as a blanket label; the accurate wording is per-segment (phone commercial exit vs. continued maintenance).
- F (relevance to the parent project): Belfiore's statement and Shuttleworth's "fragmentation" remark both point to app-ecosystem/third-party incentive as a recurring obstacle for new phone OSes; this is an inference from two insider statements, not a measured result.

### Gaps
- Windows Phone original goals/target market (2010 Windows Phone 7 launch materials) — not researched in this session (E).
- Primary-source text of Jaaksi's "best user experience" quote (Mozlando talk/video) — not located (E).
- Samsung Z1/Z4/IFA-2024 pages: fetches timed out; findings rely on search snippets — must re-open news.samsung.com pages.
- No official Samsung statement ending Tizen smartphones located (E).
- Sailfish OS 5.x release dates in 2025, and whether the 2025 Jolla Phone actually shipped in 2026 — not verified (E).
- Independent post-mortems (e.g., Mozilla wiki "Smartphone Transition" page was blocked by an Anubis anti-bot page) — not retrieved.
- Market-share figures for any of the five — not collected (not required by primary-evidence scope; avoid citing analyst numbers without the original report).

---

## Q16 — Timelines, teams and daily-driver milestones (postmarketOS/Nura, Asahi Linux, comparables)

### Takeaway
postmarketOS (now Nura) started publicly on 2017-05-26 with an explicit "Not usable for most people yet!" disclaimer; its first stable-channel release was the v20.05 beta (announced 2020-05-31). Even in Dec 2026 its maintainers describe releases as "geared mainly towards Linux enthusiasts", the "main" category has been empty since v24.12, and the first maintainer-defined path to daily-drivable devices (three SM7325 reference devices, ≥5-person teams) was only launched on 2026-09-29. Asahi Linux kicked off at the start of 2021, shipped an alpha on 2022-03-18 (no GPU acceleration; maintainers noted users were already daily-driving M1 Macs), shipped GPU drivers in Dec 2022, conformant OpenGL ES 3.1 (Aug 2023), OpenGL 4.6/ES 3.2 (Feb 2024), conformant Vulkan 1.3 (June 2024, unreleased to users at that time), Fedora Asahi Remix flagship (Aug 2023), leadership changed to a 7-person group in Feb 2025, and M3 support was merged into the installer on 2026-09-06 (no GPU/full DCP yet). For Pixel 6 (GS101), initial upstream device tree first appears in Linux v6.8 (absent in v6.7), and on Nura the Pixel 6 Pro is a "testing" port with most features broken.

### Cited Findings

#### Research matrix (Q16)

| Project/device | Start | First boot/bring-up | First meaningful function | First "usable" release (maintainer wording) | Daily-driver claim | Team (documented) |
|---|---|---|---|---|---|---|
| postmarketOS/Nura | 2017-05-26 (intro post) | Booting on old Android devices by 2017 (100-days post) | 2020: calls with audio on MSM8916 (close-to-mainline) | v20.05 "first beta release" (2020-05-31) — "very rough" | No project-wide claim; 2026-09-29 launches reference-device effort to reach it; individual users self-report on wiki | Assembly: 31 members (team page, Dec 2026); device "main" teams ≥5 people target |
| PinePhone (pmOS CE) | — | Mainline from start | Calls/SMS/data/Wi-Fi parts present (2020-06-15) | "beta state… too many bugs" | No; demoted main→community (v24.12) → testing (v26.12) | — |
| OnePlus 6 (SDM845, Nura) | Initial MR pmaports!1221 (date not verified) | — | Wiki (Dec 2026): GPU, audio, Bluetooth work; calls/SMS/data partial | community category | Only user self-reports on wiki | Not documented here |
| Asahi Linux | "officially kicked off at the beginning of the year" 2021 | m1n1 boot flow documented 2021-03-11 report | Alpha 2022-03-18 (Wi-Fi, USB, NVMe, display fb, keyboard, touchpad, battery) | Alpha "for developers and power users" | Alpha post: "Quite a few people are already daily driving these machines" (users, M1) | 7-person leadership from 2025-02-13 |
| Pixel 6 / GS101 upstream | Patch series v1 2023-10-05 (Linaro) | DT in mainline v6.8 | — | — | — | — |
| Librem 5 (Purism) | — | Aspen batch planned 2019-09-24 | — | — | — | — |

#### Evidence ledger (Q16)

| ID | Claim | Evidence | Primary source | Date | Class | Limitations |
|---|---|---|---|---|---|---|
| Q16-01 | postmarketOS public start; goal of a 10-year lifecycle; not usable yet | Title "Aiming for a 10 year life-cycle for smartphones"; "(Not usable for most people yet!)"; Alpine-based, one device package per phone; avoids Android build system and Android userspace | https://nura.eco/blog/2017/05/26/intro/ (formerly postmarketos.org/blog/2017/05/26/intro/) | 2017-05-26 | A | — |
| Q16-02 | At 100 days, only for hackers; telephony not working | "At this point our OS is only suitable for fellow hackers who enjoy using the command-line… Telephony or other typical smartphone tasks are not working yet." | https://nura.eco/blog/2017/09/03/100-days-of-postmarketos/ | 2017-09-03 | A | — |
| Q16-03 | First stable-channel release = v20.05 beta; "booting" ≠ functional; categorisation started | "This marks the first beta release v20.05 of postmarketOS. It's a very rough one"; "We have over 200 booting devices now. Yes, booting is the operative word, with most of these ports you get more of a Raspberry Pi alternative than a functional phone experience"; "Currently the only device in the main category is the QEMU virtual device"; highlight "phone calls working on MSM8916 with audio!" | https://nura.eco/blog/2020/05/31/three-years/ | 2020-05-31 | A | v20.05 described as beta, not daily-driver |
| Q16-04 | Team/funding data points (2020) — do not treat as team size | "@ollieparanoid will be able to work full time on postmarketOS for the rest of the year" (NLnet NGI0 PET Fund); "259 contributors in pmaports.git (git shortlog …)" | same as Q16-03 | 2020-05-31 | A (as reported) | 259 = all-time commit authors, explicitly not core team |
| Q16-05 | PinePhone postmarketOS Community Edition: beta, not reasonable UX | "postmarketOS is in beta state. The parts to have basic smartphone functionality with phone calls, SMS, mobile data, Wi-Fi, and a touch friendly UI are there… But as of writing, there are too many bugs to provide a reasonable user experience."; $150; pre-orders early July 2020; ships Phosh, FDE via on-device installer | https://nura.eco/blog/2020/06/15/pinephone-postmarketos-community-edition/ | 2020-06-15 | A | — |
| Q16-06 | v24.12 removed PinePhone and Librem 5 from "main" (main emptied) | "The PinePhone and Librem 5 were in the main category, but we have decided to move them to community with this release… the Librem 5 did not receive much testing… PinePhone images unfortunately did not boot in edge… fast battery drain for the PinePhone" | https://nura.eco/blog/2024/12/23/v24.12-release/ | 2024-12-23 | A | — |
| Q16-07 | New "main" category definition and reference-device program toward daily-drivable phones | "We have shown that running mainline Linux on your phone is a real possibility for highly invested Linux enthusiasts. Now how do we get from there to making it usable for everybody else"; "The 'main' category was emptied with the v24.12 release"; requirements: UEFI boot, upstream kernels with minimal patches, generic device package; phone features "calls, SMS, mobile data, Wi-Fi, audio, battery charging, Bluetooth and camera"; "each device must have a team of maintainers that consists of at least 5 people"; initial candidates Fairphone 5, Motorola Edge 30, Radxa Dragon Q6A (all SM7325); "Most of the work done in Nura is volunteer-based… we cannot really promise ETAs" | https://nura.eco/blog/2026/09/29/road-to-main-category/ (Pablo and Oliver) | 2026-09-29 | A | Target/process, not achieved status |
| Q16-08 | Project renamed to Nura | "the new name of the operating system formerly known postmarketOS has been announced… this project is known as Nura!"; trademark filed; domain nura.eco | https://nura.eco/blog/2026/09/27/nura-rename/ | 2026-09-27 | A | — |
| Q16-09 | Latest release status (research cutoff day) | "This release is geared mainly towards Linux enthusiasts… if you expect Android or iOS levels of polish, then this is not for you yet."; community category includes OnePlus 6, OnePlus 6T, Google Pixel 3A/3A XL, Fairphone 4, Librem 5, PinePhone Pro, Xiaomi Poco F1, Samsung Galaxy S9, etc.; "154 devices in the testing category"; "The PinePhone was moved from community in v26.06 to testing in v26.12 as its kernel was too old" | https://nura.eco/blog/2026/12/18/v26.12-release/ | 2026-12-18 | A | No device in "main" listed |
| Q16-10 | Team structure (documented) | "Members of The Assembly (previously TCs and CCs)… The assembly currently has 31 members" | https://nura.eco/team/ | retrieved 2026-12-18 (no page date) | A | Assembly ≠ all contributors; no employment info |
| Q16-11 | OnePlus 6 (SDM845) feature status on Nura | Category community; close-to-mainline yes; kernel 7.1_rc1-6; Works: flashing, storage, battery, screen, touch, 3D accel, audio, Bluetooth, NFC, FDE; Partial: camera, Wi-Fi, GPS, calls, SMS, mobile data; Broken: USB OTG, fingerprint; "Call audio should work with the pipewire audio server since the v26.06 stable release" | https://wiki.nura.eco/wiki/OnePlus_6_(oneplus-enchilada) | retrieved 2026-12-18 (wiki, community-edited) | B | Wiki is user-editable; "daily driver" notes in the owners list are self-reports of individual users (e.g., "daily driver, available for testing"; another: "Waiting for fingerprint support and stable calling to daily drive") — not a maintainer claim |
| Q16-12 | Pixel 6 Pro (google-raven) on Nura = testing; most hardware broken | Category testing; kernel package linux-postmarketos-gs101, 7.3_rc6-0; Works: flashing, USB networking, internal storage, touchscreen; Partial: screen; Broken: battery, 3D accel, audio, camera, Wi-Fi, Bluetooth, GPS, NFC, calls/SMS/data, sensors | https://wiki.nura.eco/wiki/Google_Pixel_6_Pro_(google-raven) | retrieved 2026-12-18 | B | Community wiki; requires device verification (G) |
| Q16-13 | GS101/Pixel 6 device tree first in mainline Linux v6.8 | `arch/arm64/boot/dts/exynos/google/gs101-oriole.dts` returns HTTP 200 at tag v6.8 and 404 at tag v6.7 on git.kernel.org (torvalds/linux) | https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/arch/arm64/boot/dts/exynos/google/gs101-oriole.dts?h=v6.8 | checked 2026-12-18 | A (file presence) | Presence of DT ≠ usable phone; Pixel 6 Pro (raven) DT not checked here |
| Q16-14 | GS101 upstream patch series initiated by Linaro | "[PATCH 00/21] Add minimal Tensor/GS101 SoC support and Oriole/Pixel6 board", Peter Griffin (Linaro); lore message-id 20231005155618.700312-1-peter.griffin@linaro.org | https://lore.kernel.org/linux-arm-kernel/20231005155618.700312-1-peter.griffin@linaro.org/ | 2023-10-05 | C (from search result + message-id; lore page not opened) | Re-open lore to confirm |
| Q16-15 | Asahi Linux start | "The Asahi Linux project officially kicked off at the beginning of the year [2021], but at that time we were all waiting for… support for the kmutil configure-boot command" | https://asahilinux.org/2021/03/progress-report-january-february-2021/ (marcan) | 2021-03-11 | A | Patreon launch date (late 2020) not verified |
| Q16-16 | Asahi alpha release: what worked / didn't; users daily-driving | Supports M1/M1 Pro/M1 Max (not Mac Studio); works: Wi-Fi, USB, NVMe, built-in display (framebuffer only), keyboard, touchpad, battery, cpufreq, lid; not working: DisplayPort, Thunderbolt, HDMI on MacBooks, Bluetooth, GPU acceleration, video codec acceleration, sleep; "software rendering is surprisingly usable"; "Quite a few people are already daily driving these machines in this state"; audience "developers and power users" | https://asahilinux.org/2022/03/asahi-linux-alpha-release/ (marcan) | 2022-03-18 | A | Daily-driving statement refers to users, with framebuffer-only graphics, on laptops/desktops (no modem/telephony domain) |
| Q16-17 | First public Apple GPU driver (alpha) | "first public Apple Silicon GPU driver release… work-in-progress OpenGL 2.1 and OpenGL ES 2.0"; "We've been working hard over the past two years"; "have not yet passed the OpenGL (ES) conformance tests" | https://asahilinux.org/2022/12/gpu-drivers-now-in-asahi-linux/ (Asahi Lina) | 2022-12-07 | A | — |
| Q16-18 | Fedora Asahi Remix named flagship | "The new Asahi Linux flagship distribution will be Fedora Asahi Remix!… not quite ready to call this a release yet. We aim to officially release… by the end of August 2023" | https://asahilinux.org/2023/08/fedora-asahi-remix/ (marcan) | 2023-08-02 | A | Actual release date not verified in this session |
| Q16-19 | Conformant OpenGL ES 3.1 (M1/M2 families) | "Conformant OpenGL® ES 3.1 drivers are now available for M1- and M2-family GPUs… the world's only conformant OpenGL ES 3.1 implementation for M1- and M2-family graphics hardware" | https://asahilinux.org/2023/08/first-conformant-m1-gpu-driver/ (Alyssa Rosenzweig) | 2023-08-22 | A (Khronos listing referenced but not opened) | — |
| Q16-20 | Conformant OpenGL 4.6 / ES 3.2 | "with our release of full OpenGL® 4.6 and OpenGL® ES 3.2"; "The official list of conformant drivers now includes our OpenGL 4.6 and ES 3.2" | https://asahilinux.org/2024/02/conformant-gl46-on-the-m1/ | 2024-02-14 | A | — |
| Q16-21 | Conformant Vulkan 1.3 ("Honeykrisp") | "the first conformant Vulkan® for Apple hardware on any operating system, implementing the full 1.3 spec"; "Honeykrisp is not yet released for end users" | https://asahilinux.org/2024/06/vk13-on-the-m1-in-1-month/ | 2024-06-05 | A | Conformance ≠ user release on that date |
| Q16-22 | Leadership change: founder resigns; 7-person group | "we announce the resignation of Asahi Linux founder Hector Martin (marcan)"; seven people share decisions: Alyssa Rosenzweig, chaos_princess, Davide Cavalca, Neal Gompa, James Calligeros, Janne Grunau, Sven Peter; "a large project cannot rest on a single person's shoulders" | https://asahilinux.org/2025/02/passing-the-torch/ | 2025-02-13 (as published) | A | — |
| Q16-23 | Founder's own stated reasons (insider statement) | Burnout ("I miss having free time…"), user demands, upstreaming "an incredibly frustrating experience", donations "kept slowly decreasing" with peak "the very first month or two", harassment in 2024 | https://marcan.st/2025/02/resigning-as-asahi-linux-project-lead/ | 2025-02-14 (as retrieved) | B (personal statement; contested claims about third parties should not be repeated as fact) | Quotes obtained via automated summary; re-verify verbatim before quoting |
| Q16-24 | M3 support merged into installer; scope | "support for M3 series machines has now been merged into the installer"; webcam, mics, USB, AV1 decode, Wi-Fi, Bluetooth work; "The only major exceptions remain full DCP support and the GPU"; sleep not working; HDMI disabled; Mac Studio (M3 Ultra) unsupported; "2026-09-15 Update: Expert mode is no longer required" | https://asahilinux.org/2026/09/m2-episode-1/ (James Calligeros) | 2026-09-06 | A | M4/M5 status not checked; docs feature-support page not opened |
| Q16-25 | Librem 5 planned shipping batches | Aspen 2019-09-24→10-22 … Dogwood, Evergreen (Q2 2020, delayed to mid-August), Fir (Q4 2020); author Todd Weaver | https://puri.sm/posts/librem-5-shipping-announcement/ | 2019-09-05 (with later delay notes) | A (plan) | First mass-production (Evergreen) shipment 2020-11-17 only via search snippet [snippet only] |

#### Per-project timeline tables (Q16)

**postmarketOS → Nura**

| Date | Milestone | Kind | ID |
|---|---|---|---|
| 2017-05-26 | Public introduction; "Not usable for most people yet!" | project start | Q16-01 |
| 2017-09-03 | Only for command-line hackers; telephony not working | status | Q16-02 |
| 2020-05-31 | v20.05 = first (beta) stable-channel release; >200 booting devices; only QEMU in main; MSM8916 calls with audio | first release / first meaningful phone function | Q16-03 |
| 2020-06-15 | PinePhone pmOS CE announced (beta; "too many bugs") | first preinstalled hardware | Q16-05 |
| 2024-12-23 | v24.12: PinePhone, Librem 5 demoted; main emptied | regression in category | Q16-06 |
| 2026-09-27 | Renamed Nura | governance | Q16-08 |
| 2026-09-29 | New "main" rules; reference-device teams (FP5, Moto Edge 30, Radxa Q6A) | path to daily driver | Q16-07 |
| 2026-12-18 | v26.12: "geared mainly towards Linux enthusiasts"; PinePhone → testing | status at cutoff | Q16-09 |

**Asahi Linux (Apple Silicon Macs)**

| Date | Milestone | Kind | ID |
|---|---|---|---|
| early 2021 | Project "officially kicked off" | start | Q16-15 |
| 2021-03-11 | First progress report: boot chain documented, m1n1 bridging to DT/U-Boot | bring-up | Q16-15 |
| 2022-03-18 | Alpha release (M1, framebuffer only, no GPU) | first release ("developers and power users") | Q16-16 |
| 2022-12-07 | First GPU driver (alpha, GL 2.1/ES 2.0) | GPU | Q16-17 |
| 2023-08-02 | Fedora Asahi Remix announced as flagship | distro | Q16-18 |
| 2023-08-22 | Conformant OpenGL ES 3.1 | GPU conformance | Q16-19 |
| 2024-02-14 | Conformant OpenGL 4.6 / ES 3.2 | GPU conformance | Q16-20 |
| 2024-06-05 | Conformant Vulkan 1.3 (not yet released to users) | GPU conformance | Q16-21 |
| 2025-02-13/14 | Founder resigns; 7-person leadership | team | Q16-22/23 |
| 2026-09-06 | M3 support in installer (no GPU, no full DCP, no sleep) | new SoC generation | Q16-24 |

Elapsed-time observations (dates only, verified): Asahi start (early 2021) → alpha (2022-03-18) ≈ 14 months; → first GPU driver (2022-12-07) ≈ 23 months; → conformant GL ES 3.1 ≈ 31–32 months. postmarketOS start (2017-05-26) → first beta stable release (2020-05-31) = 3 years; as of 2026-12-18 (≈9.5 years) the project still has no device in "main" and calls its release "geared mainly towards Linux enthusiasts".

**Pixel 6 (GS101) mainline (comparable for the parent project)**

| Date | Milestone | ID |
|---|---|---|
| 2023-10-05 | Linaro (Peter Griffin) posts GS101/Oriole minimal support series | Q16-14 (C) |
| Linux v6.8 | gs101-oriole.dts present (absent in v6.7) | Q16-13 (A) |
| 2026-12-18 | Nura Pixel 6 Pro port: testing; Wi-Fi/GPU/audio/modem/battery broken | Q16-12 (B) |

**Librem 5 / PinePhone**

| Date | Milestone | ID |
|---|---|---|
| 2019-09-05 | Purism publishes batch plan (Aspen from 2019-09-24 … Evergreen, Fir) | Q16-25 |
| 2020-06-15 | PinePhone pmOS CE (pre-orders early July 2020) | Q16-05 |
| 2024-12-23 | Both demoted from pmOS "main" | Q16-06 |
| 2026-12-18 | Librem 5 & PinePhone Pro in community; PinePhone in testing | Q16-09 |

### Inferences
- F: In both projects, "first boot" and "first release" are separated from anything maintainers call broadly usable by years. postmarketOS's own 2020 wording ("booting is the operative word") and 2026 wording ("geared mainly towards Linux enthusiasts") show that even ~9.5 years in, maintainers do not claim daily-driver status for any device category as a whole. The 2026 reference-device program sets a ≥5-person maintainer team per device as the target for reaching that state — a documented staffing benchmark from the project itself, relevant to a single-developer plan.
- F: Asahi's "daily driving" statement (2022) concerns laptops where telephony, modem and power-constrained suspend matter less; it should not be transferred to phones. M3 support (2026) arrived ~5.5 years after project start and still lacks GPU and full display controller support, showing each new SoC generation repeats a large part of the enablement work.
- F: For GS101, the mainline device tree (v6.8) plus a Nura "testing" port with Wi-Fi, GPU, audio, modem and battery broken (Dec 2026 wiki) indicates the Pixel 6 Pro is at roughly the "boots with storage/touch/USB networking" stage in community Linux — compare this with Q1 kernel-level evidence before concluding (G).

### Gaps
- postmarketOS: exact date of the first boot of any device and the OnePlus 6 initial MR (pmaports!1221) date — not retrieved (E). Exact v20.05 final (non-beta) date and the "v20.05.1" (2021-01-22 per URL) details not opened.
- Nura "core team" size over time (2017–2025) — only the current Assembly count (31) is documented here; historic TC/CC membership counts not retrieved (E). Do not infer from contributor counts.
- Asahi: Patreon launch date (late 2020), first upstream M1 support kernel version, docs feature-support page for M1/M2/M3/M4 — not opened (E). Fedora Asahi Remix actual release date (end Aug 2023 target) not verified.
- SDM845/OnePlus 6 mainlining history (Linaro / community timeline), Pixel 3a, Mobian, Droidian, Ubuntu Touch device-port milestones — not researched in this session (E).
- PinePhone BraveHeart (late 2019/Jan 2020) dates from pine64.org — not opened (E). Librem 5 Evergreen first shipment (2020-11-17) — [snippet only].
- Marcan's resignation post: quotes came via automated summary; verbatim verification needed. Dates differ by one day between asahilinux.org (2025-02-13) and marcan.st (2025-02-14) as published.

#### Sources actually opened (text retrieved this session)
- https://ubuntu.com/blog/growing-ubuntu-for-cloud-and-iot-rather-than-phone-and-convergence
- https://ubuntu.com/blog/2013/01/02/its-official-ubuntu-now-fits-phones
- https://ubports.com/blog/ubports-news-1/it-s-official-the-ubports-foundation-is-ready-for-launch-52
- https://ubports.com/blog/ubports-news-1/ubuntu-touch-24-04-1-3-release-and-updates-on-ubuntu-touch-24-04-2-0-3996
- https://blog.mozilla.org/press/2013/02/firefox-os-expansion/
- https://blog.mozilla.org/en/mozilla/firefox-os-pivot-to-connected-devices/
- https://blog.mozilla.org/press/2015/12/firefox-os-pivot-to-connected-devices/
- https://blog.mozilla.org/futurereleases/2016/02/04/next-steps-for-connected-devices/
- https://groups.google.com/g/mozilla.dev.fxos/c/FoAwifahNPY/m/my-groups
- https://learn.microsoft.com/en-us/lifecycle/announcements/windows-10-mobile-end-of-support
- https://www.sec.gov/Archives/edgar/data/789019/000119312515272806/d918813d10k.htm
- https://www.engadget.com/2017/10/08/microsoft-exec-says-windows-10-mobile-is-no-longer-a-focus/ (secondary; used only to locate Belfiore tweet URLs/text)
- https://blog.google/products/wear-os/wear-io21/
- https://jolla.com/content/uploads/2023/11/Former_leadership_buys_Jolla_Business_Pressrelease_271123_.pdf
- https://jolla.com/content/uploads/2025/12/Jolla_Phone_Press_Release_8-12-2025_FINAL_EN.pdf
- https://nura.eco/blog/ ; /blog/2017/05/26/intro/ ; /blog/2017/09/03/100-days-of-postmarketos/ ; /blog/2020/05/31/three-years/ ; /blog/2020/06/15/pinephone-postmarketos-community-edition/ ; /blog/2024/12/23/v24.12-release/ ; /blog/2026/09/27/nura-rename/ ; /blog/2026/09/29/road-to-main-category/ ; /blog/2026/12/18/v26.12-release/ ; /team/
- https://wiki.nura.eco/wiki/OnePlus_6_(oneplus-enchilada) ; https://wiki.nura.eco/wiki/Google_Pixel_6_Pro_(google-raven)
- https://asahilinux.org/blog/ ; /2021/03/progress-report-january-february-2021/ ; /2022/03/asahi-linux-alpha-release/ ; /2022/12/gpu-drivers-now-in-asahi-linux/ ; /2023/08/fedora-asahi-remix/ ; /2023/08/first-conformant-m1-gpu-driver/ ; /2024/02/conformant-gl46-on-the-m1/ ; /2024/06/vk13-on-the-m1-in-1-month/ ; /2025/02/passing-the-torch/ ; /2026/09/m2-episode-1/
- https://marcan.st/2025/02/resigning-as-asahi-linux-project-lead/
- https://puri.sm/posts/librem-5-shipping-announcement/
- git.kernel.org plain-file checks for gs101-oriole.dts at v6.7 (404) and v6.8 (200)

Attempted but not retrieved: wiki.mozilla.org/Smartphone_Transition (Anubis block); news.samsung.com Z1, Z4 and IFA 2024 pages (timeouts); web.archive.org (blocked for the fetch tool); learn.microsoft.com/en-us/lifecycle/products/windows-10-mobile (404).
