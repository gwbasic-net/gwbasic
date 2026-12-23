//! The full-screen console: the screen model, the editor's keys (SCNEDT.ASM) and the
//! function keys (GIOKYB.ASM), on top of something that shows cells and delivers keys.

use crate::canvas::Canvas;
use crate::events::{self, KeyTrap};
use crate::io::{Ask, Console, Typed};
use crate::screen::{ctl, Cell, Screen};
use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(u8),
    /// A key without a character, by its scan code.
    Scan(u8),
    /// Ctrl-Break
    Break,
    /// There is no keyboard any more.
    Closed,
}

pub trait Display {
    fn update(&mut self, screen: &Screen);
    /// The next key, waiting up to `wait` for it. With no time at all a program is running
    /// that has not asked for a key. Then pasted text had better wait.
    fn key(&mut self, wait: Duration) -> Option<Key>;
    /// Leave the terminal to somebody else, or take it back and draw everything again.
    fn suspend(&mut self, _on: bool) {}
    /// A clock that only goes forward. A browser has to bring its own.
    fn now(&self) -> Duration {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed()
    }
}

const SHIFT: u8 = 3;
const CTRL: u8 = 4;
const ALT_KEY: u8 = 8;

/// Compare the modifiers of KEY 15 to 20. Either Shift key will do. Num Lock (32), Caps Lock (64) and
/// the mark for the grey keys (128) are not known here.
fn same_flags(want: u8, have: u8) -> bool {
    let plain = |f: u8| (f & SHIFT != 0, f & (CTRL | ALT_KEY));
    plain(want) == plain(have)
}

/// The modifiers and the scan code of a key, on an American keyboard.
fn code(key: Key) -> Option<(u8, u8)> {
    const ROWS: [(u8, &[u8], &[u8]); 4] = [
        (2, b"1234567890-=", b"!@#$%^&*()_+"),
        (16, b"qwertyuiop[]", b"QWERTYUIOP{}"),
        (30, b"asdfghjkl;'`", b"ASDFGHJKL:\"~"),
        (43, b"\\zxcvbnm,./", b"|ZXCVBNM<>?"),
    ];
    let find = |c: u8| {
        ROWS.iter().find_map(|(first, plain, shift)| {
            let at = |row: &[u8]| row.iter().position(|k| *k == c).map(|i| first + i as u8);
            at(plain)
                .map(|s| (0, s))
                .or_else(|| at(shift).map(|s| (SHIFT, s)))
        })
    };
    Some(match key {
        Key::Char(8) => (0, 14),
        Key::Char(9) => (0, 15),
        Key::Char(13) => (0, 28),
        Key::Char(27) => (0, 1),
        Key::Char(b' ') => (0, 57),
        Key::Char(c @ 1..=26) => (CTRL, find(c + 96)?.1),
        Key::Char(c) => find(c)?,
        Key::Scan(15) => (SHIFT, 15),
        Key::Scan(s @ 84..=93) => (SHIFT, s - 25),
        Key::Scan(s @ 94..=103) => (CTRL, s - 35),
        Key::Scan(s @ 104..=113) => (ALT_KEY, s - 45),
        Key::Scan(s @ 16..=50) => (ALT_KEY, s),
        Key::Scan(s @ 120..=131) => (ALT_KEY, s - 118),
        Key::Scan(115) => (CTRL, 75),
        Key::Scan(116) => (CTRL, 77),
        Key::Scan(117) => (CTRL, 79),
        Key::Scan(118) => (CTRL, 81),
        Key::Scan(119) => (CTRL, 71),
        Key::Scan(132) => (CTRL, 73),
        Key::Scan(s) => (0, s),
        Key::Break | Key::Closed => return None,
    })
}

/// How often a running program's output is shown and Ctrl-Break looked for.
const FRAME: Duration = Duration::from_millis(15);
/// What to wait for a key that may be there.
const GLANCE: Duration = Duration::from_micros(1);
/// KYBQSZ, about: further keys are lost.
const QUEUE: usize = 32;

