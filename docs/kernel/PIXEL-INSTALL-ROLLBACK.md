# Pixel 6 Pro: install, test, rollback (simplified)

Short version of [`PIXEL-FIRST-BOOT.md`](PIXEL-FIRST-BOOT.md). Read that file for the sources and the
full checklist.

**Status: not run on a phone.** The device-side commands come from Track 2 (Q5/Q6) and are sourced but
unverified on this phone. Only the packaging step is measured (on the Mac).

**Why this is low-risk:** the kernel is booted from RAM with `fastboot boot`. Nothing is written to
flash, so a reboot returns the phone to stock Android.

## 0. Before touching the phone (Mac, safe)

1. `bash scripts/pixel-bootimg.sh`. It writes `target/pixel/boot.img` and `vendor_boot.img` and prints
   `kernel round-trip: identical` and the DTB equivalent.
2. `brew install --cask android-platform-tools` (provides `fastboot`).
3. **Back up the phone.** Unlocking the bootloader wipes user data.
4. Get a 1.8 V UART adapter (USB-Cereal type). Without it the first boot can't be debugged if the
   kernel is silent.

## 1. Install (one-time unlock, then RAM boot)

1. On the phone: Developer options, then OEM unlocking. The bootloader should be `slider-16.4` or
   newer (`slider-17.0-15681480` is known good).
2. Reboot to the bootloader (Power + Volume Down), then:
   ```
   fastboot flashing unlock              # wipes the phone
   fastboot oem disable-verification
   fastboot oem uart enable
   fastboot oem uart config 3000000      # 3000000 8N1; some sources say 115200
   ```
3. Boot the kernel from RAM:
   ```
   fastboot stage target/pixel/vendor_boot.img
   fastboot boot  target/pixel/boot.img
   ```

## 2. Test (in order; stop at the first failure)

Watch the UART. The first session should aim only at steps 1–4: a banner proves the image format and
entry are correct.

| # | Observe | Means |
|---|---|---|
| 1 | Stock bootloader text on the UART | Wiring and baud rate are right |
| 2 | `fastboot stage` and `fastboot boot` succeed | The bootloader accepts the images |
| 3 | "Starting Linux kernel" | Control reached our kernel's entry |
| 4 | Our banner | The kernel runs and the UART driver works |
| 5 | Exception level and MIDR (Cortex-A55 expected) | CPU identification works |
| 6 | `/memory` found in the DTB | The device tree is parsed |
| 7 | `mm` lines, `TEST mmu-*` pass | The MMU and page tables work |
| 8 | `smp` lines | Secondary cores start |
| 9 | `pan:` line | PAN behaviour on real hardware |

Steps 5–9 are unverified against the kernel's actual print format. See section 4 of
`PIXEL-FIRST-BOOT.md`.

## 3. Rollback (least to most drastic)

| Problem | Fix |
|---|---|
| Kernel hangs or panics | Hold Power for about 10 s. The phone reboots into stock Android. |
| Stuck or black screen | Hold Power + Volume Down for about 60 s to reach the bootloader, then `fastboot reboot`. |
| `fastboot boot` rejected | Nothing changed. Fix the image or the bootloader version and retry. |
| Want a locked, fully stock phone | `fastboot flashing lock`. This wipes the phone again; do it only once stock Android boots. |

Avoid in the first test: `fastboot flash` of anything, and relocking while a custom image is the only
thing that boots.

## Risks

- **Unlock wipes the phone.** This is the one step that can't be undone; the backup in step 0 covers it.
- **Not verified on this phone.** Every device-side command is sourced, not run.
- **Old bootloader.** Update stock Android first if it is older than `slider-16.4`.
