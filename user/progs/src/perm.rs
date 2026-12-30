//! The permission checks on files, as each kind of user finds `/perm` of the test disk
//! (scripts/make-root-image.sh, which sets the owners and modes this expects). Part of `user`.

use core::sync::atomic::{AtomicU32, Ordering};

use ulib::mem::Mapping;
use ulib::{eprintln, sys, thread};

use super::signals::*;
use super::{ROOT, STACK, current, ids, offset};

/// User 0; the owner of the files of user 1000; a member of group 2000 through the own group; one
/// through the 16th further group; a stranger; the owner of `big`, whose IDs need more than 16 bits,
/// and the user and group that have the low halves of those.
const USERS: [sys::Ids; 7] = [
    ROOT,
    ids(1000, 1000, &[]),
    ids(1001, 2000, &[]),
    ids(
        1002,
        1002,
        &[
            11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 2000,
        ],
    ),
    ids(3000, 3000, &[]),
    ids(70_000, 1, &[]),
    ids(4464, 14_464, &[]),
];

/// Who may, a bit for each of [`USERS`].
const R: u8 = 1;
const OWNER: u8 = 1 << 1;
const MEMBERS: u8 = 1 << 2 | 1 << 3;
const STRANGER: u8 = 1 << 4;
const BIG: u8 = 1 << 5;
const LOW: u8 = 1 << 6;
const ALL: u8 = 0x7f;

/// The files that hold their name: path, mode, owner, group and who may read.
const FILES: [(&str, u32, u32, u32, u8); 10] = [
    ("/perm/root", 0o600, 0, 0, R),
    ("/perm/owner", 0o400, 1000, 0, R | OWNER),
    ("/perm/owner-not", 0o044, 1000, 1000, ALL & !OWNER),
    ("/perm/group", 0o040, 0, 2000, R | MEMBERS),
    ("/perm/group-not", 0o604, 0, 2000, ALL & !MEMBERS),
    ("/perm/other", 0o004, 0, 0, ALL),
    ("/perm/big", 0o400, 70_000, 80_000, R | BIG),
    ("/perm/closed/file", 0o644, 0, 0, R),
    (
        "/perm/search/file",
        0o644,
        0,
        0,
        R | OWNER | MEMBERS | STRANGER | BIG | LOW,
    ),
    ("/perm/list/file", 0o644, 0, 0, R),
];
const PROGRAMS: [(&str, u32, u32, u8); 4] = [
    ("/perm/x-only", 0o111, 0, R),
    ("/perm/x-owner", 0o500, 1000, R | OWNER),
    ("/perm/x-root", 0o700, 0, R),
    ("/perm/no-x", 0o644, 0, ALL),
];
/// Directories to open: who may, through the path as written.
const DIRECTORIES: [(&str, u8); 13] = [
    ("/perm", ALL),
    ("/perm/closed", R),
    ("/perm/closed/sub", R),
    ("/perm/closed/.", R),
    ("/perm/closed/..", R),
    ("/perm/closed/sub/..", R),
    ("/perm/search", R),
    ("/perm/search/", R),
    ("/perm/search/.", R),
    ("/perm/search/..", ALL),
    ("/perm/list", ALL),
    ("/perm/list/.", R),
    ("/perm/list/..", R),
];
/// Paths that open for nobody: what user 0 and what the others are told.
const FAILING: [(&str, i64, i64); 9] = [
    ("/perm/root/", sys::ENOTDIR, sys::ENOTDIR),
    ("/perm/root/.", sys::ENOTDIR, sys::ENOTDIR),
    ("/perm/root/..", sys::ENOTDIR, sys::ENOTDIR),
    ("/perm/root/x", sys::ENOTDIR, sys::ENOTDIR),
    ("/perm/closed/file/x", sys::ENOTDIR, sys::EACCES),
    ("/perm/closed/missing", sys::ENOENT, sys::EACCES),
    ("/perm/closed/sub/file", 0, sys::EACCES),
    ("/perm/search/missing", sys::ENOENT, sys::ENOENT),
    ("/perm/list/missing", sys::ENOENT, sys::EACCES),
];