pub struct Terminal<D> {
    pub screen: Screen,
    pub display: D,
    typed: VecDeque<Key>,
    traps: Vec<KeyTrap>,
    trapped: VecDeque<u8>,
    /// The rest of a function key's text.
    text: VecDeque<u8>,
    keys: Vec<Vec<u8>>,
    keys_on: bool,
    broke: bool,
    closed: bool,
    waiting: bool,
    last: Duration,
    listing: bool,
    /// The pages that are not active.
    pages: [Vec<Cell>; 8],
    active: u8,
    visible: u8,
}

impl<D: Display> Terminal<D> {
    pub fn new(display: D) -> Self {
        let last = display.now();
        Terminal {
            screen: Screen::default(),
            display,
            typed: VecDeque::new(),
            traps: Vec::new(),
            trapped: VecDeque::new(),
            text: VecDeque::new(),
            keys: vec![Vec::new(); 10],
            keys_on: false,
            broke: false,
            closed: false,
            waiting: false,
            last,
            listing: false,
            pages: Default::default(),
            active: 0,
            visible: 0,
        }
    }

    fn refresh(&mut self) {
        if self.active == self.visible {
            self.display.update(&self.screen);
        } else {
            let mut seen = self.screen.clone();
            seen.swap_cells(&mut self.pages[usize::from(self.visible)].clone());
            self.display.update(&seen);
        }
        self.last = self.display.now();
    }

    /// Is it time to show something again?
    fn due(&self) -> bool {
        self.display.now().saturating_sub(self.last) > FRAME
    }

    fn take(&mut self, key: Key) {
        match key {
            Key::Break => {
                self.broke = true;
                self.typed.clear();
                self.text.clear();
            }
            Key::Closed => self.closed = true,
            _ if self.trap(key) => {}
            _ if self.typed.len() < QUEUE => self.typed.push_back(key),
            _ => {}
        }
    }

    /// Does the program want to be told of this key?
    fn trap(&mut self, key: Key) -> bool {
        // While a line is typed all keys are for that.
        if self.traps.is_empty() || self.waiting {
            return false;
        }
        let Some((flags, scan)) = code(key) else {
            return false;
        };
        let hit = self
            .traps
            .iter()
            .find(|t| t.2 == scan && (t.1 == events::ANY || same_flags(t.1, flags)));
        if let Some(t) = hit {
            self.trapped.push_back(t.0);
        }
        hit.is_some()
    }

    fn poll(&mut self, wait: Duration) {
        while !self.closed && self.typed.len() < QUEUE {
            let Some(k) = self.display.key(wait) else {
                break;
            };
            self.take(k);
        }
    }

    /// CHSNS: the next key, with function keys replaced by their text.
    fn next(&mut self) -> Option<Key> {
        loop {
            if let Some(c) = self.text.pop_front() {
                return Some(Key::Char(c));
            }
            let k = self.typed.pop_front()?;
            match k {
                Key::Scan(s @ 59..=68) if !self.keys[usize::from(s - 59)].is_empty() => {
                    self.text = self.keys[usize::from(s - 59)].iter().copied().collect();
                }
                _ => return Some(k),
            }
        }
    }

    /// None is Ctrl-Break or the end of input.
    fn wait_for_key(&mut self) -> Option<Key> {
        self.refresh();
        loop {
            if self.broke || self.closed {
                return None;
            }
            if let Some(k) = self.next() {
                return Some(k);
            }
            if let Some(k) = self.display.key(Duration::from_millis(500)) {
                self.waiting = true;
                self.take(k);
                self.waiting = false;
            }
        }
    }

    fn line_end(&mut self) {
        self.screen.control(ctl::RETURN);
        self.screen.control(ctl::LINE_FEED);
    }

    /// Pages nothing was written to yet.
    fn fill_pages(&mut self) {
        let blank = Screen::new(self.screen.width());
        for p in &mut self.pages {
            if p.is_empty() {
                p.extend(blank.cells());
            }
        }
    }

