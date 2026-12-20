# Track 2, part 2: Pixel 6 Pro hardware inventory, camera architecture, driver availability

Reference date 2026-12-20. Working notes in English.

## Sources and method

- **Downstream DT (primary for component identity):** `kernel/google-modules/raviole-device`, branch `android16-6.12-gs101`, head `a51d41a7af6c7c70de78b7ffdc78a5373b55959e` (committer date 2026-07-01). Files were fetched with gitiles `?format=TEXT`.
  - Raven include chain: `gs101-raven.dtso` → `gs101-raven.dtsi` → `gs101-raviole.dtsi` → `gs101-common.dtsi` plus `whitefin*`/`slider*` shared fragments.
  - SoC base: `gs101-b0.dts` → `gs101.dtsi` → 25 SoC `.dtsi` files.
  - All files are `SPDX-License-Identifier: GPL-2.0-only`.
- **Mainline:** torvalds/linux `master` = `1e61db4fe7c354e8414e0ea90424301678ab0d41` (2026-12-20T01:59:33Z, "Merge tag 'i2c-fixes-7.4-rc8'"). Presence checks used complete (`truncated: false`) GitHub tree listings of `drivers/` (40,719 entries), `sound/` (3,218) and `Documentation/devicetree/bindings/` (6,728).
- **What "NONE" means below.** No file path in those three trees contains the keyword. **A driver may still exist under another name.** Each such absence is class E within this scope.
- **Downstream driver repos:** the list of the 69 `kernel/google-modules/*` projects on android.googlesource.com, plus the file listings of the gs101 branches.
- **Retail specs:** a press summary of Google's announcement ([9to5Google, 2021-10-19](https://9to5google.com/2021/10/19/google-announces-pixel-6-pro-specs/)): 12 GB LPDDR5, UFS 3.1 128/256/512 GB, 6.7" QHD+ LTPO 120 Hz, Titan M2, 5003 mAh, Wi-Fi 6E, BT 5.2. Class B (secondary). Display resolution 1440×3120 is confirmed in DT (track 1 A).

**Important caveat:** the DT says which **driver/compatible** the vendor kernel binds. It does not prove the exact silicon part number (for example, `sec,sec_ts` names a driver family, not a touch IC part). Class A applies to "the vendor DT declares X on bus Y", and class G to "the silicon is X".

## 1. Camera architecture (the brief's specific question)

### 1.1 Components and buses (from `gs101-raven-camera.dtsi`, `gs101-isp.dtsi`)

| Role | Raven component (DT comment / node-name) | Control bus, address | Data path | Power / clock |
|---|---|---|---|---|
| Rear main sensor | "REAR CAMERA GN1", `sensor-gn1` | I²C `hsi2c_1` @ 0x3D, 1 MHz, 16-bit reg/16-bit value | MIPI CSI-2 → CSIS (link not named in the sensor node) | LDOs from SLG51000 camera PMIC; MCLK 24 MHz from `CIS_CLK3`; reset GPP2[2]; power-up sequence ldo1→ldo2→ldo3→reset→mclk with stated µs delays |
| Front sensor | "FRONT CAMERA IMX663", `sensor-imx663` | I²C `hsi2c_2` @ 0x1A | CSI-2 | — |
| Rear ultra-wide | "REAR ULTRA WIDE CAMERA IMX386", `sensor-imx386` | I²C `hsi2c_3` @ 0x1A | CSI-2 | — |
| Rear tele | "REAR CAMERA IMX586", `sensor-imx586` | I²C `hsi2c_4` @ 0x1A | CSI-2 | — |
| Module EEPROMs (calibration) | `eeprom-lc898128` (0x24, bus 1), `eeprom-m24c64x-imx663` (0x51), `eeprom-m24c64x-imx386` (0x50), `eeprom-sem1215sa` (0x34, bus 4) | I²C | — | — |
| Autofocus actuators | `act-ak7377` (bus 1, 0xC), `act-sem1215sa` (bus 4, 0x34) | I²C | — | — |
| OIS | `ois-lc898128` (bus 1, 0x24), `ois-sem1215sa` (bus 4, 0x34) | I²C | — | — |
| Flash LED driver | `flash-lm3644` | I²C `hsi2c_7` @ 0x63 | — | — |
| Laser AF (ToF) | `st,stmvl53l1` "VL53L1" (`gs101-raviole-ldaf.dtsi`) | I²C | — | — |
| CSI receivers | `lwis_csi`: "MIPI-CSIS0…7" @ 0x1A440000…0x1A4B0000, plus "CSIS EBUF", "CSIS DMA" @ 0x1A4D0000, "CSIS PHY" @ 0x1A4F0000 | MMIO | 8 links; IRQs `IRQ_CSIS0_CSIS…` | — |
| CSI PHYs | 8 × `samsung,mipi-phy-m0s4s4s4s4s4`, comments "DPHY 4.5 Gbps 2lane / CPHY 2.5 Gbps 1lane", `owner = <1>; /* 0: DSI, 1: CSI */` | MMIO + PMU isolation | **combined D-PHY/C-PHY** | — |
| ISP pipeline (LWIS ioreg devices) | `pdp` (phase-detect, 3 cores), `ipp` (3 cores), `g3aa`, `gtnr-align`, `gtnr-merge`, `itp`, `mcsc`, `scsc`, `gdc0`, `gdc1`, `votf`, `slc`, plus `top`, `dpm` | MMIO; IOMMU via SysMMUs (`sysmmu_csis0/1`, `sysmmu_ipp`, `sysmmu_g3aa` …) | DMA to/from DRAM buffers | Clocks via CMU, DVFS via `dpm` |

