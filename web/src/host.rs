//! The module's two sides: what the page calls, and what it has to offer. `web/page/engine.js` is
//! the other half.

use crate::memfs::{Change, MemFs};
use crate::text::Text;
use gw_core::cp437;
use gw_core::interp::Interp;
use gw_core::io::{Clock, DateTime, Sound, Tone};
use gw_core::picture::Picture;
use gw_core::screen::Screen;
use gw_core::speaker::{Timeline, Voice};
use gw_core::terminal::{Display, Key, Terminal};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Duration;

mod page {
    #[link(wasm_import_module = "page")]
    extern "C" {
        /// Let the page go on for some milliseconds, or until there is a key. The only call that
        /// Asyncify knows of.
        pub fn sleep(ms: f64);
        /// Milliseconds that only go forward
        pub fn now() -> f64;
        /// Milliseconds since 1970
        pub fn today() -> f64;
        /// Year, month, day, hour, minute, second of such a time, here
        pub fn local(ms: f64, to: *mut i32);
        pub fn epoch(from: *const i32) -> f64;
        /// Keep a file. `kind` is 0 for a file, 1 for a directory, 2 if it is gone.
        pub fn store(name: *const u8, name_len: usize, data: *const u8, len: usize, kind: u32);
        /// Silence, at once
        pub fn silence();
        pub fn failed(text: *const u8, len: usize);
    }
}

enum Shown {
    Text(Text),
    Picture(Picture),
}

/// What both sides use. The page's calls come only while BASIC sleeps, so nothing may be borrowed
/// then.
#[derive(Default)]
struct Shared {
    keys: RefCell<VecDeque<Key>>,
    /// Text that comes faster than anybody types. It waits until the program asks for keys.
    pasted: RefCell<VecDeque<Key>>,
    /// After Ctrl-Break it is for the prompt, not for the program that is about to stop.
    held: Cell<bool>,
    shown: RefCell<Option<Shown>>,
    changed: Cell<bool>,
    /// The picture for the page: red, green, blue and 255 for each point
    pixels: RefCell<Vec<u32>>,
    size: Cell<(usize, usize)>,
    voice: RefCell<Voice>,
    samples: RefCell<Vec<i16>>,
    disk: MemFs,
    /// When the program last let the page go on
    rested: Cell<f64>,
    saved: Cell<f64>,
}

thread_local! {
    static SHARED: Shared = Shared::default();
}

fn now() -> f64 {
    unsafe { page::now() }
}

/// Between two looks at the disk while a program runs
const SAVE_EVERY: f64 = 500.0;
/// A program that waits for a key waits longer than this. INKEY$ does not.
const GLANCE: Duration = Duration::from_millis(1);
/// How long a program that asks for keys all the time runs without the page
const TURN: f64 = 10.0;

fn rest(ms: f64) {
    // A program that writes many records should not have the page keep every one.
    if ms > 20.0 || now() - SHARED.with(|s| s.saved.get()) > SAVE_EVERY {
        save();
    }
    unsafe { page::sleep(ms) };
    SHARED.with(|s| s.rested.set(now()));
}

/// Tell the page about changed files.
#[no_mangle]
pub extern "C" fn save() {
    SHARED.with(|s| s.saved.set(now()));
    for (name, what) in SHARED.with(|s| s.disk.changes()) {
        let (data, kind) = match what {
            Change::File(d) => (d, 0),
            Change::Directory => (Vec::new(), 1),
            Change::Gone => (Vec::new(), 2),
        };
        unsafe { page::store(name.as_ptr(), name.len(), data.as_ptr(), data.len(), kind) };
    }
}

// ---- screen and keys ----

struct Page;

impl Display for Page {
    fn update(&mut self, screen: &Screen) {
        let shown = match Picture::of(screen) {
            Some(p) => Shown::Picture(p),
            None => Shown::Text(Text::of(screen)),
        };
        SHARED.with(|s| {
            s.shown.replace(Some(shown));
            s.changed.set(true);
        });
    }

    fn key(&mut self, wait: Duration) -> Option<Key> {
        let next = || {
            SHARED.with(|s| {
                if wait > GLANCE {
                    s.held.set(false);
                }
                let k = s.keys.borrow_mut().pop_front();
                k.or_else(|| match wait.is_zero() || s.held.get() {
                    true => None,
                    false => s.pasted.borrow_mut().pop_front(),
                })
            })
        };
        let wait = wait.as_secs_f64() * 1000.0;
        if wait < 1.0 {
            // INKEY$ in a loop would be slow if it gave way every time.
            if wait == 0.0 || now() - SHARED.with(|s| s.rested.get()) > TURN {
                rest(0.0);
            }
            return next();
        }
        let end = now() + wait;
        loop {
            if let Some(k) = next() {
                return Some(k);
            }
            let left = end - now();
            if left <= 0.0 {
                return None;
            }
            rest(left.max(1.0));
        }
    }

