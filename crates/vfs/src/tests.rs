use alloc::boxed::Box;
use alloc::format;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// An in-memory tree, enough to walk and open.
struct Node {
    id: u64,
    kind: Kind,
    data: Vec<u8>,
    children: Vec<(&'static [u8], Arc<Node>)>,
}

#[derive(Clone)]
struct Handle(Arc<Node>);

impl Inode for Handle {
    fn metadata(&self) -> Metadata {
        Metadata {
            inode: self.0.id,
            kind: self.0.kind,
            size: self.0.data.len() as u64,
            mode: 0,
            links: 1,
        }
    }

    fn lookup(&self, name: &[u8]) -> Result<Arc<dyn Inode>, Error> {
        if self.0.kind != Kind::Directory {
            return Err(Error::NotDirectory);
        }
        let (_, child) = self
            .0
            .children
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or(Error::NotFound)?;
        Ok(Arc::new(Handle(child.clone())))
    }

    fn reader(self: Arc<Self>) -> Box<dyn Reader> {
        Box::new((*self).clone())
    }
}

impl Reader for Handle {
    fn metadata(&self) -> Metadata {
        Inode::metadata(self)
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, Error> {
        let data = self.0.data.get(offset as usize..).unwrap_or(&[]);
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        Ok(n)
    }

    fn read_dir(
        &mut self,
        cookie: u64,
        visit: &mut dyn FnMut(&DirEntry<'_>) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        if self.0.kind != Kind::Directory {
            return Err(Error::NotDirectory);
        }
        for (i, (name, c)) in self.0.children.iter().enumerate().skip(cookie as usize) {
            let entry = DirEntry {
                inode: c.id,
                kind: Some(c.kind),
                name,
                next: i as u64 + 1,
            };
            if !visit(&entry)? {
                break;
            }
        }
        Ok(())
    }
}

struct Tree(Arc<Node>);

impl FileSystem for Tree {
    fn root(&self) -> Result<Arc<dyn Inode>, Error> {
        Ok(Arc::new(Handle(self.0.clone())))
    }
}

fn node(id: u64, kind: Kind, data: &[u8], children: Vec<(&'static [u8], Arc<Node>)>) -> Arc<Node> {
    Arc::new(Node {
        id,
        kind,
        data: data.to_vec(),
        children,
    })
}

/// `/` holds `file`, `link`, `dev` and `dir/inner`.
fn tree() -> Tree {
    let inner = node(3, Kind::File, b"inner", vec![]);
    let dir = node(2, Kind::Directory, b"", vec![(b"inner", inner)]);
    let file = node(4, Kind::File, b"0123456789", vec![]);
    let link = node(5, Kind::Symlink, b"file", vec![]);
    let dev = node(6, Kind::Other, b"", vec![]);
    Tree(node(
        1,
        Kind::Directory,
        b"",
        vec![
            (b"dir", dir),
            (b"file", file),
            (b"link", link),
            (b"dev", dev),
        ],
    ))
}

fn id(path: &[u8]) -> Result<u64, Error> {
    walk(&tree(), path).map(|i| i.metadata().inode)
}

#[test]
fn walk_follows_components_dots_and_slashes() {
    assert_eq!(id(b"/"), Ok(1));
    assert_eq!(id(b"//./"), Ok(1));
    assert_eq!(id(b"/dir/inner"), Ok(3));
    assert_eq!(id(b"//dir/./inner"), Ok(3));
    assert_eq!(id(b"/dir/"), Ok(2));
    assert_eq!(id(b"/dir/.."), Ok(1));
    assert_eq!(id(b"/dir/../file"), Ok(4));
}

#[test]
fn dot_dot_stops_at_the_root() {
    assert_eq!(id(b"/.."), Ok(1));
    assert_eq!(id(b"/../../dir/inner"), Ok(3));
    assert_eq!(id(b"/dir/../../.."), Ok(1));
}

#[test]
fn walk_refuses_bad_paths() {
    assert_eq!(id(b""), Err(Error::NotFound));
    assert_eq!(id(b"dir"), Err(Error::Invalid));
    assert_eq!(id(b"/dir\0"), Err(Error::Invalid));
    assert_eq!(id(b"/nothing"), Err(Error::NotFound));
    assert_eq!(id(b"/nothing/.."), Err(Error::NotFound));
    for path in [&b"/file/"[..], b"/file/.", b"/file/..", b"/file/x"] {
        assert_eq!(id(path), Err(Error::NotDirectory), "{path:?}");
    }
}

#[test]
fn walk_limits_names_and_paths() {
    let mut path = vec![b'/'];
    path.resize(1 + NAME_MAX, b'a');
    assert_eq!(id(&path), Err(Error::NotFound));
    path.push(b'a');
    assert_eq!(id(&path), Err(Error::NameTooLong));
    let long = vec![b'/'; PATH_MAX];
    assert_eq!(id(&long), Ok(1));
    let long = vec![b'/'; PATH_MAX + 1];
    assert_eq!(id(&long), Err(Error::NameTooLong));
}

#[test]
fn a_symlink_is_not_followed() {
    assert_eq!(id(b"/link"), Err(Error::Unsupported));
    assert_eq!(id(b"/link/x"), Err(Error::Unsupported));
}

fn open(path: &[u8]) -> OpenFile {
    OpenFile::open(walk(&tree(), path).unwrap()).unwrap()
}

/// The name and the cookie after it of the entry at the offset, which does not move.
fn next_entry(d: &mut OpenFile) -> Result<Option<(Vec<u8>, u64)>, Error> {
    let mut found = None;
    d.entries(&mut |entry| {
        assert!(found.is_none(), "went on after `false`");
        found = Some((entry.name.to_vec(), entry.next));
        Ok(false)
    })?;
    Ok(found)
}

#[test]
fn an_open_file_can_move_to_another_thread() {
    fn check<T: Send>() {}
    check::<OpenFile>();
}

#[test]
fn open_refuses_links_and_devices() {
    let dev = walk(&tree(), b"/dev").unwrap();
    assert_eq!(OpenFile::open(dev).err(), Some(Error::Unsupported));
    let root = tree().root().unwrap();
    let link = root.lookup(b"link").unwrap();
    assert_eq!(OpenFile::open(link).err(), Some(Error::Unsupported));
}

#[test]
fn read_moves_the_offset_and_peek_does_not() {
    let mut f = open(b"/file");
    let mut buf = [0u8; 4];
    assert_eq!(f.peek(&mut buf), Ok(4));
    assert_eq!(f.offset(), 0);
    assert_eq!(f.read(&mut buf), Ok(4));
    assert_eq!(&buf, b"0123");
    assert_eq!(f.peek(&mut buf), Ok(4));
    assert_eq!(&buf, b"4567");
    f.advance(2);
    assert_eq!(f.read(&mut buf), Ok(4));
    assert_eq!(&buf, b"6789");
    assert_eq!(f.read(&mut buf), Ok(0));
}

#[test]
fn seek_on_a_file() {
    let mut f = open(b"/file");
    assert_eq!(f.seek(Whence::End, -3), Ok(7));
    assert_eq!(f.seek(Whence::Current, 1), Ok(8));
    assert_eq!(f.seek(Whence::Start, 100), Ok(100), "past the end");
    assert_eq!(f.read(&mut [0; 4]), Ok(0));
    assert_eq!(f.seek(Whence::Start, -1), Err(Error::Invalid));
    assert_eq!(f.seek(Whence::End, -11), Err(Error::Invalid));
    assert_eq!(f.offset(), 100, "a refused seek moves nothing");
    assert_eq!(f.seek(Whence::Start, i64::MAX), Ok(i64::MAX as u64));
    assert_eq!(f.seek(Whence::Current, 1), Err(Error::Invalid));
    assert_eq!(f.seek(Whence::Current, i64::MAX), Err(Error::Invalid));
    f.advance(5);
    assert_eq!(f.offset(), i64::MAX as u64);
}

#[test]
fn a_directory_is_listed_and_rewound_only() {
    let mut d = open(b"/");
    assert_eq!(d.read(&mut [0; 4]), Err(Error::IsDirectory));
    let mut names = Vec::new();
    while let Some((name, next)) = next_entry(&mut d).unwrap() {
        d.advance_to(next);
        names.push(name);
    }
    assert_eq!(names.len(), 4);
    assert_eq!(d.seek(Whence::Current, 0), Err(Error::Invalid));
    assert_eq!(d.seek(Whence::End, 0), Err(Error::Invalid));
    assert_eq!(d.seek(Whence::Start, 1), Err(Error::Invalid));
    assert_eq!(d.seek(Whence::Start, 0), Ok(0));
    assert_eq!(next_entry(&mut d).unwrap().unwrap().0, b"dir");
    assert_eq!(next_entry(&mut open(b"/file")), Err(Error::NotDirectory));
}

#[test]
fn descriptors_start_at_zero_and_reuse_the_lowest() {
    let mut t = Descriptors::new();
    assert_eq!(t.insert('a'), Ok(0));
    assert_eq!(t.insert('b'), Ok(1));
    assert_eq!(t.insert('c'), Ok(2));
    assert_eq!(t.remove(1), Ok('b'));
    assert_eq!(t.remove(1), Err(Error::BadDescriptor));
    assert_eq!(t.get(1), Err(Error::BadDescriptor));
    assert_eq!(t.insert('d'), Ok(1));
    assert_eq!(t.get(1), Ok('d'));
}

#[test]
fn unknown_descriptors_are_bad() {
    let mut t = Descriptors::new();
    t.insert(1u8).unwrap();
    for n in [1, 2, 63, 64, u32::MAX] {
        assert_eq!(t.get(n), Err(Error::BadDescriptor), "{n}");
        assert_eq!(t.remove(n), Err(Error::BadDescriptor), "{n}");
    }
}

#[test]
fn the_table_fills_and_drains() {
    let mut t = Descriptors::new();
    for n in 0..MAX_DESCRIPTORS {
        assert_eq!(t.insert(n), Ok(n));
    }
    assert_eq!(t.insert(0), Err(Error::TooManyFiles));
    t.remove(10).unwrap();
    assert_eq!(t.drain().count(), 63);
    assert_eq!(t.get(3), Err(Error::BadDescriptor));
    assert_eq!(t.insert(0), Ok(0));
}

#[test]
fn a_number_can_be_set() {
    let mut t = Descriptors::new();
    t.insert('a').unwrap();
    // A free number past the end leaves the ones before it free.
    assert_eq!(t.set(3, 'b'), Ok(None));
    assert_eq!(t.get(2), Err(Error::BadDescriptor));
    assert_eq!(t.set(0, 'c'), Ok(Some('a')));
    assert_eq!(t.get(0), Ok('c'));
    assert_eq!(
        [t.insert('d'), t.insert('e'), t.insert('f')],
        [Ok(1), Ok(2), Ok(4)]
    );
    assert_eq!(t.set(63, 'g'), Ok(None));
    for n in [64, u32::MAX] {
        assert_eq!(t.set(n, 'h'), Err(Error::BadDescriptor));
    }
    assert_eq!(t.drain().count(), 6);
}

#[test]
fn the_first_numbers_can_be_cloned_alone() {
    let mut t = Descriptors::new();
    assert_eq!(t.try_clone_first(3).unwrap().drain().count(), 0);
    for c in ['a', 'b', 'c', 'd'] {
        t.insert(c).unwrap();
    }
    t.remove(1).unwrap();
    let copy = t.try_clone_first(3).unwrap();
    assert_eq!(copy.get(0), Ok('a'));
    assert_eq!(copy.get(1), Err(Error::BadDescriptor));
    assert_eq!(copy.get(2), Ok('c'));
    assert_eq!(copy.get(3), Err(Error::BadDescriptor));
    assert_eq!(t.get(3), Ok('d'));
}

/// A damaged directory whose entry `a` is itself; counts the lookups.
#[derive(Clone)]
struct SelfLoop(Arc<AtomicUsize>);

impl Inode for SelfLoop {
    fn metadata(&self) -> Metadata {
        Metadata {
            inode: 1,
            kind: Kind::Directory,
            size: 0,
            mode: 0,
            links: 1,
        }
    }

    fn lookup(&self, _: &[u8]) -> Result<Arc<dyn Inode>, Error> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(Arc::new(self.clone()))
    }

    fn reader(self: Arc<Self>) -> Box<dyn Reader> {
        unreachable!("a walk reads nothing")
    }
}

impl FileSystem for SelfLoop {
    fn root(&self) -> Result<Arc<dyn Inode>, Error> {
        Ok(Arc::new(self.clone()))
    }
}

/// The result of walking `path` and the lookups it took.
fn loop_walk(path: &str) -> (Result<(), Error>, usize) {
    let fs = SelfLoop(Arc::default());
    let result = walk(&fs, path.as_bytes()).map(|_| ());
    (result, fs.0.load(Ordering::Relaxed))
}

#[test]
fn walk_stops_at_the_lookup_limit() {
    let deep = "/a".repeat(128);
    assert_eq!(loop_walk(&deep), (Ok(()), 128));
    assert_eq!(loop_walk(&"/a".repeat(129)), (Err(Error::NameTooLong), 128));
    assert_eq!(
        loop_walk(&"/a".repeat(2048)),
        (Err(Error::NameTooLong), 128)
    );
    // `..` looks nothing up, and gives no lookup back.
    assert_eq!(loop_walk(&format!("{deep}/../..")), (Ok(()), 128));
    assert_eq!(
        loop_walk(&format!("{deep}/../a")),
        (Err(Error::NameTooLong), 128)
    );
}

#[test]
fn an_entry_is_not_passed_until_the_cookie_moves() {
    let mut d = open(b"/");
    let first = next_entry(&mut d).unwrap().unwrap();
    assert_eq!(next_entry(&mut d).unwrap().unwrap(), first);
    assert_eq!(d.offset(), 0);
    d.advance_to(first.1);
    assert_ne!(next_entry(&mut d).unwrap().unwrap(), first);
}

/// The names of the entries visited before `visit` ends the call, and the result of the call.
fn names(
    d: &mut OpenFile,
    mut visit: impl FnMut(usize) -> Result<bool, Error>,
) -> (Vec<Vec<u8>>, Result<(), Error>) {
    let mut names = Vec::new();
    let result = d.entries(&mut |entry| {
        names.push(entry.name.to_vec());
        visit(names.len())
    });
    (names, result)
}

#[test]
fn entries_go_on_until_the_visitor_stops_and_move_nothing() {
    let mut d = open(b"/");
    let all: [&[u8]; 4] = [b"dir", b"file", b"link", b"dev"];
    let (seen, result) = names(&mut d, |_| Ok(true));
    assert_eq!((&seen[..], result), (&all.map(<[u8]>::to_vec)[..], Ok(())));
    assert_eq!(d.offset(), 0);
    let (seen, result) = names(&mut d, |n| Ok(n < 2));
    assert_eq!((seen.len(), result), (2, Ok(())));
    assert_eq!(d.offset(), 0);
    // An error of the visitor comes back as it is.
    let (seen, result) = names(&mut d, |n| if n == 3 { Err(Error::Io) } else { Ok(true) });
    assert_eq!((seen.len(), result), (3, Err(Error::Io)));
    assert_eq!(d.offset(), 0);
    d.advance_to(2);
    let (seen, result) = names(&mut d, |_| Ok(true));
    assert_eq!((&seen[..], result), (&all.map(<[u8]>::to_vec)[2..], Ok(())));
    assert_eq!(d.offset(), 2);
    // The end.
    d.advance_to(4);
    assert_eq!(names(&mut d, |_| Ok(true)), (Vec::new(), Ok(())));
}

#[test]
fn records_that_fit_are_taken_and_the_rest_left_for_the_next_call() {
    let mut d = open(b"/");
    // Each record of these short names is 24 bytes: two fit.
    let mut seen = Vec::new();
    for _ in 0..3 {
        let mut records = Vec::new();
        let mut next = None;
        d.entries(&mut |entry| {
            let fitted = abi::push_dirent(&mut records, 50, entry)?;
            if fitted {
                next = Some(entry.next);
                seen.push(entry.name.to_vec());
            }
            Ok(fitted)
        })
        .unwrap();
        assert!(records.len() == 48 || next.is_none());
        if let Some(cookie) = next {
            d.advance_to(cookie);
        }
    }
    assert_eq!(seen, [&b"dir"[..], b"file", b"link", b"dev"]);
}

#[test]
fn a_cloned_table_shares_the_objects_and_nothing_else() {
    let shared = Arc::new(AtomicUsize::new(0));
    let mut t = Descriptors::new();
    for _ in 0..3 {
        t.insert(shared.clone()).unwrap();
    }
    t.remove(1).unwrap();
    let mut copy = t.try_clone().unwrap();
    // The same numbers and the same objects.
    for n in [0, 2] {
        copy.get(n).unwrap().fetch_add(1, Ordering::Relaxed);
    }
    assert_eq!(shared.load(Ordering::Relaxed), 2);
    assert!(copy.get(1).is_err());
    assert_eq!(Arc::strong_count(&shared), 5);
    // Changes to one table are not seen by the other.
    copy.remove(0).unwrap();
    assert!(t.get(0).is_ok());
    assert_eq!(copy.insert(shared.clone()), Ok(0));
    t.remove(2).unwrap();
    assert!(copy.get(2).is_ok());
    drop(copy);
    assert_eq!(Arc::strong_count(&shared), 2);
}
