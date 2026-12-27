# Writing a driver

This describes the model that exists today (D1, plus D2.1 to D2.3). The rest of D2 (a `Driver`
trait with `probe`/`remove`) will change the recipe below.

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
4. Add the kernel glue `kernel/src/<name>.rs`, modelled on `kernel/src/rtc.rs`:
   ```rust
   pub fn probe(p: &Probe) -> Result<(), ProbeError> {
       let dev = MyDriver::new(p.claim(0)?).map_err(|_| ProbeError::Failed("wrong device"))?;
       DEV.set(dev);                                   // static BootCell
       crate::interrupts::register_irq(p.node, 0, on_irq)?;
       Ok(())
   }
   fn on_irq() { if let Some(d) = DEV.get() { d.acknowledge(); } }
   ```
5. Add one line to `DRIVERS` in `kernel/src/devices.rs`:
   `driver("my-device", &["vendor,my-device"], crate::my_device::probe)`.
6. Run `cargo test`, `cargo kclippy`, `scripts/test-qemu.sh`.

## Checklist before a pull request

- [ ] Source for every hardware fact, in the crate's doc comment
- [ ] Host tests for the failure paths, not only the success path
- [ ] Interrupt handler acknowledges the device and does no blocking work
- [ ] A QEMU self-test if the device exists in QEMU
- [ ] `docs/` updated if the device adds a new rule or limit

## Limits today

One instance per driver (state is a static), except disks: `kernel/src/block.rs` is the model for
per-instance state (D2.3); interrupt handlers may carry their device
(`irqtable::IrqHandler`, D2.2) but are never unregistered; no
remove, suspend or resume; no clock, reset or regulator consumer API. See INVESTIGATION.md.