    fn now(&self) -> Duration {
        Duration::from_secs_f64(now() / 1000.0)
    }
}

/// A key: 0 with a character, 1 with a scan code, 2 is Ctrl-Break.
#[no_mangle]
pub extern "C" fn key(kind: u32, code: u32) {
    let key = match kind {
        0 => char::from_u32(code)
            .and_then(|c| match c {
                ..' ' => Some(c as u8),
                _ => cp437::byte(c),
            })
            .map(Key::Char),
        1 => Some(Key::Scan(code as u8)),
        _ => Some(Key::Break),
    };
    let Some(key) = key else { return };
    SHARED.with(|s| {
        if key == Key::Break {
            s.pasted.borrow_mut().clear();
            s.held.set(true);
        }
        s.keys.borrow_mut().push_back(key);
    });
}

/// Text to be typed, in UTF-8
#[no_mangle]
pub extern "C" fn paste(text: *const u8, len: usize) {
    let text = String::from_utf8_lossy(unsafe { slice(text, len) }).replace("\r\n", "\r");
    let keys = text.chars().filter_map(|c| match c {
        '\n' => Some(13),
        '\r' | '\t' | '\x1b' => Some(c as u8),
        c => cp437::byte(c),
    });
    SHARED.with(|s| s.pasted.borrow_mut().extend(keys.map(Key::Char)));
}

/// Draw the screen if there is something new. Returns width times 65536 plus height, or 0.
#[no_mangle]
pub extern "C" fn draw(cursor: bool, letters: bool, blinked: bool) -> usize {
    SHARED.with(|s| {
        let shown = s.shown.borrow();
        let blinks = blinked && matches!(*shown, Some(Shown::Text(_)));
        if !s.changed.replace(false) && !blinks {
            return 0;
        }
        let text;
        let p = match &*shown {
            None => return 0,
            Some(Shown::Picture(p)) => p,
            Some(Shown::Text(t)) => {
                text = t.draw(cursor, letters);
                &text
            }
        };
        let colors = p.colors.map(|c| {
            let [_, r, g, b] = c.to_be_bytes();
            u32::from_le_bytes([r, g, b, 255])
        });
        let mut pixels = s.pixels.borrow_mut();
        pixels.clear();
        pixels.extend(p.points.iter().map(|c| colors[usize::from(c & 15)]));
        s.size.set((p.width, p.height));
        p.width << 16 | p.height
    })
}

#[no_mangle]
pub extern "C" fn pixels() -> *const u32 {
    SHARED.with(|s| s.pixels.borrow().as_ptr())
}

/// The text on the screen in UTF-8, in the buffer that `buffer` gives. Returns its length. The
/// graphics modes have none.
#[no_mangle]
pub extern "C" fn text() -> usize {
    let text = SHARED.with(|s| match &*s.shown.borrow() {
        Some(Shown::Text(t)) => {
            let glyphs = cp437::table();
            let row = |r: &[gw_core::screen::Cell]| {
                let line: String = r
                    .iter()
                    .map(|c| match c.ch {
                        0 => ' ',
                        c => glyphs[usize::from(c)],
                    })
                    .collect();
                line.trim_end().to_string() + "\n"
            };
            let rows: String = t.cells.chunks(t.width).map(row).collect();
            rows.trim_end().to_string()
        }
        _ => String::new(),
    });
    fill(text.into_bytes())
}

/// For tests: width, cursor column and row, then characters and attributes.
#[no_mangle]
pub extern "C" fn cells() -> usize {
    let bytes = SHARED.with(|s| match &*s.shown.borrow() {
        Some(Shown::Text(t)) => [t.width, t.column, t.row]
            .map(|n| n as u8)
            .into_iter()
            .chain(t.cells.iter().flat_map(|c| [c.ch, c.attr]))
            .collect(),
        _ => Vec::new(),
    });
    fill(bytes)
}

// ---- memory ----

thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn fill(bytes: Vec<u8>) -> usize {
    let n = bytes.len();
    BUFFER.set(bytes);
    n
}

/// Room for `len` bytes that the page wants to hand over. With 0 it is what is there.
#[no_mangle]
pub extern "C" fn buffer(len: usize) -> *mut u8 {
    BUFFER.with(|b| {
        let mut b = b.borrow_mut();
        if len > 0 {
            b.clear();
            b.resize(len, 0);
        }
        b.as_mut_ptr()
    })
}

