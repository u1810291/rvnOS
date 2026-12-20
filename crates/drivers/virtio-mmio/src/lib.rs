//! virtio over MMIO: transport identification. Register layout: Virtual I/O Device (VIRTIO)
//! Version 1.2, §4.2.2 "MMIO Device Register Layout" (MagicValue 0x000 = "virt",
//! Version 0x004, DeviceID 0x008, VendorID 0x00c). Device IDs: §5 "Device Types".
//! Queue setup and device drivers (block, GPU, input) are milestone K7.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use mmio::Io;

const MAGIC: usize = 0x000;
const VERSION: usize = 0x004;
const DEVICE_ID: usize = 0x008;
const VENDOR_ID: usize = 0x00c;
pub const MAGIC_VALUE: u32 = 0x7472_6976; // "virt", little-endian

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// 1 = legacy, 2 = modern.
    pub version: u32,
    pub device_id: u32,
    pub vendor_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    BadMagic(u32),
    UnsupportedVersion(u32),
}

/// `Ok(None)` for an empty slot (DeviceID 0).
pub fn identify<I: Io>(io: &I) -> Result<Option<Identity>, Error> {
    let magic = io.read32(MAGIC);
    if magic != MAGIC_VALUE {
        return Err(Error::BadMagic(magic));
    }
    let version = io.read32(VERSION);
    if !(1..=2).contains(&version) {
        return Err(Error::UnsupportedVersion(version));
    }
    let device_id = io.read32(DEVICE_ID);
    Ok((device_id != 0).then(|| Identity {
        version,
        device_id,
        vendor_id: io.read32(VENDOR_ID),
    }))
}

pub fn device_name(id: u32) -> &'static str {
    match id {
        1 => "network",
        2 => "block",
        3 => "console",
        4 => "entropy",
        5 => "memory balloon",
        9 => "9P transport",
        16 => "GPU",
        18 => "input",
        19 => "socket",
        26 => "file system",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::mock::MockIo;

    #[test]
    fn identifies_slots() {
        let io = MockIo::new(0x200);
        assert_eq!(identify(&io), Err(Error::BadMagic(0)));
        io.set(MAGIC, MAGIC_VALUE.into());
        io.set(VERSION, 2);
        assert_eq!(identify(&io), Ok(None));
        io.set(DEVICE_ID, 4);
        io.set(VENDOR_ID, 0x554d_4551);
        assert_eq!(
            identify(&io),
            Ok(Some(Identity {
                version: 2,
                device_id: 4,
                vendor_id: 0x554d_4551
            }))
        );
        assert_eq!(device_name(4), "entropy");
        io.set(VERSION, 3);
        assert_eq!(identify(&io), Err(Error::UnsupportedVersion(3)));
    }
}
