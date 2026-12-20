# Track 2, part 1: Pixel 6 Pro boot chain, what can be replaced, and how boot time is measured

Reference date 2026-12-20. Language: English (working notes; the report is in Russian). Evidence classes A–H as in MASTER_RESEARCH_PROMPT §6. Track 1 ledger IDs (Q5-xx, Q6-xx) refer to `research_notes/Rust ОС для Pixel 6 Pro/q05-06_uart_bootchain.md` and are not re-derived here.

## Takeaway

- **Replaceable boundary.** Everything up to and including ABL (the LK-based `pixel_loader`) is signed Google code. Our code starts at the payload ABL loads from `boot` + `vendor_boot` (header v4, DTB inside `vendor_boot`) (Q6-07…Q6-09, Q6-18, Q6-21). Stages before LK (BootROM, BL1, BL2, EL3 monitor, GSA, Titan M2) are not publicly documented (Q6-21: НЕ НАЙДЕНО).
- **Our time budget starts only after a fixed cost we cannot remove:**
  - the bootloader's own time, which Android exposes per stage in `ro.boot.boottime` (T2-B03);
  - with an unlocked bootloader, an ORANGE warning screen that the AOSP reference boot flow dismisses "after ten seconds", on every boot (T2-B05).
  A locked stock Pixel boots green and shows no screen. **An end-to-end "power-on to UI" race against stock Android therefore starts with a ~10 s handicap, if Pixel follows the reference flow.** Pixel's actual delay is ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ.
- **Real levers inside our boundary:**
  - kernel image size and compression, which the bootloader must read and decompress (stage `KL`, kernel load, is reported separately);
  - kernel init;
  - driver probe ordering and parallelism;
  - userspace start.

  Google's own measured wins on the original Pixel give the order of magnitude of each lever (T2-B01, T2-B02).
- **Instruments for the stock baseline exist on the device:** `ro.boot.boottime`, `bootstat`, bootchart, systrace (T2-B03, T2-B04). Whether each runs without root on a user build is ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ.

## Evidence ledger

