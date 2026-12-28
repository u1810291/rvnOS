//! Memory-management logic for the kernel, with no `unsafe`: everything here manipulates
//! numbers (addresses, bit indices, descriptors), never memory. `kcore::mm` turns the results
//! into real page tables and pointers. That split keeps the hard logic host-testable.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod bitmap;
pub mod fault;
pub mod heap;
pub mod paging;
pub mod plan;
pub mod range;
pub mod window;
pub mod zones;

pub const PAGE_SIZE: u64 = 4096;
pub const PAGE_SHIFT: u32 = 12;