    /// The page and the place in it of a byte at B800h.
    fn video_cell(&self, offset: u16) -> (u8, usize) {
        let page = if self.screen.width() == 40 {
            0x800
        } else {
            0x1000
        };
        (
            (offset % 0x4000 / page) as u8,
            usize::from(offset % page / 2),
        )
    }

    /// KEYDSP: the function keys in the last row.
    fn show_keys(&mut self) {
        let mut row = Vec::new();
        if self.keys_on {
            // The EGA's graphics modes have them in white, whatever COLOR says.
            let ega = self.screen.canvas.as_ref().is_some_and(|c| c.is_ega());
            let normal = if ega { 15 } else { self.screen.attr };
            // Measured on 3.23. XFGBG in the source swaps the two colors.
            let swapped = match normal & 0x70 {
                _ if ega => normal,
                0 => 0x70,
                _ => 7,
            };
            for n in 0..usize::from(self.screen.width() / 8) {
                let digit = b'0' + ((n + 1) % 10) as u8;
                row.push(Cell {
                    ch: digit,
                    attr: normal,
                });
                let text = &self.keys[n];
                for i in 0..6 {
                    let (ch, attr) = match text.get(i) {
                        Some(10 | 13) => (27, swapped),
                        Some(c) => (*c, swapped),
                        None => (b' ', normal),
                    };
                    row.push(Cell { ch, attr });
                }
                row.push(Cell {
                    ch: b' ',
                    attr: normal,
                });
            }
        }
        self.screen.status(row);
    }
}

/// What Alt and a letter type in the editor, from Q (scan code 16), A (30) and Z (44).
const ALT: [(u8, &[&str]); 3] = [
    (
        16,
        &[
            "Q", "WIDTH ", "ELSE ", "RUN ", "THEN ", "Y", "USING ", "INPUT ", "OPEN ", "PRINT ",
        ],
    ),
    (
        30,
        &[
            "AUTO ", "SCREEN ", "DELETE ", "FOR ", "GOTO ", "HEX$ ", "J", "KEY ", "LOCATE ",
        ],
    ),
    (
        44,
        &["Z", "XOR ", "COLOR ", "VAL ", "BSAVE ", "NEXT ", "MOTOR "],
    ),
];

fn alt_word(key: Key) -> Option<&'static str> {
    let Key::Scan(s) = key else { return None };
    ALT.iter()
        .find_map(|(first, words)| words.get(usize::from(s.checked_sub(*first)?)))
        .copied()
}

/// The editing keys, as measured on 3.23. The other control characters are shown.
fn function(key: Key) -> Option<u8> {
    Some(match key {
        Key::Char(27) => ctl::DELETE_LINE,
        Key::Char(c @ (2 | 5..=14 | 18 | 28..=31)) => c,
        Key::Scan(71) => ctl::HOME,
        Key::Scan(72) => ctl::UP,
        Key::Scan(75) => ctl::LEFT,
        Key::Scan(77) => ctl::RIGHT,
        Key::Scan(79) => ctl::APPEND,
        Key::Scan(80) => ctl::DOWN,
        Key::Scan(82) => ctl::INSERT,
        Key::Scan(83) => ctl::DELETE,
        Key::Scan(115) => ctl::BACK_WORD,
        Key::Scan(116) => ctl::NEXT_WORD,
        Key::Scan(117) => ctl::CLEAR_TO_END,
        Key::Scan(119) => ctl::CLEAR,
        _ => return None,
    })
}

impl<D: Display> Console for Terminal<D> {
    fn write(&mut self, bytes: &[u8]) {
        for &c in bytes {
            match c {
                7 => {}
                13 => {
                    // LIST leaves no old text behind its lines.
                    if self.listing {
                        self.screen.control(ctl::CLEAR_TO_END);
                    }
                    self.line_end();
                }
                9..=12 | 28..=31 => self.screen.control(c),
                _ => {
                    self.screen.show(c);
                    if !self.listing {
                        self.screen.wrap();
                    }
                }
            }
        }
        if self.due() {
            self.refresh();
        }
    }

