//! DOS file names on the host's file system.
//!
//! A name matches a host file in any case, by its full name or cut to 8.3 characters as
//! DOS does. New files get the cut name in upper case. The drive is always C:, and its
//! root is shown as the directory the program was started in.

use gw_core::io::{Access, Entry, File, FileSystem, FsError};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct HostFs {
    root: PathBuf,
    here: PathBuf,
    /// What FILES reports as free. None asks the system.
    pub free: Option<u64>,
}

struct HostFile(fs::File);

fn error(e: std::io::Error) -> FsError {
    match e.kind() {
        ErrorKind::NotFound => FsError::NotFound,
        ErrorKind::NotADirectory => FsError::NoPath,
        ErrorKind::PermissionDenied
        | ErrorKind::IsADirectory
        | ErrorKind::DirectoryNotEmpty
        | ErrorKind::ReadOnlyFilesystem => FsError::Access,
        ErrorKind::AlreadyExists => FsError::Exists,
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => FsError::Full,
        _ => FsError::Other,
    }
}

impl File for HostFile {
    fn size(&mut self) -> u64 {
        self.0.metadata().map_or(0, |m| m.len())
    }
    fn read(&mut self, at: u64, into: &mut [u8]) -> Result<usize, FsError> {
        self.0.seek(SeekFrom::Start(at)).map_err(error)?;
        let mut done = 0;
        while done < into.len() {
            match self.0.read(&mut into[done..]) {
                Ok(0) => break,
                Ok(n) => done += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(error(e)),
            }
        }
        Ok(done)
    }
    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), FsError> {
        self.0.seek(SeekFrom::Start(at)).map_err(error)?;
        self.0.write_all(data).map_err(error)
    }
}

/// A name cut to 8 and 3 characters, in upper case.
fn short(name: &str) -> (String, String) {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    };
    let cut = |s: &str, n: usize| -> String {
        let s = s.chars().filter(|c| !matches!(c, ' ' | '.'));
        s.take(n).collect::<String>().to_uppercase()
    };
    (cut(stem, 8), cut(ext, 3))
}

fn dos(name: &str) -> String {
    match short(name) {
        (stem, ext) if ext.is_empty() => stem,
        (stem, ext) => format!("{stem}.{ext}"),
    }
}

/// `*` and `?` in one part of a name, as DOS compares it.
fn fits(pattern: &str, text: &str) -> bool {
    let mut text = text.chars();
    for p in pattern.chars() {
        match p {
            '*' => return true,
            '?' => {
                text.next();
            }
            c => {
                if text.next() != Some(c) {
                    return false;
                }
            }
        }
    }
    text.next().is_none()
}

impl HostFs {
    pub fn new(root: PathBuf) -> Self {
        HostFs {
            here: root.clone(),
            root,
            free: None,
        }
    }

    /// The host's name for a DOS name in `dir`, if it exists.
    fn find(dir: &Path, name: &str) -> Option<PathBuf> {
        let exact = dir.join(name);
        if exact.exists() {
            return Some(exact);
        }
        let mut names: Vec<String> = fs::read_dir(dir)
            .ok()?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        names.sort();
        let full = names.iter().find(|n| n.eq_ignore_ascii_case(name));
        let cut = || names.iter().find(|n| dos(n) == dos(name));
        full.or_else(cut).map(|n| dir.join(n))
    }