/// `fstat` of `fd` as (mode, user, group).
fn stat(fd: u64) -> (u32, u32, u32) {
    sys::fstat(fd).map_or((0, 0, 0), |s| (s.mode, s.user, s.group))
}

/// Opens `path`, reads its start and its entries: the first check that fails, as the user `bit`.
fn file(path: &str, mode: u32, user: u32, group: u32, content: &[u8], allowed: bool) -> i64 {
    let fd = sys::open(path);
    if !allowed {
        expect!(10, (path, fd), (path, sys::EACCES));
        return 0;
    }
    expect!(11, (path, fd >= 0), (path, true));
    let fd = fd as u64;
    expect!(12, (path, stat(fd)), (path, (0o100000 | mode, user, group)));
    let mut bytes = [0; 32];
    let wanted = content.len() as i64;
    expect!(
        13,
        (path, sys::read(fd, &mut bytes[..content.len()])),
        (path, wanted)
    );
    expect!(14, (path, &bytes[..content.len()]), (path, content));
    let mut entries = [0; 64];
    expect!(
        15,
        (path, sys::getdents(fd, &mut entries).err()),
        (path, Some(sys::ENOTDIR))
    );
    sys::close(fd);
    0
}

fn directory(path: &str, allowed: bool) -> i64 {
    let fd = sys::open(path);
    if !allowed {
        expect!(20, (path, fd), (path, sys::EACCES));
        return 0;
    }
    expect!(21, (path, fd >= 0), (path, true));
    let fd = fd as u64;
    expect!(22, (path, sys::read(fd, &mut [0; 8])), (path, sys::EISDIR));
    let mut entries = [0; 512];
    let names = sys::getdents(fd, &mut entries).map(|found| {
        found
            .filter(|entry| entry.name == b"." || entry.name == b"..")
            .count()
    });
    expect!(23, (path, names), (path, Ok(2)));
    sys::close(fd);
    0
}

/// All of `/perm` as the user with the bit `bit`, which this process is.
fn as_user(bit: u8) -> i64 {
    for (path, mode, user, group, who) in FILES {
        // Each file holds its name below `/perm`.
        let mut content = [0; 32];
        let name = &path.as_bytes()["/perm/".len()..];
        content[..name.len()].copy_from_slice(name);
        content[name.len()] = b'\n';
        let content = &content[..=name.len()];
        let code = file(path, mode, user, group, content, who & bit != 0);
        if code != 0 {
            return code;
        }
    }
    for (path, mode, user, who) in PROGRAMS {
        let code = file(path, mode, user, 0, b"\x7fELF", who & bit != 0);
        if code != 0 {
            return code;
        }
    }
    for (path, who) in DIRECTORIES {
        let code = directory(path, who & bit != 0);
        if code != 0 {
            return code;
        }
    }
    for (path, root, others) in FAILING {
        let want = if bit == R { root } else { others };
        let got = sys::open(path);
        // 0: it opens.
        let got = if got >= 0 {
            sys::close(got as u64);
            0
        } else {
            got
        };
        expect!(30, (path, got), (path, want));
    }
    // The owners and modes of directories.
    for (path, mode, who) in [
        ("/perm/closed", 0o700, R),
        ("/perm/list", 0o744, ALL),
        ("/perm", 0o755, ALL),
    ] {
        if who & bit != 0 {
            let fd = sys::open(path) as u64;
            expect!(31, (path, stat(fd)), (path, (0o040000 | mode, 0, 0)));
            sys::close(fd);
        }
    }
    0
}