    /// INLIN
    fn read_line(&mut self, ask: Ask) -> Typed {
        let answer = matches!(ask, Ask::Answer { .. });
        let edit = matches!(ask, Ask::Edit { .. });
        if let Ask::Edit { text, .. } | Ask::Auto(text) = ask {
            self.screen.set_editing(edit);
            if edit {
                self.screen.control(ctl::CLEAR_TO_END);
            }
            for &c in text {
                match c {
                    10 => self.screen.control(c),
                    _ => self.screen.show(c),
                }
            }
        }
        self.screen.begin(answer, edit);
        if let Ask::Edit { at, .. } = ask {
            for _ in 0..at {
                self.screen.control(ctl::RIGHT);
            }
        }
        self.screen.typing = true;
        let done = loop {
            let Some(key) = self.wait_for_key() else {
                break false;
            };
            if let Some(word) = alt_word(key) {
                self.text = word.bytes().collect();
                continue;
            }
            if key == Key::Char(13) {
                break true;
            }
            match (function(key), key) {
                (Some(f), _) => self.screen.control(f),
                (None, Key::Char(c)) => self.screen.show(c),
                _ => {}
            }
        };
        self.screen.typing = false;
        let mut line = self.screen.read(answer);
        if !answer {
            while matches!(line.last(), Some(b' ' | 10 | 0)) {
                line.pop();
            }
        }
        self.screen.set_editing(false);
        // The source goes to the end of the logical line first. 3.23 only leaves the row.
        if !done || !matches!(ask, Ask::Answer { newline: false }) {
            self.line_end();
        }
        self.refresh();
        match done {
            true => Typed::Line(line),
            false if self.closed => Typed::Closed,
            false => {
                self.broke = false;
                Typed::Break
            }
        }
    }

    fn key(&mut self) -> Option<Vec<u8>> {
        if self.due() {
            self.refresh();
        }
        if self.typed.is_empty() && self.text.is_empty() {
            self.poll(GLANCE);
        }
        Some(match self.next()? {
            Key::Scan(s) => vec![0, s],
            Key::Char(c) => vec![c],
            _ => return None,
        })
    }

    fn wait_key(&mut self) -> Option<u8> {
        match self.wait_for_key() {
            Some(Key::Char(c)) => Some(c),
            Some(_) => Some(0),
            None => {
                self.broke = false;
                None
            }
        }
    }

    fn broke(&mut self) -> bool {
        if self.due() {
            self.refresh();
            // With a full queue this looks for Ctrl-Break only.
            while let Some(k) = self.display.key(Duration::ZERO) {
                self.take(k);
                if self.closed {
                    break;
                }
            }
        }
        std::mem::take(&mut self.broke)
    }

