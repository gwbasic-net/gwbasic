//! A console that types a session from a file and records what is shown, the way
//! tools/oracle/dos/gwkeys does with the real GW-BASIC.
#![allow(dead_code)]
use gw_core::interp::Interp;
use gw_core::io::{Ask, Clock, Console, DateTime, FileSystem, NoFiles, Typed};
use gw_core::screen::Screen;
use gw_core::terminal::{Display, Key, Terminal};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

struct Script {
    keys: Vec<u8>,
    at: usize,
    shown: Rc<RefCell<Vec<u8>>>,
    row: u16,
    col: u16,
}

impl Script {
    fn next(&mut self) -> Option<u8> {
        let c = self.keys.get(self.at).copied();
        self.at += 1;
        c
    }
}

impl Console for Script {
    fn write(&mut self, bytes: &[u8]) {
        for &c in bytes {
            let nl = matches!(c, 10 | 13);
            self.col += u16::from(c >= 32);
            if nl || self.col == 80 {
                self.col = 0;
                self.row = (self.row + 1).min(24);
            }
            // A zero looks like a blank on the screen, and 3.23 leaves it out of a file.
            if c != 0 {
                self.shown.borrow_mut().push(if nl { b'\n' } else { c });
            }
        }
    }
    fn read_line(&mut self, ask: Ask) -> Typed {
        let text = match ask {
            Ask::Edit { text, .. } | Ask::Auto(text) => text,
            _ => b"",
        };
        let newline = ask != Ask::Answer { newline: false };
        // AUTO's line number is part of the result.
        let auto = if let Ask::Auto(n) = ask { n } else { b"" };
        self.write(text);
        let mut line = Vec::new();
        loop {
            match self.next() {
                None => return Typed::Closed,
                Some(b'\r') => break,
                // Esc clears the line in the editor.
                Some(27) => line.clear(),
                Some(c) => line.push(c),
            }
        }
        self.write(&line);
        // Enter in the last column does not add an empty line.
        if newline && (self.col > 0 || line.is_empty()) {
            self.write(b"\r");
        }
        Typed::Line([auto, &line].concat())
    }
    fn key(&mut self) -> Option<Vec<u8>> {
        self.next().map(|c| vec![c])
    }
    fn wait_key(&mut self) -> Option<u8> {
        self.next()
    }
    fn clear(&mut self) {
        (self.row, self.col) = (1, 0);
    }
    fn row(&self) -> u16 {
        self.row
    }
}

struct Fixed(DateTime);
impl Clock for Fixed {
    fn now(&self) -> DateTime {
        self.0
    }
    fn elapsed(&self) -> u64 {
        0
    }
    fn set(&mut self, to: DateTime) {
        self.0 = to;
    }
}

fn clock() -> Fixed {
    Fixed(DateTime {
        year: 2026,
        month: 12,
        day: 23,
        hour: 7,
        minute: 2,
        second: 58,
        hundredth: 50,
    })
}

type Shown = Rc<RefCell<Vec<u8>>>;

pub fn start(input: &str, fs: Box<dyn FileSystem>) -> (Interp, Shown) {
    let shown = Rc::new(RefCell::new(Vec::new()));
    let con = Script {
        keys: input.replace('\n', "\r").into_bytes(),
        at: 0,
        shown: shown.clone(),
        row: 4,
        col: 0,
    };
    let basic = Interp::new(Box::new(con), Box::new(clock()), fs);
    (basic, shown)
}

/// Type `input` line by line at the "Ok" prompt. Returns the screen output.
pub fn session(input: &str, fs: Box<dyn FileSystem>) -> String {
    let (mut basic, shown) = start(input, fs);
    basic.repl();
    let bytes = shown.borrow().clone();
    // Code page 437 above 127 is not needed yet.
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// A console that nobody types at.
pub fn silent() -> Box<dyn Console> {
    Box::new(Script {
        keys: Vec::new(),
        at: 0,
        shown: Default::default(),
        row: 1,
        col: 0,
    })
}

/// An interpreter to call directly.
pub fn interp() -> Interp {
    start("", Box::new(NoFiles)).0
}

/// Keys for the full-screen console, in the format of tools/oracle/dos/gwkeys: 0 and a scan
/// code, or 0, FFh to copy the screen.
struct Keys {
    keys: Vec<u8>,
    at: usize,
    looks: u32,
    screen: Vec<u8>,
    copies: Rc<RefCell<Vec<Vec<u8>>>>,
}

impl Display for Keys {
    fn update(&mut self, s: &Screen) {
        self.screen = vec![
            if s.width() == 80 { 3 } else { 1 },
            s.width(),
            s.col() - 1,
            s.row() - 1,
        ];
        if let Some(c) = &s.canvas {
            // The even rows of the upper half.
            self.screen[0] = if c.bits == 2 { 5 } else { 6 };
            self.screen.extend((0..4000).map(|a| c.peek(a)));
            return;
        }
        self.screen
            .extend(s.cells().iter().flat_map(|c| [c.ch, c.attr]));
        self.screen.resize(4004, 0);
    }
    fn key(&mut self, wait: Duration) -> Option<Key> {
        // A program that only looks for a key gets the next one after a while.
        if wait < Duration::from_millis(1) {
            self.looks += 1;
            if self.looks < 20 {
                return None;
            }
        }
        self.looks = 0;
        loop {
            let rest = &self.keys[self.at..];
            let (key, n) = match *rest {
                [] => (Key::Closed, 0),
                [0, 0xFF, ..] => {
                    self.copies.borrow_mut().push(self.screen.clone());
                    self.at += 2;
                    continue;
                }
                [3, ..] => (Key::Break, 1),
                [0, 0, ..] => (Key::Break, 2),
                [0, scan, ..] => (Key::Scan(scan), 2),
                [b'\n', ..] => (Key::Char(13), 1),
                [c, ..] => (Key::Char(c), 1),
            };
            self.at += n;
            return Some(key);
        }
    }
}

/// Type `keys` at the full-screen console. Returns the screens copied on the way: mode, width,
/// cursor column and row from 0, then characters and attributes.
pub fn screens(keys: &[u8]) -> Vec<Vec<u8>> {
    full_screen(keys, Box::new(NoFiles))
}

/// The same with files.
pub fn full_screen(keys: &[u8], fs: Box<dyn FileSystem>) -> Vec<Vec<u8>> {
    let copies = Rc::new(RefCell::new(Vec::new()));
    let con = Terminal::new(Keys {
        keys: keys.to_vec(),
        at: 0,
        looks: 0,
        screen: Vec::new(),
        copies: copies.clone(),
    });
    let mut basic = Interp::new(Box::new(con), Box::new(clock()), fs);
    basic.repl();
    copies.take()
}