/// Where Asyncify puts the stack: a pointer to the place and one to its end, then the place.
#[no_mangle]
pub extern "C" fn stack_room(len: usize) -> *mut u32 {
    let room = Box::leak(vec![0u32; len / 4].into_boxed_slice());
    let start = room.as_mut_ptr() as usize;
    room[0] = (start + 8) as u32;
    room[1] = (start + len) as u32;
    room.as_mut_ptr()
}

/// # Safety
/// The page has to give a place that it got from `buffer`.
unsafe fn slice<'a>(at: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(at, len)
    }
}

// ---- files ----

/// Put a file on the disk; the buffer has its full name, then its bytes. `kind` 0 is a file, 1 a
/// directory, 2 deletes it. Returns false if the disk is full.
#[no_mangle]
pub extern "C" fn put(name_len: usize, len: usize, kind: u32) -> bool {
    let bytes = BUFFER.take();
    let (name, data) = bytes.split_at(name_len);
    let name = String::from_utf8_lossy(name);
    SHARED.with(|s| match kind {
        0 => s.disk.put(&name, Some(&data[..len])).is_ok(),
        1 => s.disk.put(&name, None).is_ok(),
        _ => {
            s.disk.delete(&name);
            true
        }
    })
}

// ---- sound ----

#[derive(Default)]
struct Speaker(Timeline);

fn nanoseconds() -> u64 {
    (now() * 1e6) as u64
}

impl Sound for Speaker {
    fn queue(&mut self, tone: Tone) {
        self.0.queue(nanoseconds(), tone);
        SHARED.with(|s| s.voice.borrow_mut().follow(tone));
    }
    fn pending(&self) -> usize {
        self.0.pending(nanoseconds())
    }
    fn notes(&mut self) -> i16 {
        self.0.notes(nanoseconds())
    }
    fn wait(&mut self) {
        let now = nanoseconds();
        if let Some(t) = self.0.next(now) {
            // Not long, so that Ctrl-Break is noticed.
            rest(((t - now) as f64 / 1e6).min(10.0));
        }
    }
    fn stop(&mut self) {
        self.0.stop();
        SHARED.with(|s| s.voice.borrow_mut().clear());
        unsafe { page::silence() };
    }
}

/// Up to `most` samples, fewer if the music ends before. They are at `sample_place`.
#[no_mangle]
pub extern "C" fn sound(most: usize) -> usize {
    SHARED.with(|s| {
        let (mut voice, mut samples) = (s.voice.borrow_mut(), s.samples.borrow_mut());
        samples.clear();
        while samples.len() < most && !voice.idle() {
            let mut one = [0];
            voice.render(&mut one);
            samples.push(one[0]);
        }
        samples.len()
    })
}

#[no_mangle]
pub extern "C" fn sample_place() -> *const i16 {
    SHARED.with(|s| s.samples.borrow().as_ptr())
}

// ---- clock ----

/// The local time plus the milliseconds DATE$ = and TIME$ = moved it by.
#[derive(Default)]
struct Watch(f64);

impl Clock for Watch {
    fn now(&self) -> DateTime {
        let ms = unsafe { page::today() } + self.0;
        let mut t = [0; 6];
        unsafe { page::local(ms, t.as_mut_ptr()) };
        DateTime {
            year: t[0] as u16,
            month: t[1] as u8,
            day: t[2] as u8,
            hour: t[3] as u8,
            minute: t[4] as u8,
            second: t[5] as u8,
            hundredth: (ms.rem_euclid(1000.0) / 10.0) as u8,
        }
    }
    fn elapsed(&self) -> u64 {
        (now() / 10.0) as u64
    }
    fn set(&mut self, to: DateTime) {
        let t: [i32; 6] = [
            to.year.into(),
            to.month.into(),
            to.day.into(),
            to.hour.into(),
            to.minute.into(),
            to.second.into(),
        ];
        let ms = unsafe { page::epoch(t.as_ptr()) } + f64::from(to.hundredth) * 10.0;
        self.0 = ms - unsafe { page::today() };
    }
}

// ---- start ----

/// BASIC, until SYSTEM
#[no_mangle]
pub extern "C" fn basic() {
    std::panic::set_hook(Box::new(|p| {
        let text = p.to_string();
        unsafe { page::failed(text.as_ptr(), text.len()) };
    }));
    let disk = SHARED.with(|s| s.disk.clone());
    let mut basic = Interp::new(
        Box::new(Terminal::new(Page)),
        Box::new(Watch::default()),
        Box::new(disk),
    );
    basic.sound = Box::new(Speaker::default());
    // Browsers have about a megabyte of stack. This needs less than half of it.
    basic.deepest = 3000;
    basic.print_line(concat!("GW-BASIC in Rust ", env!("CARGO_PKG_VERSION")));
    basic.repl();
    save();
}
