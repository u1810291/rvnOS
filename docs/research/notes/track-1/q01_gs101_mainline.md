# Q1 — Mainline Linux support for Google Tensor GS101 (Pixel 6 / 6 Pro / 6a), per subsystem

Research date: **2026-12-18**. Researcher notes (evidence-ledger style). Language: English; labels per track-1-platform-survey-prompt §2 (НЕ ПОДТВЕРЖДЕНО / НЕ НАЙДЕНО / НЕИЗВЕСТНО / ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ); evidence classes A–H per §6.

## Takeaway

- Mainline (Linus's tree, **v7.4-rc7**, HEAD `21eda3ea57c561749b61dfd15776c6da0dd9dc74`, 2026-12-18) contains a **Pixel 6 Pro (raven) board DTS** (`gs101-raven.dts`, first released in **v6.15**) built on a shared `gs101-pixel-common.dtsi`. GS101 + Pixel 6 (oriole) first landed in **v6.8**.
- What is upstream is the "SoC plumbing" + boot-to-console set: clocks, pinctrl, UART, I2C/SPI/USI, watchdog, MCT, TRNG, OTP/chip-id, PMU/reboot/poweroff, ACPM firmware IPC + mailbox, S2MPG10/S2MPG11 PMICs (MFD, regulators, RTC, clk), CPU DVFS via ACPM clocks + OPP tables (cpufreq-dt), PSCI CPU idle, UFS storage, USB (DWC3 + USB3.1 DRD PHY) with MAX77759 TCPCI role/orientation switching (USB-PD disabled in DT), MAX77759 MFD/GPIO/NVMEM/charger/fuel gauge, and a **bootloader-inherited simple-framebuffer** (1440×3120 on raven).
- **Not upstream (НЕ НАЙДЕНО in v7.4-rc7):** real display controller (DECON/DPU/DSI/panel) driver, touchscreen, GPU node, PCIe controller, Wi-Fi, Bluetooth, cellular modem, camera, audio, power domains (series posted 2025–26, not merged). Thermal: ACPM-TMU **driver + binding landed in v7.4-rc1**, but **no TMU node in gs101.dtsi** → not wired for any board.
- Raven-specific functional evidence is thin: one Google engineer (William McVicker) reported USB/adb working on **his Pixel 6 Pro** in June 2024 while testing the USB PHY series; most Tested-by tags say "on gs101-oriole". Everything else on raven = **ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ**.
- Important limitation: the simple-framebuffer cover letter states that **the stock bootloader disables the DECON hardware trigger before jumping to Linux**, so framebuffer updates do not reach the panel without a workaround (Linaro used a Yocto BSP workaround; uniLoader suggested).

---

## 0. Method, scope, and access notes

- **Tree inspected:** `https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git` master. `Makefile`: `VERSION = 7`, `PATCHLEVEL = 4`, `SUBLEVEL = 0`, `EXTRAVERSION = -rc7`, `NAME = Baby Opossum Posse`. HEAD commit `21eda3ea57c561749b61dfd15776c6da0dd9dc74` "Merge tag 'drm-fixes-2026-12-16' of https://gitlab.freedesktop.org/drm/kernel", Linus Torvalds, 2026-12-18 10:02:07 -0800. Latest *final* release: **v7.3** (tags page; v7.4-rc1…rc7 follow). GitHub mirror `raw.githubusercontent.com/torvalds/linux/master/Makefile` also showed 7.4.0-rc7 at check time.
- **Elixir** (elixir.bootlin.com) indexed up to **v7.4-rc4** at check time; used for compatible→driver mapping (`/linux/v7.4-rc4/B/ident/<compatible>`) and compatible enumeration via `/acp?q=google%2Cgs101…&f=B&p=linux`.
- **First-release method:** fetched each file at tags v6.7 … v7.3, v7.4-rc1, v7.4-rc7 (git.kernel.org `plain/<path>?h=<tag>`, later `raw.githubusercontent.com/torvalds/linux/<tag>/<path>`) sequentially with HTTP-code checks, grepping for the given string. "first = vX" means present in vX and absent in the immediately preceding release tag. An earlier *parallel* run produced wrong (too-late) answers due to rate limiting; those are only used where marked "≤ vX (upper bound)".
- **Access problems (documented):** lore.kernel.org returned **HTTP 403** to curl; git.kernel.org became unreachable (curl status 000) partway through (also blocks linux-next and krzk/linux-samsung-soc checks); GitHub REST API hit its unauthenticated rate limit. Workarounds: GitHub `/commit/<sha>.patch` (full commit messages incl. trailers), raw.githubusercontent.com, lkml.iu.edu / lists.infradead.org / patchwork mbox / ratatoskr.run mail archives.
- Commit dates below are **author dates** from the commit header unless stated otherwise.

---

## 1. Research matrix

| # | Sub-question | Required evidence | Best primary source | Finding (short) | Status |
|---|---|---|---|---|---|
| 1.1 | Which DTS files exist; is raven in mainline? | tree listing + Makefile + first tag | git.kernel.org tree/plain | gs101.dtsi, gs101-pinctrl.dtsi/.h, gs101-pixel-common.dtsi, gs101-oriole.dts, gs101-raven.dts; no bluejay | A |
| 1.2 | When added? | per-tag probes + commits | plain?h=tag, GitHub .patch | oriole/gs101.dtsi v6.8; raven + pixel-common v6.15 (commits 825c4bfd5c52, 58dbafb73173) | A |
| 1.3 | Display | DT nodes, drivers, cover letters | gs101-*.dts, simplefb v4 cover | simple-framebuffer only (v6.15); DECON trigger caveat; cmu_dpu clocks only (v7.0); no DRM driver | A / E |
| 1.4 | Touchscreen | DT node / driver | pixel-common, elixir | no node | E |
| 1.5 | USB / Type-C | drivers, DT, test reports | dwc3-exynos, phy-exynos5-usbdrd, tcpci_maxim | in mainline; PD disabled; Pixel 6 Pro adb test (2024) | A / B |
| 1.6 | UFS | driver, DT, cover letter | ufs-exynos, phy-samsung-ufs | v6.10; "functional upstream for Pixel 6" | A (oriole) / G (raven) |
| 1.7 | GPU | DT node | gs101.dtsi | no GPU node (deep dive: Q3) | E |
| 1.8 | Modem / Wi-Fi / BT / camera / audio | DT nodes, compatibles | gs101.dtsi, pixel-common, elixir | none; no PCIe controller compatible | E |
| 1.9 | Clocks | driver + DT | clk-gs101.c | v6.8 (top/misc/apm) … cmu_dpu v7.0 | A |
| 1.10 | PMIC / regulators | drivers + DT | sec-acpm.c, s2mps11.c, max77759*.c | S2MPG10 MFD v6.16, regulators v7.0, DT v6.17/v7.1; MAX77759 family v6.16–v7.1 | A |
| 1.11 | PM: ACPM, mailbox, cpufreq, cpuidle, thermal, power domains | drivers + DT | exynos-acpm.c, clk-acpm.c, acpm-tmu.c, pmdomain | ACPM v6.15, DVFS v6.19, TMU driver v7.4-rc1 (no DT), PD not merged | A / E |
| 1.12 | Misc SoC (pinctrl, wdt, I2C/SPI, TRNG, OTP, reboot) | drivers + DT | various | all upstream | A |
| 1.13 | Defconfig | arm64 defconfig + Kconfig defaults | defconfig | most enabled (=y/=m or default ARCH_EXYNOS) | A |
| 1.14 | In-flight series 2025–2026 | lore/mirrors | lkml.iu.edu, ratatoskr | PD series v8 (Mar 2026, bindings dropped); MAX77759 charger merged; DPU clocks merged | B/C |
| 1.15 | 6 vs 6 Pro differences | commit messages | 862529843fb0, 58dbafb73173 | resolution, UWB, TCXO/NFC rails, battery capacity | A |
| 1.16 | Downstream | googlesource | android.googlesource.com | kernel/gs (android-gs-raviole-*), kernel/google-modules/* | A (existence only) |

---

## 2. Evidence ledger

Evidence classes: A confirmed primary; B single source; C partial; D conflicting; E not found (scope given); F inference; G needs device test.

### 2.1 Device tree / board support

| ID | Claim | Evidence (verbatim / location) | Source | Date/version | Class | Limitations |
|---|---|---|---|---|---|---|
| Q1-01 | Mainline google DTS directory contains exactly: Makefile, gs101-oriole.dts, gs101-pinctrl.dtsi, gs101-pinctrl.h, gs101-pixel-common.dtsi, gs101-raven.dts, gs101.dtsi | cgit tree listing (sizes 104, 965, 33106, 870, 22378, 786, 53181 B) | [tree](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/tree/arch/arm64/boot/dts/exynos/google) | v7.4-rc7, 2026-12-18 | A | — |
| Q1-02 | Both Pixel 6 and 6 Pro DTBs are built | `dtb-$(CONFIG_ARCH_EXYNOS) += \ gs101-oriole.dtb \ gs101-raven.dtb` | [Makefile](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/arch/arm64/boot/dts/exynos/google/Makefile) | v7.4-rc7 | A | — |
| Q1-03 | Raven DT identity | `model = "Raven"; compatible = "google,gs101-raven", "google,gs101";` `#include "gs101-pixel-common.dtsi"` | [gs101-raven.dts](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/arch/arm64/boot/dts/exynos/google/gs101-raven.dts) | v7.4-rc7 | A | — |
| Q1-04 | Raven board file first released in **v6.15** | plain `?h=v6.14` → 404; `?h=v6.15` → 200 | git.kernel.org plain endpoints | v6.15 | A | merge commit into Linus tree not recorded |
| Q1-05 | Raven commit `825c4bfd5c526b6fd18c8ad8503761143c90a142` | "Raven is Google's code name for Pixel 6 Pro… For now, the relevant difference here is the display resolution: 1440 x 3120 instead of 1080 x 2400." Reviewed-by: Peter Griffin; Link: lore …20250117-gs101-simplefb-v4-4…; applied by Krzysztof Kozlowski. **No Tested-by.** | [GitHub patch](https://github.com/torvalds/linux/commit/825c4bfd5c52.patch) | authored 2025-01-17 | A | no raven test recorded in commit |
| Q1-06 | Common DTSI split (`58dbafb73173`) | "In order to support Pixel 6 (Oriole), Pixel 6 Pro (Raven), Pixel 6a (Bluejay)… Raven has a larger display. There are other differences, like battery design capacity, etc." | [GitHub patch](https://github.com/torvalds/linux/commit/58dbafb73173.patch) | 2025-01-17 | A | — |
| Q1-07 | gs101.dtsi and gs101-oriole.dts first in **v6.8** | parallel probe: first tag v6.8; coordinator independently: absent v6.7, present v6.8; gs101-wdt string in gs101.dtsi: v6.7 absent → v6.8 present (sequential) | git.kernel.org plain | v6.8 | A | — |
| Q1-08 | Initial series = "Add minimal Tensor/GS101 SoC support and Oriole/Pixel6 board" (Peter Griffin, Linaro) | v2 cover on infradead, Nov 2023 | [linux-arm-kernel archive](https://lists.infradead.org/pipermail/linux-arm-kernel/2023-November/879058.html) (search result; title only inspected) | 2023-11 | B | cover text not opened by me |
| Q1-09 | No Pixel 6a (bluejay) DTS in mainline | absence from tree listing + Makefile | Q1-01/Q1-02 sources | v7.4-rc7 | E (scope: that directory, v7.4-rc7) | — |
| Q1-10 | Pixel 6 vs 6 Pro rail differences documented upstream | "only Pro has UWB; Pro uses l2m, not l14m, for TCXO; Pro uses bucka, not l31m, for NFC" | [862529843fb0.patch](https://github.com/torvalds/linux/commit/862529843fb0.patch) | 2026-02-10 | A | — |
| Q1-11 | Raven-only DT content: S2MPG11 `ldo4s` "vdd2_uwb" (2.5–3.3 V), `ldo14s` "vdd3_uwb" (1.6–1.95 V); framebuffer 1440×3120 | file content | gs101-raven.dts | v7.4-rc7 | A | — |

### 2.2 Display

| ID | Claim | Evidence | Source | Date/version | Class | Limitations |
|---|---|---|---|---|---|---|
| Q1-12 | Display output upstream = `simple-framebuffer` under `/chosen`, `memory-region = <&cont_splash_mem>`, supplies `vci-supply = <&s2mpg10_ldo22m>`, `vddi-supply = <&s2mpg11_bucka>`, comment "Use display framebuffer as setup by bootloader" | gs101-pixel-common.dtsi lines ~28–37 | [pixel-common](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/arch/arm64/boot/dts/exynos/google/gs101-pixel-common.dtsi) | v7.4-rc7 | A | generic simplefb/simpledrm, no panel control |
| Q1-13 | Raven framebuffer: `reg = <0x0 0xfac00000 (1440 * 3120 * 4)>`, `width = <1440>; height = <3120>; stride = <(1440 * 4)>; format = "a8r8g8b8"` | gs101-raven.dts | as Q1-03 | v7.4-rc7 | A | — |
| Q1-14 | simple-framebuffer first released v6.15 (pixel-common, simple-framebuffer string: v6.14 absent → v6.15 present) | sequential probe (GitHub raw tags) | raw.githubusercontent.com/torvalds/linux/v6.15/… | v6.15 | A | — |
| Q1-15 | **Stock bootloader breaks simplefb updates**: "The stock bootloader disables the decon hardware trigger before jumping to Linux, preventing framebuffer updates from reaching the display. We have added a work-around in our Yocto BSP layer for the time being (until a proper display exists upstream). An alternative might be to port and use uniLoader…" | simplefb v4 cover letter (André Draszik) | [lkml.iu.edu 2501.2/02386](https://lkml.iu.edu/hypermail/linux/kernel/2501.2/02386.html) | 2025-01-17 | A | workaround not upstream; affects raven as well (same series) – F |
| Q1-16 | Cover letter: series "enables simple framebuffer support on Google Pixel 6 and Pixel 6 Pro"; differences other than resolution "don't matter at this stage due to incomplete upstream support" | same | same | 2025-01-17 | A | — |
| Q1-17 | Only display-adjacent HW upstream: `google,gs101-cmu-dpu` clock controller and `google,gs101-dpu-sysreg` (commit `024d8f4aa359` "add cmu_dpu and sysreg_dpu dt nodes… It feeds some of the display IPs"); DT first v7.0; clk-gs101.c cmu-dpu first v7.0 | commit + probes | [024d8f4aa359.patch](https://github.com/torvalds/linux/commit/024d8f4aa359.patch) | 2026-01-13 / v7.0 | A | clocks only, no display pipeline |
| Q1-18 | No GS101 DECON/DPU/DSIM/panel DRM driver in mainline | elixir compatible enumeration of `google,gs101*` (all prefixes a–x) at v7.4-rc4 lists no decon/dpu (other than cmu-dpu, dpu-sysreg)/dsi compatible; gs101.dtsi/pixel-common have no such nodes; arm64 defconfig DRM_EXYNOS* entries are for Exynos5433/7 DECON | [elixir acp](https://elixir.bootlin.com/acp?q=google%2Cgs101-d&f=B&p=linux); defconfig | v7.4-rc4 / v7.4-rc7 | E | scope: compatibles with `google,gs101` prefix and DT; a driver matching a generic Samsung compatible would not show — none in DT either |
| Q1-19 | No in-flight upstream DRM display series for GS101 found | WebSearch "gs101 DECON display driver patch…", "gs101 DPU DRM driver upstream RFC 2026…" found only cmu_dpu clock series (ratatoskr "[PATCH v2 0/5] gs101: Add support for Display…" = DPU CMU clocks, Peter Griffin, Jan 2026) and unrelated Samsung panel drivers (OnePlus 6T etc.) | [ratatoskr thread](https://ratatoskr.run/linux-samsung-soc/2026/01/3363624/t) | 2026-01 | E | lore not directly searchable (403) |

### 2.3 Touchscreen

| ID | Claim | Evidence | Source | Class |
|---|---|---|---|---|
| Q1-20 | No touchscreen node in gs101.dtsi, gs101-pixel-common.dtsi, gs101-oriole.dts or gs101-raven.dts | grep for "touch" and listing of all compatibles in pixel-common: simple-framebuffer, gpio-keys, nvmem-reboot-mode, regulator-fixed, s2mpg10/11, atmel,24c08 (eeprom on hsi2c_8), max77759-tcpci, usb-c-connector, max77759-fg, max77759(+gpio,+nvmem) | DT files at v7.4-rc7 | E (scope: these 4 files, v7.4-rc7) |
| Q1-21 | Touch controller part numbers for 6 vs 6 Pro | not sourced in this research | — | НЕИЗВЕСТНО (downstream repos `kernel/google-modules/touch/*` exist, e.g. fts_touch, sec_touch, goodix_touch — which one raven uses not verified) |

### 2.4 USB / Type-C

| ID | Claim | Evidence | Source | Date/version | Class | Limitations |
|---|---|---|---|---|---|---|
| Q1-22 | USB controller: `google,gs101-dwusb3` glue + `snps,dwc3` child; driver `drivers/usb/dwc3/dwc3-exynos.c` | elixir: "Defined as a compatible in drivers/usb/dwc3/dwc3-exynos.c" (L219) | [elixir](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/google%2Cgs101-dwusb3) | v7.4-rc4 | A | — |
| Q1-23 | USB PHY: `google,gs101-usb31drd-phy` in `drivers/phy/samsung/phy-exynos5-usbdrd.c` (L2911) | elixir | [elixir](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/google%2Cgs101-usb31drd-phy) | — | A | — |
| Q1-24 | First releases: dwc3-exynos gs101 **v6.10**; phy gs101 **v6.11**; DT `usbdrd31_phy` **v6.10** | sequential probes | plain endpoints | — | A | DT in v6.10 before PHY driver in v6.11 (F: USB not functional in v6.10 alone) |
| Q1-25 | Original USB DTS series: "These patches enable USB in peripheral mode on Pixel 6. We can only support peripheral mode at this stage, as the MAX77759 TCPCI controller used on Pixel 6 to do the role selection doesn't have a(n upstream) Linux driver." Tested as CDC ECM Ethernet | "[PATCH v2 0/2] enable USB on Pixel 6 (Oriole)", 2024-04-29 | [patchwork mbox](https://patchwork.kernel.org/project/linux-samsung-soc/cover/20240429-usb-dts-gs101-v2-0-7c1797c9db80@linaro.org/mbox) | 2024-04-29 | A (historic) | superseded by later TCPCI work |
| Q1-26 | **Pixel 6 Pro test (USB):** William McVicker: "I tested this out on my Pixel 6 Pro. I verified the USB modules load and probe as expected. I also verified my device is detected via adb on my host machine. However, occasionally when I boot from RAM the device doesn't come up via adb… about 30% adb detection fail rate." lsmod shows dwc3_exynos, phy_exynos5_usbdrd, ufs_exynos, phy_exynos_ufs, i2c_exynos5, s3c2410_wdt | reply to "[PATCH v3 6/6] phy: exynos5-usbdrd: support Exynos USBDRD 3.1 combo phy (HS & SS)" | [lkml.iu.edu 2406.2/09368](https://lkml.iu.edu/hypermail/linux/kernel/2406.2/09368.html) | 2024-06-21 | B (single tester; Android userspace with adb; pre-dates raven DTS, so presumably oriole DT on raven – F) | not current kernel; 30 % flakiness from RAM boot |
| Q1-27 | Current DT: `&usbdrd31_dwc3 { dr_mode = "otg"; usb-role-switch; role-switch-default-mode = "peripheral"; maximum-speed = "super-speed-plus"; }`; PHY `orientation-switch;` with supplies all `<&reg_placeholder>` and comment "TODO: Update these once PMIC is implemented" | pixel-common | Q1-12 source | v7.4-rc7 | A | placeholder regulators |
| Q1-28 | Type-C: `maxim,max77759-tcpci`, fallback `maxim,max33359` at I2C 0x25 on hsi2c_12; driver `drivers/usb/typec/tcpm/tcpci_maxim_core.c` matches `maxim,max33359` (L587); no driver match for `maxim,max77759-tcpci` itself | DT + elixir | [elixir max33359](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/maxim%2Cmax33359) | v7.4-rc4 | A | — |
| Q1-29 | **USB-PD disabled in DT**: `/* Until bootloader is updated to set those two when console is enabled, we disable PD here. */ pd-disable; typec-power-opmode = "default";` | pixel-common | Q1-12 | v7.4-rc7 | A | power negotiation beyond default USB current not active |
| Q1-30 | TCPCI node first: gs101-oriole.dts v6.14, moved to pixel-common v6.15 | sequential probes | — | — | A | — |
| Q1-31 | `CONFIG_TYPEC_TCPCI_MAXIM` in arm64 defconfig since v6.14; `CONFIG_USB_DWC3=y`; `USB_DWC3_EXYNOS` default USB_DWC3; `PHY_EXYNOS5_USBDRD` default ARCH_EXYNOS | defconfig + Kconfig | [defconfig](https://raw.githubusercontent.com/torvalds/linux/master/arch/arm64/configs/defconfig), [dwc3 Kconfig](https://raw.githubusercontent.com/torvalds/linux/master/drivers/usb/dwc3/Kconfig) | 7.4-rc7 | A | — |
| Q1-32 | `hsi2c_12` has comment `/* TODO: add the devices once drivers exist */` | pixel-common | Q1-12 | v7.4-rc7 | A | — |

### 2.5 UFS storage

| ID | Claim | Evidence | Source | Date/version | Class | Limitations |
|---|---|---|---|---|---|---|
| Q1-33 | `google,gs101-ufs` → `drivers/ufs/host/ufs-exynos.c` (L2315); `google,gs101-ufs-phy` → `drivers/phy/samsung/phy-samsung-ufs.c` (L357) | elixir | [ufs](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/google%2Cgs101-ufs), [phy](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/google%2Cgs101-ufs-phy) | v7.4-rc4 | A | — |
| Q1-34 | First release v6.10 for both drivers and the DT node (each: v6.9 absent → v6.10 present) | sequential probes | plain endpoints | v6.10 | A | — |
| Q1-35 | "With this series, plus the phy, clock and dts changes UFS is functional upstream for Pixel 6. The SKhynix HN8T05BZGKX015 can be enumerated, partitions mounted etc." | "[PATCH v3 0/6] ufs-exynos support for Tensor GS101", Peter Griffin | [infradead archive](https://lists.infradead.org/pipermail/linux-arm-kernel/2024-April/924056.html) | 2024-04-26 | A (for Pixel 6) | Pixel 6 Pro not mentioned; storage part on raven not sourced |
| Q1-36 | Later gs101 UFS commits: WriteBooster/`gs101_ufs_drv_init()` (9cc4a4a57677), clock gating with hibern8 (cabc453ca6c3), "Put UFS device in reset on .suspend()" (cd4c0025069f), merge "ufs-exynos stability fixes for gs101" (8a65b75dc4b2, 2025-04-03); DT `dma-coherent` (4292564c71cf, 2025-06-30) | GitHub commit history page | [GitHub history](https://github.com/torvalds/linux/commits/master/drivers/ufs/host/ufs-exynos.c) | 2024-11 – 2025-06 | A | — |
| Q1-37 | DT: `&ufs_0 { vcc-supply = <&ufs_0_fixed_vcc_reg>; status = "okay"; }` (fixed regulator, not PMIC-controlled) | pixel-common | Q1-12 | v7.4-rc7 | A | — |
| Q1-38 | defconfig: `CONFIG_SCSI_UFS_EXYNOS=y`, `CONFIG_PHY_SAMSUNG_UFS=y` (present since ≤v6.7, i.e. pre-GS101) | defconfig probes | defconfig | — | A | — |

### 2.6 GPU, modem, Wi-Fi, Bluetooth, camera, audio

| ID | Claim | Evidence | Source | Class | Scope of negative search |
|---|---|---|---|---|---|
| Q1-39 | No GPU node in gs101.dtsi (only a "/* GPU */" comment on a regulator in pixel-common, line 196) | grep gpu/g3d/mali | gs101.dtsi, pixel-common v7.4-rc7 | E | DT files at v7.4-rc7; GPU driver status → Q3 researcher |
| Q1-40 | No PCIe controller for GS101 in mainline: no `google,gs101-pcie*` compatible; DT has only `CLK_DOUT_CMU_HSI2_PCIE` clock input to cmu_hsi2 and an S2MPG regulator named "vdd085_pcie0" | elixir acp for `google,gs101-p` returns peric0/peric1-sysreg, pinctrl, pmu, pmu-intr-gen only | [elixir acp](https://elixir.bootlin.com/acp?q=google%2Cgs101-p&f=B&p=linux) | E | elixir compatible index (all versions), DT v7.4-rc7 |
| Q1-41 | No Wi-Fi / Bluetooth / modem / camera / audio nodes or `google,gs101-*` compatibles for them | full compatible enumeration (prefixes a, b, c, d, e, f, g, h, i, l, m, o, p, r, s, t, u, w, x) | elixir acp | E | as above; Wi-Fi/BT would sit behind PCIe/UART per downstream (not verified here) |
| Q1-42 | `aoc_reserve: aoc@94000000` and `tpu_fw_reserved` reserved-memory exist but no AoC (audio/sensor DSP) driver node | gs101.dtsi lines 537–546 | gs101.dtsi | A (reservation only) / E (driver) | — |

### 2.7 Clocks

| ID | Claim | Evidence | Source | Date/version | Class |
|---|---|---|---|---|---|
| Q1-43 | `drivers/clk/samsung/clk-gs101.c`, binding `Documentation/devicetree/bindings/clock/google,gs101-clock.yaml`; compatibles cmu-top, cmu-apm, cmu-misc, cmu-hsi0, cmu-hsi2, cmu-peric0, cmu-peric1, cmu-dpu | elixir + DT | [elixir cmu-apm](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/google%2Cgs101-cmu-apm) | v7.4-rc4 | A |
| Q1-44 | clk-gs101.c first in v6.8 (v6.7 absent); initial commit `2c597bb7d66a` "clk: samsung: clk-gs101: Add cmu_top, cmu_misc and cmu_apm support" (Peter Griffin, 2023-12-12) | probe + cgit log | git.kernel.org | v6.8 | A |
| Q1-45 | cmu-hsi0 ≤ v6.10, cmu-hsi2 ≤ v6.11 (upper bounds, parallel probe); cmu-dpu v7.0 (sequential) | probes | — | — | C (hsi0/hsi2 exact tag not re-verified) |
| Q1-46 | cmu-top has no driver-match entry in elixir ("No definitions found") | elixir | [elixir cmu-top](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/google%2Cgs101-cmu-top) | — | C — F: likely registered via CLK_OF_DECLARE (not verified) |

### 2.8 PMICs, regulators, charger, fuel gauge

| ID | Claim | Evidence | Source | Date/version | Class | Limitations |
|---|---|---|---|---|---|---|
| Q1-47 | S2MPG10 (main) and S2MPG11 (sub) PMICs are children of the ACPM node (`&acpm_ipc { pmic-1 {compatible = "samsung,s2mpg10-pmic"}; pmic-2 {compatible = "samsung,s2mpg11-pmic"} }`), driver `drivers/mfd/sec-acpm.c` (L563–564) | DT + elixir | [elixir](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/samsung%2Cs2mpg10-pmic) | v7.4-rc4 | A | — |
| Q1-48 | "Contrary to existing Samsung S2M series PMICs supported, communication is not via I2C, but via the Samsung ACPM firmware." (`5338709089b7`, MFD core) | commit | [patch](https://github.com/torvalds/linux/commit/5338709089b7.patch) | 2025-04-09; release v6.16 | A | — |
| Q1-49 | S2MPG11 MFD support (`3a17ba6557e2`, 2026-02-04): `s2mpg11` string in sec-acpm.c first v7.0 | probe | GitHub raw tags | v7.0 | A | — |
| Q1-50 | Regulators for S2MPG10/S2MPG11 in `drivers/regulator/s2mps11.c` (includes `samsung,s2mpg10-regulator.h`, `S2MPG10_REGULATOR_OPS_*`), first v7.0 (v6.19 absent) | probe | [s2mps11.c](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/drivers/regulator/s2mps11.c) | v7.0 | A | — |
| Q1-51 | DT: main PMIC node first v6.17 (`cb98b8a8d6e2`: "This change enables the PMIC itself and the RTC… only a small subset… The regulators… still being finalised"); s2mpg11 + all regulators (`862529843fb0`) first v7.1 | commit + probes | [cb98b8a8d6e2.patch](https://github.com/torvalds/linux/commit/cb98b8a8d6e2.patch) | v6.17 / v7.1 | A | — |
| Q1-52 | S2MPG10 RTC supported in `drivers/rtc/rtc-s5m.c` (`s2mpg10_rtc_regs`) | source grep | [rtc-s5m.c](https://raw.githubusercontent.com/torvalds/linux/master/drivers/rtc/rtc-s5m.c) | 7.4-rc7 | A | first tag not probed |
| Q1-53 | S2MPG10 clock outputs: `samsung,s2mpg10-clk` → `drivers/clk/clk-s2mps11.c` (L252); DT node commit `f409bd20f0a9` (2025-10-13) | elixir + cgit log | [elixir](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/samsung%2Cs2mpg10-clk) | — | A | — |
| Q1-54 | MAX77759 "companion PMIC for USB Type-C applications… four functional blocks: top (incl. GPIO & NVMEM), charger, fuel gauge, TCPCi" "On Pixel 6 (and Pro)" | `8deaddf13538` and `3d7bd20e0266` commit messages | [8deaddf13538.patch](https://github.com/torvalds/linux/commit/8deaddf13538.patch) | 2025-05-24 | A | — |
| Q1-55 | MAX77759 drivers & first release: `drivers/mfd/max77759.c` v6.16 (commit `bb71e40db1b7`); `drivers/gpio/gpio-max77759.c` v6.16; `drivers/nvmem/max77759-nvmem.c` v6.16; fuel gauge `maxim,max77759-fg` in `drivers/power/supply/max17042_battery.c` v7.1; charger `drivers/power/supply/max77759_charger.c` v7.1 (v7.0 absent) | probes + elixir | GitHub raw tags | — | A | — |
| Q1-56 | MAX77759 DT: MFD node v6.17; fuel gauge (`3d7bd20e0266`, Tested-by: Peter Griffin, board not named) v7.1; charge path `usb-typec@25 -> pmic@66 -> fuel-gauge@36` (`3653ea2aa0a2`, Amit Sunil Dhamne, Google) first **v7.4-rc1** | probes + commits | [3653ea2aa0a2.patch](https://github.com/torvalds/linux/commit/3653ea2aa0a2.patch) | — | A | charging behaviour on raven = G |
| Q1-57 | MAX77759 charger series went through ≥v10 on list (Nov 2025 – Mar 2026), author Amit Sunil Dhamne | search results / lkml mirrors (titles) | [v10 cover](https://lkml.iu.edu/2603.3/16177.html) (title only) | 2026-03 | B | cover text not opened |
| Q1-58 | defconfig: `CONFIG_MFD_SEC_ACPM=m` (since v6.17), `CONFIG_REGULATOR_S2MPS11=y`, `CONFIG_COMMON_CLK_S2MPS11=y`, `CONFIG_MFD_MAX77759=m` (since v6.17), `CONFIG_BATTERY_MAX17042=m`; NVMEM_MAX77759 default MFD_MAX77759 | defconfig + Kconfig | defconfig | 7.4-rc7 | A | charger Kconfig default not checked |

### 2.9 Power management: ACPM, mailbox, cpufreq, cpuidle, thermal, power domains, PMU

| ID | Claim | Evidence | Source | Date/version | Class | Limitations |
|---|---|---|---|---|---|---|
| Q1-59 | ACPM protocol driver `drivers/firmware/samsung/exynos-acpm.c` (`a88927b534ba`, Tudor Ambarus): "communicate with each other using mailbox messages and shared memory"; first v6.15 | commit + probe | [patch](https://github.com/torvalds/linux/commit/a88927b534ba.patch) | 2025-02-13 / v6.15 | A | depends on proprietary ACPM/APM firmware (F) |
| Q1-60 | Mailbox `google,gs101-mbox` → `drivers/mailbox/exynos-mailbox.c` first v6.14; DT mailbox + ACPM node first v6.15 | probes | — | — | A | — |
| Q1-61 | CPU DVFS: `drivers/clk/samsung/clk-acpm.c` (`40498a742053`, "clocks that are controlled by firmware that implements the ACPM interface", **Tested-by: Peter Griffin # on gs101-oriole**) first v6.19; DT CPU clocks `GS101_CLK_ACPM_DVFS_CPUCL0/1/2` and OPP tables (`bb103f6c7317` "add OPPs", Tested-by # on gs101-oriole) first v6.19 | commits + probes | [40498a742053.patch](https://github.com/torvalds/linux/commit/40498a742053.patch), [bb103f6c7317.patch](https://github.com/torvalds/linux/commit/bb103f6c7317.patch) | v6.19 | A (oriole) | raven = G |
| Q1-62 | OPP ranges in gs101.dtsi: cpucl0 300 MHz–1803 MHz (537.5–906.25 mV), cpucl1 from 400 MHz … (table continues) | gs101.dtsi L233–360 | gs101.dtsi | v7.4-rc7 | A | — |
| Q1-63 | cpufreq-dt auto-registers when CPU0 has an OPP-v2 table and machine not in blocklist (`if (cpu0_node_has_opp_v2_prop() && !of_machine_device_match(blocklist)) goto create_pdev;`); no gs101 entry in cpufreq-dt-platdev.c; `CONFIG_CPUFREQ_DT=y`, `CONFIG_EXYNOS_ACPM_CLK=m` (since v6.19) | source | [cpufreq-dt-platdev.c](https://raw.githubusercontent.com/torvalds/linux/master/drivers/cpufreq/cpufreq-dt-platdev.c) | 7.4-rc7 | F (that cpufreq-dt binds on gs101 is inferred from code path; blocklist contents not fully read) | G |
| Q1-64 | CPU idle: `arm,idle-state` "c2" states per cluster (ananke/enyo/hera), PSCI 1.0; `cpu-idle-states` present since v6.8; `local-timer-stop` added `b649082312dd` (2025-06-18) | gs101.dtsi + probe + GitHub history | gs101.dtsi | v6.8+ | A | — |
| Q1-65 | Thermal: `google,gs101-tmu-top` → `drivers/thermal/samsung/acpm-tmu.c` (`50a2c5d4062a`, Tudor Ambarus): "TMU on the GS101 utilizes a hybrid management model… delegating… sensor initialization, threshold configuration, and temperature acquisition, to the ACPM firmware"; first **v7.4-rc1** (v7.3 absent); Kconfig `EXYNOS_ACPM_THERMAL` default ARCH_EXYNOS | commit + probe + Kconfig | [patch](https://github.com/torvalds/linux/commit/50a2c5d4062a.patch), [elixir](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/google%2Cgs101-tmu-top) | v7.4-rc1 | A | not in a final release yet |
| Q1-66 | **No TMU / thermal-zones node in gs101.dtsi at v7.4-rc7** (grep "tmu", "thermal" → only reboot-mode `mode-shutdown-thermal` values) | grep | gs101.dtsi v7.4-rc7 | v7.4-rc7 | E | linux-next / krzk for-next not checkable (git.kernel.org unreachable) |
| Q1-67 | **Power domains not in mainline**: `drivers/pmdomain/samsung/exynos-pm-domains.c` only matches `samsung,exynos4210-pd`, `samsung,exynos5433-pd`; no power-domain nodes in gs101.dtsi | source grep | [exynos-pm-domains.c](https://raw.githubusercontent.com/torvalds/linux/master/drivers/pmdomain/samsung/exynos-pm-domains.c) | 7.4-rc7 | E→A (absence verified in file) | — |
| Q1-68 | In-flight PD series "[PATCH v8 00/10] pmdomain: samsung: add support for Google GS101" (André Draszik, 2026-03-18): register access via PMU regmap ("uses Arm SMCC calls under the hood"), DTZPC calls to EL3 firmware, regulator-fed domains. Krzysztof Kozlowski (2026-03-21): "Applied" binding patches 01/03/04 to krzk/linux, then on 04/10: "This causes warnings, so I dropped the patches." | ratatoskr mirror of linux-samsung-soc | [ratatoskr v8 thread](https://ratatoskr.run/linux-samsung-soc/2026/03/3466722/t) | 2026-03 | A (status as of Mar 2026) | later versions (after Mar 2026) not traced; `google,gs101-pmu.yaml` and `google,gs101-dtzpc.yaml` both 404 on mainline master |
| Q1-69 | PMU: `google,gs101-pmu` → `drivers/soc/samsung/exynos-pmu.c` (gs101 first v6.9); reboot: `google,gs101-reboot` → `drivers/power/reset/syscon-reboot.c` (first v6.16); `syscon-poweroff`, `syscon-reboot-mode`; `google,gs101-pmu-intr-gen` binding only (no driver match) | elixir + probes | [elixir pmu](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/google%2Cgs101-pmu) | — | A | — |

### 2.10 Pinctrl, serial, I2C/SPI/USI, watchdog, timer, TRNG, OTP

| ID | Claim | Evidence | Source | First release | Class |
|---|---|---|---|---|---|
| Q1-70 | `google,gs101-pinctrl` → `drivers/pinctrl/samsung/pinctrl-samsung.c`; `google,gs101-wakeup-eint` → `pinctrl-exynos.c` | elixir | [elixir](https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/google%2Cgs101-pinctrl) | v6.8 | A |
| Q1-71 | `google,gs101-uart` → `drivers/tty/serial/samsung_tty.c`; DT `stdout-path = &serial_0`, `bootargs = ""` ("Bootloader expects bootargs specified otherwise it crashes") | elixir + DT | — | v6.8 | A |
| Q1-72 | `google,gs101-hsi2c` (+`samsung,exynosautov9-hsi2c`, i2c-exynos5), `google,gs101-spi` → spi-s3c64xx.c (v6.9), `google,gs101-usi` (+`samsung,exynos850-usi`); enabled on Pixel: usi8 + usi12 in I2C mode (eeprom @0x50 on hsi2c_8; MAX77759 on hsi2c_12) | elixir + DT | — | v6.8/v6.9 | A |
| Q1-73 | `google,gs101-wdt` → `drivers/watchdog/s3c2410_wdt.c`; `watchdog_cl0` okay, `timeout-sec = <30>` | elixir + DT | — | v6.8 | A |
| Q1-74 | `google,gs101-mct` + `samsung,exynos4210-mct` (DT string first v6.9) | DT probe | — | v6.9 | A |
| Q1-75 | TRNG `google,gs101-trng` + `samsung,exynos850-trng` → `drivers/char/hw_random/exynos-trng.c` (exynos850 first v6.11); DT node `d45eafec01fa` first v7.0 | probes + history | — | v7.0 (DT) | A |
| Q1-76 | OTP `google,gs101-otp` → `drivers/soc/samsung/exynos-chipid.c`; driver + DT (`9afdf3e1a59e`) first v7.0 | probes | — | v7.0 | A |

### 2.11 Downstream (strictly separate from upstream)

| ID | Claim | Evidence | Source | Class |
|---|---|---|---|---|
| Q1-77 | Google's Android kernel `kernel/gs` exists with Pixel 6/6 Pro ("raviole") branches, e.g. `android-gs-raviole-mainline`, `android-gs-raviole-android14-release`, `android-gs-raviole-5.10-android15-qpr1` | +refs listing | [kernel/gs +refs](https://android.googlesource.com/kernel/gs/+refs) | A (existence) |
| Q1-78 | Out-of-tree `kernel/google-modules/*` repos exist incl. display, display/samsung, gpu, aoc, bms, typec, touch/{fts,sec,goodix,…}_touch, radio/samsung/s5300, wlan/bcmdhd/bcm43752, bluetooth/broadcom, lwis (camera), edgetpu, raviole-device, soc/gs, uwb | android.googlesource.com repo list | [repo list](https://android.googlesource.com/?format=TEXT) | A (existence only; which modules serve raven not verified) |
| Q1-79 | Upstream DTS explicitly reuses downstream knowledge (NVMEM layout "matches downstream's open-coded configuration", link to `kernel/google-modules/bms/+/96e729a83817/max77759_maxq.c#67`) | commit 8deaddf13538 | as Q1-54 | A |
| Q1-80 | Google presented "Pixel 6 support on android-mainline" (William McVicker, LPC 2023) — Android GKI testing on Pixel 6, not upstream DT support | LPC slides (search result) | [LPC2023 PDF](https://lpc.events/event/17/contributions/1445/attachments/1154/2392/LPC2023_p21mainline.pdf) | B (not opened in full) |
| Q1-81 | Community: an unofficial "linux-gs101" kernel repo exists (Rocho-EL-Locho, GitHub) for postmarketOS/Nura Pixel 6 port | search result titles | [GitHub](https://github.com/Rocho-EL-Locho/linux-gs101) | B (existence only; not upstream; not inspected) |

---

## 3. Per-subsystem summary table (mainline v7.4-rc7, checked 2026-12-18)

Status ladder: **P** proposed · **D** discussed · **A** accepted · **S** subsystem tree/linux-next · **M** in Linus mainline · **R** in a final release (first given) · **DC** enabled in arm64 defconfig (explicit or Kconfig default) · **V** verified on Pixel 6 Pro (cited). "Raven DT" = node enabled in DT used by gs101-raven.dtb.

| Subsystem | HW block / compatible(s) | Mainline driver path | Driver first R | DT first R | Raven DT | Ladder reached | Raven (6 Pro) evidence | Key limitations |
|---|---|---|---|---|---|---|---|---|
| Board DTS | `google,gs101-raven` | arch/arm64/boot/dts/exynos/google/gs101-raven.dts | — | **v6.15** | yes | M, R | build only (no Tested-by) | 6a not upstream |
| Display output | `simple-framebuffer` (bootloader FB, 1440×3120 a8r8g8b8 @0xfac00000) | generic simplefb/simpledrm | generic | v6.15 | okay | M, R | none | **stock bootloader disables DECON HW trigger** → needs workaround (Q1-15); no brightness/blanking control |
| Display controller/DSI/panel | only `google,gs101-cmu-dpu`, `google,gs101-dpu-sysreg` | clk-gs101.c (clocks only) | v7.0 | v7.0 | n/a | E for DRM | — | no DECON/DPU/DSI/panel driver; no in-flight DRM series found |
| Touchscreen | — | — | — | — | — | E | — | not in DT; part number НЕИЗВЕСТНО |
| USB 3.x device/OTG | `google,gs101-dwusb3` + `snps,dwc3`; `google,gs101-usb31drd-phy` | dwc3-exynos.c; phy-exynos5-usbdrd.c | v6.10 / v6.11 | v6.10 | okay (otg, default peripheral, SS+) | M, R, DC | **B: Pixel 6 Pro adb works (McVicker, 2024-06-21), ~30 % failure on RAM boot** | PHY supplies are placeholders |
| USB Type-C/TCPC | `maxim,max77759-tcpci` / `maxim,max33359` | tcpm/tcpci_maxim_core.c | ≤v6.6 (max33359) | v6.14 (oriole) / v6.15 (common) | okay, **`pd-disable`** | M, R, DC | none | USB-PD disabled in DT pending bootloader update |
| UFS | `google,gs101-ufs`, `google,gs101-ufs-phy` | ufs/host/ufs-exynos.c; phy/samsung/phy-samsung-ufs.c | v6.10 | v6.10 | okay | M, R, DC | ufs_exynos module loaded in Pixel 6 Pro lsmod (Q1-26) — not a functional test | Pixel 6 "functional" per cover letter; vcc fixed regulator |
| GPU | — | — | — | — | — | E (DT) | — | see Q3 |
| Cellular modem | — | — | — | — | — | E | — | no PCIe controller upstream |
| Wi-Fi / Bluetooth | — | — | — | — | — | E | — | no PCIe; no nodes |
| Camera | — | — | — | — | — | E | — | — |
| Audio | — | — | — | — | — | E | — | only `aoc_reserve` memory |
| Clocks | `google,gs101-cmu-{top,apm,misc,hsi0,hsi2,peric0,peric1,dpu}` | clk/samsung/clk-gs101.c | v6.8 (hsi0 ≤6.10, hsi2 ≤6.11, dpu 7.0) | v6.8+ | n/a | M, R, DC | — | many CMUs (e.g. G3D, CAM, AUD) not present — F from compatible list |
| ACPM + mailbox | `google,gs101-acpm-ipc`, `google,gs101-mbox` | firmware/samsung/exynos-acpm.c; mailbox/exynos-mailbox.c | v6.15 / v6.14 | v6.15 | n/a | M, R, DC (=m) | — | relies on proprietary APM firmware |
| PMIC S2MPG10/11 | `samsung,s2mpg10-pmic`, `samsung,s2mpg11-pmic`, `samsung,s2mpg10-clk` | mfd/sec-acpm.c; regulator/s2mps11.c; clk/clk-s2mps11.c; rtc/rtc-s5m.c | MFD v6.16 (S2MPG11 v7.0); regulators v7.0 | v6.17 (S2MPG10) / v7.1 (S2MPG11 + all regulators) | okay (+UWB LDOs) | M, R, DC | — | — |
| MAX77759 (top/GPIO/NVMEM/charger/FG) | `maxim,max77759`, `-gpio`, `-nvmem`, `-fg` | mfd/max77759.c; gpio/gpio-max77759.c; nvmem/max77759-nvmem.c; power/supply/max77759_charger.c; power/supply/max17042_battery.c | v6.16 (MFD/GPIO/NVMEM); v7.1 (charger, FG) | MFD v6.17; FG v7.1; charge path v7.4-rc1 | okay | M, R (charge-path DT only rc) , DC (MFD=m, FG=m) | — | battery capacity differs 6 vs 6 Pro (commit msg) — not encoded in DT |
| CPU DVFS | ACPM DVFS clocks + OPP-v2 tables | clk/samsung/clk-acpm.c + cpufreq-dt | v6.19 | v6.19 | n/a | M, R, DC | Tested on **oriole** only | firmware-mediated |
| CPU idle | PSCI `arm,idle-state` c2 | generic | — | v6.8 | n/a | M, R | — | only one idle state per cluster |
| Thermal | `google,gs101-tmu-top` | thermal/samsung/acpm-tmu.c | **v7.4-rc1** (no final release) | **none** | — | M (driver+binding only) | — | no DT node ⇒ unused |
| Power domains | (proposed `google,gs101-pd`, `google,gs101-dtzpc`) | not in mainline | — | — | — | P, D (v8 Mar 2026; bindings applied then dropped) | — | blocks GPU/display/etc. upstreaming (F) |
| PMU / reboot / poweroff | `google,gs101-pmu`, `google,gs101-reboot`, `syscon-poweroff`, `syscon-reboot-mode`, `nvmem-reboot-mode` | soc/samsung/exynos-pmu.c; power/reset/syscon-reboot.c | v6.9 / v6.16 | v6.8+ | okay | M, R, DC | — | — |
| Pinctrl/GPIO/EINT | `google,gs101-pinctrl`, `google,gs101-wakeup-eint` | pinctrl/samsung/* | v6.8 | v6.8 | n/a | M, R | — | — |
| UART console | `google,gs101-uart` | tty/serial/samsung_tty.c | v6.8 | v6.8 | okay (serial_0) | M, R, DC | — | physical access → Q5 |
| I2C/SPI/USI | `google,gs101-hsi2c`, `google,gs101-spi`, `google,gs101-usi` | i2c-exynos5.c (fallback); spi-s3c64xx.c; exynos-usi.c (fallback) | v6.8–v6.9 | v6.8 | usi8, usi12 okay | M, R, DC | — | — |
| Watchdog | `google,gs101-wdt` | watchdog/s3c2410_wdt.c | v6.8 | v6.8 | cl0 okay | M, R, DC | — | — |
| MCT timer | `google,gs101-mct` | clocksource exynos_mct (fallback) | — | v6.9 | n/a | M, R | — | — |
| TRNG | `google,gs101-trng` | char/hw_random/exynos-trng.c | v6.11 (exynos850) | v7.0 | n/a | M, R | — | — |
| OTP / chip-id | `google,gs101-otp` | soc/samsung/exynos-chipid.c | v7.0 | v7.0 | n/a | M, R | — | — |

---

## 4. Inferences (class F — reasoning shown)

- F1. Raven upstream functionality = shared gs101.dtsi + pixel-common.dtsi + framebuffer/UWB deltas (Q1-03, Q1-05, Q1-11). Therefore any block working on oriole *probably* has the same DT on raven, but this does not prove the hardware behaves identically (different rails for TCXO/NFC, Q1-10) → per-block raven verification is ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ.
- F2. A Linux system on raven from mainline alone today could reach: serial console, UFS rootfs, USB gadget (e.g. CDC ECM / adb), PMIC/regulators, cpufreq/cpuidle, watchdog, reboot — but no usable graphics beyond a bootloader framebuffer that the stock bootloader leaves non-updating (Q1-15), no touch, no radios, no audio/camera, no thermal zones (Q1-66), no power domains (Q1-67). Based on the per-subsystem table; not a device test.
- F3. The absence of power domains (Q1-67/68) and a display pipeline are likely prerequisites for GPU and DRM upstreaming; that dependency is my inference, not a maintainer statement.
- F4. The McVicker Pixel 6 Pro USB test (June 2024) predates the raven DTS (v6.15), so it presumably ran the oriole DT on raven hardware with an Android userspace; it is therefore evidence for the USB PHY on raven hardware, not for today's raven DTB.

## 5. Open unknowns / gaps

- U1. linux-next and krzk/linux-samsung-soc `for-next` state at 2026-12-18 (e.g. TMU DT node, PD series v9+) — **НЕИЗВЕСТНО**: git.kernel.org became unreachable (curl 000) and lore returned 403. Re-check: `git.kernel.org/…/next/linux-next.git/plain/arch/arm64/boot/dts/exynos/google/gs101.dtsi`.
- U2. Status of the GS101 power-domain series after v8 (March 2026) — НЕ НАЙДЕНО; only v8 thread read.
- U3. Exact first tags for cmu-hsi0 / cmu-hsi2 (only upper bounds v6.10/v6.11).
- U4. Any Tested-by on raven for UFS, PMIC, cpufreq, TCPC, charger, simplefb — НЕ НАЙДЕНО in the commit messages read (825c4bfd5c52, 58dbafb73173, 862529843fb0, 3d7bd20e0266, 40498a742053, bb103f6c7317, 50a2c5d4062a, a88927b534ba, 5338709089b7, cb98b8a8d6e2, 8deaddf13538, 3653ea2aa0a2, 024d8f4aa359). Raven functionality = **ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ**.
- U5. Touchscreen / panel / UFS part numbers on raven — not sourced (НЕИЗВЕСТНО).
- U6. Whether the "DECON hardware trigger" bootloader limitation has been fixed by a newer stock bootloader — НЕИЗВЕСТНО.
- U7. Merge commits / pull requests that brought each item into Linus's tree (only author commits + first tag recorded).
- U8. Whether cpufreq-dt actually binds on gs101 (blocklist not fully read) — F/G.
- U9. Kernelnewbies per-release cross-check not done.

## 6. Sources actually opened (2026-12-18)

Primary — kernel source (git.kernel.org, torvalds/linux.git, v7.4-rc7 unless stated):
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Makefile
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/commit/ (HEAD 21eda3ea57c5)
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/refs/tags
- https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/tree/arch/arm64/boot/dts/exynos/google
- …/plain/arch/arm64/boot/dts/exynos/google/{Makefile,gs101.dtsi,gs101-pixel-common.dtsi,gs101-pinctrl.dtsi,gs101-oriole.dts,gs101-raven.dts}
- …/log/arch/arm64/boot/dts/exynos/google/gs101-raven.dts, …/gs101-pixel-common.dtsi, drivers/clk/samsung/clk-acpm.c, drivers/thermal/samsung/acpm-tmu.c, drivers/firmware/samsung/exynos-acpm.c, drivers/mfd/sec-acpm.c, drivers/mfd/max77759.c, drivers/mailbox/exynos-mailbox.c, drivers/clk/samsung/clk-gs101.c
- …/plain/<path>?h=<tag> probes (v6.7 … v7.4-rc7) for the files listed in §2
- …/plain/drivers/regulator/s2mps11.c, drivers/ufs/host/ufs-exynos.c?h=v6.10
GitHub mirror (torvalds/linux):
- https://raw.githubusercontent.com/torvalds/linux/master/{Makefile,arch/arm64/configs/defconfig,drivers/usb/dwc3/Kconfig,drivers/phy/samsung/Kconfig,drivers/nvmem/Kconfig,drivers/thermal/samsung/Kconfig,drivers/thermal/samsung/Makefile,drivers/soc/samsung/Kconfig,drivers/char/hw_random/Kconfig,drivers/clk/samsung/Kconfig,drivers/pmdomain/samsung/exynos-pm-domains.c,drivers/power/supply/Makefile,drivers/power/supply/max77759_charger.c,drivers/mfd/max77759.c,drivers/rtc/rtc-s5m.c,drivers/cpufreq/cpufreq-dt-platdev.c}
- https://raw.githubusercontent.com/torvalds/linux/<tag>/… probes
- Commit patches: https://github.com/torvalds/linux/commit/{825c4bfd5c52,58dbafb73173,862529843fb0,50a2c5d4062a,40498a742053,3d7bd20e0266,3653ea2aa0a2,b422f7c072ac,a88927b534ba,5338709089b7,cb98b8a8d6e2,8deaddf13538,bb103f6c7317,024d8f4aa359}.patch
- History pages: https://github.com/torvalds/linux/commits/master/drivers/ufs/host/ufs-exynos.c ; https://github.com/torvalds/linux/commits/master/arch/arm64/boot/dts/exynos/google/gs101.dtsi
Elixir:
- https://elixir.bootlin.com/acp?q=google%2Cgs101…&f=B&p=linux (prefix enumeration), samsung%2Cs2mpg, maxim%2Cmax777, maxim%2Cmax77759
- https://elixir.bootlin.com/linux/v7.4-rc4/B/ident/<compatible> for all compatibles in §2
Mailing-list archives:
- https://lists.infradead.org/pipermail/linux-arm-kernel/2024-April/924056.html (UFS v3 cover, 2024-04-26)
- https://patchwork.kernel.org/project/linux-samsung-soc/cover/20240429-usb-dts-gs101-v2-0-7c1797c9db80@linaro.org/mbox (USB DTS v2 cover, 2024-04-29)
- https://lkml.iu.edu/hypermail/linux/kernel/2406.2/09368.html (McVicker Pixel 6 Pro USB test, 2024-06-21)
- https://lkml.rescloud.iu.edu/2412.2/07075.html ("[PATCH v2 0/3] Google Pixel 6 Pro support", 2024-12-20)
- https://lkml.iu.edu/hypermail/linux/kernel/2501.2/02386.html (simplefb v4 cover, 2025-01-17)
- https://lkml.iu.edu/hypermail/linux/kernel/2501.2/07194.html (Rob Herring reply, 2025-01-22)
- https://ratatoskr.run/linux-samsung-soc/2026/01/3363624/t (DPU CMU clocks series v2, Jan 2026)
- https://ratatoskr.run/linux-samsung-soc/2026/03/3466722/t (gs101 PD v8, Mar 2026)
Downstream:
- https://android.googlesource.com/kernel/gs/+refs ; https://android.googlesource.com/kernel/google-modules/display/+refs ; https://android.googlesource.com/?format=TEXT
Attempted but blocked: https://lore.kernel.org/all/?q=gs101-raven (403); git.kernel.org linux-next and krzk/linux for-next (connection failure); api.github.com (rate limit).
Search-result-only (titles seen, content not opened — not used for factual claims beyond existence): LWN 953598/952118, Phoronix "Linux-6.8-GS101-SoC-Pixel-6", LPC 2023 McVicker slides, MAX77759 charger v10 cover, Rocho-EL-Locho/linux-gs101.
