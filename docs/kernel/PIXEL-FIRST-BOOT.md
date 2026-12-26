# First boot on the Pixel 6 Pro (experiment E3 / V3)

Goal: learn, with as little risk as possible, whether the Pixel's bootloader starts this kernel,
at which exception level, and what it hands over. Nothing is flashed: images go to RAM with
`fastboot stage` + `fastboot boot`, and a reboot returns the phone to stock.

Evidence grades follow the Track 1/2 reports: **measured** = I ran it on this Mac;
**sourced** = taken from the cited document, not tried here; **unverified** = nobody has
tried it on a raven.

## 1. Packaging (host only, measured 2026-12-26)

```
bash scripts/pixel-bootimg.sh [cmdline]      # default cmdline: "selftest"
```

It builds `target/pixel/boot.img` (the kernel, `Image.lz4`) and `target/pixel/vendor_boot.img`
(DTB, empty vendor ramdisk, cmdline), both header v4, and talks to no device. It downloads
`mkbootimg` from AOSP at a pinned commit, so review it before the first run. Needs `lz4`,
`cpio` and `python3`.

Checked by the script and by hand on this tree (K9, `cb0dd5c`):

| Check | Result |
|---|---|
| `boot.img` magic and header version | `ANDROID!`, 4 |
| `vendor_boot.img` magic and header version | `VNDRBOOT`, 4 |
| Page size, vendor ramdisk, cmdline | 0x800, 52 bytes (empty cpio), `selftest` |
| DTB inside `vendor_boot.img` equals the input DTB | identical |
| Kernel inside `boot.img` equals `Image.lz4` | identical |
| Sizes against the 64 MiB partitions | 249,856 B and 71,680 B |
| arm64 Image header (decompressed) | magic `ARM\x64` at 0x38, `text_offset` 0, image size 0x7e000, flags 0xa (little-endian, 4 KiB pages, placement anywhere) |

What this does **not** show: that ABL accepts the images. That is the experiment.

## 2. What you need before touching the phone

| Item | Why | Status |
|---|---|---|
| A phone you can wipe (a spare is strongly preferred) | `fastboot flashing unlock` erases user data (Q6-02) | decision pending |
| Bootloader `slider-16.4-14330915` or newer (`slider-17.0-15681480` is known good) | Older ones crash without a DTBO or patch the DT with downstream paths (Q5-11) | check with `fastboot getvar version-bootloader` |
| 1.8 V USB-C UART adapter (USB-Cereal type) | Without it the first boot is blind; there is no other output (Track 1 §3.5) | decision pending |
| `fastboot` (Android platform-tools) | Not installed on this Mac | `brew install --cask android-platform-tools` |

Read the Q5/Q6 notes in `docs/research_notes/` for the sources behind each line.

## 3. Procedure (sourced, never run on this phone)

1. **Stock first.** Boot Android, enable Developer options and OEM unlocking, then
   `adb reboot bootloader`. Check `fastboot getvar version-bootloader`.
2. **UART on stock.** With the adapter connected (try both cable orientations: it has no
   orientation detection, Q5-07):
   `fastboot oem uart enable`, then `fastboot oem uart config 3000000`;
   host: `screen -fn /dev/cu.usbserial* 3000000`. Reboot to the bootloader and confirm ABL
   prints. **Do not go on until the stock bootloader is visible on the UART**: otherwise a
   silent kernel cannot be told from a dead adapter.
3. **Unlock** (wipes data): `fastboot flashing unlock`, confirm on the phone.
4. **Disable verification** (Q6-15): `fastboot oem disable-verification`.
5. **Boot from RAM:**
   ```
   fastboot stage target/pixel/vendor_boot.img
   fastboot boot  target/pixel/boot.img
   ```
6. **Recover** from a hang or crash: hold Power + Volume Down for about 60 s to return to the
   bootloader (Q6-17, Q6-23). Nothing was written, so a normal reboot gives stock Android.

## 4. Checklist: what each outcome tells you

Tick them in order; stop at the first failure and use the matching fallback.

| # | Observation | Means | If it fails |
|---|---|---|---|
| 1 | Stock ABL text on the UART at 3000000 8N1 | Adapter, orientation, voltage and baud are right | Swap orientation; check 1.8 V; try 115200 (Q5-05 lists both rates) |
| 2 | `fastboot stage` and `fastboot boot` return without an error | ABL accepted the header v4 images and sizes | Read the fastboot message; try an uncompressed `Image`, then a non-empty vendor ramdisk |
| 3 | ABL prints `Starting Linux kernel` (or similar) after the load lines | ABL found a kernel and tried to run it | Compare the load lines with the stock log; check `/chosen/bootargs` exists (ABL crashes without it) |
| 4 | Our banner appears | The kernel runs, the entry code works, the UART driver is right for this SoC | Silence after step 3 = fault before the first print: see "Debugging a silent kernel" |
| 5 | Entry EL printed | EL2 or EL1: tells which entry path real hardware uses | Report it; both paths are tested in QEMU |
| 6 | MIDR printed | A55 expected on the boot CPU (Track 1) | Anything else: record it, it changes the CPU plan |
| 7 | `/memory` in the DTB passed by ABL, or not | Whether we must take memory from elsewhere | Record it |
| 8 | `mm` lines and `TEST mmu-*`, `frames` | First real check of cache enable, the high-half map, and the 9 `no-map` regions staying unmapped | A fault here is the most informative result: capture ESR, FAR and ELR |
| 9 | `smp` lines: which secondaries came up via PSCI | PSCI conduit and CPU ids on this phone | Single-CPU first; record the PSCI error code |
| 10 | `pan:` line | Whether PAN exists on the boot CPU | Informational |

Everything before step 4 is the bootloader's behaviour; from step 4 on it is ours.

## 5. Debugging a silent kernel

- Check step 1 again: the adapter, not the kernel, is the likelier culprit.
- The only output channel is the UART at the address the DT gives (`serial@10a00000` in the
  Linaro log, Q5-09). The kernel reads it from the DTB; the early tables assume the UART sits
  in GiB 0 or in the image's or the DTB's GiB (CLAUDE.md, K9.3 known limits). If it does not,
  that is a bug to fix, not a hardware fault.
- A faster fault test: boot a minimal image that only writes one byte to the UART. That
  separates "ABL did not run it" from "our entry code faulted".
- Write down the exact bootloader version and the first 40 lines of the UART log in the
  experiment record before changing anything.

## 6. Not in scope for E3

Flashing anything, relocking, touching `vbmeta`, `avb_custom_key`, the modem, or the
bootloader partitions. Relocking with an unsigned `boot` can fail verification and its
brick behaviour on Pixel 6 is undocumented (Q6-14). Stay with RAM boot.
