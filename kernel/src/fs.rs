//! The filesystem layer in the kernel: the one mount, chosen by `root=`, and open files
//! (docs/design/filesystem.md).
//!
//! Disk reads sleep, so no `IrqCell` lock is held across one, across dropping anything of the
//! filesystem, or across a print: the root is cloned out of [`ROOT`] first.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicUsize, Ordering};

use cred::{Access, Credentials};
use kcore::sync::IrqCell;
use vfs::{Error, FileSystem, Inode, OpenFile};

use crate::wait::{Guard, SleepLock};

/// Holds the block class handle of its disk: once the disk is unbound, reads fail with `Io`,
/// also after it is bound again.
static ROOT: IrqCell<Option<Arc<dyn FileSystem>>> = IrqCell::new(None);
/// Open files that exist, for the tests.
static OPEN_FILES: AtomicUsize = AtomicUsize::new(0);

/// Mounts the disk that `root=N` names: the N-th entry of [`crate::disks::ids`], so the first
/// bound disk is 0. Without `root=` nothing is mounted. A failure is reported and boot goes on.
pub fn mount_root(value: Option<&str>) {
    let Some(value) = value else {
        return;
    };
    let Ok(number) = value.parse::<usize>() else {
        kprintln!("boot: no root filesystem: root={value} is not a disk number");
        return;
    };
    let id = crate::disks::ids().get(number).copied();
    let Some(disk) = id.and_then(crate::disks::get) else {
        kprintln!("boot: no root filesystem: no disk {number}");
        return;
    };
    // What ext2 takes after it has read the disk may go further down than what a program asks
    // for, but not to the end of the heap.
    let may_take = || !kcore::mm::heap_below(16);
    match ext2::Ext2::mount(disk, may_take) {
        Ok(fs) => {
            let fs: Arc<dyn FileSystem> = fs;
            let old = ROOT.with(|root| root.replace(fs));
            drop(old); // outside the lock
            kprintln!("boot: root filesystem ext2 on disk {number}");
        }
        Err(e) => kprintln!("boot: no root filesystem: disk {number}: {e}"),
    }
}

/// Whether a root filesystem is mounted.
pub fn is_mounted() -> bool {
    ROOT.with(|root| root.is_some())
}

/// The inode at the absolute `path`; `NotFound` while nothing is mounted. `who` says on whose
/// behalf it is asked, so the kernel's own reads say so too.
pub fn lookup(path: &[u8], who: &Credentials) -> Result<Arc<dyn Inode>, Error> {
    let root = ROOT.with(|root| root.clone()).ok_or(Error::NotFound)?;
    vfs::walk(&*root, path, who)
}

/// Opens the file or directory at the absolute `path`, read-only, if `who` may have `access` to it
/// ([`Access::Execute`] for a program to load).
pub fn open(path: &[u8], who: &Credentials, access: Access) -> Result<Arc<File>, Error> {
    let open = OpenFile::open(lookup(path, who)?, who, access)?;
    // The `Arc` below cannot be refused.
    if crate::memory::heap_is_low() {
        return Err(Error::NoMemory);
    }
    let lock = SleepLock::new();
    lock.install(open);
    OPEN_FILES.fetch_add(1, Ordering::Relaxed);
    Ok(Arc::new(File(lock)))
}

/// How many open files exist.
pub fn open_files() -> usize {
    OPEN_FILES.load(Ordering::Relaxed)
}

/// An open file with a sleeping lock for its offset, held across the disk reads of one call.
pub struct File(SleepLock<OpenFile>);

impl File {
    pub fn lock(&self) -> Result<Guard<'_, OpenFile>, Error> {
        // The value is installed before the file is handed out and never taken.
        self.0.lock().ok_or(Error::Io)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        OPEN_FILES.fetch_sub(1, Ordering::Relaxed);
    }
}
