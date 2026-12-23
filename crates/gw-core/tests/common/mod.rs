//! A console that types a session from a file and records what is shown, the way
//! tools/oracle/dos/gwkeys does with the real GW-BASIC.
#![allow(dead_code)]
use gw_core::interp::Interp;
use gw_core::io::{Clock, Console, DateTime, FileSystem, Typed};
use std::cell::RefCell;
use std::rc::Rc;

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
    fn read_line(&mut self, text: &[u8], newline: bool) -> Typed {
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
        Typed::Line(line)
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
    fn set(&mut self, to: DateTime) {
        self.0 = to;
    }
}

type Shown = Rc<RefCell<Vec<u8>>>;

fn start(input: &str, fs: Box<dyn FileSystem>) -> (Interp, Shown) {
    let shown = Rc::new(RefCell::new(Vec::new()));
    let con = Script {
        keys: input.replace('\n', "\r").into_bytes(),
        at: 0,
        shown: shown.clone(),
        row: 4,
        col: 0,
    };
    let clock = Fixed(DateTime {
        year: 2026,
        month: 12,
        day: 23,
        hour: 7,
        minute: 2,
        second: 58,
        hundredth: 50,
    });
    let basic = Interp::new(Box::new(con), Box::new(clock), fs);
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

/// An interpreter to call directly.
pub fn interp() -> Interp {
    start("", Box::new(gw_core::io::NoFiles)).0
}