    /// The directory a name starts from, and its parts.
    fn split<'a>(&self, name: &'a str) -> (PathBuf, Vec<&'a str>) {
        let rooted = name.starts_with(['\\', '/']);
        let start = if rooted { &self.root } else { &self.here };
        let parts = name.split(['\\', '/']).filter(|p| !p.is_empty());
        (start.clone(), parts.collect())
    }

    fn step(&self, dir: PathBuf, part: &str) -> Result<PathBuf, FsError> {
        match part {
            "." => Ok(dir),
            // The root has no parent, as on a drive.
            ".." if dir == self.root => Err(FsError::NoPath),
            ".." => Ok(dir.parent().map_or(dir.clone(), Path::to_path_buf)),
            _ => Self::find(&dir, part)
                .filter(|p| p.is_dir())
                .ok_or(FsError::NoPath),
        }
    }

    fn dir(&self, name: &str) -> Result<PathBuf, FsError> {
        let (start, parts) = self.split(name);
        parts.into_iter().try_fold(start, |d, p| self.step(d, p))
    }

    /// The directory and the last part of a name.
    fn place<'a>(&self, name: &'a str) -> Result<(PathBuf, &'a str), FsError> {
        let (start, mut parts) = self.split(name);
        let last = parts.pop().ok_or(FsError::BadName)?;
        let dir = parts.into_iter().try_fold(start, |d, p| self.step(d, p))?;
        Ok((dir, last))
    }

    fn existing(&self, name: &str) -> Result<PathBuf, FsError> {
        let (dir, last) = self.place(name)?;
        let found = Self::find(&dir, last).filter(|p| !p.is_dir());
        found.ok_or(FsError::NotFound)
    }

    /// Where a file is, or where it would be created.
    fn target(&self, name: &str) -> Result<PathBuf, FsError> {
        let (dir, last) = self.place(name)?;
        if let Some(p) = Self::find(&dir, last) {
            return Ok(p);
        }
        let new = dos(last);
        if new.is_empty() {
            return Err(FsError::BadName);
        }
        Ok(dir.join(new))
    }

    /// Everything in a directory that a pattern fits, sorted.
    fn search(&self, name: &str) -> Result<Vec<(PathBuf, Entry)>, FsError> {
        let (dir, pattern) = self.place(name)?;
        let (stem, ext) = match pattern.rfind('.') {
            Some(i) => (&pattern[..i], &pattern[i + 1..]),
            None => (pattern, ""),
        };
        let (stem, ext) = (stem.to_uppercase(), ext.to_uppercase());
        let exact = Self::find(&dir, pattern);
        let mut found = Vec::new();
        for e in fs::read_dir(&dir).map_err(error)? {
            let path = e.map_err(error)?.path();
            let Some(host) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if host.starts_with('.') {
                continue;
            }
            let (name, end) = short(host);
            if exact.as_ref() == Some(&path) || (fits(&stem, &name) && fits(&ext, &end)) {
                let dir = path.is_dir();
                let entry = Entry {
                    name,
                    ext: end,
                    dir,
                };
                found.push((path, entry));
            }
        }
        found.sort_by(|a, b| (&a.1.name, &a.1.ext).cmp(&(&b.1.name, &b.1.ext)));
        Ok(found)
    }

    fn files(&self, name: &str) -> Result<Vec<PathBuf>, FsError> {
        let found = self.search(name)?;
        let files: Vec<PathBuf> = found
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

fn key(path: &Path) -> String {
    path.to_string_lossy().to_uppercase()
}

impl FileSystem for HostFs {
    fn shell(&mut self, command: &str, environment: &[Vec<u8>]) -> Result<Vec<u8>, FsError> {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let own = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
        let interactive = command.is_empty();
        let mut run = Command::new(if interactive {
            &own
        } else {
            OsStr::new("/bin/sh")
        });
        run.current_dir(&self.here);
        for v in environment {
            if let Some(at) = v.iter().position(|c| *c == b'=') {
                run.env(OsStr::from_bytes(&v[..at]), OsStr::from_bytes(&v[at + 1..]));
            }
        }
        if interactive {
            run.status().map_err(error)?;
            return Ok(Vec::new());
        }
        // What it says goes to BASIC's screen, errors too.
        run.arg("-c").arg(format!("exec 2>&1\n{command}"));
        run.stdin(Stdio::null());
        Ok(run.output().map_err(error)?.stdout)
    }
    fn open(&mut self, name: &str, access: Access) -> Result<Box<dyn File>, FsError> {
        let mut how = OpenOptions::new();
        let path = match access {
            Access::Read => {
                how.read(true);
                self.existing(name)?
            }
            Access::Create => {
                how.write(true).create(true).truncate(true);
                self.target(name)?
            }
            Access::Update => {
                how.read(true).write(true).create(true).truncate(false);
                self.target(name)?
            }
        };
        Ok(Box::new(HostFile(how.open(path).map_err(error)?)))
    }

    fn key(&self, name: &str) -> String {
        self.target(name).map_or(name.to_uppercase(), |p| key(&p))
    }

    fn matches(&self, name: &str) -> Result<Vec<String>, FsError> {
        Ok(self.files(name)?.iter().map(|p| key(p)).collect())
    }

    fn remove(&mut self, name: &str) -> Result<(), FsError> {
        for p in self.files(name)? {
            fs::remove_file(p).map_err(error)?;
        }
        Ok(())
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), FsError> {
        let from = self.existing(from)?;
        let to = self.target(to)?;
        if to.exists() {
            return Err(FsError::Exists);
        }
        fs::rename(from, to).map_err(error)
    }

    fn make_dir(&mut self, name: &str) -> Result<(), FsError> {
        let to = self.target(name)?;
        fs::create_dir(to).map_err(|_| FsError::Access)
    }

    fn remove_dir(&mut self, name: &str) -> Result<(), FsError> {
        let dir = self.dir(name)?;
        if dir == self.here || dir == self.root {
            return Err(FsError::Access);
        }
        fs::remove_dir(dir).map_err(|_| FsError::Access)
    }

    fn change_dir(&mut self, name: &str) -> Result<(), FsError> {
        self.here = self.dir(name)?;
        Ok(())
    }

    fn current(&self) -> String {
        let below = self.here.strip_prefix(&self.root).unwrap_or(Path::new(""));
        let parts: Vec<String> = below.iter().map(|p| dos(&p.to_string_lossy())).collect();
        format!("C:\\{}", parts.join("\\"))
    }

    fn list(&self, name: &str) -> Result<Vec<Entry>, FsError> {
        // A directory's name with a "\" behind it means all of it.
        let all = name.ends_with(['\\', '/']);
        let name = if all {
            format!("{name}*.*")
        } else {
            name.into()
        };
        let mut found: Vec<Entry> = self.search(&name)?.into_iter().map(|f| f.1).collect();
        let (dir, pattern) = self.place(&name)?;
        if dir != self.root && pattern == "*.*" {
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
        self.free.unwrap_or_else(|| {
            use std::os::unix::ffi::OsStrExt;
            let Ok(path) = std::ffi::CString::new(self.here.as_os_str().as_bytes()) else {
                return 0;
            };
            // SAFETY: the path is a C string and the struct is only written to.
            unsafe {
                let mut s: libc::statvfs = std::mem::zeroed();
                if libc::statvfs(path.as_ptr(), &mut s) != 0 {
                    return 0;
                }
                #[allow(clippy::unnecessary_cast)] // The types differ between systems.
                let free = s.f_bavail as u64 * s.f_frsize as u64;
                free
            }
        })
    }
}