| ID | Claim | Evidence (verbatim where quoted) | Source | Date/version | Class | Limitations |
|---|---|---|---|---|---|---|
| T2-B01 | Google measured boot-time savings per component on Google Pixel / Pixel XL (Android 8.0 era). | "Saved 1.6s by removing UART log"; "Saved 0.4s by changing to LZ4 from GZIP" (bootloader); "Saved 0.3s by removing unused kernel configs and reducing driver size"; "Saved 0.3s with dm-verity prefetch optimization"; "Saved 0.15s to remove unnecessary wait/test in driver"; "Saved 2s on normal boot" (I/O tuning); "Saved 1.5s by paralleling init commands"; "Saved 0.25s by starting zygote early". Also "on a Google Pixel, about 1.2GB of data is read on boot". | [Optimize boot times](https://source.android.com/docs/core/perf/boot-times) | Last updated 2026-10-09 | A (Google's measurements, on the 2016 Pixel) | Not Pixel 6. The figures show how big each lever is; they are not a baseline for raven. |
| T2-B02 | Kernel-side guidance with stated savings ranges. | "Switching to LZ4 should give 500ms to 1000ms faster boot time." "Reducing logging can save about 100 - 300ms". "Enabling asynchronous probing can save about 100 - 500ms on boot times depending on your hardware/drivers." Async probing is not free: "the time it takes to fork a thread and kick off the probe might be as high as the time it takes to probe the device." Probe cpufreq early: "The faster the CPU, the faster the boot." Slow probes: "Devices that are connected through a slow bus such as I2C, devices that do firmware loading in their probe function, and devices that do a lot of hardware initialization". | [Boot time optimization (kernel)](https://source.android.com/docs/core/architecture/kernel/boot-time-opt) | Last updated 2026-12-16 | A (guidance) / B (ranges, no device named) | Ranges are generic. They are not measurements on GS101. |
| T2-B03 | Android exposes bootloader stage timings in `ro.boot.boottime` ("stage1:time1,...,stageN:timeN", ms). `bootstat` records the stage names `1BLE`, `1BLL`, `KL`, `2BLE`, `2BLL`, `SW` and a total. **`SW` is excluded from the "absolute boot time"**, and the property "is not reported on all devices". | `bootstat.cpp`: `// |ro.boot.boottime| is of the form 'stage1:time1,...,stageN:timeN', // where timeN is in milliseconds.`; `// ro.boot.boottime is not reported on all devices.`; event names `boottime.bootloader.1BLE` … `boottime.bootloader.SW`; `GetAbsoluteBootTime`: `if (timing.first.compare("SW") != 0) { bootloader_time_ms += timing.second; }` | [bootstat.cpp](https://android.googlesource.com/platform/system/core/+/refs/heads/main/bootstat/bootstat.cpp); [bootstat README](https://android.googlesource.com/platform/system/core/+/refs/heads/main/bootstat/README.md) | main, 2026-12-20 | A (code) | The stage-name meanings are not defined in the file. "KL" = kernel load and "SW" = time waiting on a screen are **inferences from naming and from SW's exclusion** (F). Whether Pixel 6 Pro populates `ro.boot.boottime` is ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ. |
| T2-B04 | Tools named by Google for boot analysis. | bootchart (`adb shell 'touch /data/bootchart/enabled'`, `adb reboot`, then `grab-bootchart.sh`); systrace during boot; `system/extras/boottime_tools/bootanalyze/bootanalyze.py` "Measures boot time with a breakdown of important steps in the boot process." init logs slow commands: "init: Command 'wait_for_coldboot_done' … took 585.012ms" | [Optimize boot times](https://source.android.com/docs/core/perf/boot-times) | 2026-10-09 | A | Several tools need root or userdebug builds. Availability on a retail user build is ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ. |
| T2-B05 | AOSP reference boot flow: an UNLOCKED device shows an ORANGE screen on every boot, dismissed after ten seconds. A LOCKED device with a custom root of trust shows a YELLOW screen, also dismissed after ten seconds. A device with no issues proceeds "without displaying anything". | "Show an ORANGE screen on every boot if the device is UNLOCKED. The ORANGE screen is dismissed after ten seconds and the device continues booting." "The YELLOW screen is dismissed after ten seconds". "If the device doesn't have any issues, then proceed without displaying anything." | [Boot flow](https://source.android.com/docs/security/features/verifiedboot/boot-flow) | Last updated 2026-12-16 | A (reference spec) | This is the *recommended* flow, not a Pixel 6 trace. The actual duration on raven is ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ. Whether the time appears as `SW` in `ro.boot.boottime` is F/G. |
| T2-B06 | Pixel 10 / Pixel Fold module-loading improvement through parallel module loading in init ("Performance Mode"). | "30% reduction in loading time on the Pixel 10" and "25% reduction on 'Pixel Fold'"; the article warns that this is "only referring to one specific part of the boot process". Gerrit changes 3534701 and 3534702. | [9to5Google, 2025-03-21](https://9to5google.com/2025/03/21/google-pixel-10-aosp-android-boot-time-improvement/) → [AOSP change 3534701](https://android-review.googlesource.com/c/platform/system/core/+/3534701) | 2025-03-21 | B (secondary summary; the Gerrit text was not opened) | ⟨перепроверить⟩ the numbers against the Gerrit commit message. Not Pixel 6. |
| T2-B07 | The downstream board overlay for raven DVT declares `board_id = <0x20204>`, `board_rev = <0x010000>`, model "Raven DVT". The AoC audio config uses `aoc-board-id = <0x20202>`. | `gs101-raven.dtso`; `gs101-raven-audio.dtsi` | [raviole-device android16-6.12-gs101](https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/arch/arm64/boot/dts/google/), branch head a51d41a7 (2026-07-01) | 2026-07-01 | A (DT source) | Which overlay a retail raven actually matches is ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ (UART log line "DTBO match: id …", Q6-10). This partly resolves the track 1 gap "raven board-id НЕИЗВЕСТНО". |
| T2-B08 | Boot-relevant constraints carried from track 1. | The bootloader crashes without `/chosen/bootargs`. A recent bootloader is needed with upstream DT. `deferred_probe_timeout=60` is needed, otherwise "The UART and USB drivers then fail to probe with -ETIMEDOUT, leaving no console and no adb." | Q6-19, Q6-20 | 2026 | A/B | `deferred_probe_timeout=60` is a Linux-specific workaround. It shows that probe ordering is already a practical problem on GS101 (F). |

## What a custom OS can and cannot change (F, from the ledger)

| Stage | Who controls it | Can we change it? | Lever |
|---|---|---|---|
| BootROM → BL1/BL2 → EL3 → GSA/Titan M2 | Google/Samsung, signed | No | None. Undocumented (Q6-21). |
| ABL (`pixel_loader`): AVB, DTBO merge, kernel load | Google, signed | No (only inputs) | Smaller and faster-to-decompress `boot.img` (stage `KL`, T2-B03, T2-B01 LZ4). Avoid DTBO merge work by erasing `dtbo` (Linaro practice, Q6-18), with brick caveats (Q6-05). |
| Warning screen (ORANGE/YELLOW) | ABL | No, except by pressing power to *pause* | ~10 s per the reference flow (T2-B05). Relocking with `avb_custom_key` gives YELLOW, also 10 s. Locked green boot is reserved for Google-signed images. |
| Kernel entry → init | Us | Yes | Image size, initcall/probe order, async probe, deferring non-boot devices, early cpufreq (T2-B02). |
| Userspace → first frame → interactive UI | Us | Yes | Service graph, lazy start, display path (simplefb today, a DRM driver later). |

## Measurement procedures for the stock baseline (to be run by the device owner; nothing was run in this research)

Each step is read-only on the stock system. Results are ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ until recorded.

1. `adb shell getprop ro.boot.boottime`. If populated, it gives per-stage bootloader ms (T2-B03).
2. `adb shell getprop | grep boottime`. This gives `ro.boottime.init*` and per-service `ro.boottime.<svc>` (the property names come from bootstat.cpp's list: `ro.boottime.init`, `ro.boottime.init.first_stage`, `ro.boottime.init.selinux`).
3. `adb logcat -b events -d | grep boot_progress`. This gives framework boot milestones. That these events exist on the retail build is G.
4. `adb shell bootstat -p`. May require root (G).
5. A wall-clock cross-check: film the screen at ≥120 fps from power-press to lock screen, 10 cold boots and 10 warm reboots. This is the only method independent of software instrumentation.
6. Energy: needs an external power monitor on the battery terminals. A software-only estimate from `dumpsys batterystats` is not a substitute for a boot-energy measurement (F).

## Gaps

- Pre-ABL stages and their timings: НЕ НАЙДЕНО (not public).
- Raven's real `ro.boot.boottime` contents, warning-screen duration, and whether `fastboot boot` (RAM boot) changes the warning flow: G.
- No published per-stage boot timing for Pixel 6 / 6 Pro was found. Search: AOSP docs, the bootstat source, and a web search for "Pixel 6 boot time measurement" (results were reviews without methodology, or other Pixels): E.
