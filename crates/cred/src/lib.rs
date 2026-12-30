//! The IDs of a process and what they allow (docs/design/users-and-permissions.md, "The IDs").
//!
//! The kernel knows numbers only. User 0 may do what the rules below do not refuse to anyone.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

/// Further groups a process may have, beside its own.
pub const MAX_GROUPS: usize = 16;
/// Bytes of the record of the system calls.
pub const RECORD_BYTES: usize = 80;
/// The value that is no ID.
const NO_ID: u32 = u32::MAX;

/// One user, one group and up to [`MAX_GROUPS`] further groups, held inline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Credentials {
    user: u32,
    group: u32,
    /// How many of `further` count.
    count: u32,
    /// The places beyond `count` are 0, so that `==` compares only what counts.
    further: [u32; MAX_GROUPS],
}

impl Credentials {
    /// User 0, group 0 and no further groups.
    pub const ROOT: Self = Self {
        user: 0,
        group: 0,
        count: 0,
        further: [0; MAX_GROUPS],
    };

    /// `None` for more than [`MAX_GROUPS`] groups, or a number that is no ID.
    pub fn new(user: u32, group: u32, groups: &[u32]) -> Option<Self> {
        if user == NO_ID || group == NO_ID || groups.contains(&NO_ID) {
            return None;
        }
        let mut further = [0; MAX_GROUPS];
        further.get_mut(..groups.len())?.copy_from_slice(groups);
        Some(Self {
            user,
            group,
            count: groups.len() as u32,
            further,
        })
    }

    pub fn user(&self) -> u32 {
        self.user
    }

    pub fn group(&self) -> u32 {
        self.group
    }

    /// The further groups.
    pub fn groups(&self) -> &[u32] {
        self.further.get(..self.count as usize).unwrap_or_default()
    }

    pub fn is_root(&self) -> bool {
        self.user == 0
    }

    fn is_member(&self, group: u32) -> bool {
        self.group == group || self.groups().contains(&group)
    }

    /// The record of the system calls: little-endian words, user, group, number of further groups,
    /// 0, then [`MAX_GROUPS`] places.
    pub fn to_record(&self) -> [u8; RECORD_BYTES] {
        let head = [self.user, self.group, self.count, 0];
        let mut record = [0; RECORD_BYTES];
        let words = head.iter().chain(&self.further);
        for (place, word) in record.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            *place = word.to_le_bytes();
        }
        record
    }

    /// The IDs a record holds. `None` for more than [`MAX_GROUPS`] groups, a number that is no ID
    /// among those that count, or a fourth word other than 0.
    pub fn from_record(record: &[u8; RECORD_BYTES]) -> Option<Self> {
        let mut words = [0; RECORD_BYTES / 4];
        for (word, bytes) in words.iter_mut().zip(record.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        let [user, group, count, zero, further @ ..] = words;
        if zero != 0 {
            return None;
        }
        Self::new(user, group, further.get(..count as usize)?)
    }
}

/// What is wanted of a file or directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    /// Start a file as a program.
    Execute,
    /// Look up a name in a directory.
    Search,
}

/// Whether `who` may have `access` to what belongs to `owner` and `group` with `mode`, as Linux
/// decides it (`acl_permission_check` and `generic_permission` in `fs/namei.c`, v6.12).
///
/// User 0 reads and searches everything, and executes a file that has any execute bit. For others
/// one set of bits counts and no other: the owner's for the owner, else the group's for a member,
/// else the last three.
pub fn may_access(who: &Credentials, owner: u32, group: u32, mode: u16, access: Access) -> bool {
    if who.is_root() {
        return access != Access::Execute || mode & 0o111 != 0;
    }
    let shift = if who.user == owner {
        6
    } else if who.is_member(group) {
        3
    } else {
        0
    };
    let bit = match access {
        Access::Read => 4,
        Access::Execute | Access::Search => 1,
    };
    (mode >> shift) & bit != 0
}

/// Whether a process with the IDs `from` may signal one with the IDs `to`.
pub fn may_signal(from: &Credentials, to: &Credentials) -> bool {
    from.is_root() || from.user == to.user
}

#[cfg(test)]
mod tests;
