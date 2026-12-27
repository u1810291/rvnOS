# Typed kernel errors (F6, risk R8)

`docs/kernel/RESEARCH-ROADMAP.md` (section "Error classification and propagation") asks for one
error enum per subsystem instead of `&'static str`, with explicit conversions, so that a
recoverable error cannot silently become fatal and a syscall can map each cause to an errno. This
document records what F6 changed, what it left alone, and how it was checked.

## The rule

| Class | What happens | Examples after F6 |
|---|---|---|
| Recoverable | Returned to the caller as a typed error; the caller decides | `SpawnError`, `UserMapError`, `DisplayError` |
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
| `UserMapError` | same | `AddressSpace::{map_zeroed, map_shared, write}` | too large, bad range, out of memory, conflict, unmapped |
| `MemoryError` | `kernel/src/memory.rs` | `memory::{plan, init}` | bad image or DTB range, range capacity, no usable RAM, wraps `MmuError` |
| `SpawnError` | `kernel/src/process.rs` | `process::spawn` | not an ELF, no address space, bad segment, segment outside user space, wraps `UserMapError`, no thread |
| `DisplayError` | `kernel/src/display.rs` | `display::{fill, flush}` | no display, wraps `virtio_gpu::Error` |
| `PciError` | `kernel/src/pci.rs` | `bind_virtio` | not coherent, capability layout, I/O BAR, window full, BAR claim refused, no interrupt route, IOMMU not bound, unexpected header, driver bind |

Conversions are explicit `From` impls (`MapError` into `MmuError`, `ZoneError` into `MmuError`,
`MmuError` into `MemoryError`, `UserMapError` into `SpawnError`, `virtio_gpu::Error` into
`DisplayError`). No blanket error trait is used: boot, interrupt and syscall contexts differ.

`Display` text is unchanged for every message that existed before, so reports and any text people
search for read the same.

## Syscall boundary

A syscall returns an errno, never a typed error. The mapping is a function with an exhaustive
`match`, so a new variant cannot compile until it is given an errno:
`process.rs::display_errno` (`NoDisplay` is `ENODEV`, a GPU failure is `EIO`).

One behaviour changed on purpose: `fb_flush` and `fill_rect` with no display bound used to return
`EIO` for every failure; `NoDisplay` is now `ENODEV`, as `fill_rect` already returned when it checked
the size first. `read_input`'s `ENOMEM` mapping is from F5 (`ALLOC-FAILURE.md`).

## Not done: what is still `&'static str`

25 `Result<_, &'static str>` signatures remain in `kernel/` and `crates/kcore`/`crates/mm`
(counted with a grep of that exact form; about 45 before F6):

| Files | Count | Why left |
|---|---|---|
| `block.rs` | 9 | the virtio device layer below it is not typed |
| `virtio.rs` | 5 | `Device::{transport, register_irq, dma}`, `bind`: the layer the drivers share; typing it is the next step and touches `block`, `input`, `display::bind` and `PciError::Driver` |
| `interrupts.rs`, `iommu.rs` | 3 + 3 | boot-time, fatal or contained; not on any syscall path |
| `sched.rs` | 2 | `init`, `init_secondary`: fatal at boot |
| `devices.rs`, `display.rs`, `input.rs` | 1 each | `console_from_dt`, `display::bind`, `input::bind`: call the virtio layer |

The driver crates under `crates/drivers/` already have their own typed `Error` enums (with `as_str`);
they were not changed. No REL-006 test (initialisation that fails halfway releases what it took)
was written; only `spawn` has a leak check (below).

## Verification

* Host tests: `ZoneError` variants and text (`crates/mm`): two new tests, and `too_many_banks` now checks the variant.
* Selftest row `typed-errors` (QEMU, `-smp 4`): `spawn` of garbage gives `Err(SpawnError::NotElf)`; five
  user-mapping calls give `BadRange`, `TooLarge`, `Ok`, `Conflict`, `Unmapped`; the free frame count is
  the same before and after; the `Display` text of two variants is checked.
* The existing suite is the regression check for the unchanged text and paths.

Limits: `OutOfMemory` for a user page and the `MmuError` boot causes are not injected (the
allocation hook of F5 covers the heap, not frames); the display errno mapping has no QEMU row that
makes the GPU fail.