/// A file opened before the IDs changed stays readable, also in a forked child.
fn kept_open() -> i64 {
    let fd = sys::open("/perm/root");
    expect!(40, fd >= 0, true);
    let fd = fd as u64;
    expect!(41, sys::set_ids(&USERS[1]), 0);
    expect!(42, sys::open("/perm/root"), sys::EACCES);
    let mut bytes = [0; 2];
    expect!(43, (sys::read(fd, &mut bytes), &bytes), (2, b"ro"));
    let child = in_child(|| {
        let mut bytes = [0; 8];
        expect!(
            44,
            (sys::read(fd, &mut bytes), &bytes[..3]),
            (3, &b"ot\n"[..])
        );
        expect!(45, sys::open("/perm/root"), sys::EACCES);
        0
    });
    expect!(46, child, 0);
    0
}

/// `user files`.
pub fn files() -> i64 {
    for (number, who) in USERS.iter().enumerate() {
        let child = in_child(|| {
            expect!(50, sys::set_ids(who), 0);
            as_user(1 << number)
        });
        if child != 0 {
            eprintln!("user: files: user {number} ({}): {child}", who[0]);
            return 51;
        }
    }
    in_child(kept_open)
}

/// The programs to start: path, argument block, and what user 0 and each of the others gets, an
/// exit code or an errno.
const STARTS: [(&str, &[u8], u8, i64, i64); 11] = [
    ("/perm/x-only", b"", ALL, 33, 0),
    ("/perm/x-owner", b"", R | OWNER, 34, sys::EACCES),
    ("/perm/x-root", b"x-root\0root-spawned\0", R, 0, sys::EACCES),
    ("/perm/no-x", b"", 0, 0, sys::EACCES),
    ("/perm/root", b"", 0, 0, sys::EACCES),
    ("/perm/closed/file", b"", 0, 0, sys::EACCES),
    ("/perm/search/file", b"", 0, 0, sys::EACCES),
    ("/hello.txt", b"", 0, 0, sys::EACCES),
    ("/perm/closed", b"", 0, 0, sys::EISDIR),
    ("/perm", b"", 0, 0, sys::EISDIR),
    ("/perm/root/x", b"", 0, 0, sys::ENOTDIR),
];

static TICKS: AtomicU32 = AtomicU32::new(0);

extern "C" fn ticks(_: u64) -> ! {
    loop {
        TICKS.fetch_add(1, Ordering::Relaxed);
        sys::sleep_ms(1);
    }
}

/// Every refused `exec` of the user `number`, one after the other: the caller goes on as it was,
/// its IDs, descriptor and other thread included.
fn refused_execs(number: usize, threads: bool) -> i64 {
    let who = &USERS[number];
    let fd = sys::open("/perm/other") as u64;
    let Ok(stack) = Mapping::new(STACK) else {
        return 60;
    };
    if threads {
        expect!(61, thread::spawn(ticks, &stack, 0).is_ok(), true);
    }
    for (path, args, may, _, errno) in STARTS {
        if may & (1 << number) == 0 {
            expect!(62, (path, sys::exec(path, args)), (path, errno));
        }
    }
    expect!(63, current(), *who);
    expect!(64, offset(fd), 0);
    let before = TICKS.load(Ordering::Relaxed);
    while threads && TICKS.load(Ordering::Relaxed) == before {
        sys::sleep_ms(1);
    }
    0
}

/// `user perm-exec THREADS`: `spawn` and `exec` of the programs as each user.
pub fn starts(threads: bool) -> i64 {
    for (number, who) in USERS.iter().enumerate() {
        let child = in_child(|| {
            expect!(70, sys::set_ids(who), 0);
            for (path, args, may, code, errno) in STARTS {
                let allowed = may & (1 << number) != 0;
                let want = if allowed { code } else { errno };
                let spawned = sys::spawn(path, args);
                let got = if spawned < 0 {
                    spawned
                } else {
                    end_of(spawned)
                };
                expect!(71, (path, got), (path, want));
                if allowed {
                    let executed = in_child(|| {
                        sys::exec(path, args);
                        72
                    });
                    expect!(73, (path, executed), (path, code));
                }
            }
            expect!(74, in_child(|| refused_execs(number, threads)), 0);
            0
        });
        if child != 0 {
            eprintln!("user: perm-exec: user {number} ({}): {child}", who[0]);
            return 75;
        }
    }
    0
}
