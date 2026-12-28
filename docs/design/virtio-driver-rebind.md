# Removing and rebinding virtio drivers (D2.7)

Status (2026-12-27): **implemented.** Tasks: A (framework and disk), B (display), C (input).
Step D2.7 of
[`driver-and-linux-parity-plan.md`](../plans/driver-and-linux-parity-plan.md).

Before this step the virtio disk, display and input drivers leaked their registers and state, so `unbind`
refused them. This design gives each device one owned instance that can be stopped and dropped.

## Driver trait

- `trait Driver { remove; shutdown }` is all the device graph needs from a bound device.
- `trait DtDriver: Driver + Sized { probe(&Probe) }` is for drivers probed from the device tree.
- A PCI driver's probe takes a `&'static PciFunction` and returns `Arc<dyn Driver>`.
- `ProbeFn` has three forms: `Instance` (device tree), `InstancePci`, and `Fixed` (cannot be removed:
  GIC, timer, SMMU, PCI host bridge). `probe_all` and `bind` share one dispatch function.

## Ownership

- **Registers.** `Regs { region: Arc<OwnedMmio>, offset, len }` implements `Io`. The claim is given
  back when the last `Regs` is dropped.
- **Device.** `virtio::Device` owns its label, path, interrupt line and IOMMU attachment. A virtio
  type without a driver stays bound through a small instance that only holds the registers.
- **PCI function.** The first probe sizes the BARs and allocates their addresses, which are kept with
  the function. Later probes reuse them, so rebinding uses no new window space, and touch nothing
  before the registers are claimed. Dropping the function's hardware object turns off memory
  decoding and bus mastering.
- **Interrupt.** The line is resolved once with `interrupts::resolve_spec` and released by the driver.

## Disk (task A)

`Disk` owns its `Device`; the virtio driver field is declared before it, so it is dropped first.
The registry handle and the primary-disk record share one link, a cell holding a `Weak<Disk>`. It
is upgraded under the cell's lock and emptied on removal, so an old handle gets `NotBound` and no new
reference can appear. `devices::unbind` then waits up to 1 s for calls already inside the disk, so the
registers are free when it returns; without that wait an immediate rebind was refused. The primary disk is remembered by path for the whole boot, so it is primary again after a
rebind.

Remove order:

1. empty the link and unregister from the block class
2. take the driver out, which waits for the request in progress (it may already be gone after shutdown)
3. release the interrupt; **if that fails, put the driver back, register again and return the error**
4. drop the driver, which resets the device
5. turn off bus mastering
6. detach the IOMMU domain; a failure is logged and removal still succeeds
7. give back the registers

A probe that fails after taking the interrupt releases it.

## Display (task B)

State lives in one instance per GPU. Displays are kept in a list; the first is the active one, which
user space sees. A display that is bound again goes to the end.

The framebuffer's owner is part of the display: free, a process, or "being removed". `fb_map` claims
ownership *before* it looks up the framebuffer, or a removal could happen between the two. Removal
is refused while a process owns the framebuffer, because its mapped frames would otherwise be freed.

Remove order: mark the owner as "being removed", take the driver out, release the interrupt (if that
fails, put everything back and refuse), and only then leave the list. Leaving earlier would let a
process claim the second display while the first may still stay active. Drawing calls refuse a display
that is being removed without queueing for its driver, or they would starve the removal.

Two rules this depends on:

- **Mapping is all or nothing.** `AddressSpace::map_shared` takes back what it wrote on an error.
  Otherwise a failed `fb_map` would leave framebuffer pages mapped in a process that does not own them.
- **Ownership ends with the mapping.** The address space that maps the framebuffer releases it when it is
  dropped, after its translations are gone, and every thread of the process holds that address space (P3.1, P3.2).

## Input (task C)

One instance per device, all feeding one event queue.

- The number of devices is kept in the queue, under the same lock as the sleeping reader. A reader
  checks for a device and registers itself in one step; otherwise the last device could go in between
  and the reader would sleep for good.
- When the last device goes, the sleeping reader is woken and gets "no device". Events already queued
  are delivered first.
- There is one reader slot. A second reader takes it and wakes the first, which returns with nothing.
- The probe drains the device once after installing the driver. An interrupt that came earlier was
  acknowledged with nothing to drain, and virtio-mmio lines are edge-triggered.

A key held down while its keyboard is removed gets no release event.

## Tests

| Test | Checks |
|---|---|
| `disk-rebind` (new) | four unbind/bind cycles lose no heap, frames or PCI window space; an old handle gets `NotBound` |
| `disk-unbind-busy` (new) | 32 cycles while three threads read: every read is right or `NotBound` |
| `disk-unbind-refused` (new) | the interrupt cannot be released: the disk stays in service |
| `disk-probe-undo` (new) | a probe that fails, before and after the handler is installed, gives everything back |
| `disk-shutdown` | unbind and bind work after shutdown |
| PCI graph | a real unbind/bind of a PCI function |
| `display-rebind`, `-unbind-busy`, `-unbind-refused`, `-probe-undo` (new) | as for the disk |
| `display-unbind-mapped` (new) | refused while a process owns the framebuffer, allowed after it exits |
| `virtio-gpu-multi` (new) | two displays; removing the first leaves the second active |
| `map-shared-conflict` (new) | a mapping that collides leaves nothing behind |
| `input-rebind`, `-unbind-refused`, `-probe-undo` (new) | as for the disk; the event queue is not allocated again |
| `input-unbind-reader`, `-two-readers` (new) | a sleeping reader is woken by the last removal, or by a second reader |
| `input-reader-race` (new) | 256 removals while a reader enters `read`: none sleeps for good |
| `virtio-input-multi` (new) | two keyboards: the service stays while either is bound |
| keys through a rebound input device (new) | a real key press reaches `init` through a keyboard that was removed and bound again |

All run on virtio-mmio, PCI, and PCI behind the SMMU (the PCI graph test on PCI only).

Not tested: the 1 s deadline in `unbind`, a failed domain detach, a shutdown racing an
unbind, a refused display removal while processes claim it, and in QEMU the TLB invalidation after a
mapping fails part way (the page-table part has host tests). No test notices if the probe's drain is
left out. `input-reader-race` depends on timing: with the bug put back it failed in 8 of 12 boots, so
one pass is not proof.