**Answer to the brief [A for DT declarations, F for the interpretation]:** the Pixel 6 Pro camera does **not** use PCIe.
- **Sensor control** is I²C (four dedicated `hsi2c` buses plus `hsi2c_7` for flash).
- **Pixel data** travels over MIPI CSI-2 on Samsung combo PHYs that support D-PHY (4.5 Gbps/lane, 2-lane groupings per PHY comment) or C-PHY (2.5 Gbps, 1 trio). Which PHY mode each sensor uses is not stated in the nodes read: НЕ ПОДТВЕРЖДЕНО.
- **CSIS DMA** writes frames to memory through SysMMU-translated addresses.
- **ISP blocks** are memory-to-memory or on-the-fly stages exposed as raw register windows.

### 1.2 Who programs what: LWIS + proprietary HAL

| ID | Claim | Evidence | Source | Class |
|---|---|---|---|---|
| T2-C01 | Every camera device node uses a generic LWIS driver (`google,lwis-i2c-device`, `google,lwis-ioreg-device`, `google,lwis-top-device`, `google,lwis-dpm-device`). No sensor-specific kernel driver is declared. | DT compatibles above | raviole-device DT | A |
| T2-C02 | The LWIS kernel interface lets userspace enable and disable devices, enroll DMA buffers, do register I/O, submit transactions triggered by events, and do periodic I/O. | `lwis_commands.h`: `LWIS_CMD_ID_DEVICE_ENABLE`, `LWIS_CMD_ID_DMA_BUFFER_ENROLL`, `LWIS_CMD_ID_DMA_BUFFER_ALLOC`, `LWIS_CMD_ID_REG_IO = 0x30000`, `LWIS_CMD_ID_TRANSACTION_SUBMIT`, `LWIS_CMD_ID_PERIODIC_IO_SUBMIT`, `LWIS_CMD_ID_FENCE_CREATE`; file list contains no sensor-named files | [lwis android16-6.12-gs101](https://android.googlesource.com/kernel/google-modules/lwis/+/refs/heads/android16-6.12-gs101/) (GPL-2.0-only) | A (interface) |
| T2-C03 | **Inference:** sensor init tables, CSIS/ISP register programming and 3A tuning live in userspace (the Lyric camera HAL), not in the GPL kernel. | Follows from T2-C01/C02. The kernel only proxies register writes. | — | F |
| T2-C04 | The Pixel camera HAL is "Lyric". It is selected through `hardware/google/camera` (GCH, public), with an HWL from `vendor/google/services/LyricCameraHAL` (source or prebuilt APEX). `vendor/google/camera` returned HTTP 404 on android.googlesource.com. | `gs-common/camera/lyric.mk`: `PRODUCT_SOONG_NAMESPACES += hardware/google/camera`; `ifneq ($(wildcard vendor/google/services/LyricCameraHAL/src),)` …; "All shipping releases will switch to prebuilts". gs101 `device.mk`: `# Lyric Camera HAL settings`, `include device/google/gs-common/camera/lyric.mk` | [lyric.mk](https://android.googlesource.com/device/google/gs-common/+/refs/heads/main/camera/lyric.mk); [gs101 device.mk](https://android.googlesource.com/device/google/gs101/+/refs/heads/main/device.mk) | A (build config) / E (no public Lyric source found) |
| T2-C05 | Mainline has no drivers for GN1, IMX663, IMX386, IMX586, AK7377, LC898128, SEM1215, LM3644 or LWIS. | Keyword search over mainline trees: all NONE | mainline `1e61db4f` | E |
| T2-C06 | Mainline has Samsung CSIS CSI-2 receiver drivers for *other* SoCs: `exynos4-is/mipi-csis.c` and `nxp/imx-mipi-csis.c`. The latter states "The Samsung CSIS IP is a MIPI CSI-2 receiver found in various NXP i.MX7 and i.MX8 SoCs. The i.MX7 features version 3.3 of the IP, while i.MX8 features version 3.6.3." | File header | mainline | A (existence); **G** whether GS101's CSIS version is register-compatible (no version stated in the downstream DT) |
| T2-C07 | Mainline has drivers for some camera-adjacent parts: `slg51000-regulator.c` (camera PMIC); `vl53l1x-i2c.c` ("ST VL53L1X FlightSense ToF … requires a firmware configuration blob"); `leds-lm3601x.c` (another TI flash family); `at24` EEPROM. | Tree listings; vl53l1x header | mainline | A (existence); **D/G** whether the DT's "VL53L1" equals VL53L1X, and whether LM3644 is covered by lm3601x |

**Per-role assessment for an independent OS [F]:**
- **I²C control** of sensors, EEPROM, actuators and OIS is buildable: GS101 `hsi2c` is supported in mainline (track 1 A).
- **Sensor bring-up register sequences** are not published for GN1, IMX663, IMX386 or IMX586 within this search (E). The sequences that do exist are sent at runtime by a proprietary HAL. Capturing them means observing the stock HAL on an owned device: an I²C bus capture with a logic analyzer, or LWIS ioctl tracing on a rooted device (category 3 + H).
- **CSIS + DMA:** code from a related IP exists (category 2/3). It also needs the SysMMU v8 (see §2) and CMU/power-domain support.
- **The ISP proper** (PDP/IPP/G3AA/TNR/ITP/MCSC/GDC): no public register documentation and no open driver. Programming comes from the proprietary HAL (category 4/5).
- **A realistic first milestone:** RAW frames from one sensor via CSIS DMA into memory, bypassing the ISP. Even this needs the sensor init sequence (G/H).

## 2. Hardware inventory and driver availability

Columns: downstream DT declaration (A); mainline presence at `1e61db4f` (A presence / E absence); downstream GPL driver repo (A); firmware needed (from track 1 or the DT); category per the brief (1 = public spec, 2 = adapt OSS code, 3 = needs authorized investigation, 4 = proprietary firmware or undocumented interface, 5 = cannot currently be supported). **The category is an assessment (F).**

| Subsystem | Downstream DT (compatible / bus) | Mainline status | Downstream source | Firmware | Category [F] |
|---|---|---|---|---|---|
| CPU 4×A55 + 2×A76 + 2×X1, PSCI 1.0, idle states | `arm,cortex-*`, `arm,psci-1.0` | Yes (track 1) | — | EL3/PSCI firmware (Google, closed); "Non compliant PSCI firmware" (Q6-22) | 1 (Arm ARM, PSCI spec) + 3 (quirks) |
| GICv3, arch timer, Exynos MCT | `arm,gic-v3`, `arm,armv8-timer`, `google,gs101-mct` | Yes | — | — | 1/2 |
| Clocks (CMU), pinctrl, USI/UART/I²C/SPI, watchdog, TRNG, OTP, mailbox | `google,gs101-*` | Yes, most CMUs (track 1) | soc/gs | — | 2 |
| PMICs S2MPG10/11, ACPM DVFS | `samsung,s2mpg10mfd`, ACPM IPC | Yes (track 1) | soc/gs | **ACPM firmware** (APM core, closed) | 2 + 4 (ACPM protocol only as Linux code) |
| Power domains | `samsung,exynos-pd` ×23 | No (v8 series withdrawn, track 1) | soc/gs | — | 2/3 |
| RAM 12 GB LPDDR5, memory map | `/memory` set by ABL | — | — | DRAM training in pre-ABL firmware | Not ours: ABL passes the memory map in the DT (F) |
| IOMMUs: SysMMU ×28 **v8**, Google S2MPU ×33 (+2 groups) | `samsung,sysmmu-v8`, `google,gs101-s2mpu-v1` | mainline `exynos-iommu.c` has register sets up to v7 ("v7.x registers"); **no S2MPU** in mainline | soc/gs | — | SysMMU: 2/3 (v8 delta unknown, G). S2MPU: 3. Its state at handoff is **unknown (G)**. Mainline UFS and USB DMA work without an S2MPU driver, which suggests the bootloader leaves those paths permissive (F). |
| UFS 3.1 | `google,gs101-ufs` | Yes (v6.10) | — | — | 2 |
| USB DWC3 + PHY + TCPC MAX77759 | `snps,dwc3`, `max77759tcpc`, `max20339ovp` | DWC3/PHY yes; MAX77759 MFD/GPIO/NVMEM yes; charger and FG v7.1 (track 1) | typec, bms | — | 2 |
| Display: DECON ×3, DPP ×6, DSIM ×2, M4M4 DSI PHY, writeback | `samsung,exynos-decon`, `samsung,exynos-dsim`, `samsung,mipi-phy-m4m4` | mainline has `exynos5433_drm_decon.c`, `exynos7_drm_decon.c`, bridge `samsung-dsim.c` (other SoCs). **No GS101 DPU** (track 1) | display/samsung (GPL) | — | 2/3 (IP-version deltas G); the bootloader disables the DECON trigger (track 1 A) |
| Panel Samsung S6E3HC3 (DSI) | `samsung,s6e3hc3` | **NONE** (mainline has other S6E3 panels: fa7, fc2x01, ha8) | `display/samsung/panel/panel-samsung-s6e3hc3.c` (branch `android-gs-raviole-6.1-android16-dp`) | — | **2** (the GPL panel init source exists) |
| Touch: Samsung `sec_ts` on SPI11 @ 10 MHz; bus shared with AoC through a "touch bus negotiator" (`/* Low: AP, High: AOC */`, TS_SPI_SEL = GPP26[1]) | `sec,sec_ts` | **NONE** (mainline `s6sy761.c` is a different Samsung driver; compatibility G) | `touch/sec_touch` (`sec_ts.c`, GPL-2.0 header) | The touch IC firmware is presumably in on-chip flash; `sec_ts_fw.c` handles updates (G) | 2 + G (the AP/AoC bus mux must be set to AP) |
| GPU Mali-G78 (job manager) | `arm,malit6xx` | Panfrost lacks G78 (track 1 A) | gpu/mali_kbase | — | 3/5 (track 1) |
| Video: Samsung MFC, Google BigOcean (AV1) | `samsung,exynos-mfc`, `google,bigocean` | `s5p-mfc` exists for older MFC versions; BigOcean NONE | video/gchips | MFC firmware (G) | 3/4 |
| TPU (EdgeTPU "abrolhos") | `google,edgetpu-gs101` | NONE | edgetpu/abrolhos | `edgetpu-abrolhos.fw` (device.mk) | 4 |
| Camera (see §1) | LWIS | NONE | lwis | Lyric HAL (closed) | Sensors 3/4; ISP 4/5 |
| Audio: AoC DSP; amps 2× CS35L41 (SPI13, 25 MHz); haptics CS40L25A (I²C hsi2c_8 @ 0x43); `maxim,max98357a` node | `google,aoc`, `cirrus,cs35l41`, `cirrus,cs40l25a` | CS35L41 ASoC codec yes (`cs35l41-spi.c`); CS40L25 NONE (mainline has CS40L50); AoC NONE | aoc, amplifiers/cs35l41, cs40l25 | **`aoc.bin`** (AoC firmware, track 1); CS35L41 DSP firmware/tuning (G) | Speaker amp 2; mic path (via AoC, "GSA controls MIC power on this platform") 4; haptics 2/3 |
| Wi-Fi BCM4389 on PCIe1 | `android,bcmdhd_wlan`, `samsung,exynos-pcie-rc` | No GS101 PCIe; brcmfmac lacks 4389 (track 1) | wlan/bcmdhd/bcm4389 | Broadcom firmware + NVRAM (license H) | 4 |
| Bluetooth (BCM4389 per track 1) on UART `serial_16`; power via `goog,nitrous` | `goog,nitrous` | "4389" NONE | bluetooth/broadcom | `.hcd` patch (track 1 H) | 2/4 |
| Cellular Exynos 5123 | PCIe + SPI + GPIO, SIT/SIPC 5.0 | NONE (track 1) | radio (track 1) | modem firmware | 4/5 |
| GNSS BCM4775 on SPI | `ssp-spi,bcm4775` | NONE (mainline gnss has a `brcm,bcm4751` binding) | gps/broadcom/bcm47765 | Broadcom GNSS firmware (G) | 4 |
| NFC ST21NFC; eSE ST54/ST33 on SPI | `st,st21nfc`, `st,st54spi`, `st,st33spi` | `st21nfca` and `st-nci` exist (different named parts; compatibility G); `st33zp24` is a TPM driver (different function) | nfc | NFC firmware (G) | 3 |
| UWB Qorvo DW3000 | `decawave,dw3000`; reset via AoC (`google,aoc_uwb_rst`) | NONE | uwb/qorvo/dw3000 | (G) | 3/4 |
| Fingerprint (under-display) | `goodix,fingerprint` | NONE for this sensor class | fingerprint/goodix | TEE trusted app (G) | 4 |
| Charging: MAX77759 charger + FG, PCA9468 direct charger, P9412 wireless, MAX77729 | `maxim,max77759chrg`, `nxp,pca9468`, `p9412@3c`, `maxim,max77729pmic` | MAX77759 yes; PCA9468, P9412 NONE | bms (`pca9468_charger.c`, `p9221_charger.c`, `max77759_charger.c`) | — | 2 (MAX77759 upstream); 2/3 others |
| Thermal (TMU via ACPM) | — | ACPM-TMU driver v7.4-rc1, no DT node (track 1) | soc/gs | ACPM | 2/4 |
| Security: GSA, Titan M2 (GSC via GSA proxy), Trusty TEE | `google,gs101-gsa-v1`, `google,gs101-gsa-gsc-v1`, `android,trusty-*` | NONE | trusty, soc/gs | GSA/GSC/Trusty images (closed, signed) | 4/5 (interfaces are Google-internal) |
| BCL (battery current limiter), sensors hub-free IMU | `gs101-raviole-bcl.dtsi` | — | power/mitigation | — | 3 (not examined in depth) |

## 3. Facts that change the plan (F)

1. **The panel and touch driver sources are public GPL code.** `panel-samsung-s6e3hc3.c` and `sec_ts.c` let us learn the exact command sequences and protocols. Copying them into a non-GPL kernel is H; the clean-room option is "write a spec from the GPL code, implement from the spec", which is also H. This resolves track 1's "touch controller model НЕИЗВЕСТНО" at the driver-family level.
2. **Touch shares its SPI bus with the AoC.** A custom kernel must make sure the bus mux selects the AP (`/* Low: AP, High: AOC */`, GPP26[1]). What the AoC does with the bus if its firmware is not running is G.
3. **Every DMA-capable multimedia block sits behind SysMMU v8**, and mainline's Exynos IOMMU driver stops at v7. Display, camera and video all depend on this.
4. **The camera is the subsystem least reachable by an independent OS.** The kernel side is a generic register proxy (LWIS). The knowledge lives in a closed HAL.

## 4. Gaps

- Exact silicon part numbers for touch, PMIC variants and the GPU core count: G.
- Which CSI-2 PHY mode (D-PHY or C-PHY) and lane count each sensor uses: not in the nodes read (E). The sensor-to-CSIS link mapping is probably in the HAL config (E).
- GS101 CSIS, DECON, DSIM and SysMMU IP versions relative to mainline-supported versions: G.
- S2MPU state at kernel entry: G. This is a hard prerequisite for any DMA in our kernel.
