//! A disk in memory, which the page keeps for the next visit. It behaves as `HostFs` does with
//! the Mac's folders, except that all names are 8.3 in upper case.

use gw_core::dosname::{dos, fits, short};
use gw_core::io::{Access, Entry, File, FileSystem, FsError};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Browsers let a page keep about 5 million characters.
pub const SIZE: usize = 4_500_000;
/// What a file takes besides its bytes.
const EXTRA: usize = 64;

type Bytes = Rc<RefCell<Vec<u8>>>;

#[derive(Default)]
struct Disk {
    /// By full name, such as `\GAMES\CHESS.BAS`. None is a directory.
    files: RefCell<BTreeMap<String, Option<Bytes>>>,
    /// Names that the page has not been told of.
    changed: RefCell<BTreeSet<String>>,
    used: Cell<usize>,
}

/// Every copy is the same disk, but has its own current directory.
#[derive(Clone, Default)]
pub struct MemFs {
    disk: Rc<Disk>,
    here: String,
    /// What FILES reports as free, for tests
    pub free: Option<u64>,
}

pub enum Change {
    File(Vec<u8>),
    Directory,
    Gone,
}

struct Open {
    disk: Rc<Disk>,
    name: String,
    bytes: Bytes,
}

impl Disk {
    fn mark(&self, name: &str) {
        self.changed.borrow_mut().insert(name.into());
    }
    /// Make room for more, or fail.
    fn take(&self, more: usize) -> Result<(), FsError> {
        let used = self.used.get() + more;
        if used > SIZE {
            return Err(FsError::Full);
        }
        self.used.set(used);
        Ok(())
    }
    fn give(&self, less: usize) {
        self.used.set(self.used.get().saturating_sub(less));
    }
    fn is_dir(&self, name: &str) -> bool {
        name.is_empty() || matches!(self.files.borrow().get(name), Some(None))
    }
    fn file(&self, name: &str) -> Option<Bytes> {
        self.files.borrow().get(name)?.clone()
    }
    fn exists(&self, name: &str) -> bool {
        self.files.borrow().contains_key(name)
    }
    fn insert(&self, name: &str, what: Option<Bytes>) -> Result<(), FsError> {
        self.take(EXTRA + what.as_ref().map_or(0, |b| b.borrow().len()))?;
        self.files.borrow_mut().insert(name.into(), what);
        self.mark(name);
        Ok(())
    }
    fn remove(&self, name: &str) {
        if let Some(what) = self.files.borrow_mut().remove(name) {
            self.give(EXTRA + what.map_or(0, |b| b.borrow().len()));
            self.mark(name);
        }
    }
}

impl File for Open {
    fn size(&mut self) -> u64 {
        self.bytes.borrow().len() as u64
    }
    fn read(&mut self, at: u64, into: &mut [u8]) -> Result<usize, FsError> {
        let bytes = self.bytes.borrow();
        let rest = bytes.get(at as usize..).unwrap_or_default();
        let n = rest.len().min(into.len());
        into[..n].copy_from_slice(&rest[..n]);
        Ok(n)
    }
    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), FsError> {
        let mut bytes = self.bytes.borrow_mut();
        let end = usize::try_from(at)
            .ok()
            .and_then(|at| at.checked_add(data.len()))
            .ok_or(FsError::Full)?;
        if end > bytes.len() {
            self.disk.take(end - bytes.len())?;
            bytes.resize(end, 0);
        }
        bytes[end - data.len()..end].copy_from_slice(data);
        self.disk.mark(&self.name);
        Ok(())
    }
}

impl MemFs {
    // ---- for the page ----

    /// Put a file on the disk, or a directory. `name` is a full name.
    pub fn put(&self, name: &str, data: Option<&[u8]>) -> Result<(), FsError> {
        let data = data.map(|d| Rc::new(RefCell::new(d.to_vec())));
        let old = self.disk.file(name);
        let room = SIZE - self.disk.used.get() + old.map_or(0, |b| b.borrow().len() + EXTRA);
        if data.as_ref().map_or(0, |d| d.borrow().len()) + EXTRA > room {
            return Err(FsError::Full);
        }
        self.disk.remove(name);
        self.disk.insert(name, data)
    }

    pub fn delete(&self, name: &str) {
        self.disk.remove(name);
    }

    /// What has changed since the last time.
    pub fn changes(&self) -> Vec<(String, Change)> {
        let names = std::mem::take(&mut *self.disk.changed.borrow_mut());
        let files = self.disk.files.borrow();
        let change = |name: String| {
            let what = match files.get(&name) {
                None => Change::Gone,
                Some(None) => Change::Directory,
                Some(Some(b)) => Change::File(b.borrow().clone()),
            };
            (name, what)
        };
        names.into_iter().map(change).collect()
    }

    // ---- names ----

