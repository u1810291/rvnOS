//! PL061 GPIO controller and `gpio-keys` (power button on QEMU virt: `system_powerdown`
//! pulses GPIO 3). On the Pixel the keys sit on GS101 pin controllers (driver: V5).

use devgraph::ProbeError;
use kcore::sync::{BootCell, IrqCell};
use mmio::MmioRegion;
use pl061::{Edge, Pl061};

use crate::devices::Probe;

/// Linux input event code of the power key (`include/uapi/linux/input-event-codes.h`).
const KEY_POWER: u32 = 116;

struct Controller {
    node_offset: usize,
    chip: Pl061<MmioRegion>,
}

static CONTROLLER: BootCell<Controller> = BootCell::new();
/// Per pin: Linux key code of the key wired to it.
static KEYS: IrqCell<[Option<u32>; pl061::PINS as usize]> =
    IrqCell::new([None; pl061::PINS as usize]);

pub fn probe(p: &Probe) -> Result<(), ProbeError> {
    let chip = Pl061::new(p.claim(0)?).map_err(ProbeError::Failed)?;
    CONTROLLER.set(Controller {
        node_offset: p.node.offset(),
        chip,
    });
    crate::interrupts::register_irq(p.node, 0, on_irq)?;
    Ok(())
}

fn on_irq() {
    let Some(c) = CONTROLLER.get() else { return };
    let pending = c.chip.take_pending();
    for pin in (0..pl061::PINS).filter(|&p| pending & (1 << p) != 0) {
        match KEYS.with(|k| k[pin as usize]) {
            Some(KEY_POWER) => {
                kprintln!("\ngpio-keys: power key pressed (GPIO {pin}), powering off");
                crate::power::off();
            }
            Some(code) => kprintln!("\ngpio-keys: key code {code} pressed (GPIO {pin})"),
            None => {}
        }
    }
}

/// `gpio-keys`: each child node is a key with `gpios = <&controller pin flags>` and
/// `linux,code`.
pub fn keys_probe(p: &Probe) -> Result<(), ProbeError> {
    let c = CONTROLLER
        .get()
        .ok_or(ProbeError::Failed("GPIO controller not ready"))?;
    let mut keys = 0;
    for key in p.node.children() {
        let Some(gpios) = key.property("gpios") else {
            continue;
        };
        let cell = |i: usize| {
            gpios
                .get(i * 4..i * 4 + 4)
                .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
        };
        let (Some(phandle), Some(pin), flags) = (cell(0), cell(1), cell(2).unwrap_or(0)) else {
            return Err(ProbeError::Failed("malformed gpios"));
        };
        if p.fdt.find_phandle(phandle).map(|n| n.offset()) != Some(c.node_offset) {
            return Err(ProbeError::Failed("key on an unsupported GPIO controller"));
        }
        let pin = u8::try_from(pin).map_err(|_| ProbeError::Failed("GPIO pin out of range"))?;
        let code = key.prop_u32("linux,code").unwrap_or(0);
        // Flag bit 0 = GPIO_ACTIVE_LOW: a press is then a falling edge.
        let edge = if flags & 1 != 0 {
            Edge::Falling
        } else {
            Edge::Rising
        };
        c.chip
            .configure_edge_input(pin, edge)
            .map_err(ProbeError::Failed)?;
        KEYS.with(|k| k[pin as usize] = Some(code));
        c.chip.enable(pin);
        kprintln!(
            "  keys       : \"{}\" on GPIO {pin}, code {code}",
            key.prop_str("label").unwrap_or(key.name())
        );
        keys += 1;
    }
    if keys == 0 {
        Err(ProbeError::Absent)
    } else {
        Ok(())
    }
}
