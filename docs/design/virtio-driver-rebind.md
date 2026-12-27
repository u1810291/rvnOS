# Removing and rebinding virtio drivers (D2.7)

Status (2026-12-27): **approved design, not implemented.** Step D2.7 of
[`driver-and-linux-parity-plan.md`](../plans/driver-and-linux-parity-plan.md).

Today the virtio disk, display and input drivers leak their registers and state, so `unbind`
refuses them. This design gives each device one owned instance that can be stopped and dropped.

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
The registry handle holds a `Weak<Disk>`: an old handle gets `NotBound` and does not keep the disk
alive. The primary disk is remembered by path for the whole boot, so it is primary again after a
rebind.

Remove order:

1. unregister from the block class
2. take the driver out, which waits for the request in progress (it may already be gone after shutdown)
3. release the interrupt; **if that fails, put the driver back, register again and return the error**
4. drop the driver, which resets the device
5. turn off bus mastering
6. detach the IOMMU domain; a failure is logged and removal still succeeds
7. give back the registers

A probe that fails after taking the interrupt releases it.

## Display (task B)

State moves from statics into an instance. Displays are kept in a list, and user space sees the first.

`remove` first claims the framebuffer owner with a sentinel (0 to `u64::MAX`). If a process owns the
framebuffer, removal is refused, because its mapped frames would otherwise be freed. `fb_map` must
claim ownership *before* it looks up the framebuffer, or a removal could happen between the two.

## Input (task C)

One instance per device, all feeding one event queue. When the last device goes, readers asleep in
`read_input` are woken and get an error.

Until tasks B and C are done, display and input use a leaked instance that refuses removal.

## Tests

| Test | Checks |
|---|---|
| `disk-rebind` (new) | four unbind/bind cycles lose no heap, frames or PCI window space |
| `virtio-blk-multi`, block class | an old handle gets `NotBound` after unbind |
| `disk-shutdown` | unbind and bind work after shutdown |
| PCI graph | a real unbind/bind of a PCI function |
| Display, input (new) | two of each bind; unbinding a mapped display is refused; a sleeping reader wakes |

All run on virtio-mmio, PCI, and PCI behind the SMMU.
