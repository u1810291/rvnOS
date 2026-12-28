//! Directory entries (spec, "Linked Directory Entry Structure"). An indexed directory keeps
//! this linear view, so it is read the same way. A cookie is a byte offset in the directory.

use vfs::{DirEntry, Error, Kind};

use crate::inode::{Cursor, Inode};
use crate::{Volume, le16, le32};

/// Bytes of an entry before its name.
const HEADER: usize = 8;

struct Entry<'a> {
    /// 0 for an unused entry.
    inode: u32,
    length: usize,
    kind: Option<Kind>,
    name: &'a [u8],
}

/// Parses and checks the entry at `at` of a directory block.
fn parse<'a>(volume: &Volume, block: &'a [u8], at: usize) -> Result<Entry<'a>, Error> {
    let inode = le32(block, at)?;
    let length = usize::from(le16(block, at + 4)?);
    // With the file type feature the name length is one byte and the type the next;
    // without it the two are one 16-bit length.
    let both = le16(block, at + 6)?;
    let (name_length, kind) = if volume.filetype {
        let [low, file_type] = both.to_le_bytes();
        // Spec, "file_type".
        let kind = match file_type {
            1 => Some(Kind::File),
            2 => Some(Kind::Directory),
            3..=6 => Some(Kind::Other),
            7 => Some(Kind::Symlink),
            _ => None,
        };
        (usize::from(low), kind)
    } else {
        (usize::from(both), None)
    };
    // A length of at least 8 also means the walk moves forward.
    if length < HEADER
        || !length.is_multiple_of(4)
        || length > block.len().saturating_sub(at)
        || name_length > length - HEADER
    {
        return Err(Error::Corrupt);
    }
    let name = block
        .get(at + HEADER..at + HEADER + name_length)
        .ok_or(Error::Corrupt)?;
    if inode != 0
        && (inode > volume.inodes_count
            || name.is_empty()
            || name.len() > vfs::NAME_MAX
            || name.iter().any(|&b| b == b'/' || b == 0))
    {
        return Err(Error::Corrupt);
    }
    Ok(Entry {
        inode,
        length,
        kind,
        name,
    })
}

impl Inode {
    /// Calls `visit` with each used entry of the blocks from the one holding `from`, and the
    /// entry's offset and end, until it returns a value.
    ///
    /// Every block is walked from its start, so a cookie that is not an entry boundary is
    /// harmless.
    fn scan<R>(
        &self,
        cursor: &mut Cursor,
        from: u64,
        mut visit: impl FnMut(u64, u64, &Entry<'_>) -> Option<Result<R, Error>>,
    ) -> Result<Option<R>, Error> {
        let volume = self.volume().clone();
        let block_size = u64::from(volume.block_size);
        let mut base = from - from % block_size;
        while base < self.size() {
            // A directory has no holes.
            let block = self.map(cursor, base / block_size)?.ok_or(Error::Corrupt)?;
            self.load_block(cursor, block)?;
            let mut at = 0;
            while at < cursor.data.len() {
                let entry = parse(&volume, &cursor.data, at)?;
                let here = base + at as u64;
                let end = here + entry.length as u64;
                if entry.inode != 0
                    && let Some(result) = visit(here, end, &entry)
                {
                    return result.map(Some);
                }
                at += entry.length;
            }
            base += block_size;
        }
        Ok(None)
    }

    /// The inode number of the entry called `name`.
    pub(crate) fn find(&self, name: &[u8]) -> Result<Option<u32>, Error> {
        self.scan(&mut Cursor::default(), 0, |_, _, entry| {
            (entry.name == name).then_some(Ok(entry.inode))
        })
    }

    /// See [`vfs::Reader::read_dir`]. One read of a block serves all its entries.
    pub(crate) fn entries_from(
        &self,
        cursor: &mut Cursor,
        cookie: u64,
        visit: &mut dyn FnMut(&DirEntry<'_>) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        if cookie >= self.size() {
            return Ok(());
        }
        self.scan(cursor, cookie, |here, end, entry| {
            if here < cookie {
                return None;
            }
            let entry = DirEntry {
                inode: u64::from(entry.inode),
                kind: entry.kind,
                name: entry.name,
                next: end,
            };
            match visit(&entry) {
                Ok(true) => None,
                Ok(false) => Some(Ok(())),
                Err(e) => Some(Err(e)),
            }
        })
        .map(|_| ())
    }
}
