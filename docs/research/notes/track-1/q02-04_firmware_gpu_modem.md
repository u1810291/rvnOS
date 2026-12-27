# Q2–Q4: Pixel 6 Pro (GS101 / "raven") firmware and redistribution, GPU (Panfrost/Panthor), Exynos 5123 modem interface

Research cutoff: 18 Dec 2026. All sources were opened through web endpoints (gitiles `?format=TEXT/JSON`, cgit `/plain/`, GitLab raw/API, WebFetch). Nothing was cloned. No factory or vendor image was downloaded, so the contents of the vendor image were **not** inspected.

Status labels follow track-1-platform-survey-prompt §2/§6: НЕ ПОДТВЕРЖДЕНО, НЕ НАЙДЕНО, НЕИЗВЕСТНО, ЧАСТИЧНО ПОДТВЕРЖДЕНО, ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ, ТРЕБУЕТ ЮРИДИЧЕСКОЙ ПРОВЕРКИ. Evidence classes are A–H.

## 0. Exact versions checked

| Source | Ref / version | Commit or id | Date seen |
|---|---|---|---|
| Linux mainline (torvalds/linux.git, `master`) | Makefile `VERSION = 7`, `PATCHLEVEL = 4`, `EXTRAVERSION = -rc7` (v7.4-rc7) | first commit id on cgit summary: `21eda3ea57c561749b61dfd15776c6da0dd9dc74` | fetched 2026-12-18 |
| linux-firmware.git `main` | WHENCE (545,812 bytes) | ids on summary page: `c46910a4cbd8332ac45205424c5383dfbcb99ac5` (newest commit date shown 2026-12-18 10:30:30 +0000) | fetched 2026-12-18 |
| Mesa `main` (gitlab.freedesktop.org/mesa/mesa) | `src/panfrost/model/pan_model.c` | `3a97c266f80c1b2851ef3390827b0e915b8802db` (2026-12-18T18:35:48Z) | fetched 2026-12-18 |
| docs.mesa3d.org/drivers/panfrost.html | "latest documentation" | n/a | fetched 2026-12-18 |
| AOSP `kernel/google-modules/raviole-device`, branch `android16-6.12-gs101` | Pixel 6/6 Pro vendor kernel tree (DT + Samsung/Google drivers) | HEAD `a51d41a7af6c7c70de78b7ffdc78a5373b55959e` (2026-07-01, "pcie: dwc-whi: Return fake value for cfg access for modem") | fetched 2026-12-18 |
| AOSP `kernel/google-modules/gpu`, branch `android16-6.12-gs101` | Arm Mali kbase (Pixel fork) | HEAD `6258248dfb579acd01288c9c2f8b16732ea1c4d9` (2024-11-22) | fetched 2026-12-18 |
| AOSP `kernel/google-modules/wlan/bcmdhd/bcm4389`, `android16-6.12-gs101` | Broadcom DHD Wi-Fi driver | HEAD `be4270316395c92dc265efd91718a99ae6755791` (2024-11-21) | fetched 2026-12-18 |
| AOSP `kernel/google-modules/aoc`, `android16-6.12-gs101` | AoC driver | HEAD `537152eb781c8a22b71e839de2ee7188e6f3253f` (2024-11-21) | fetched 2026-12-18 |
| AOSP `device/google/gs101` `main` | device makefiles | HEAD `fd8ae4af90419640564fd8dd73dfbc255bb881a0` (2025-03-18) | fetched 2026-12-18 |
| AOSP `device/google/raviole` `main` | device makefiles, self-extractor license | HEAD `4128a035ae66f68f17ef82536dfc881e5c0d70a2` (2025-03-08) | fetched 2026-12-18 |
| developers.google.com/android/drivers | "Last updated 2025-08-07 UTC"; newest raven entry "Android 15.0.0 (BP1A.250505.005)" | n/a | fetched 2026-12-18 |

