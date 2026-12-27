# Writing a driver

This describes the model that exists today (D1, and D2 up to the `Driver` trait, D2.4).

## Rules

1. The driver crate has `#![forbid(unsafe_code)]` and reaches registers only through
   `mmio::Io`. It never depends on `kcore`. (Enforced by
   `crates/drivers/template/tests/conventions.rs`.)
2. Every register, bit and timing has a source: datasheet, specification, or code at a pinned
   revision. Mark anything unverified as unverified. Never invent a measurement.
3. `new` checks the device identity first and returns an error for another device, without
   writing to it.
4. The kernel never dereferences user pointers; a driver never takes one.
5. Device memory shared with hardware goes through `mmio::dma::DmaMemory`. Only
   `dma-coherent` devices are supported.

## Recipe

1. Copy `crates/drivers/template` to `crates/drivers/<name>`; rename the package.
2. Add it to `members` and `default-members` in the root `Cargo.toml`, and to
   `[workspace.dependencies]`.
3. Replace the register map and driver with yours. Keep the tests: identity refused, nothing
   written on a refused device, start-up state, each operation, interrupt acknowledge.
   Model any non-memory register behaviour (write-1-to-clear, read-clears) with
   `MockIo::on_write` or `script_reads`, or the tests will pass for the wrong reason.
4. Add the kernel glue `kernel/src/<name>.rs`, modelled on `kernel/src/rtc.rs`. One value is one
   device; keep no per-device state in statics:
   ```rust
   pub struct My { chip: MyDriver<OwnedMmio>, line: Line }

   impl Driver for My {
       fn probe(p: &Probe) -> Result<Arc<Self>, ProbeError> {
           let my = Arc::new(My {
               chip: MyDriver::new(p.claim_owned(0)?).map_err(ProbeError::Failed)?,
               line: p.irq(0)?,
           });
           my.line.attach(my.clone())?;
           Ok(my)
       }
       fn remove(&self) -> Result<(), &'static str> {
           self.line.release().map_err(|e| e.as_str())?; // first: no handler runs after this
           self.chip.stop();
           Ok(())
       }
   }

   impl IrqHandler for My {
       fn handle(&self) { self.chip.acknowledge(); }
   }
   ```
   `remove` must also withdraw the device from any list consumers find it in. Do not hold a lock
   that `handle` takes while calling `release`: it waits for the handler.

   `shutdown` is optional. It runs when the machine is about to power off or reset, from a thread,
   on consumers before their suppliers. Stop what the next kernel would not expect (an armed
   alarm, DMA) and return in bounded time. The instance stays bound and `remove` is not called.
   Disks are not drivers' business here: the block class's `BlockDevice::shutdown` flushes them.
5. Add one line to `DRIVERS` in `kernel/src/devices.rs`:
   `driver::<crate::my_device::My>("my-device", &["vendor,my-device"])`.
6. Run `cargo test`, `cargo kclippy`, `scripts/test-qemu.sh`.

## Checklist before a pull request

- [ ] Source for every hardware fact, in the crate's doc comment
- [ ] Host tests for the failure paths, not only the success path
- [ ] Interrupt handler acknowledges the device and does no blocking work
- [ ] A QEMU self-test if the device exists in QEMU, including `unbind` and `bind`
- [ ] `docs/` updated if the device adds a new rule or limit

## Pitfalls

Each of these came up while building D2.

Interrupts and teardown:

- Taking a handler off its line is not enough: it may still be running on another CPU.
  `Line::release` waits for it, so call it before stopping the device.
- A handler cannot release its own line (`IrqError::InHandler`): it would wait for itself.
- Do not sleep, flush or allocate in a handler. Wake a thread, as the power key does
  (`power::request`).
- Do not call a driver or drop its last reference inside `IrqCell::with`: interrupts are masked.
  Take the value out, then drop it outside.
- Treat a repeated button edge as contact bounce before giving it a meaning of its own.

Disks and shared resources:

- To shut a disk down, take the driver out first and flush second. The other order lets a write
  land after the flush.
- "The first disk" is not stable. Probe order differs between virtio-mmio and PCI, and a rebound
  disk moves to the end of the registry. Identify a disk by its content.
- Interrupt lines are not shared. QEMU `virt` routes PCI INTx to four lines by slot, so a function
  whose line is taken stays unbound.
- `BootCell::set` panics once secondary CPUs run. State that `bind` can set again belongs in the
  instance or in an `IrqCell`.

Tests:

- `scripts/qemu.sh` boots the image that is already built. Run `scripts/build.sh release` first and
  check that your new `TEST` line is in the log.
- Some harness runs break devices on purpose. Compare the device graph before and after your test;
  do not require it to be healthy.
- An alarm set for the current second is missed if the second ends first. Retry it.

## Limits today

Drivers listed as `fixed` in `DRIVERS` predate the trait: one instance (except disks) and no
removal. There is no suspend or resume hook, and no clock, reset or regulator consumer
API. Interrupt lines are not shared. See ../plans/driver-and-linux-parity-plan.md.
