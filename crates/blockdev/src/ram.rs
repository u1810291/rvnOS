//! A disk in memory, for host tests of anything that consumes the block class.

extern crate std;

use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::{BlockDevice, Error, SECTOR_SIZE, check_request};

pub struct RamDisk {
    data: Mutex<Vec<u8>>,
    read_only: bool,
    flushes: Mutex<u32>,
    down: AtomicBool,
}

impl RamDisk {
    pub fn new(sectors: u64) -> Self {
        Self {
            data: Mutex::new(vec![0; sectors as usize * SECTOR_SIZE]),
            read_only: false,
            flushes: Mutex::new(0),
            down: AtomicBool::new(false),
        }
    }

    /// A disk holding `data`, padded with zeros to whole sectors.
    pub fn from_bytes(mut data: Vec<u8>) -> Self {
        data.resize(data.len().next_multiple_of(SECTOR_SIZE), 0);
        Self {
            data: Mutex::new(data),
            read_only: false,
            flushes: Mutex::new(0),
            down: AtomicBool::new(false),
        }
    }

    /// Sector `s` byte `j` holds `(s * 7 + j) as u8`: the same pattern the QEMU test disk uses
    /// (tools/make-test-disk.py), so a test can tell sectors apart.
    pub fn with_pattern(sectors: u64) -> Self {
        let disk = Self::new(sectors);
        for (i, b) in disk.data.lock().unwrap().iter_mut().enumerate() {
            let (s, j) = (i / SECTOR_SIZE, i % SECTOR_SIZE);
            *b = (s * 7 + j) as u8;
        }
        disk
    }

    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    pub fn flushes(&self) -> u32 {
        *self.flushes.lock().unwrap()
    }
}

impl RamDisk {
    fn in_service(&self) -> Result<(), Error> {
        if self.down.load(Ordering::Acquire) {
            Err(Error::NotBound)
        } else {
            Ok(())
        }
    }
}

impl BlockDevice for RamDisk {
    fn capacity(&self) -> u64 {
        (self.data.lock().unwrap().len() / SECTOR_SIZE) as u64
    }

    fn read_only(&self) -> bool {
        self.read_only
    }

    fn read(&self, sector: u64, buf: &mut [u8]) -> Result<(), Error> {
        self.in_service()?;
        check_request(self.capacity(), sector, buf.len(), false, self.read_only)?;
        let at = sector as usize * SECTOR_SIZE;
        buf.copy_from_slice(&self.data.lock().unwrap()[at..at + buf.len()]);
        Ok(())
    }

    fn write(&self, sector: u64, data: &[u8]) -> Result<(), Error> {
        self.in_service()?;
        check_request(self.capacity(), sector, data.len(), true, self.read_only)?;
        let at = sector as usize * SECTOR_SIZE;
        self.data.lock().unwrap()[at..at + data.len()].copy_from_slice(data);
        Ok(())
    }

    fn flush(&self) -> Result<(), Error> {
        self.in_service()?;
        *self.flushes.lock().unwrap() += 1;
        Ok(())
    }

    fn shutdown(&self) -> Result<(), Error> {
        if self.down.swap(true, Ordering::AcqRel) {
            return Err(Error::NotBound);
        }
        *self.flushes.lock().unwrap() += 1;
        Ok(())
    }
}
