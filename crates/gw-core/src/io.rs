//! What the interpreter needs from its host. The core does no I/O itself.

/// Answer to a request for a line of input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    Line(Vec<u8>),
    /// Ctrl-Break
    Break,
    /// The input is closed. Ends the session.
    Closed,
}

/// Text in and out. Bytes are code page 437; 10 and 13 move to the start of the next
/// line.
pub trait Console {
    /// After the last column the cursor is at the start of the next line at once.
    fn write(&mut self, bytes: &[u8]);
    /// Read a line, showing what is typed. `text` is already on the line, to be edited.
    /// With `newline` false the cursor stays behind the text when Enter is pressed.
    fn read_line(&mut self, text: &[u8], newline: bool) -> Typed;
    /// Next key without waiting, for INKEY$. Extended keys are a zero and a scan code.
    fn key(&mut self) -> Option<Vec<u8>>;
    /// Wait for one character, for INPUT$. None is Ctrl-Break or closed input.
    fn wait_key(&mut self) -> Option<u8>;
    /// Has Ctrl-Break been pressed? Called before every statement.
    fn broke(&mut self) -> bool {
        false
    }
    fn clear(&mut self) {}
    /// Cursor row, from 1.
    fn row(&self) -> u16 {
        1
    }
    fn set_width(&mut self, _columns: u8) {}
    /// Move the cursor; row and column count from 1.
    fn locate(&mut self, _row: u16, _column: u16) {}
    fn show_cursor(&mut self, _on: bool) {}
}

/// One entry of the music queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tone {
    /// Hertz. 0 is a pause.
    pub freq: u16,
    /// Length in units of 2.5 ms.
    pub units: u16,
}

/// The speaker. Tones follow each other without a gap.
pub trait Sound {
    /// Add a tone behind the others.
    fn queue(&mut self, tone: Tone);
    /// Tones that have not started yet.
    fn pending(&self) -> usize;
    /// The same without pauses.
    fn notes(&self) -> usize;
    /// Sleep until the next tone starts, or for a moment.
    fn wait(&mut self);
    /// Silence, and forget what is queued.
    fn stop(&mut self);
    /// Wait until everything has been heard.
    fn finish(&mut self) {}
}

/// No speaker: every tone is over at once.
pub struct Silent;

impl Sound for Silent {
    fn queue(&mut self, _: Tone) {}
    fn pending(&self) -> usize {
        0
    }
    fn notes(&self) -> usize {
        0
    }
    fn wait(&mut self) {}
    fn stop(&mut self) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub hundredth: u8,
}

pub trait Clock {
    fn now(&self) -> DateTime;
    /// DATE$ = and TIME$ =. The host keeps the difference, it does not set the system clock.
    fn set(&mut self, to: DateTime);
}

/// Why a file operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsError {
    NotFound,
    /// A directory on the way does not exist.
    NoPath,
    /// Not permitted: a directory, a read-only file, an existing directory.
    Access,
    Exists,
    Full,
    BadName,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    /// Create, or empty what is there.
    Create,
    /// Read and write, created if missing.
    Update,
}

/// An open file, addressed by position.
pub trait File {
    fn size(&mut self) -> u64;
    /// Returns how much was read; less than asked only at the end.
    fn read(&mut self, at: u64, into: &mut [u8]) -> Result<usize, FsError>;
    /// Writing behind the end fills the gap with zeros.
    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), FsError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Up to 8 characters, and up to 3 for the extension.
    pub name: String,
    pub ext: String,
    pub dir: bool,
}

/// Files by DOS name: `\` between directories, any case.
pub trait FileSystem {
    fn open(&mut self, name: &str, access: Access) -> Result<Box<dyn File>, FsError>;
    /// The same for all names of one file, to see if it is already open.
    fn key(&self, name: &str) -> String;
    /// Delete the files that match, `*` and `?` allowed. Returns their keys to `check`
    /// first; false leaves everything alone.
    fn matches(&self, name: &str) -> Result<Vec<String>, FsError>;
    fn remove(&mut self, name: &str) -> Result<(), FsError>;
    fn rename(&mut self, from: &str, to: &str) -> Result<(), FsError>;
    fn make_dir(&mut self, name: &str) -> Result<(), FsError>;
    fn remove_dir(&mut self, name: &str) -> Result<(), FsError>;
    fn change_dir(&mut self, name: &str) -> Result<(), FsError>;
    /// The current directory as FILES shows it.
    fn current(&self) -> String;
    fn list(&self, name: &str) -> Result<Vec<Entry>, FsError>;
    fn free(&self) -> u64;
}

/// No files at all.
pub struct NoFiles;

impl FileSystem for NoFiles {
    fn open(&mut self, _: &str, _: Access) -> Result<Box<dyn File>, FsError> {
        Err(FsError::NotFound)
    }
    fn key(&self, name: &str) -> String {
        name.into()
    }
    fn matches(&self, _: &str) -> Result<Vec<String>, FsError> {
        Err(FsError::NotFound)
    }
    fn remove(&mut self, _: &str) -> Result<(), FsError> {
        Err(FsError::NotFound)
    }
    fn rename(&mut self, _: &str, _: &str) -> Result<(), FsError> {
        Err(FsError::NotFound)
    }
    fn make_dir(&mut self, _: &str) -> Result<(), FsError> {
        Err(FsError::NoPath)
    }
    fn remove_dir(&mut self, _: &str) -> Result<(), FsError> {
        Err(FsError::NoPath)
    }
    fn change_dir(&mut self, _: &str) -> Result<(), FsError> {
        Err(FsError::NoPath)
    }
    fn current(&self) -> String {
        "C:\\".into()
    }
    fn list(&self, _: &str) -> Result<Vec<Entry>, FsError> {
        Err(FsError::NotFound)
    }
    fn free(&self) -> u64 {
        0
    }
}
