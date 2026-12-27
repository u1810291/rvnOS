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

## Limits today

Drivers listed as `fixed` in `DRIVERS` predate the trait: one instance (except disks) and no
removal. There is no suspend or resume hook, and no clock, reset or regulator consumer
API. Interrupt lines are not shared. See IMPLEMENTATION-PLAN.md.
