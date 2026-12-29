# Typed kernel errors (F6 and F7, risk R8)

`docs/plans/reliability-and-energy-roadmap.md` (section "Error classification and propagation") asks for one
error enum per subsystem instead of `&'static str`, with explicit conversions, so that a
recoverable error cannot silently become fatal and a syscall can map each cause to an errno. This
document records what F6 and F7 changed, what they left alone, and how it was checked.

## The rule

| Class | What happens | Examples after F7 |
|---|---|---|
| Recoverable | Returned to the caller as a typed error; the caller decides | `SpawnError`, `UserMapError`, `displaydev::Error` |
| Contained | One object is dropped, the rest continue | `PciError` (the function stays unbound, the bus goes on) |
| Fatal | Invariant violated or the kernel cannot start: stop and report | `MemoryError`, `MmuError`, `ZoneError` (boot panics with the text) |

Fatal errors are still typed: the panic message is the error's `Display`, and a test can tell the
causes apart without matching text.

## What is typed now

| Enum | Where | Replaces | Causes |
|---|---|---|---|
| `ZoneError` | `crates/mm/src/zones.rs` | `zones::layout` strings | too many RAM ranges, range capacity, no storage for a frame bitmap |
| `MmuError` | `crates/kcore/src/mm.rs` | `enable`, `init_frames`, `init_heap`, `map_linear`, `map_device` | already enabled, no 4 KiB granule, no early pool, no root table, range capacity, a page-map error (wraps `paging::MapError`), zone error, frame overlap, no heap or heap metadata |
| `MappedError` | same | `probe_unmapped` | the address is mapped |
| `UserMapError` | same | `AddressSpace::{map_zeroed, map_shared, map, unmap, write, read, fork}` | too large, bad range, out of memory, conflict, unmapped, shared page, no ASID, no room for a mapping, not mapped by `map`, too many shared mappings (P3.1) |
| `window::WindowError` | `crates/mm/src/window.rs` | `Window::{insert, reserve_split, remove}` | not a mapped range, no gap or over the limit, no memory; `AddressSpace` maps it to `UserMapError` (P3.1) |
| `MemoryError` | `kernel/src/memory.rs` | `memory::{plan, init}` | bad image or DTB range, range capacity, no usable RAM, wraps `MmuError` |
| `SpawnError` | `kernel/src/process.rs` | `process::{spawn, spawn_path}`, the `exec` call | not an ELF, no address space, bad segment, segment outside user space, wraps `UserMapError`, no thread, wraps `vfs::Error` (file), bad arguments, malformed argument block, no memory, too many processes (P2) |
| `paging::PageError` | `crates/mm/src/paging.rs` | `protect_page`, `remap_page` | not mapped, in a block, occupied, refused arguments (P2.5) |
| `thread::ReplaceError` | `crates/kcore/src/thread.rs` | `replace_address_space`, `leave_address_space` | no current thread, kernel thread; `exec` maps it to `EINVAL` (P2.4) |
| `proctable::InsertError` | `crates/proctable` | `Table::insert` | full, no memory; `process.rs` maps it to `SpawnError` |
| `proctable::SendError` | `crates/proctable` | `Table::send` | no such process, neither the sender nor a descendant; `kill` maps it to `ESRCH`, `EPERM` (P3.5) |
| `proctable::AddError` | `crates/proctable` | `Table::add` | the process is ending or in `exec`, limit of threads, no memory; `thread_create` maps it to `EINTR`, `EAGAIN`, `ENOMEM` (P3.2) |
| `elf::Error` | `crates/elf` | `elf::parse`, `Image::{relocations, check_range}` | why a file is not loaded, among them more than 16 loadable segments; the loader maps it to `SpawnError` |
| `elf::LoadError` | `crates/elf` | `elf::parse`, `Image::relocations` | the file is bad (`elf::Error`) or its `Source` failed (the source's own error) (P3.0) |
| `proc::ArgError` | `crates/proc` | `ArgBlock`, `stack_image` | too many, too long, unterminated, NUL inside, no memory, does not fit |
| `displaydev::Error` | `crates/displaydev` | `displays::{fill, flush, claim}` | no display, framebuffer owned, the driver's own description (D2.8) |
| `vfs::Error` | `crates/vfs` | `fs::{open, lookup}`, `File`, the file system calls | not found, not a directory, is a directory, name too long, I/O, corrupt, unsupported, no memory, bad descriptor, too many files, invalid, read-only (P1) |
| `ext2::MountError` | `crates/fs/ext2` | `Ext2::mount`, reported by `fs::mount_root` (boot goes on) | not ext2, incompatible features, bad superblock, disk error, no memory (P1) |
| `PciError` | `kernel/src/pci.rs` | `bind_virtio` | not coherent, capability layout, I/O BAR, window full, BAR claim refused, no interrupt route, IOMMU not bound, unexpected header, driver bind (carries `BindError`) |
| `IommuError` | `kernel/src/iommu.rs` | `attach`, `attach_scratch`, `detach` | IOMMU not bound, no IOMMU, stream attached, out of ASIDs, no free stream, not attached, wraps `smmu_v3::Error` (F7) |
| `IrqError` | `kernel/src/interrupts.rs` | `register`, `register_exclusive`, `init_secondary` | controller not up, no redistributor, wrong parent, bad specifier, line in use, INTID out of range, wraps `gic_v3::Error` (F7) |
| `DeviceError` | `kernel/src/virtio.rs` | `Device::{transport, register_irq, dma}` | transport, IOMMU bypass, interrupt, interrupt set-up through the device tree, IOMMU domain (F7) |
| `BindError` | `kernel/src/virtio.rs` | `virtio::bind` | wraps the three below (F7) |
| `BlockError` | `kernel/src/block.rs` | every `block::` function | already bound, no disk, not bound, not whole sectors, timed out, wraps `DeviceError` and `virtio_blk::Error` (F7) |
| `BindError` (input), `BindError` (display) | `input.rs`, `display.rs` | their `bind` | already bound, no memory (input), wraps `DeviceError` and the driver's error (F7) |

Conversions are explicit `From` impls (`MapError` into `MmuError`, `ZoneError` into `MmuError`,
`MmuError` into `MemoryError`, `UserMapError` into `SpawnError`). The display driver turns its own errors into
`displaydev::Error::Device` with their text. No blanket error trait is used: boot, interrupt and syscall contexts differ.

The `spawn`, `exec` and `fork` system calls turn a `SpawnError` into an errno (`SpawnError::errno`, exhaustive):
not an ELF, bad segment, outside user space and mapping errors other than memory
are `ENOEXEC`; no address space (or no ASID), no thread or a full process table is `EAGAIN`; no memory is `ENOMEM`; bad arguments are
`E2BIG`; a block that does not end with a NUL is `EINVAL`; a file error has the errno `open` would give.

`Display` text is unchanged for every message that existed before, so reports and any text people
search for read the same.

## Syscall boundary

A syscall returns an errno, never a typed error. The mapping is a function with an exhaustive
`match`, so a new variant cannot compile until it is given an errno:
`process.rs::display_errno` (`NoDisplay` is `ENODEV`, a GPU failure is `EIO`) and
`files.rs::errno` for `vfs::Error` (the table is in [`filesystem.md`](filesystem.md)).

One behaviour changed on purpose: `fb_flush` and `fill_rect` with no display bound used to return
`EIO` for every failure; `NoDisplay` is now `ENODEV`, as `fill_rect` already returned when it checked
the size first. `read_input`'s `ENOMEM` mapping is from F5 (`overflow-and-allocation-failure.md`).

## Not done: what is still `&'static str`

After F7, 3 `Result<_, &'static str>` signatures remain in `kernel/`, `crates/kcore` and
`crates/mm` (counted with a grep of that exact form; about 45 before F6, 25 after F6):
`devices::console_from_dt` and `sched::{init, init_secondary}`. All three are fatal at boot and are
not on any syscall path.

Two kinds of string remain on purpose:

* `ProbeError::Failed(&'static str)` is the device-graph engine's own type. The typed errors
  convert to it through `as_str()` at the probe boundary (`virtio::probe`, `interrupts::register_irq`),
  so the typed value is the one that is built, tested and kept up to that point.
* `DeviceError::IrqSetup(&'static str)` carries the device-tree interrupt failure, which arrives
  from `interrupts::register_irq` as a `ProbeError`. Typing that means typing `ProbeError`.

The driver crates under `crates/drivers/` already have their own typed `Error` enums (with
`as_str`); they were not changed. No REL-006 test (initialisation that fails halfway releases what it
took) was written; only `spawn` has a leak check (below).

## Verification

* Host tests: `ZoneError` variants and text (`crates/mm`): two new tests, and `too_many_banks` now checks the variant.
* Selftest row `typed-errors` (QEMU, `-smp 4`): `spawn` of garbage gives `Err(SpawnError::NotElf)`; five
  user-mapping calls give `BadRange`, `TooLarge`, `Ok`, `Conflict`, `Unmapped`; the free frame count is
  the same before and after; the `Display` text of two variants is checked.
* F7: the selftest row `virtio-blk-refusals` now asserts the variants: a read past the end is
  `Err(Driver(OutOfRange))`, a partial sector is `Err(NotWholeSectors)`.
* The existing suite is the regression check for the unchanged text and paths, including the row that
  needs `FAILED (device bypasses its IOMMU` three times, which now travels through `DeviceError`,
  `BlockError`/`BindError` and `PciError` and must read the same.

Limits: `OutOfMemory` for a user page and the `MmuError` boot causes are not injected (the
allocation hook of F5 covers the heap, not frames); the display errno mapping has no QEMU row that
makes the GPU fail.