    fn clear(&mut self) {
        self.screen.clear(true);
        self.show_keys();
    }
    fn flush(&mut self) {
        self.refresh();
    }
    fn set_listing(&mut self, on: bool) {
        self.listing = on;
    }
    fn mark_prompt(&mut self) {
        self.screen.mark();
    }
    fn row(&self) -> u16 {
        self.screen.row().into()
    }
    fn column(&self) -> Option<u8> {
        Some(self.screen.col())
    }
    fn set_width(&mut self, columns: u8) {
        let (attr, cursor) = (self.screen.attr, self.screen.cursor);
        self.screen = Screen::new(columns);
        (self.screen.attr, self.screen.cursor) = (attr, cursor);
        self.pages = Default::default();
        (self.active, self.visible) = (0, 0);
        self.show_keys();
    }
    fn video(&self, offset: u16) -> u8 {
        if let Some(c) = &self.screen.canvas {
            return c.peek(offset);
        }
        let (page, cell) = self.video_cell(offset);
        let cells = if page == self.active {
            self.screen.cells()
        } else {
            &self.pages[usize::from(page)]
        };
        let cell = cells
            .get(cell)
            .copied()
            .unwrap_or(Cell { ch: b' ', attr: 7 });
        if offset.is_multiple_of(2) {
            cell.ch
        } else {
            cell.attr
        }
    }
    fn set_video(&mut self, offset: u16, byte: u8) {
        if let Some(c) = &mut self.screen.canvas {
            return c.poke(offset, byte);
        }
        let (page, cell) = self.video_cell(offset);
        self.fill_pages();
        let cells = if page == self.active {
            self.screen.cells_mut()
        } else {
            &mut self.pages[usize::from(page)][..]
        };
        if let Some(c) = cells.get_mut(cell) {
            *(if offset.is_multiple_of(2) {
                &mut c.ch
            } else {
                &mut c.attr
            }) = byte;
        }
    }
    fn plane(&self, offset: u16) -> u8 {
        let c = self.screen.canvas.as_ref();
        c.map_or(0, |c| c.peek_plane(offset))
    }
    fn canvas(&mut self) -> Option<&mut Canvas> {
        self.screen.canvas.as_mut()
    }
    fn set_graphics(&mut self, mode: u8) {
        self.screen.canvas = (mode > 0).then(|| Canvas::new(mode));
        if mode > 2 {
            self.pages = Default::default();
            self.screen.attr = 15;
        }
        self.show_keys();
    }
    fn set_pages(&mut self, active: u8, visible: u8) {
        self.fill_pages();
        if active != self.active {
            self.screen
                .swap_cells(&mut self.pages[usize::from(self.active)]);
            self.screen.swap_cells(&mut self.pages[usize::from(active)]);
        }
        (self.active, self.visible) = (active, visible);
        if let Some(c) = &mut self.screen.canvas {
            c.set_pages(active, visible);
        }
        self.show_keys();
    }
    fn set_rows(&mut self, top: u8, bottom: u8) {
        self.screen.set_rows(top, bottom);
    }
    fn locate(&mut self, row: u8, column: u8) {
        self.screen.locate(row, column);
    }
    fn copy_page(&mut self, from: u8, to: u8) {
        self.fill_pages();
        if let Some(c) = &mut self.screen.canvas {
            c.copy_page(from, to);
        }
        let cells = if from == self.active {
            self.screen.cells().to_vec()
        } else {
            self.pages[usize::from(from)].clone()
        };
        if to == self.active {
            self.screen.cells_mut().copy_from_slice(&cells);
        } else {
            self.pages[usize::from(to)] = cells;
        }
    }
    fn suspend(&mut self, on: bool) {
        self.display.suspend(on);
        self.refresh();
    }
    fn typed(&self) -> Vec<(u8, u8)> {
        let bytes = |k: &Key| match *k {
            Key::Char(c) => (c, code(*k).map_or(0, |(_, scan)| scan)),
            Key::Scan(s) => (0, s),
            _ => (0, 0),
        };
        self.typed.iter().map(bytes).collect()
    }
    fn set_typed(&mut self, keys: &[(u8, u8)]) {
        let key = |&(c, scan): &(u8, u8)| {
            if c == 0 {
                Key::Scan(scan)
            } else {
                Key::Char(c)
            }
        };
        self.typed = keys.iter().map(key).collect();
    }
    fn set_traps(&mut self, keys: &[KeyTrap]) {
        self.traps = keys.to_vec();
        if keys.is_empty() {
            self.trapped.clear();
        }
    }
    fn trapped(&mut self) -> Option<u8> {
        self.trapped.pop_front()
    }
    fn show_cursor(&mut self, on: bool) {
        self.screen.cursor = on;
    }
    fn set_color(&mut self, attr: u8) {
        self.screen.attr = attr;
    }
    fn cell(&self, row: u8, column: u8) -> (u8, u8) {
        let c = self.screen.seen(row, column);
        (c.ch, c.attr)
    }
    fn set_keys(&mut self, keys: &[Vec<u8>], on: bool) {
        self.keys = keys.to_vec();
        self.keys_on = on;
        self.show_keys();
    }
}
