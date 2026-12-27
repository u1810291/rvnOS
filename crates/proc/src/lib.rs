//! The pure parts of starting a process (docs/design/processes-from-disk.md): the name of a
//! process or thread, the block of argument strings, and the bytes at the top of a new user
//! stack.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;

/// Longest [`Name`], in bytes.
pub const NAME_MAX: usize = 15;
/// Most arguments of one program.
pub const MAX_ARGS: usize = 64;
/// Most bytes of one argument block, the NULs included.
pub const MAX_ARG_BYTES: usize = 16 * 1024;

/// The name of a process or thread: at most [`NAME_MAX`] printable ASCII bytes, stored inline,
/// so copying it (the panic report does) allocates nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name {
    bytes: [u8; NAME_MAX],
    len: u8,
}

impl Name {
    /// For what has no name (or a name table that cannot be read).
    pub const UNKNOWN: Self = {
        let mut bytes = [0; NAME_MAX];
        bytes[0] = b'?';
        Self { bytes, len: 1 }
    };

    /// The first [`NAME_MAX`] bytes of `name`; a byte that is not printable ASCII becomes `?`.
    pub fn new(name: &[u8]) -> Self {
        let mut bytes = [0; NAME_MAX];
        let mut len = 0;
        for (to, &from) in bytes.iter_mut().zip(name) {
            *to = if (0x20..=0x7e).contains(&from) {
                from
            } else {
                b'?'
            };
            len += 1;
        }
        Self { bytes, len }
    }

    /// The name of the program at `path`: its last component.
    pub fn of_path(path: &[u8]) -> Self {
        let last = path.rsplit(|&b| b == b'/').find(|part| !part.is_empty());
        last.map_or(Self::UNKNOWN, Self::new)
    }

    pub fn as_str(&self) -> &str {
        self.bytes
            .get(..usize::from(self.len))
            .and_then(|b| core::str::from_utf8(b).ok())
            .unwrap_or("?")
    }
}

impl From<&str> for Name {
    fn from(name: &str) -> Self {
        Self::new(name.as_bytes())
    }
}

impl core::fmt::Display for Name {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.pad(self.as_str())
    }
}

impl core::fmt::Debug for Name {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.as_str(), f)
    }
}

/// Why arguments were refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgError {
    /// More than [`MAX_ARGS`] strings.
    TooMany,
    /// More than [`MAX_ARG_BYTES`] bytes.
    TooLong,
    /// The block does not end in a NUL.
    Unterminated,
    /// A single argument given to [`ArgBlock::push`] holds a NUL.
    Nul,
    NoMemory,
    /// The stack is too small for them.
    DoesNotFit,
}

/// NUL-terminated argument strings, one after the other, within the limits.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ArgBlock {
    bytes: Vec<u8>,
    count: usize,
}

impl ArgBlock {
    /// No arguments.
    pub const fn new() -> Self {
        Self {
            bytes: Vec::new(),
            count: 0,
        }
    }

    /// Checks a block as a system call delivers it. An empty block means no arguments.
    pub fn parse(bytes: Vec<u8>) -> Result<Self, ArgError> {
        if bytes.len() > MAX_ARG_BYTES {
            return Err(ArgError::TooLong);
        }
        if bytes.last().is_some_and(|&b| b != 0) {
            return Err(ArgError::Unterminated);
        }
        let count = bytes.iter().filter(|&&b| b == 0).count();
        if count > MAX_ARGS {
            return Err(ArgError::TooMany);
        }
        Ok(Self { bytes, count })
    }

    /// Adds one argument (without its NUL). On an error the block is unchanged.
    pub fn push(&mut self, arg: &[u8]) -> Result<(), ArgError> {
        if arg.contains(&0) {
            return Err(ArgError::Nul);
        }
        if self.count == MAX_ARGS {
            return Err(ArgError::TooMany);
        }
        if arg.len() >= MAX_ARG_BYTES - self.bytes.len() {
            return Err(ArgError::TooLong);
        }
        self.bytes
            .try_reserve(arg.len() + 1)
            .map_err(|_| ArgError::NoMemory)?;
        self.bytes.extend_from_slice(arg);
        self.bytes.push(0);
        self.count += 1;
        Ok(())
    }

    /// Adds `value` in decimal.
    pub fn push_decimal(&mut self, mut value: u64) -> Result<(), ArgError> {
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        loop {
            at -= 1;
            digits[at] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        self.push(&digits[at..])
    }

    /// How many arguments.
    pub fn count(&self) -> usize {
        self.count
    }

    /// The strings, without their NULs.
    pub fn iter(&self) -> impl Iterator<Item = &[u8]> {
        self.bytes.split(|&b| b == 0).take(self.count)
    }
}

/// The top of a new user stack: from `sp` upwards, argv (one pointer per argument, then a null
/// one), padding and the strings.
#[derive(Debug, PartialEq, Eq)]
pub struct StackImage {
    /// The bytes at `sp..top`.
    pub bytes: Vec<u8>,
    /// Initial stack pointer, 16-byte aligned.
    pub sp: u64,
    pub argc: u64,
    /// Address of argv (equal to `sp`: nothing above it is below the stack pointer).
    pub argv: u64,
}

/// The image for a stack whose top is `top`, at most `max` bytes long.
pub fn stack_image(args: &ArgBlock, top: u64, max: usize) -> Result<StackImage, ArgError> {
    let strings_at = top
        .checked_sub(args.bytes.len() as u64)
        .ok_or(ArgError::DoesNotFit)?;
    let table = (args.count as u64 + 1) * 8;
    let sp = strings_at.checked_sub(table).ok_or(ArgError::DoesNotFit)? & !15;
    let len = usize::try_from(top - sp).map_err(|_| ArgError::DoesNotFit)?;
    if len > max {
        return Err(ArgError::DoesNotFit);
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| ArgError::NoMemory)?;
    let mut at = strings_at;
    for arg in args.iter() {
        bytes.extend_from_slice(&at.to_le_bytes());
        at += arg.len() as u64 + 1;
    }
    bytes.extend_from_slice(&[0; 8]);
    bytes.resize(len - args.bytes.len(), 0);
    bytes.extend_from_slice(&args.bytes);
    Ok(StackImage {
        bytes,
        sp,
        argc: args.count as u64,
        argv: sp,
    })
}
