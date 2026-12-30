//! The records the system calls hand to user space, encoded here so that they are tested on the
//! host. All fields are little-endian.

use alloc::vec::Vec;

use crate::{DirEntry, Error, Kind, Metadata};

/// Bytes of the `fstat` record.
pub const STAT_LEN: usize = 32;
/// Bytes of a directory record before its name.
const DIRENT_HEADER: usize = 19;

/// The `fstat` record: u64 inode, u64 size, u32 mode, u32 links, u32 user, u32 group.
pub fn stat_record(meta: &Metadata) -> [u8; STAT_LEN] {
    let mut out = [0; STAT_LEN];
    let fields = meta
        .inode
        .to_le_bytes()
        .into_iter()
        .chain(meta.size.to_le_bytes())
        .chain(u32::from(meta.mode).to_le_bytes())
        .chain(u32::from(meta.links).to_le_bytes())
        .chain(meta.user.to_le_bytes())
        .chain(meta.group.to_le_bytes());
    for (to, from) in out.iter_mut().zip(fields) {
        *to = from;
    }
    out
}

/// The `d_type` values of Linux `getdents64(2)`; anything else is `DT_UNKNOWN` (0).
fn dirent_type(kind: Option<Kind>) -> u8 {
    match kind {
        Some(Kind::Directory) => 4,
        Some(Kind::File) => 8,
        Some(Kind::Symlink) => 10,
        Some(Kind::Other) | None => 0,
    }
}

/// Appends `entry` as a `linux_dirent64` record (Linux man-page `getdents64(2)`): u64 `d_ino`,
/// i64 `d_off` (the cookie of the next entry), u16 `d_reclen` (a multiple of 8), u8 `d_type`,
/// then the name, a NUL and zero padding.
///
/// Returns `false`, leaving `out` as it was, if `out` would grow beyond `limit` bytes.
pub fn push_dirent(out: &mut Vec<u8>, limit: usize, entry: &DirEntry<'_>) -> Result<bool, Error> {
    let length = (DIRENT_HEADER + entry.name.len() + 1).next_multiple_of(8);
    let record = u16::try_from(length).map_err(|_| Error::NameTooLong)?;
    let end = out.len() + length;
    if end > limit {
        return Ok(false);
    }
    out.try_reserve(length).map_err(|_| Error::NoMemory)?;
    out.extend_from_slice(&entry.inode.to_le_bytes());
    out.extend_from_slice(&entry.next.to_le_bytes());
    out.extend_from_slice(&record.to_le_bytes());
    out.push(dirent_type(entry.kind));
    out.extend_from_slice(entry.name);
    out.resize(end, 0);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    fn entry(name: &[u8], kind: Option<Kind>) -> DirEntry<'_> {
        DirEntry {
            inode: 0x0102,
            kind,
            name,
            next: 0x0304,
        }
    }

    #[test]
    fn the_stat_record_has_its_fields_in_place() {
        let record = stat_record(&Metadata {
            inode: 12,
            kind: Kind::File,
            size: 0x1_0000_0001,
            mode: 0o100644,
            links: 2,
            user: 70_000,
            group: 80_000,
        });
        assert_eq!(record[0..8], 12u64.to_le_bytes());
        assert_eq!(record[8..16], 0x1_0000_0001u64.to_le_bytes());
        assert_eq!(record[16..20], 0o100644u32.to_le_bytes());
        assert_eq!(record[20..24], 2u32.to_le_bytes());
        assert_eq!(record[24..28], 70_000u32.to_le_bytes());
        assert_eq!(record[28..32], 80_000u32.to_le_bytes());
    }

    #[test]
    fn a_directory_record_is_a_linux_dirent64() {
        let mut out = Vec::new();
        assert_eq!(
            push_dirent(&mut out, 64, &entry(b"abcd", Some(Kind::File))),
            Ok(true)
        );
        let mut want = vec![];
        want.extend_from_slice(&0x0102u64.to_le_bytes());
        want.extend_from_slice(&0x0304i64.to_le_bytes());
        want.extend_from_slice(&24u16.to_le_bytes());
        want.push(8);
        want.extend_from_slice(b"abcd\0");
        assert_eq!(out, want);
    }

    #[test]
    fn records_are_padded_to_eight_and_whole_or_absent() {
        for length in 1..=crate::NAME_MAX {
            let name = vec![b'n'; length];
            let mut out = Vec::new();
            let size = (19 + length + 1).next_multiple_of(8);
            assert_eq!(
                push_dirent(&mut out, size - 1, &entry(&name, None)),
                Ok(false)
            );
            assert!(out.is_empty());
            assert_eq!(push_dirent(&mut out, size, &entry(&name, None)), Ok(true));
            assert_eq!(out.len(), size);
            assert_eq!(out[19..19 + length], name[..]);
            assert!(out[19 + length..].iter().all(|&b| b == 0));
        }
    }

    #[test]
    fn types_follow_linux() {
        for (kind, want) in [
            (Some(Kind::Directory), 4),
            (Some(Kind::File), 8),
            (Some(Kind::Symlink), 10),
            (Some(Kind::Other), 0),
            (None, 0),
        ] {
            let mut out = Vec::new();
            push_dirent(&mut out, 64, &entry(b"x", kind)).unwrap();
            assert_eq!(out[18], want, "{kind:?}");
        }
    }
}
