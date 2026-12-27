# Files from disk, read-only (P1)

Status: draft design for plan step P1 in
[`driver-and-linux-parity-plan.md`](../plans/driver-and-linux-parity-plan.md).

## Shape

```
process.rs (open, read, close, lseek, fstat, getdents)
  -> crates/vfs    traits, path walk, open files, descriptor table   (no hardware, host-tested)
  -> crates/fs/ext2 on-disk format over blockdev::BlockDevice         (host-tested on real images)
  -> crates/blockdev registry -> virtio disk
kernel/src/fs.rs    mounts root=, holds the one mount
```

Both crates are `no_std` + `alloc` and `#![forbid(unsafe_code)]`.

## crates/vfs

- `Error`: `NotFound`, `NotDirectory`, `IsDirectory`, `NameTooLong`, `Io`, `Corrupt`,
  `Unsupported`, `NoMemory`, `BadDescriptor`, `TooManyFiles`, `Invalid`, `ReadOnly`. The system call layer
  maps each to an errno in one exhaustive match; `Corrupt` becomes `EIO`.
- `trait Inode: Send + Sync`: `metadata()` (inode number, kind, size, mode, links),
  `read_at(offset, buf) -> n` (may be short; 0 only at or past the end), `lookup(name)`,
  `read_dir(cookie)` (the first entry at or after the cookie, with the cookie of the one after it).
- `trait FileSystem: Send + Sync`: `root()`.
- `walk(fs, path)`: absolute paths only (a process has no working directory yet). `.` and empty
  components are skipped, `..` at the root stays at the root. A component is at most 255 bytes, a
  path at most 4096. `..` uses the parents already walked, not the disk, so a damaged directory cannot loop.
  An empty path is `NotFound`; a relative path or a NUL byte is `Invalid`; anything after a
  non-directory, even a trailing slash, is `NotDirectory`. Symbolic links are not followed: one
  on the way or at the end is `Unsupported`.
- `OpenFile { inode, offset }` and `Descriptors` (at most 64; 0 to 2 are the console and
  cannot be closed or replaced yet; the lowest free number is given out).
- An open file can be read without moving its offset (`peek`, then `advance`), and a directory
  entry taken without moving its cookie (`next_entry`, then `advance_to`). A file may be moved past
  its end, not before 0 or beyond `i64::MAX`. A directory can only be moved back to the start.

## crates/fs/ext2

Accepts revision 0 and 1, blocks of 1, 2 or 4 KiB. The format is taken from "The Second Extended
File System" (D. Poirier, <https://www.nongnu.org/ext2-doc/ext2.html>). An incompatible feature
other than `filetype` is refused with its bits (and their names, where that document has them),
so an ext4 disk is an error and never misread. Read-only-compatible features are fine, as nothing
is written.

Checks, each with a test on a damaged image:

- Superblock: magic, block size, blocks/inodes per group not zero and at most 8 x block size, first data block,
  total blocks within the disk, inode size a power of two from 128 to the block size, the group
  descriptor table inside the filesystem, no more inodes than the groups hold.
- An inode table lies wholly inside the filesystem (checked when used). An inode reached through
  a directory has a known type, a non-zero mode and at least one link; the root is a directory.
- Every block number read from disk is between the first data block and the total. Every inode number is between 1
  and the total. A zero block pointer is a hole and reads as zeros.
- A directory has no holes, and its size is a multiple of the block size and at most the size of
  the filesystem. So every walk of a directory ends, whatever its pointers say.
- Directory entries: record length at least 8 + name length, multiple of 4, inside the block. Zero
  length is an error; otherwise the walk would never end. A used entry has a name of 1 to 255
  bytes without `/` or NUL.
- Sizes use 64 bits; arithmetic is checked. File size beyond what triple-indirect blocks can address is
  an error.
- Work per call is bounded: a read touches at most the blocks of the buffer plus three
  levels of indirect blocks each.
- A call allocates at most four block buffers (the last pointer block of each indirect level,
  and one for partial blocks and directories), reserved with `try_reserve`; no size from the
  disk is used as an allocation size before it is checked. Nothing is kept between calls, so any
  number of readers may run at once.
- Whole sectors are read straight into the caller's buffer, and blocks that follow each other on
  the disk go into one request of at most 64 KiB.
- `read_dir` walks its block from the start, so any cookie is safe. Listing a directory therefore
  reads a block for each entry.

Symbolic links, devices and sockets are listed but opening one gives `Unsupported`.

## Kernel

- `root=N` names the disk by its place in the registry (`root=0`, the first bound); without it nothing is mounted.
  A disk that does not mount is reported and boot goes on.
- The mount holds the block class handle. When the disk is unbound, reads give `NotBound`, which
  becomes `Io` and then `EIO`. Binding again does not revive a mount: the disk may have changed. A
  remount is a later step.
- Disk reads sleep. No `IrqCell` lock is held across one: a system call clones the `Arc` of the
  open file out of the table, reads, then stores the offset. An open file has its own sleeping lock for the offset.
- Reads copy through a 4 KiB kernel buffer with `copy_to_user`; no user pointer is dereferenced. If the copy
  faults, the offset does not move.
- Descriptors close when the process ends, on exit, fault and kill alike.

## System calls

| Number | Call | Result |
|---|---|---|
| 11 | `open(path, len, flags)` | descriptor; flags must be 0 (read-only) or `EROFS` |
| 12 | `read(fd, buf, len)` | bytes, at most 64 KiB per call; 0 at the end; `EISDIR` on a directory |
| 13 | `close(fd)` | 0 or `EBADF` |
| 14 | `lseek(fd, offset, whence)` | new offset; before the start is `EINVAL` |
| 15 | `fstat(fd, buf)` | fixed 32-byte little-endian record |
| 16 | `getdents(fd, buf, len)` | whole records only; `EINVAL` if not one fits |

## Tests

- Host: images made by `mke2fs` (`tools/make-ext2-images.sh`), kept small in the repository. They
  cover each block size; revision 0; an ext4 disk to refuse; a file past direct, single, double
  and triple indirect blocks (sparse); a directory of more than one block; holes. Damaged variants
  are made in the test by changing bytes, plus a loop that changes metadata bytes in turn and
  requires an answer: no panic, and a bounded number of disk requests. To stay short it changes
  every byte that steers the whole filesystem and every 61st byte of the rest.
- QEMU: a third image on `--disk2`; `init` reads a file and checks its checksum; bad descriptor, pointer
  and path; unbind while mounted; four rounds lose no heap.

## Tasks

1. `crates/vfs`. 2. `crates/fs/ext2` and images. 3. `kernel/src/fs.rs`, shell `ls` and `cat`.
4. System calls, `ulib`, QEMU tests.