    /// The directory a name starts from, and its parts.
    fn split<'a>(&self, name: &'a str) -> (String, Vec<&'a str>) {
        let rooted = name.starts_with(['\\', '/']);
        let start = if rooted { "" } else { &self.here };
        let parts = name.split(['\\', '/']).filter(|p| !p.is_empty());
        (start.into(), parts.collect())
    }

    fn step(&self, dir: String, part: &str) -> Result<String, FsError> {
        match part {
            "." => Ok(dir),
            // The root has no parent, as on a drive.
            ".." => match dir.rfind('\\') {
                Some(at) => Ok(dir[..at].into()),
                None => Err(FsError::NoPath),
            },
            _ => {
                let to = format!("{dir}\\{}", dos(part));
                match self.disk.is_dir(&to) {
                    true => Ok(to),
                    false => Err(FsError::NoPath),
                }
            }
        }
    }

    fn dir(&self, name: &str) -> Result<String, FsError> {
        let (start, parts) = self.split(name);
        parts.into_iter().try_fold(start, |d, p| self.step(d, p))
    }

    /// The directory and the last part of a name.
    fn place<'a>(&self, name: &'a str) -> Result<(String, &'a str), FsError> {
        let (start, mut parts) = self.split(name);
        let last = parts.pop().ok_or(FsError::BadName)?;
        let dir = parts.into_iter().try_fold(start, |d, p| self.step(d, p))?;
        Ok((dir, last))
    }

    /// Where a file is, or where it would be created.
    fn target(&self, name: &str) -> Result<String, FsError> {
        let (dir, last) = self.place(name)?;
        match dos(last) {
            new if new.is_empty() => Err(FsError::BadName),
            new => Ok(format!("{dir}\\{new}")),
        }
    }

    /// Everything in a directory that a pattern fits, sorted.
    fn search(&self, name: &str) -> Result<Vec<(String, Entry)>, FsError> {
        let (dir, pattern) = self.place(name)?;
        let (stem, ext) = match pattern.rfind('.') {
            Some(i) => (&pattern[..i], &pattern[i + 1..]),
            None => (pattern, ""),
        };
        let (stem, ext) = (stem.to_uppercase(), ext.to_uppercase());
        let exact = dos(pattern);
        let mut found = Vec::new();
        for (path, what) in self.disk.files.borrow().iter() {
            let Some(name) = path.strip_prefix(&dir).and_then(|n| n.strip_prefix('\\')) else {
                continue;
            };
            if name.contains('\\') {
                continue;
            }
            let (first, end) = short(name);
            if name == exact || (fits(&stem, &first) && fits(&ext, &end)) {
                let entry = Entry {
                    name: first,
                    ext: end,
                    dir: what.is_none(),
                };
                found.push((path.clone(), entry));
            }
        }
        found.sort_by(|a, b| (&a.1.name, &a.1.ext).cmp(&(&b.1.name, &b.1.ext)));
        Ok(found)
    }

    fn files(&self, name: &str) -> Result<Vec<String>, FsError> {
        let found = self.search(name)?;
        let files: Vec<String> = found
            .into_iter()
            .filter(|f| !f.1.dir)
            .map(|f| f.0)
            .collect();
        if files.is_empty() {
            return Err(FsError::NotFound);
        }
        Ok(files)
    }
}

impl FileSystem for MemFs {
    fn open(&mut self, name: &str, access: Access) -> Result<Box<dyn File>, FsError> {
        let name = self.target(name)?;
        if self.disk.is_dir(&name) {
            return Err(match access {
                Access::Read => FsError::NotFound,
                _ => FsError::Access,
            });
        }
        let bytes = match (self.disk.file(&name), access) {
            (Some(b), Access::Create) => {
                self.disk.give(b.borrow().len());
                b.borrow_mut().clear();
                self.disk.mark(&name);
                b
            }
            (Some(b), _) => b,
            (None, Access::Read) => return Err(FsError::NotFound),
            (None, _) => {
                let b = Bytes::default();
                self.disk.insert(&name, Some(b.clone()))?;
                b
            }
        };
        Ok(Box::new(Open {
            disk: self.disk.clone(),
            name,
            bytes,
        }))
    }

    fn key(&self, name: &str) -> String {
        self.target(name).unwrap_or(name.to_uppercase())
    }

    fn matches(&self, name: &str) -> Result<Vec<String>, FsError> {
        self.files(name)
    }

    fn remove(&mut self, name: &str) -> Result<(), FsError> {
        for name in self.files(name)? {
            self.disk.remove(&name);
        }
        Ok(())
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), FsError> {
        let from = self.target(from)?;
        let bytes = self.disk.file(&from).ok_or(FsError::NotFound)?;
        let to = self.target(to)?;
        if self.disk.exists(&to) {
            return Err(FsError::Exists);
        }
        self.disk.remove(&from);
        self.disk.insert(&to, Some(bytes))
    }

    fn make_dir(&mut self, name: &str) -> Result<(), FsError> {
        let to = self.target(name)?;
        if self.disk.exists(&to) {
            return Err(FsError::Access);
        }
        self.disk.insert(&to, None)
    }

    fn remove_dir(&mut self, name: &str) -> Result<(), FsError> {
        let dir = self.dir(name)?;
        let inside = format!("{dir}\\");
        let full = |f: &String| f.starts_with(&inside);
        if dir == self.here || dir.is_empty() || self.disk.files.borrow().keys().any(full) {
            return Err(FsError::Access);
        }
        self.disk.remove(&dir);
        Ok(())
    }

    fn change_dir(&mut self, name: &str) -> Result<(), FsError> {
        self.here = self.dir(name)?;
        Ok(())
    }

    fn current(&self) -> String {
        format!("C:\\{}", self.here.trim_start_matches('\\'))
    }

    fn list(&self, name: &str) -> Result<Vec<Entry>, FsError> {
        // A directory's name with a "\" behind it means all of it.
        let name = match name.ends_with(['\\', '/']) {
            true => format!("{name}*.*"),
            false => name.into(),
        };
        let mut found: Vec<Entry> = self.search(&name)?.into_iter().map(|f| f.1).collect();
        let (dir, pattern) = self.place(&name)?;
        if !dir.is_empty() && pattern == "*.*" {
            for n in ["..", "."] {
                let entry = Entry {
                    name: String::new(),
                    ext: n.into(),
                    dir: true,
                };
                found.insert(0, entry);
            }
        }
        if found.is_empty() {
            return Err(FsError::NotFound);
        }
        Ok(found)
    }

    fn free(&self) -> u64 {
        self.free
            .unwrap_or((SIZE - self.disk.used.get().min(SIZE)) as u64)
    }
}
