#!/usr/bin/env python3
"""Validates a kernel Image against the arm64 boot protocol header and the link it came from.

Checks: magic, flags, text_offset, that image_size equals __image_end from the ELF and
covers the file, and that the ELF has only R_AARCH64_RELATIVE dynamic relocations (the
only kind entry.s applies). Exits non-zero on any failure.
"""
import struct, subprocess, sys

image_path, elf_path, tools = sys.argv[1], sys.argv[2], sys.argv[3]
data = open(image_path, "rb").read()
code0, code1, text_offset, image_size, flags, r2, r3, r4, magic, r5 = struct.unpack_from("<IIQQQQQQII", data, 0)
errors = []
if magic != 0x644D5241:
    errors.append(f"bad magic {magic:#x}")
if (code0 >> 26) != 0b000101:
    errors.append(f"code0 {code0:#x} is not a B instruction")
if text_offset != 0:
    errors.append(f"text_offset {text_offset:#x} != 0")
if flags != 0xA:
    errors.append(f"flags {flags:#x} != 0xa (LE, 4K, anywhere)")

nm = subprocess.run([f"{tools}/llvm-nm", elf_path], capture_output=True, text=True, check=True).stdout
syms = {l.split()[2]: int(l.split()[0], 16) for l in nm.splitlines() if len(l.split()) == 3}
if image_size != syms.get("__image_end"):
    errors.append(f"image_size {image_size:#x} != __image_end {syms.get('__image_end', 0):#x}")
if image_size < len(data):
    errors.append(f"image_size {image_size:#x} smaller than file {len(data):#x}")

relocs = subprocess.run([f"{tools}/llvm-objdump", "-R", elf_path], capture_output=True, text=True, check=True).stdout
kinds = {l.split()[1] for l in relocs.splitlines() if "R_AARCH64" in l}
if kinds - {"R_AARCH64_RELATIVE"}:
    errors.append(f"unsupported dynamic relocations: {sorted(kinds - {'R_AARCH64_RELATIVE'})}")

if errors:
    print("check-image: FAIL\n  " + "\n  ".join(errors))
    sys.exit(1)
print(f"check-image: OK  file {len(data)} B, image_size {image_size} B, relocations {sorted(kinds) or 'none'}")
