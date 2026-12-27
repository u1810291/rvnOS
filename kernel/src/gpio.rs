//! PL061 GPIO controllers and `gpio-keys` (power button on QEMU virt: `system_powerdown`
//! pulses GPIO 3). On the Pixel the keys sit on GS101 pin controllers (driver: V5).

use alloc::sync::Arc;
use alloc::vec::Vec;

use devgraph::ProbeError;
use kcore::resources::OwnedMmio;
use kcore::sync::IrqCell;
use pl061::{Edge, Pl061};

use crate::devices::{Driver, DtDriver, Probe};
use crate::interrupts::{IrqHandler, Line};

/// Linux input event code of the power key (`include/uapi/linux/input-event-codes.h`).
const KEY_POWER: u32 = 116;

pub struct Gpio {
    node_offset: usize,
    chip: Pl061<OwnedMmio>,
    line: Line,
    /// Per pin: Linux key code of the key wired to it.
    keys: IrqCell<[Option<u32>; pl061::PINS as usize]>,
}

/// The controllers in service, for consumers to find by device-tree node.
static CONTROLLERS: IrqCell<Vec<Arc<Gpio>>> = IrqCell::new(Vec::new());

impl DtDriver for Gpio {
    fn probe(p: &Probe) -> Result<Arc<Self>, ProbeError> {
        let gpio = Arc::new(Gpio {
            node_offset: p.node.offset(),
            chip: Pl061::new(p.claim_owned(0)?).map_err(ProbeError::Failed)?,
            line: p.irq(0)?,
            keys: IrqCell::new([None; pl061::PINS as usize]),
        });
        gpio.line.attach(gpio.clone())?;
        CONTROLLERS.with(|c| c.push(gpio.clone()));
        Ok(gpio)
    }
}

impl Driver for Gpio {
    /// Consumers are gone (the device graph removes them first), so every pin is masked.
    fn remove(&self) -> Result<(), &'static str> {
        self.line.release().map_err(|e| e.as_str())?;
        let removed = CONTROLLERS.with(|c| {
            let at = c.iter().position(|g| core::ptr::eq(&**g, self))?;
            Some(c.swap_remove(at))
        });
        drop(removed); // outside the lock
        Ok(())
    }
}

impl IrqHandler for Gpio {
    fn handle(&self) {
        let pending = self.chip.take_pending();
        for pin in (0..pl061::PINS).filter(|&p| pending & (1 << p) != 0) {
            match self.keys.with(|k| k[pin as usize]) {
                Some(KEY_POWER) => {
                    kprintln!("\ngpio-keys: power key pressed (GPIO {pin})");
                    // Flushing sleeps, so a thread does the work. A second press is the way
                    // out of a hang, and acts at once; the rest of this batch is ignored.
                    crate::power::request(crate::power::Action::Off);
                    return;
                }
                Some(code) => kprintln!("\ngpio-keys: key code {code} pressed (GPIO {pin})"),
                None => {}
            }
        }
    }
}

/// `gpio-keys`: each child node is a key with `gpios = <&controller pin flags>` and
/// `linux,code`.
pub struct GpioKeys {
    pins: Vec<(Arc<Gpio>, u8)>,
}

impl DtDriver for GpioKeys {
    fn probe(p: &Probe) -> Result<Arc<Self>, ProbeError> {
        // Dropped on an error: the keys set up so far are taken off again.
        let mut keys = GpioKeys { pins: Vec::new() };
        for key in p.node.children() {
            keys.add(p, key)?;
        }
        if keys.pins.is_empty() {
            return Err(ProbeError::Absent);
        }
        Ok(Arc::new(keys))
    }
}

impl Driver for GpioKeys {
    fn remove(&self) -> Result<(), &'static str> {
        self.detach();
        Ok(())
    }
}

impl GpioKeys {
    fn add(&mut self, p: &Probe, key: fdt::Node<'static>) -> Result<(), ProbeError> {
        let Some(gpios) = key.property("gpios") else {
            return Ok(());
        };
        let cell = |i: usize| {
            gpios
                .get(i * 4..i * 4 + 4)
                .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
        };
        let (Some(phandle), Some(pin), flags) = (cell(0), cell(1), cell(2).unwrap_or(0)) else {
            return Err(ProbeError::Failed("malformed gpios"));
        };
        let node = p.fdt.find_phandle(phandle).map(|n| n.offset());
        let gpio = CONTROLLERS
            .with(|c| c.iter().find(|g| Some(g.node_offset) == node).cloned())
            .ok_or(ProbeError::Failed("key on an unsupported GPIO controller"))?;
        let pin = u8::try_from(pin).map_err(|_| ProbeError::Failed("GPIO pin out of range"))?;
        let code = key.prop_u32("linux,code").unwrap_or(0);
        // Flag bit 0 = GPIO_ACTIVE_LOW: a press is then a falling edge.
        let edge = if flags & 1 != 0 {
            Edge::Falling
        } else {
            Edge::Rising
        };
        gpio.chip
            .configure_edge_input(pin, edge)
            .map_err(ProbeError::Failed)?;
        gpio.keys.with(|k| k[pin as usize] = Some(code));
        gpio.chip.enable(pin);
        kprintln!(
            "  keys       : \"{}\" on GPIO {pin}, code {code}",
            key.prop_str("label").unwrap_or(key.name())
        );
        self.pins.push((gpio, pin));
        Ok(())
    }

    fn detach(&self) {
        for (gpio, pin) in &self.pins {
            gpio.chip.disable(*pin);
            gpio.keys.with(|k| k[*pin as usize] = None);
        }
    }
}

impl Drop for GpioKeys {
    fn drop(&mut self) {
        self.detach();
    }
}