Note: both kernel `android16-6.12-gs101` and `android17-6.18-gs101` branches exist for `kernel/google-modules/gpu` and `raviole-device` ([refs](https://android.googlesource.com/kernel/google-modules/gpu/+refs)). I only inspected the 6.12 branch.

---

## 1. Research matrix

| Q | Sub-question | Required evidence | Best primary source | Finding (short) | Status |
|---|---|---|---|---|---|
| Q2 | Does linux-firmware contain anything for GS101/Pixel/BCM4389/Mali-G78? | WHENCE entries | linux-firmware WHENCE | No GS101/Pixel/BCM4389 entries. Mali entries exist only for CSF (`mali_csffw.bin`, used by panthor), which GS101 does not use | A (negative within WHENCE) |
| Q2 | What license governs Google's Pixel 6 Pro vendor package? | License text | `device/google/raviole/self-extractors_raven/google_devices/LICENSE`; drivers page | Google "Developer Software License Agreement": non-commercial, device-locked, redistribution only "for academic purposes"; "No Commercialization or Distribution" | A (text), H (application) |
| Q2 | Which blobs go into that package? | extract list | `self-extractors_raven/extract-lists.txt` | `IMAGES/vendor.img`, `IMAGES/vendor_dlkm.img`, `RADIO/bootloader.img`, `RADIO/radio.img`, Shannon IMS/RCS APKs, and others | A |
| Q2 | Wi-Fi firmware filenames/paths | driver config | `bcmdhd/bcm4389` Kbuild | `/vendor/firmware/fw_bcmdhd.bin`, `/vendor/etc/wifi/bcmdhd.cal`, `/vendor/etc/wifi/bcmdhd_clm.blob`, `fw_bcmdhd.map` | A (paths), license НЕИЗВЕСТНО |
| Q2 | BT firmware | AOSP files | `device/google/gs101/firmware/` | `BCM4389C0_…_Google_eval_USI_ES10.hcd`, `BCM4389C1_…_ePA_Updated.hcd` are in public AOSP; raven sets `persist.bluetooth.firmware.selection=BCM.hcd` | A (presence); license H |
| Q2 | AoC, TPU, GPU, modem, touch, GSA firmware | driver sources / DT | google-modules, DT | AoC default `"aoc.bin"`; TPU name macro not resolved; GPU needs no firmware on GS101 (JM); modem image `radio.img` loaded via SPI+PCIe; touch firmware unknown | mixed |
| Q3 | Exact GPU IP | kbase source + DT | google-modules/gpu, raviole-device DT | Mali-G78 (kbase `TBEX`, arch 9 / product 2), job-manager (JM) build on GS101; "MP20" core count not confirmed from a primary source | A (G78 by code inference chain, see Q3-03), MP20 E |
| Q3 | Panfrost support | mainline driver + Mesa | panfrost_gpu.c, pan_model.c, Mesa docs | Neither kernel nor Mesa lists G78; kernel returns `-ENODEV` for unknown models | A (absence), F (probe failure) |
| Q3 | Panthor support | mainline driver | panthor_hw.c | Panthor binds arch_major ≥10 only (CSF). G78 is arch 9 | A/F |
| Q3 | GS101 GPU node in mainline DT | gs101.dtsi | mainline DT | No `gpu`/`mali` node in `gs101.dtsi` at v7.4-rc7 | A (negative, for that file) |
| Q4 | Physical link AP↔CP | DT + driver | raviole-device DT `gs101-cp-s5200-sit.dtsi`, cpif | PCIe (`mif,link_type = <LINKDEV_PCIE>`, PCIe channel 0, RC `pcie@11920000` 2-lane Gen3 max) plus SPI boot (`cpboot_spi_bus_num = <9>`) plus GPIO control/interrupts | A (vendor DT) |
| Q4 | Protocol/IPC | DT + driver | same | `mif,protocol = <PROTOCOL_SIT>`, `mif,ipc_version = <SIPC_VER_50>`, shared-memory regions (MSI, PKTPROC, PKTPROC_UL), doorbell "mailbox" interrupts over PCIe | A (as configured); semantics НЕИЗВЕСТНО |
| Q4 | Power/reset sequence | driver | `modem_ctrl_s5100.c` | GPIO sequence `cp_pwr_on`/`nreset_n`/`pm_wrst_n`/`cp_wrst_n` with delays; board GPIO pins in DT | A (code), G (hardware behaviour) |
| Q4 | Mainline driver / public spec | mainline tree, vendor page | drivers/net/wwan, Samsung product page | No Exynos CP driver in `drivers/net/wwan`; Samsung 5123 page gives no host-interface spec | E |

---

## 2. Evidence ledger

### Q2: Firmware and redistribution

**Q2-01: linux-firmware has no GS101/Pixel/BCM4389 firmware.** Class A (negative, scoped to WHENCE).
- Evidence: a case-insensitive grep of WHENCE for `gs101|tensor|pixel|google|4389|shannon|s5123|exynos|aoc|edgetpu|citadel|titan` returned no matching entries. The only Samsung entry is `Driver: s5p-mfc` (video codec, unrelated to GS101 per this search). The `4389` grep returned nothing.
- Source: https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/plain/WHENCE (main, fetched 2026-12-18).
- Limitations: WHENCE only. I did not list the full tree. No claim is made about other distributions' firmware packages.

**Q2-02: Mali firmware in linux-firmware is CSF-only (panthor).** Class A.
- Evidence (WHENCE): `Driver: panthor - Arm Mali CSF firmware`, `File: arm/mali/arch10.8/mali_csffw.bin` … `arch15.14/mali_csffw.bin`, `License: Redistributable. See LICENCE.mali-csffw-vpu for details`.
- Source: same WHENCE.
- Limitations: no arch9 (Valhall JM, i.e. G78) entry exists. JM GPUs do not use this firmware (see Q3-05). I could not open the `LICENCE.mali-csffw-vpu` file itself: the `/plain/LICENCE.mali-csffw-vpu` fetch did not return the license text. Only the WHENCE wording is cited.

**Q2-03: Google states that the driver binaries may not be redistributed.** Class A (text).
- Quote (page body): "These files are for use only on your personal devices and may not be redistributed by you or used in any way except as specifically set forth in the license terms enclosed in each individual download."
- Pixel 6 Pro ("raven") section: 78 entries, from Android 12.0.0 (SD1A.210817.015.A4) to Android 15.0.0 (BP1A.250505.005). Each entry is a single "Vendor image", Company "Google". Newest link: `https://dl.google.com/dl/android/aosp/google_devices-raven-bp1a.250505.005-01f8d127.tgz`. Page "Last updated 2025-08-07 UTC".
- Source: https://developers.google.com/android/drivers
- Limitations: the page also carries an auto-generated "Page Summary". I quote only the body sentence. The tgz was not downloaded, so I cannot confirm that its enclosed license is byte-identical to Q2-04.

**Q2-04: License text of the Pixel 6 Pro vendor self-extractor.** Class A (text). Application is class H (ТРЕБУЕТ ЮРИДИЧЕСКОЙ ПРОВЕРКИ).
- Source: https://android.googlesource.com/device/google/raviole/+/refs/heads/main/self-extractors_raven/google_devices/LICENSE (16,269 bytes) and `COPYRIGHT` ("# (C) Google Inc."). `PART1` says "Usage is subject to the enclosed license agreement" and requires typing "I ACCEPT".
- Key quotes:
  - §1c: "'Authorized Android Enabled Device' means only the device identified on the site from which You downloaded the Software. The term 'Software' means the Licensor's proprietary software and libraries in object code form…"
  - §2a: "…a non-exclusive, non-sublicensable, non-transferable, limited copyright license … to download, install and use the Software internally in machine-readable (i.e., object code) form and the Documentation for non-commercial use on an Authorized Android Enabled Device and non-commercial redistribution for academic purposes only of a reasonable number of copies of the Authorized Android Enabled Device Software (the 'Limited Purpose')."
  - §3b: "No Commercialization or Distribution of the Software and Documentation. Except as expressly provided in Section 2 … You shall have no right to (i) copy, disclose, distribute, … reverse engineer, or adapt the Software … (ii) rent, lease, assign, sublicense, resell…". It also says "…provided that You shall not contain, incorporate, and/or compile the Software … into Your Android Applications and/or any software/devices created by You…"
  - §3c: "No Reverse Engineering … except if and to the extent expressly permitted under any applicable law."
  - §3d: "…you may not distribute such third party software for any purpose without appropriate licenses from the applicable third party or parties."
- Limitations: this is the license in the AOSP self-extractor template (main branch). Whether every historical raven tgz encloses the same text is НЕ ПОДТВЕРЖДЕНО. Applying these terms to a non-Android OS that loads extracted blobs on the user's own device is a legal question (H).

**Q2-05: Contents of the Google vendor package for raven.** Class A.
- Evidence (`extract-lists.txt`): `IMAGES/vendor.img`, `IMAGES/vendor_dlkm.img`, `RADIO/bootloader.img`, `RADIO/radio.img`, `system_ext/priv-app/ShannonIms/ShannonIms.apk`, `ShannonRcs.apk`, `ShannonQualifiedNetworksService.apk`, `system_ext/framework/oemrilhook.jar`, `system_ext/lib64/libmediaadaptor.so`, `UwbVendorService.apk`, plus permission XMLs.
- Source: https://android.googlesource.com/device/google/raviole/+/refs/heads/main/self-extractors_raven/extract-lists.txt
- Meaning: the modem image (`radio.img`) and bootloader image (`bootloader.img`) are part of the package that the Q2-04 license governs. That is package-level evidence, not per-blob evidence.

**Q2-06: Wi-Fi (BCM4389, out-of-tree `bcmdhd`) firmware paths.** Class A (paths). License НЕИЗВЕСТНО.
- Evidence (Kbuild): `CONFIG_BCM4389=y`. Under `ifneq ($(CONFIG_SOC_GOOGLE),)`: `CONFIG_BCMDHD_FW_PATH="\"/vendor/firmware/fw_bcmdhd.bin\""`, `CONFIG_BCMDHD_NVRAM_PATH="\"/vendor/etc/wifi/bcmdhd.cal\""`, `CONFIG_BCMDHD_CLM_PATH="\"/vendor/etc/wifi/bcmdhd_clm.blob\""`, `CONFIG_BCMDHD_MAP_PATH="\"/vendor/etc/wifi/fw_bcmdhd.map\""`. `dhd_linux.c` also references `VENDOR_PATH WIFI_PATH"logstrs.bin"` and `"rtecdc.bin"`.
- Source: https://android.googlesource.com/kernel/google-modules/wlan/bcmdhd/bcm4389/+/refs/heads/android16-6.12-gs101/Kbuild ; `.../dhd_linux.c`
- Board DT: `compatible = "android,bcmdhd_wlan"` on `&pcie_1` (`wl_reg_on = <&gpp14 2 0x1>`). Source: https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/arch/arm64/boot/dts/google/gs101-common-wlan.dtsi . AOSP `BOARD_WLAN_DEVICE := bcmdhd`: https://android.googlesource.com/device/google/gs101/+/refs/heads/main/wifi/BoardConfig-wifi.mk
- Mainline: the brcmfmac `pcie.c` firmware table has 4378B1/4378B3/4387C2 and no 4389, and `brcm_hw_ids.h` has `BRCM_CC_4387_CHIP_ID` and no 4389 (v7.4-rc7). Sources: https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/drivers/net/wireless/broadcom/brcm80211/brcmfmac/pcie.c , `.../include/brcm_hw_ids.h`.
- Limitations: these are paths, not file contents. The blobs presumably sit in `vendor.img` (not inspected, ТРЕБУЕТ ПРОВЕРКИ). Their license is governed at package level by Q2-04 plus §3d (third-party software). No per-blob Broadcom license was found.

**Q2-07: Bluetooth BCM4389 `.hcd` files are in public AOSP.** Class A (presence). License class H.
- Evidence: `device/google/gs101/firmware/` lists `BCM.btaddr`, `BCM4362A2_001.003.006.0027.0033.hcd`, `BCM4389C0_003.001.010.0101.0000_Google_eval_USI_ES10.hcd`, `BCM4389C1_003.002.009.0050.0000_Google_eval_USI_ES10_ePA_Updated.hcd`. The raven makefile sets `persist.bluetooth.firmware.selection=BCM.hcd`, and BT DT uses `compatible = "goog,nitrous"` on `&serial_16`.
- Sources: https://android.googlesource.com/device/google/gs101/+/refs/heads/main/firmware ; https://android.googlesource.com/device/google/raviole/+/refs/heads/main/device-raven.mk ; `gs101-common-bluetooth.dtsi` (raviole-device).
- License: the repository NOTICE is "Copyright (c) 2014, The Android Open Source Project … Licensed under the Apache License, Version 2.0" (https://android.googlesource.com/device/google/gs101/+/refs/heads/main/NOTICE). Whether a repository-level Apache NOTICE grants redistribution rights over a Broadcom binary `.hcd` is not established: **ТРЕБУЕТ ЮРИДИЧЕСКОЙ ПРОВЕРКИ** (H). The "eval" in the filenames and which revision (C0/C1) a production Pixel 6 Pro uses are НЕИЗВЕСТНО. Also unknown is whether production devices load these files or a different `BCM.hcd` from `vendor.img`. Gitiles history pages require sign-in (403), so the file history could not be checked.

**Q2-08: AoC (Always-on Compute, audio/sensor DSP) firmware.** Class A (default name). License = package (Q2-04).
- Evidence: `static const char *default_firmware = "aoc.bin";` in `aoc.c`. Mainline gs101 DT reserves `aoc_reserve: aoc@94000000`.
- Sources: https://android.googlesource.com/kernel/google-modules/aoc/+/refs/heads/android16-6.12-gs101/aoc.c ; https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/arch/arm64/boot/dts/exynos/google/gs101.dtsi (reserved-memory, ~line 532–547)

**Q2-09: TPU (EdgeTPU "abrolhos") firmware.** Class C (ЧАСТИЧНО ПОДТВЕРЖДЕНО).
- Evidence: the driver declares `MODULE_FIRMWARE(EDGETPU_DEFAULT_FIRMWARE_NAME);` (`abrolhos-platform.c:103`) and `.default_firmware_name = EDGETPU_DEFAULT_FIRMWARE_NAME` (`mobile-firmware.c:515`). DT: `compatible = "google,edgetpu-gs101"`, `memory-region = <&tpu_fw_reserved>`. Mainline DT reserves `tpu_fw_reserved: tpu-fw@93000000` (16 MiB).
- Sources: https://android.googlesource.com/kernel/google-modules/edgetpu/abrolhos/+/refs/heads/android16-6.12-gs101/drivers/edgetpu/abrolhos-platform.c ; `gs101-tpu.dtsi` (raviole-device); mainline gs101.dtsi.
- Gap: the string value of `EDGETPU_DEFAULT_FIRMWARE_NAME` was not found in `abrolhos/config.h`, so the filename is **НЕ ПОДТВЕРЖДЕНО**.

**Q2-10: GSA (Google Security Anchor / Titan-family), ACPM/APM, ABL.** Class C.
- Evidence: mainline gs101.dtsi reserves `gsa_reserved_protected: gsa@90200000` (no-map) and `abl_reserved: abl@f8800000`. Mainline ACPM: `compatible = "google,gs101-acpm-ipc"`, `mboxes = <&ap2apm_mailbox>`, `shmem = <&apm_sram>`. Vendor DT: `compatible = "google,gs101-gsa-v1"` (NS mailbox `0x17c90000`).
- The firmware that runs on APM, GSA and the bootloader stages comes from `RADIO/bootloader.img` in the Google package (Q2-05). Whether the bootloader alone loads ACPM/GSA firmware or the kernel also loads it is **НЕ ПОДТВЕРЖДЕНО** in this pass. Titan M2 firmware filenames: **НЕ НАЙДЕНО**. Only `vendor/google_nos` references and `CitadelProvision … gs101` were seen in AOSP makefiles (https://android.googlesource.com/device/google/gs101/+/refs/heads/main/device.mk ; BoardConfig-common.mk line 25).

**Q2-11: Touchscreen firmware (raven).** Class E (НЕ НАЙДЕНО).
- Evidence: `device/google/gs101/device.mk` has a commented-out line `#PRODUCT_COPY_FILES += device/google/gs101/firmware/touch/s6sy761.bin:$(TARGET_COPY_OUT_VENDOR)/firmware/s6sy761.fw`. The `firmware/` dir contains no touch file. Raven includes `device/google/gs-common/touch/lsi/lsi.mk`, which contains only sepolicy and a dump script.
- The actual touch firmware filename used by raven is НЕИЗВЕСТНО. It is presumably in vendor.img, which was not inspected.

**Q2-12: GPU userspace blobs (Android).** Class A (names).
- Evidence: `PRODUCT_SOONG_NAMESPACES += vendor/arm/mali/gs101`, `libGLES_mali`, `vulkan.mali`, `ro.hardware.vulkan=mali`, `ro.hardware.egl = mali`.
- Source: https://android.googlesource.com/device/google/gs101/+/refs/heads/main/device.mk (lines ~213–268).
- These are proprietary Arm userspace drivers in the non-public `vendor/` tree, covered by the package license (Q2-04 + §3d). They are not needed with Mesa/Panfrost (see Q3).

**Q2-13: Camera ISP / "Calliope" firmware.** Class C.
- Evidence: commented-out lines in device.mk: `#PRODUCT_COPY_FILES += device/google/gs101/firmware/calliope_dram.bin … calliope_sram.bin … calliope2.dt`. These files are not present in the public `firmware/` dir.
- Status: actual camera/ISP firmware set **НЕИЗВЕСТНО**.

**Q2-14: Modem firmware.** Class A (package) / E (per-file).
- Evidence: `RADIO/radio.img` is in the extract list (Q2-05). `TARGET_NO_RADIOIMAGE := true` appears in the AOSP BoardConfig (line 52). Boot path: `cpboot_spi_load_cp_image()` (`boot_device_spi.c`, `MAX_IMAGE_SIZE SZ_128K`) plus `LINK_ATTR_XMIT_BTDLR_SPI | LINK_ATTR_XMIT_BTDLR | LINK_ATTR_MEM_BOOT` (see Q4).
- The individual files inside `radio.img` are **НЕИЗВЕСТНО** (image not inspected).

### Q3: GPU

**Q3-01: The GS101 GPU is a Mali job-manager (JM) GPU in Google's DT.** Class A.
- Evidence: `mali: mali@1C500000 { compatible = "arm,malit6xx"; reg = <0x0 0x1C500000 0x5000>; interrupts = <… IRQ_G3D_IRQJOB_G3D …>, <… IRQMMU …>, <… IRQGPU …>; interrupt-names = "JOB", "MMU", "GPU";`, with power domains `pd_g3d` and `pd_embedded_g3d` and ACPM DVFS ids `ACPM_DVFS_G3DL2` and `ACPM_DVFS_G3D`.
- Source: https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/arch/arm64/boot/dts/google/gs101-gpu.dtsi (included by `gs101.dtsi` line 27).
- Limitation: vendor DT, not a mainline binding.

**Q3-02: The Pixel kbase build disables CSF on GS101.** Class A.
- Evidence (`mali_kbase/Kbuild`): `ifneq ($(CONFIG_SOC_GS101),y)` / `CONFIG_MALI_CSF_SUPPORT ?= y` / `endif`. The else-branch sets `MALI_USE_CSF ?= 0`.
- Source: https://android.googlesource.com/kernel/google-modules/gpu/+/refs/heads/android16-6.12-gs101/mali_kbase/Kbuild (lines ~85–95).

**Q3-03: The GPU product is Mali-G78 (kbase `TBEX`).** Class B/F. It is directly evidenced that kbase maps TBEX to "Mali-G78". That the GS101 silicon reports TBEX is **ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ**.
- Evidence: `#define GPU_ID2_PRODUCT_TBEX GPU_ID2_MODEL_MAKE(9, 2)` (`mali_kbase_gpu_id.h:116`), and in `mali_kbase_core_linux.c:3269` `{ .id = GPU_ID_PRODUCT_TBEX, .name = "Mali-G78" }`. `GPU_ID2_MODEL_MAKE(arch_major, product_major)` puts arch_major at bit 28 and product_major at bit 16.
- Sources: https://android.googlesource.com/kernel/google-modules/gpu/+/refs/heads/android16-6.12-gs101/common/include/uapi/gpu/arm/midgard/gpu/mali_kbase_gpu_id.h ; https://android.googlesource.com/kernel/google-modules/gpu/+/refs/heads/android16-6.12-gs101/mali_kbase/mali_kbase_core_linux.c
- Gap: I found no primary Google/Arm document (in this pass) that says "GS101 = Mali-G78 MP20". "MP20" appears only in secondary sources (Notebookcheck), which are not accepted as evidence. Core count is **НЕ ПОДТВЕРЖДЕНО**. Mali core count is discoverable at runtime (`shader_present`), so it can be checked on the device (G).
- Arm product page: "The Valhall architecture is the basis of Mali-G77, Mali-G68, Mali-G78 and future Mali GPUs"; it supports up to 24 shader cores. Source: https://www.arm.com/products/silicon-ip-multimedia/gpu/mali-g78 (WebFetch summary; date not shown).

**Q3-04: Mainline Panfrost has no Mali-G78 model entry.** Class A (code). Consequence class F.
- Evidence (`panfrost_gpu.c`, v7.4-rc7): the `gpu_models[]` Valhall entries are `GPU_MODEL(g57, 0x9001…)`, `GPU_MODEL(g57, 0x9003…)` ("MediaTek MT8192 has a Mali-G57 with a different GPU ID"), `GPU_MODEL(g57, 0x9093…)` ("MediaTek MT8188 Mali-G57 MC3") and `GPU_MODEL(g68, 0x9004…)`. There is no 0x9002 entry.
- Lookup: `panfrost_model_cmp()` masks `match_id &= 0xf00f` for ids with `0xf000` set. If no model matches, it calls `dev_err(… "GPU model not found: mali-%s id rev %#x %#x\n" …); return -ENODEV;`.
- The generic compatible `"arm,mali-valhall-jm"` exists in `panfrost_drv.c` and the bifrost binding.
- Sources: https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/drivers/gpu/drm/panfrost/panfrost_gpu.c ; `.../panfrost_device.h` ; `.../panfrost_drv.c` ; `.../Documentation/devicetree/bindings/gpu/arm,mali-bifrost.yaml`
- Inference (F): G78 = arch_major 9, product_major 2, so the masked ID is 0x9002 (from Q3-03). Mainline Panfrost at v7.4-rc7 would therefore fail probe with `-ENODEV` on GS101 even with a correct DT node. Assumptions: the GS101 GPU_ID matches kbase TBEX, and the masking is as read. Needs on-device confirmation (G).

**Q3-05: Mainline Panthor does not cover G78.** Class A (code) / F.
- Evidence: `panthor_hw_match[] = { { .arch_min = 10, .arch_max = 13, .hwdev = &panthor_hw_arch_v10 }, …}`. If nothing matches, it returns `-EOPNOTSUPP`. Product-name table entries start at `GPU_PROD_ID_MAKE(10, 2): "Mali-G710"`. Panthor compatibles: `mediatek,mt8196-mali`, `rockchip,rk3588-mali`, `arm,mali-valhall-csf`. The CSF binding lists `mediatek,mt8196-mali`, `nxp,imx95-mali # G310`, `rockchip,rk3588-mali`.
- Sources: https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/drivers/gpu/drm/panthor/panthor_hw.c ; `.../panthor/panthor_drv.c` ; `.../bindings/gpu/arm,mali-valhall-csf.yaml`
- Inference (F): G78 is arch 9 (JM), so Panthor does not apply. The `mali_csffw.bin` files in linux-firmware (Q2-02) are irrelevant to GS101. Panfrost does not call `request_firmware` (0 matches in `panfrost_drv.c`; no "firmware" match in `panfrost_device.c`). So the JM GPU path needs **no GPU firmware file**. That last point is class F (grep-based, two files only).

**Q3-06: Mesa (userspace) has no G78 entry.** Class A.
- Mesa docs table: "G57, G68 | Valhall (v9) | OpenGL ES 3.1 [†] | OpenGL 3.1 | Vulkan (blank) | OpenCL 3.0", footnote "[†] Mali-G57 OpenGL ES 3.1 submission". G78 and G77 are absent from the "currently supported" table. Note: "On GPUs where PanVK support is experimental, the driver refuses to load by default."
- `pan_model.c` (main `3a97c266`): v9 models are `PAN_PROD_ID(9, 0, 1) "G57"`, `PAN_PROD_ID(9, 0, 3) "G57"`, `PAN_PROD_ID(9, 2, 4) "G68"`. There is no prod_major 2. The string "G78" appears only as the performance-counter set name reused for G68.
- Sources: https://docs.mesa3d.org/drivers/panfrost.html ; https://gitlab.freedesktop.org/mesa/mesa/-/raw/main/src/panfrost/model/pan_model.c
- Consequence: even on v9 hardware that is supported (G57/G68), Mesa lists no Vulkan version. So PanVK on Valhall v9 is not listed as supported (A for the table).

**Q3-07: No GPU node in mainline gs101.dtsi.** Class A (negative, scoped).
- Evidence: a case-insensitive grep for `gpu|mali|g3d` in mainline `arch/arm64/boot/dts/exynos/google/gs101.dtsi` (1,939 lines) gave 0 matches. `gs101-raven.dts` contains only `acpm_ipc` regulators, `cont_splash_mem` and `framebuffer0` (1440×3120).
- Sources: https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/arch/arm64/boot/dts/exynos/google/gs101.dtsi ; `…/gs101-raven.dts`
- Limitation: lore.kernel.org returned HTTP 403 to curl and to WebFetch, so in-flight (unmerged) GS101 GPU patches could not be checked. A WebSearch (2026-12-18) found no GS101 GPU patch. Unmerged patch status is **НЕИЗВЕСТНО**.

**Q3-08: Demonstrations on G78 hardware.** Class B.
- Collabora (Alyssa Rosenzweig, 27 Jan 2022): Valhall work names "Mali-G57, Mali-G78". The first reverse engineering used an unspecified "Android phone with a Mali-G78". Linux testing was on "a Chromebook with a MediaTek MT8192 … 'Mali-G57'". There is no mention of Google Tensor/Pixel.
- Source: https://www.collabora.com/news-and-blog/blog/2022/01/27/writing-an-open-source-gpu-driver-without-the-hardware/ (WebFetch summary)
- Status: no primary evidence was found of Panfrost running on GS101 or any G78 device under Linux. **НЕ НАЙДЕНО** within this search (Mesa docs, kernel source, the Collabora post, one web search). The cover letter `https://lore.kernel.org/all/20220211202728.6146-1-alyssa.rosenzweig@collabora.com/` (Valhall Panfrost kernel support) could not be opened (403).

### Q4: Exynos 5123 modem interface

**Q4-01: Pixel 6/6 Pro vendor DT describes the CP as "s5123" over PCIe.** Class A (vendor DT). Exact-device applicability: see Q4-03.
- Evidence (`gs101-cp-s5200-sit.dtsi`, "Copyright (c) 2019-2020 Samsung Electronics"): `compatible = "samsung,exynos-cp"; pci_ch_num = <0>; pci_db_addr = <0x40060000>; cpboot_spi_bus_num = <9>; s2mpu = <&s2mpu_hsi1>; mif,name = "s5123"; mif,modem_type = <SEC_S5100>; mif,protocol = <PROTOCOL_SIT>; mif,ipc_version = <SIPC_VER_50>; mif,link_type = <LINKDEV_PCIE>; mif,link_name = "PCIE"; mif,link_attrs = <(LINK_ATTR_XMIT_BTDLR_SPI | LINK_ATTR_XMIT_BTDLR | LINK_ATTR_DUMP_ALIGNED | LINK_ATTR_BOOT_ALIGNED | LINK_ATTR_MEM_DUMP | LINK_ATTR_MEM_BOOT | LINK_ATTR_DPRAM_MAGIC)>; mif,interrupt_types = <INTERRUPT_GPIO>;`
- Source: https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/arch/arm64/boot/dts/google/gs101-cp-s5200-sit.dtsi

**Q4-02: Logical channels, mailbox-style doorbells and shared memory.** Class A (as configured).
- Evidence: AP→CP "Mailbox interrupt" numbers (`mif,int_ap2cp_msg = <0>`, `…wakeup = <1>`, `…status = <2>`, `…active = <3>`, `…lcd_status = <4>`, `…pcie_link_ack = <14>`, `…uart_noti = <15>`). Status words in DRAM (`ap2cp_msg = <DRAM_V1 2048>`, `ap2cp_united_status = <DRAM_V1 2056>`, …). `pktproc_cp_base = <0x0 0x20000000>`. Shared-memory regions `MSI` (0x1000), `PKTPROC` (0x01C00000) and `PKTPROC_UL` (0x00400000). IO devices `umts_ipc`, `umts_boot0`, `oem_ipc0..7`, all `iod,link_type = <LINKDEV_PCIE>`. The comment `pktproc_ul_padding_required = <1>; /* for s5123 EVT1 only */` names s5123 explicitly.
- Source: same file.
- Driver files: `s51xx_pcie.c` (PCI id table `{ PCI_VENDOR_ID_SAMSUNG, PCI_ANY_ID, … }`, comment "SC Basic"), `link_device_pcie_iommu.c`, `shm_ipc.c`, `link_rx_pktproc.c`, `link_tx_pktproc.c`, `modem_ctrl_s5100.c`, `boot_device_spi.c`. Kconfig: `config SEC_MODEM_S5100 … "Exynos S51xx" … select BOOT_DEVICE_SPI … select LINK_DEVICE_PCIE`.
- Source: https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/drivers/soc/google/cpif/ (`Kconfig`, `s51xx_pcie.c`)
- Defconfig fragment: `CONFIG_EXYNOS_MODEM_IF=m`, `CONFIG_SEC_MODEM_S5100=m`, `CONFIG_LINK_DEVICE_PCIE_GPIO_WA=y`, `CONFIG_LINK_DEVICE_PCIE_IOCC=y` (https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/arch/arm64/configs/slider_gki.fragment). "slider" is the gs101 dev-board name used by `build.config.gs101`.
- Limitation: the SIT/SIPC 5.0 message formats are not documented publicly (see Q4-06). Only their configuration and implementation are visible.

**Q4-03: The raviole (Pixel 6 and 6 Pro) board DT includes this CP config and assigns control GPIOs.** Class A (vendor DT).
- Evidence: `gs101-raviole.dtsi` includes `gs101-whitefin-cp-s5200-sit-common.dtsi` and `gs101-whitefin2-cp-s5200-sit.dtsi`. The first includes `gs101-cp-s5200-sit.dtsi` and sets `gpio_ap2cp_wake_up = <&gph0 2 0x1>`, `gpio_ap2cp_dump_noti = <&gph0 3 0x1>`, `gpio_ap2cp_cp_pwr_on = <&gph1 0 0x1>`, `gpio_ap2cp_pda_active = <&gph1 1 0x1>`, `gpio_ap2cp_nreset_n = <&gph1 3 0x1>`, `gpio_cp2ap_wake_up = <&gpa8 4 0x1>`, `gpio_cp2ap_cp_ps_hold = <&gpa9 5 0x1>`. The second sets `gpio_cp2ap_phone_active = <&gpa8 5 0x1>`.
- Sources: https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/arch/arm64/boot/dts/google/gs101-raviole.dtsi ; `…/gs101-whitefin-cp-s5200-sit-common.dtsi` ; `…/gs101-whitefin2-cp-s5200-sit.dtsi`
- Limitation: `gs101-raviole.dtsi` is shared by oriole (Pixel 6) and raven (Pixel 6 Pro). I did not check whether `gs101-raven.dtso` overrides any CP property, so raven-specific differences are НЕ ПОДТВЕРЖДЕНО. These are GPIO bank names, not electrical data.

**Q4-04: PCIe root complex used for the CP.** Class A (vendor DT). Pairing is class F.
- Evidence: `pcie_0: pcie@11920000 { compatible = "samsung,exynos-pcie-rc"; num-lanes = <2>; ch-num = <0>; max-link-speed = <LINK_SPEED_GEN3>; status = "disabled"; }` and `pcie_1: pcie@14520000 { … ch-num = <1> …}`. Wi-Fi is attached to `&pcie_1` (Q2-06).
- Source: https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/arch/arm64/boot/dts/google/gs101-pcie.dtsi
- Inference (F): the CP's `pci_ch_num = <0>` corresponds to `pcie_0` (ch-num 0). The negotiated lane count and link speed are **ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ**.
- Mainline: `pci-exynos.c` only has `compatible = "samsung,exynos5433-pcie"`, and mainline gs101.dtsi has no PCIe controller node (only `CLK_DOUT_CMU_HSI2_PCIE` clock references), at v7.4-rc7. Source: https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/drivers/pci/controller/dwc/pci-exynos.c . GS101 PCIe is therefore not in mainline per these files (E for unmerged patches; lore was inaccessible).

**Q4-05: Power/reset/boot sequencing is implemented in vendor code.** Class A (code). Hardware timing class G.
- Evidence (`modem_ctrl_s5100.c`): `power_on_cp()` drains the wakeup workqueue, sets the state to OFFLINE, calls `pcie_clean_dislink(mc)`, sets `AP2CP_AP_ACTIVE`=1 and `AP2CP_DUMP_NOTI`=0, clears the shared-memory ctrl msgs, then calls `gpio_power_offon_cp(mc)`. Inside the latter (lines ~778–794) are `mif_gpio_set_value(&mc->cp_gpio[CP_GPIO_AP2CP_CP_PWR], 1, 50)`, `…AP2CP_NRESET, 1, 50`, `…AP2CP_PM_WRST_N, 1, 10`, `…AP2CP_CP_WRST_N, 1, 0`, and a later toggle of `CP_WRST_N`/`PM_WRST_N` 0→1 with 50-unit delays. GPIO DT names: `gpio_ap2cp_cp_pwr_on`, `gpio_ap2cp_nreset_n`, `gpio_ap2cp_wake_up`, `gpio_ap2cp_dump_noti`, `gpio_ap2cp_pda_active`, `gpio_ap2cp_cp_wrst_n`, `gpio_ap2cp_pm_wrst_n`, `gpio_cp2ap_cp_ps_hold`, `gpio_cp2ap_wake_up`, `gpio_cp2ap_phone_active`. `s5100_poweron_pcie()` brings the PCIe link up and checks `s51xx_check_pcie_link_status()`. `start_normal_boot()` calls `ld->link_start_normal_boot`. The boot loader is pushed over SPI by `cpboot_spi_load_cp_image()` (`MAX_IMAGE_SIZE SZ_128K`). The SPI device is `compatible = "samsung,exynos-cp-spi"` on `&spi_9`, `spi-max-frequency = <2150000>`.
- Sources: https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/drivers/soc/google/cpif/modem_ctrl_s5100.c ; `…/boot_device_spi.c` ; `gs101-cp-s5200-sit.dtsi` (lines ~550–575)
- Limitations: the delay units are those of `mif_gpio_set_value`'s third argument, which was not traced (presumably ms; НЕ ПОДТВЕРЖДЕНО). The order of boot steps (SPI bootloader, then PCIe main image via `LINK_ATTR_XMIT_BTDLR`/`MEM_BOOT`) is inferred from attrs and function names (F). It is not a documented specification. The userspace side (Samsung/Google RIL "sit-ril", Shannon IMS) is proprietary (Q2-05; `persist.vendor.ril.log.base_dir=/data/vendor/radio/sit-ril` in device.mk).

**Q4-06: No public interface specification or mainline driver.** Class E.
- Samsung's Exynos Modem 5123 product page lists 7nm EUV/FinFET, 5G Sub-6/mmWave NSA/SA and legacy RATs. It does **not** mention a host interface or offer a public datasheet (WebFetch, 2026-12-18): https://semiconductor.samsung.com/processor/modem/exynos-modem-5123
- Caution: a PCIe mention in search results refers to the **Exynos Auto T5123** (automotive product), not the phone modem 5123. Do not conflate them.
- Mainline `drivers/net/wwan/` (v7.4-rc7) contains `iosm`, `mhi_wwan_ctrl.c`, `mhi_wwan_mbim.c`, `qcom_bam_dmux.c`, `rpmsg_wwan_ctrl.c`, `t7xx`, `wwan_core.c` and `wwan_hwsim.c`. There is no Samsung Exynos CP driver (https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/tree/drivers/net/wwan). The scope is this directory only. The rest of the tree was not grepped, and lore was inaccessible.

**Q4-07: Project Zero (2023) confirms Pixel 6 is affected but gives no interface details.** Class B.
- Tim Willis, Project Zero, 2023-03-16: "The Pixel 6 and Pixel 7 series of devices from Google" are affected. Specific modem models are deferred to Samsung's advisory. There are no statements about the AP–CP connection.
- Source: https://projectzero.google/2023/03/multiple-internet-to-baseband-remote-rce.html (redirected from googleprojectzero.blogspot.com; WebFetch summary)

---

## 3. Summary tables

### 3.1 Firmware (Q2)

| Subsystem | Blob / package (verified name) | Function | Source / extraction | License / terms | Redistribution | Evidence granularity |
|---|---|---|---|---|---|---|
| Whole vendor set | `google_devices-raven-<build>.tgz` → `vendor.img`, `vendor_dlkm.img`, `bootloader.img`, `radio.img`, Shannon APKs | all proprietary HW support | developers.google.com/android/drivers; self-extractor | Google Developer Software License Agreement (Q2-04) | **Explicitly restricted**: non-commercial; redistribution "for academic purposes only"; §3b "No Commercialization or Distribution" (H) | package |
| Modem | `RADIO/radio.img` (inner files НЕИЗВЕСТНО) | CP firmware | vendor package | Q2-04 | restricted (package) | package |
| Bootloader / ABL / ACPM / GSA | `RADIO/bootloader.img` | boot chain, APM, security | vendor package | Q2-04 | restricted (package) | package |
| Wi-Fi BCM4389 | `/vendor/firmware/fw_bcmdhd.bin`, `/vendor/etc/wifi/bcmdhd.cal`, `/vendor/etc/wifi/bcmdhd_clm.blob`, `fw_bcmdhd.map` | Wi-Fi FW, NVRAM/cal, CLM | vendor.img (presumed, not inspected) | Q2-04 + §3d third-party | unresolved per-blob; package restricted | path only |
| Bluetooth BCM4389 | `BCM4389C0_…_Google_eval_USI_ES10.hcd`, `BCM4389C1_…_ePA_Updated.hcd` (public AOSP) | BT patchram | device/google/gs101/firmware | Repository NOTICE Apache-2.0; blob-specific license not found | **ТРЕБУЕТ ЮРИДИЧЕСКОЙ ПРОВЕРКИ** | exact files |
| AoC | `aoc.bin` (driver default) | audio/sensor DSP | vendor image (presumed) | Q2-04 | restricted (package) | name from driver |
| TPU | `EDGETPU_DEFAULT_FIRMWARE_NAME` (value НЕ ПОДТВЕРЖДЕНО) | EdgeTPU | vendor image (presumed) | Q2-04 | restricted (package) | macro only |
| GPU | none required for JM path (F); userspace `libGLES_mali`, `vulkan.mali` | GL/VK (Android) | vendor/arm/mali/gs101 (non-public) | Q2-04 | restricted (package) | names |
| Touch (raven, LSI) | НЕ НАЙДЕНО | touch controller FW | — | — | НЕИЗВЕСТНО | — |
| Camera/ISP | НЕИЗВЕСТНО (calliope_* lines commented out) | ISP | — | — | НЕИЗВЕСТНО | — |
| Titan M2 | НЕ НАЙДЕНО | secure element | — | — | НЕИЗВЕСТНО | — |
| linux-firmware | nothing GS101-specific; `arm/mali/arch*/mali_csffw.bin` is CSF-only (not GS101) | — | WHENCE | "Redistributable" (CSF) | n/a for GS101 | exact entries |

### 3.2 GPU (Q3)

| Item | Finding | Class |
|---|---|---|
| GPU IP | Mali-G78 (kbase TBEX, arch 9 / prod 2), Valhall, job-manager build on GS101 | A (code) / G (silicon readback) |
| Core count "MP20" | НЕ ПОДТВЕРЖДЕНО (secondary sources only) | E |
| Panfrost (mainline v7.4-rc7) | No G78 model; `-ENODEV` on unknown model; no GS101 GPU DT node | A / F |
| Panthor (mainline) | arch 10–13 (+) CSF only; G78 out of scope | A / F |
| Mesa main | G78 absent; v9 (G57/G68) GLES 3.1, GL 3.1, OpenCL 3.0, no Vulkan listed | A |
| GPU firmware for JM | none (no `request_firmware` in panfrost_drv.c) | F |
| Demonstrated APIs on GS101 | none found | E |

### 3.3 Modem (Q4)

| Aspect | Pixel 6/6 Pro evidence (vendor kernel) | Class |
|---|---|---|
| Physical link | PCIe (RC ch 0, `pcie@11920000`, 2 lanes, Gen3 max in DT) + SPI (bus 9, boot) + GPIOs | A (DT) / G (actual link) |
| Protocol | `PROTOCOL_SIT`, `SIPC_VER_50`, PCIe doorbell interrupts, shared-memory regions (MSI, PKTPROC, PKTPROC_UL) | A (config) / E (spec) |
| Control | GPIOs `cp_pwr_on`, `nreset_n`, `pm_wrst_n`, `cp_wrst_n`, `pda_active`, `phone_active`, `ps_hold`, wake lines | A |
| Driver | Samsung `cpif` (`SEC_MODEM_S5100`, `s51xx_pcie.c`, `modem_ctrl_s5100.c`) in Google vendor tree, GPL-2.0 headers | A |
| Mainline | No Exynos CP driver in `drivers/net/wwan`; no GS101 PCIe node/compatible | E (scoped) |
| Public spec | none found (Samsung page: marketing specs only) | E |

---

## 4. Unknowns and what would resolve them

1. **Per-blob licenses inside `vendor.img` / `radio.img` / `bootloader.img`**: НЕИЗВЕСТНО. Resolution: download one raven tgz (~hundreds of MB, not done because of the machine constraint) and inspect the enclosed license and any third-party notices. Legal analysis (H) is still required for any redistribution scenario, including "academic" redistribution.
2. **BT `.hcd` in AOSP under an Apache NOTICE**: ТРЕБУЕТ ЮРИДИЧЕСКОЙ ПРОВЕРКИ. Also unknown is which `.hcd` production raven actually loads.
3. **Exact filenames** of the TPU firmware, touch firmware (raven LSI), ISP/camera firmware, Titan M2 firmware and ACPM/GSA payloads: НЕ НАЙДЕНО. Resolution: a file listing of `vendor.img`/`vendor_dlkm.img` from a raven package, or the `MODULE_FIRMWARE` strings in each Google module.
4. **GS101 GPU_ID and core count**: ТРЕБУЕТ ПРОВЕРКИ НА УСТРОЙСТВЕ (read `GPU_ID`/`shader_present` via kbase sysfs or dmesg).
5. **Unmerged GS101 GPU/PCIe/modem patches on lore.kernel.org**: НЕИЗВЕСТНО. lore returned 403 to both curl and WebFetch. Resolution: a manual browser search of lore for `gs101 gpu`, `gs101 pcie`, `exynos-cp`.
6. **Would Panfrost work on G78 if a model entry were added?** НЕ ПОДТВЕРЖДЕНО. No primary demonstration on any G78 device was found.
7. **SIT/SIPC 5.0 protocol semantics, the PCIe BAR layout and the CP boot handshake**: no public specification exists (E). Only the vendor GPL source is available as de-facto documentation.
8. **Raven-specific CP DT overrides** (`gs101-raven.dtso`): not checked.
9. **Factory-image Terms of Service** (developers.google.com/android/images): not opened in this pass.

---

## 5. Sources actually opened

- linux-firmware WHENCE: https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/plain/WHENCE (and the cgit summary page)
- Mainline (v7.4-rc7):
  - https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/Makefile
  - …/drivers/gpu/drm/panfrost/panfrost_drv.c
  - …/panfrost_gpu.c
  - …/panfrost_device.h
  - …/panfrost_device.c
  - …/drivers/gpu/drm/panthor/panthor_drv.c
  - …/panthor_hw.c
  - …/Documentation/devicetree/bindings/gpu/arm,mali-bifrost.yaml
  - …/arm,mali-valhall-csf.yaml
  - …/arch/arm64/boot/dts/exynos/google/gs101.dtsi
  - …/gs101-raven.dts
  - …/drivers/pci/controller/dwc/pci-exynos.c
  - tree …/drivers/net/wwan
  - …/brcmfmac/pcie.c
  - …/brcm80211/include/brcm_hw_ids.h
- Mesa:
  - https://docs.mesa3d.org/drivers/panfrost.html
  - https://gitlab.freedesktop.org/mesa/mesa/-/raw/main/src/panfrost/model/pan_model.c
  - …/pan_model.h
  - GitLab API commits (main HEAD)
- AOSP / Google vendor kernel:
  - https://android.googlesource.com/kernel/google-modules/raviole-device/+/refs/heads/android16-6.12-gs101/ — DT files: gs101-gpu.dtsi, gs101-cp-s5200-sit.dtsi, gs101-pcie.dtsi, gs101-common-wlan.dtsi, gs101-common-bluetooth.dtsi, gs101-tpu.dtsi, gs101-aoc.dtsi, gs101-gsa.dtsi, gs101-raviole.dtsi, gs101-whitefin-cp-s5200-sit-common.dtsi, gs101-whitefin2-cp-s5200-sit.dtsi, gs101-common.dtsi, gs101.dtsi; cpif: Kconfig, modem_ctrl_s5100.c, s51xx_pcie.c, boot_device_spi.c; build.config.gs101; arch/arm64/configs/slider_gki.fragment
  - https://android.googlesource.com/kernel/google-modules/gpu/+/refs/heads/android16-6.12-gs101/ — mali_kbase/Kbuild, mali_kbase/mali_kbase_core_linux.c, common/include/uapi/gpu/arm/midgard/gpu/mali_kbase_gpu_id.h
  - https://android.googlesource.com/kernel/google-modules/wlan/bcmdhd/bcm4389/+/refs/heads/android16-6.12-gs101/Kbuild , dhd_linux.c
  - https://android.googlesource.com/kernel/google-modules/aoc/+/refs/heads/android16-6.12-gs101/aoc.c
  - https://android.googlesource.com/kernel/google-modules/edgetpu/abrolhos/+/refs/heads/android16-6.12-gs101/ (abrolhos-platform.c, mobile-firmware.c, abrolhos/config.h)
  - https://android.googlesource.com/device/google/gs101/+/refs/heads/main/ (device.mk, BoardConfig-common.mk, NOTICE, firmware/, wifi/BoardConfig-wifi.mk)
  - https://android.googlesource.com/device/google/raviole/+/refs/heads/main/ (device-raven.mk, board-info.txt, self-extractors_raven/{PROLOGUE,PART1,PART2,PART3,extract-lists.txt,google_devices/LICENSE,google_devices/COPYRIGHT})
  - https://android.googlesource.com/device/google/gs-common/+/refs/heads/main/touch/lsi/lsi.mk
- Google: https://developers.google.com/android/drivers
- Arm: https://www.arm.com/products/silicon-ip-multimedia/gpu/mali-g78 (WebFetch)
- Samsung: https://semiconductor.samsung.com/processor/modem/exynos-modem-5123 (WebFetch)
- Collabora: https://www.collabora.com/news-and-blog/blog/2022/01/27/writing-an-open-source-gpu-driver-without-the-hardware/ (WebFetch)
- Project Zero: https://projectzero.google/2023/03/multiple-internet-to-baseband-remote-rce.html (WebFetch)
- Attempted, inaccessible: lore.kernel.org search and message pages (HTTP 403); gitiles `+log` for a specific file path (403, "Please sign in to view the history pages").
