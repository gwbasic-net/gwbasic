//! What the interpreter needs from its host. The core does no I/O itself.

use crate::canvas::Canvas;
use crate::events::KeyTrap;

/// Answer to a request for a line of input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    Line(Vec<u8>),
    /// Ctrl-Break
    Break,
    /// The input is closed. Ends the session.
    Closed,
}

/// What a typed line is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask<'a> {
    /// At the "Ok" prompt.
    Statement,
    /// The same with AUTO's line number on the line. It is part of the result.
    Auto(&'a [u8]),
    /// A program line to be changed, with the cursor on the character `at`.
    Edit { text: &'a [u8], at: usize },
    /// For INPUT. Without `newline` the cursor stays behind what was typed.
    Answer { newline: bool },
}

/// Text in and out. Bytes are code page 437; 10 and 13 move to the start of the next
/// line.
pub trait Console {
    /// After the last column the cursor is at the start of the next line at once.
    fn write(&mut self, bytes: &[u8]);
    /// Read a line, showing what is typed.
    fn read_line(&mut self, ask: Ask) -> Typed;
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
    /// Show what has been written.
    fn flush(&mut self) {}
    /// LIST clears the rest of its rows, and does not go to the next row when it has filled
    /// one. PRINT does the opposite.
    fn set_listing(&mut self, _on: bool) {}
    /// "Ok" or an error message has been written.
    fn mark_prompt(&mut self) {}
    /// Cursor column, from 1, if the console decides about it.
    fn column(&self) -> Option<u8> {
        None
    }
    /// Clears every page and goes to page 0.
    fn set_width(&mut self, _columns: u8) {}
    /// The page that text goes to and the one that is seen.
    fn set_pages(&mut self, _active: u8, _visible: u8) {}
    /// Color attribute of what is written next, as the display adapter has it: foreground,
    /// background from bit 4, blinking in bit 7.
    fn set_color(&mut self, _attr: u8) {}
    /// Character and attribute on the screen.
    fn cell(&self, _row: u8, _column: u8) -> (u8, u8) {
        (b' ', 7)
    }
    /// A byte of the display adapter's memory at B800h, 16K long.
    fn video(&self, _offset: u16) -> u8 {
        0
    }
    fn set_video(&mut self, _offset: u16, _byte: u8) {}
    /// A byte of the EGA's memory at A000h, of the plane that is to be read.
    fn plane(&self, _offset: u16) -> u8 {
        0
    }
    /// The picture, in the graphics modes.
    fn canvas(&mut self) -> Option<&mut Canvas> {
        None
    }
    /// SCREEN 1 or 2, which clears it. 0 is text.
    fn set_graphics(&mut self, _mode: u8) {}
    /// What the function keys type, and if the last row shows it.
    fn set_keys(&mut self, _keys: &[Vec<u8>], _on: bool) {}
    /// VIEW PRINT: the rows text scrolls in. The cursor goes to the first.
    fn set_rows(&mut self, _top: u8, _bottom: u8) {}
    /// Move the cursor; row and column count from 1.
    fn locate(&mut self, _row: u8, _column: u8) {}
    fn show_cursor(&mut self, _on: bool) {}
    /// Copy a page of text over another.
    fn copy_page(&mut self, _from: u8, _to: u8) {}
    /// Give the terminal away for a while, or take it back.
    fn suspend(&mut self, _on: bool) {}
    /// Typed keys that nobody has asked for yet, as character and scan code.
    fn typed(&self) -> Vec<(u8, u8)> {
        Vec::new()
    }
    fn set_typed(&mut self, _keys: &[(u8, u8)]) {}
    /// Keys that a running program wants to be told of instead of finding them in INKEY$.
    fn set_traps(&mut self, _keys: &[KeyTrap]) {}
    /// The number of the next one of those that was pressed.
    fn trapped(&mut self) -> Option<u8> {
        None
    }
}

/// One entry of the music queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tone {
    /// Hertz. 0 is a pause.
    pub freq: u16,
    /// Length in units of 2.5 ms.
    pub units: u16,
    pub part: Part,
}

/// What a tone is for PLAY(n).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Foreground music, which is not counted.
    Uncounted,
    /// A whole note, a rest or a SOUND
    Whole,
    /// A note that has a gap behind it
    Note,
    Gap,
}

/// The speaker. Tones follow each other without a gap.
pub trait Sound {
    /// Add a tone behind the others.
    fn queue(&mut self, tone: Tone);
    /// Tones that have not started yet.
    fn pending(&self) -> usize;
    /// PLAY(n): background notes that have not started yet, more or less. See `NoteCount`.
    fn notes(&mut self) -> i16;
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
    fn notes(&mut self) -> i16 {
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
    /// Time in hundredths of a second that only goes forward, for ON TIMER.
    fn elapsed(&self) -> u64;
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
    /// Run a command there and return what it says, or let the user type some if it is empty.
    fn shell(&mut self, _command: &str, _environment: &[Vec<u8>]) -> Result<Vec<u8>, FsError> {
        Err(FsError::NotFound)
    }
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
