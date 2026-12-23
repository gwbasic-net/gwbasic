//! Interpreter state, text scanning, the statement loop and error handling. Port of
//! CHRGET, NEWSTT, ERROR, READY and MAIN (GWMAIN.ASM) and of CLEARC, STOP and CONT
//! (BIMISC.ASM).

use crate::crunch::{crunch, linget};
use crate::error::BasicError;
use crate::events::Events;
use crate::files::Open;
use crate::graphics::Graphics;
use crate::io::{Ask, Clock, Console, FileSystem, Silent, Sound, Typed};
use crate::list::{list, token_len};
use crate::mbf::{Ev, Event, MathError, Num, Rnd};
use crate::play::Music;
use crate::program::{Find, Memory, TXTTAB};
use crate::tokens as t;
use crate::vars::{KBUF, SNG};

/// CURLIN in direct mode.
pub const DIRECT: u16 = 65535;
/// TOPMEM and the default stack below it.
const TOPMEM: u16 = 65534;
const STACK: u16 = 512;
/// RNDCOP: the seed after CLEAR.
const SEED: u32 = 0x4F_C752;

/// Why a statement did not simply finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Error(BasicError),
    /// ON ERROR GOTO 0 inside a handler: the old error, reported at its own line.
    Again(BasicError),
    /// STOP or Ctrl-Break
    Break,
    /// END or the end of the program
    End,
    /// Commands that go back to "Ok" (LIST, NEW, DELETE)
    Ready,
    /// Commands that go back without "Ok" (AUTO, EDIT)
    Main,
    /// SYSTEM, or the input was closed
    Exit,
}

impl From<BasicError> for Stop {
    fn from(e: BasicError) -> Self {
        Stop::Error(e)
    }
}
impl From<MathError> for BasicError {
    fn from(e: MathError) -> Self {
        match e {
            MathError::IllegalCall => BasicError::ILLEGAL_CALL,
            MathError::Overflow => BasicError::OVERFLOW,
        }
    }
}
impl From<MathError> for Stop {
    fn from(e: MathError) -> Self {
        Stop::Error(e.into())
    }
}

pub type R<T> = Result<T, Stop>;

/// An entry on the BASIC stack.
#[derive(Debug, Clone, Copy)]
pub enum Frame {
    For {
        /// Address of the loop variable's value.
        var: u16,
        step: Num,
        /// Sign of the step. 2 for a zero step, which no comparison equals.
        sign: i16,
        limit: Num,
        line: u16,
        /// End of the FOR statement.
        text: u16,
        /// Behind the matching NEXT.
        next: u16,
    },
    Gosub {
        line: u16,
        text: u16,
        /// The event whose handler this is.
        trap: Option<u8>,
    },
    While {
        line: u16,
        /// The condition.
        text: u16,
        /// Behind the matching WEND.
        wend: u16,
    },
}

impl Frame {
    fn size(&self) -> u16 {
        match self {
            Frame::For { .. } => 20,
            Frame::Gosub { .. } | Frame::While { .. } => 8,
        }
    }
}

/// AUTO: next line and step.
#[derive(Debug, Clone, Copy)]
pub struct Auto {
    pub line: u16,
    pub step: u16,
}

/// An output device's column, counted from 0, and its width. 255 is unlimited.
#[derive(Debug, Clone, Copy)]
pub struct Column {
    pub pos: u8,
    pub width: u8,
}

/// Where PRINT, LIST and WRITE go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Out {
    Screen,
    Printer,
    File(u8),
}

pub struct Interp {
    pub mem: Memory,
    pub con: Box<dyn Console>,
    pub clock: Box<dyn Clock>,
    pub fs: Box<dyn FileSystem>,
    /// Silent until the host puts a speaker here.
    pub sound: Box<dyn Sound>,
    /// COM1: and COM2:
    pub ports: Box<dyn crate::serial::Ports>,
    /// WIDTH "COM1:"
    pub(crate) com_width: [u8; 2],
    pub(crate) music: Music,
    /// Text pointer: address of the current character or token.
    pub(crate) tp: u16,
    pub(crate) curlin: u16,
    /// SAVTXT: the terminator before the current statement.
    pub(crate) savtxt: u16,
    pub(crate) frames: Vec<Frame>,
    /// Stack taken by active DEF FN calls.
    pub(crate) fn_stack: u16,
    /// The most of it, for a host whose own stack is small. Then it is "Out of memory".
    pub deepest: u16,
    pub(crate) topmem: u16,
    pub(crate) stack: u16,
    /// OLDTXT, OLDLIN: where CONT goes on. Text 0 means it cannot.
    pub(crate) oldtxt: u16,
    oldlin: u16,
    pub(crate) errflg: u8,
    pub(crate) errlin: u16,
    pub(crate) errtxt: u16,
    /// ONELIN: address of the error handler's line, 0 for none.
    pub(crate) onelin: u16,
    /// ONEFLG: the handler is running.
    pub(crate) handling: bool,
    pub(crate) events: Events,
    /// The BIOS's buffer for keys, as POKE has left it.
    pub(crate) key_buffer: [u8; 32],
    /// NAME=value, for ENVIRON and SHELL
    pub environment: Vec<Vec<u8>>,
    pub(crate) datptr: u16,
    pub(crate) datlin: u16,
    /// Line "." stands for.
    pub(crate) dot: u16,
    pub(crate) auto: Option<Auto>,
    pub(crate) auto_step: u16,
    pub(crate) trace: bool,
    /// OPTION BASE, and whether it was given.
    pub(crate) base: u16,
    pub(crate) base_set: bool,
    pub(crate) deftbl: [u8; 26],
    pub(crate) rnd: Rnd,
    pub(crate) screen: Column,
    pub(crate) printer: Column,
    pub(crate) output: Out,
    pub(crate) files: Vec<Open>,
    /// LOAD with ",R" and CHAIN leave files open.
    pub(crate) keep_files: bool,
    /// What went wrong while PRINT# was writing.
    pub(crate) io_error: Option<BasicError>,
    /// PROFLG: the program came from a protected file.
    pub(crate) protected: bool,
    pub lpt: Vec<u8>,
    /// DEF SEG. None is BASIC's own segment.
    pub(crate) segment: Option<u16>,
    /// STRTAB: what the function keys type.
    pub(crate) keys: [Vec<u8>; 10],
    /// KEYSW: the last screen line shows them.
    pub(crate) keys_on: bool,
    /// The attribute COLOR has set.
    pub(crate) color: u8,
    /// The color switch of SCREEN.
    pub(crate) graphics: Graphics,
    /// VIEW PRINT
    pub(crate) text_rows: Option<(u8, u8)>,
    /// The registers of an EGA that OUT has chosen: of 3C4h and 3CEh.
    pub(crate) ega_index: (u8, u8),
    pub(crate) color_burst: bool,
    /// Active and visible page.
    pub(crate) pages: (u8, u8),
    /// Line to offer for editing with the next prompt.
    pub(crate) edit: Option<(u16, u16)>,
}

/// What the function keys type at the start.
const KEYS: [&[u8]; 10] = [
    b"LIST ",
    b"RUN\r",
    b"LOAD\"",
    b"SAVE\"",
    b"CONT\r",
    b",\"LPT1:\"\r",
    b"TRON\r",
    b"TROFF\r",
    b"KEY ",
    b"SCREEN 0,0,0\r",
];

impl Interp {
    pub fn new(con: Box<dyn Console>, clock: Box<dyn Clock>, fs: Box<dyn FileSystem>) -> Self {
        let col = Column { pos: 0, width: 80 };
        let mut i = Interp {
            mem: Memory::new(),
            con,
            clock,
            fs,
            sound: Box::new(Silent),
            ports: Box::new(crate::serial::NoPorts),
            com_width: [255; 2],
            music: Music::START,
            tp: 0,
            curlin: DIRECT,
            savtxt: 0,
            frames: Vec::new(),
            fn_stack: 0,
            deepest: u16::MAX,
            topmem: TOPMEM,
            stack: STACK,
            oldtxt: 0,
            oldlin: 0,
            errflg: 0,
            errlin: 0,
            errtxt: 0,
            onelin: 0,
            handling: false,
            events: Events::new(),
            key_buffer: [0; 32],
            environment: Vec::new(),
            datptr: 0,
            datlin: 0,
            dot: 0,
            auto: None,
            auto_step: 10,
            trace: false,
            base: 0,
            base_set: false,
            deftbl: [SNG; 26],
            rnd: Rnd(SEED),
            screen: col,
            printer: col,
            output: Out::Screen,
            files: Vec::new(),
            keep_files: false,
            io_error: None,
            protected: false,
            lpt: Vec::new(),
            segment: None,
            keys: KEYS.map(|k| k.to_vec()),
            keys_on: true,
            color: 7,
            graphics: Graphics::default(),
            text_rows: None,
            ega_index: (0, 0),
            color_burst: true,
            pages: (0, 0),
            edit: None,
        };
        i.con.set_keys(&i.keys, i.keys_on);
        i.clearc();
        i
    }

    // ---- text scanning ----

    /// The character or token at the text pointer.
    pub(crate) fn cur(&self) -> u8 {
        self.mem.byte(self.tp)
    }

    /// First address from `p` on that is not a blank.
    pub(crate) fn blanks(&self, mut p: u16) -> u16 {
        while matches!(self.mem.byte(p), b' ' | 9 | 10) {
            p += 1;
        }
        p
    }

    /// Address of the token after the one at `p`.
    pub(crate) fn after(&self, p: u16) -> u16 {
        self.blanks(p + token_len(self.mem.byte(p)) as u16)
    }

    /// CHRGTR: go to the next token.
    pub(crate) fn chrget(&mut self) {
        self.tp = self.after(self.tp);
    }

    pub(crate) fn is_end(&self, p: u16) -> bool {
        matches!(self.mem.byte(p), 0 | b':')
    }

    /// At the end of the statement?
    pub(crate) fn end(&self) -> bool {
        self.is_end(self.tp)
    }

    /// SYNCHR: the current character must be `c`; go past it.
    pub(crate) fn expect(&mut self, c: u8) -> R<()> {
        if self.cur() != c {
            return Err(BasicError::SYNTAX.into());
        }
        self.chrget();
        Ok(())
    }

    /// Go past `c` if it is next.
    pub(crate) fn accept(&mut self, c: u8) -> bool {
        let yes = self.cur() == c;
        if yes {
            self.chrget();
        }
        yes
    }

    /// LINGET on crunched text. None when there is no line number.
    pub(crate) fn line_number(&mut self) -> Option<u16> {
        (self.cur() == t::LINCON).then(|| {
            let n = self.mem.word(self.tp + 1);
            self.chrget();
            n
        })
    }

    /// REMZER: from `p` to the next terminator outside quotes, or to the end of the line
    /// when `rem`. Also counts the IFs passed.
    pub(crate) fn skip(&self, mut p: u16, rem: bool) -> (u16, u16) {
        let (mut quoted, mut ifs) = (false, 0);
        loop {
            let c = self.mem.byte(p);
            match c {
                0 => return (p, ifs),
                b':' if !quoted && !rem => return (p, ifs),
                b'"' => quoted = !quoted,
                t::IF if !quoted => ifs += 1,
                _ => {}
            }
            p += if quoted || rem {
                1
            } else {
                token_len(c) as u16
            };
        }
    }

    // ---- stack ----

    /// GETSTK: is there room for `words` more on the stack? 254 bytes of it are reserve.
    pub(crate) fn getstk(&self, words: u16) -> R<()> {
        let used: u16 = self.frames.iter().map(Frame::size).sum::<u16>() + self.fn_stack;
        if used + 2 * words + 254 > self.stack {
            return Err(BasicError::OUT_OF_MEMORY.into());
        }
        Ok(())
    }

    /// GETSTK as LPOPER calls it. The limit was measured on 3.23 with nested parentheses.
    pub(crate) fn expr_stack(&self) -> R<()> {
        let used: u16 = self.frames.iter().map(Frame::size).sum::<u16>() + self.fn_stack;
        if used + 240 > self.stack || self.fn_stack > self.deepest {
            return Err(BasicError::OUT_OF_MEMORY.into());
        }
        Ok(())
    }

    // ---- clearing ----

    /// CLEARC: variables, stack, DATA pointer and error trapping start afresh.
    pub(crate) fn clearc(&mut self) {
        self.mem.clear_vars();
        self.base = 0;
        self.base_set = false;
        self.deftbl = [SNG; 26];
        self.rnd = Rnd(SEED);
        self.handling = false;
        self.onelin = 0;
        self.oldtxt = 0;
        self.errlin = 0;
        self.datptr = TXTTAB - 1;
        self.frames.clear();
        self.fn_stack = 0;
        if !self.keep_files {
            self.close_all();
        }
        self.output = Out::Screen;
        self.reset_music();
        self.reset_events();
        self.reset_graphics();
    }

    // ---- errors ----

    /// Conditions that print a message and go on, unless ON ERROR is active. `once` is
    /// FLGOV: inside a function only the first is reported.
    pub(crate) fn soft(&mut self, ev: Ev, once: bool) -> R<()> {
        for e in ev.0.iter().take(if once { 1 } else { usize::MAX }) {
            let e = match e {
                Event::Overflow => BasicError::OVERFLOW,
                Event::DivZero => BasicError::DIVISION_BY_ZERO,
            };
            if self.onelin != 0 {
                return Err(e.into());
            }
            self.say(e.message());
            self.crdo();
        }
        Ok(())
    }

    /// ERROR: go to the handler, or report and return false.
    fn error(&mut self, e: BasicError, again: bool) -> bool {
        if !again {
            self.errlin = self.curlin;
            if self.curlin != DIRECT {
                self.dot = self.curlin;
            }
        }
        self.mem.reset_temps();
        self.fn_stack = 0;
        self.output = Out::Screen;
        self.errflg = e.0;
        self.errtxt = self.savtxt;
        let direct = self.errlin == DIRECT;
        if !direct {
            self.oldlin = self.errlin;
            self.oldtxt = self.savtxt;
        }
        if self.onelin != 0 && (direct || !self.handling) {
            self.handling = true;
            self.tp = self.onelin - 1;
            return true;
        }
        self.handling = false;
        self.crdonz();
        self.say(e.message());
        self.in_line(self.errlin);
        self.con.mark_prompt();
        if e == BasicError::SYNTAX && !direct && !self.protected {
            self.edit = Some((self.errlin, self.tp));
        }
        false
    }

    fn in_line(&mut self, line: u16) {
        if line != DIRECT {
            self.say(&format!(" in {line}"));
        }
    }

    // ---- running ----

    /// Run from the text pointer until something ends it.
    fn run(&mut self) -> Stop {
        loop {
            let stop = match self.newstt() {
                Ok(()) => continue,
                Err(s) => s,
            };
            match stop {
                Stop::Error(e) if self.error(e, false) => continue,
                Stop::Again(e) if self.error(e, true) => continue,
                Stop::Break | Stop::End => self.endcon(stop == Stop::Break),
                _ => {}
            }
            return stop;
        }
    }

    /// ENDCON: remember where to continue, and say "Break".
    fn endcon(&mut self, say: bool) {
        if self.curlin != DIRECT {
            self.oldlin = self.curlin;
            self.oldtxt = self.savtxt;
        }
        self.mem.reset_temps();
        self.output = Out::Screen;
        self.crdonz();
        if say {
            self.say("Break");
            self.in_line(self.curlin);
        }
    }

    /// NEWSTT: one statement. The text pointer is at the terminator before it.
    fn newstt(&mut self) -> R<()> {
        self.savtxt = self.tp;
        if self.con.broke() {
            return Err(Stop::Break);
        }
        self.events()?;
        match self.cur() {
            b':' => {}
            0 => {
                if self.curlin == DIRECT && self.in_kbuf(self.tp) {
                    return Err(Stop::End);
                }
                if self.mem.word(self.tp + 1) == 0 {
                    // PRGEND
                    if self.handling && self.curlin != DIRECT {
                        return Err(BasicError::NO_RESUME.into());
                    }
                    return Err(Stop::End);
                }
                self.curlin = self.mem.word(self.tp + 3);
                self.tp += 4;
                if self.trace {
                    self.say(&format!("[{}]", self.curlin));
                }
            }
            _ => return Err(BasicError::SYNTAX.into()),
        }
        self.tp = self.blanks(self.tp + 1);
        self.statement()
    }

    fn in_kbuf(&self, p: u16) -> bool {
        p < TXTTAB - 1
    }

    /// CONT
    pub(crate) fn cont(&mut self) -> R<()> {
        if self.oldtxt == 0 {
            return Err(BasicError::CANT_CONTINUE.into());
        }
        self.tp = self.oldtxt;
        self.curlin = self.oldlin;
        Ok(())
    }

    /// GOTO2: continue at line `n`.
    pub(crate) fn goto(&mut self, n: u16) -> R<()> {
        match self.mem.find(n) {
            Find::Found(a, _) => {
                self.tp = a - 1;
                Ok(())
            }
            _ => Err(BasicError::UNDEFINED_LINE.into()),
        }
    }

    // ---- direct mode ----

    /// The prompt loop, until SYSTEM or the end of input.
    pub fn repl(&mut self) {
        self.ready();
        while self.prompt() {}
    }

    /// A line from the program around the interpreter.
    pub fn print_line(&mut self, text: &str) {
        self.say(text);
        self.crdo();
    }

    /// Let the music end.
    pub fn finish_sound(&mut self) {
        self.con.flush();
        self.sound.finish();
    }

    /// READY: say "Ok" at the start of a line.
    pub fn ready(&mut self) {
        self.crdonz();
        self.say("Ok");
        self.con.mark_prompt();
        self.crdo();
    }

    /// MAIN: read a line and act on it. False ends the session.
    fn prompt(&mut self) -> bool {
        self.curlin = DIRECT;
        let mut head = Vec::new();
        if let Some(a) = self.auto {
            let used = matches!(self.mem.find(a.line), Find::Found(..));
            head = format!("{}", a.line).into_bytes();
            head.push(if used { b'*' } else { b' ' });
        }
        let text = self.edit.take().and_then(|(n, p)| {
            let text = self.listing(n)?;
            // After a syntax error 3.23 puts the cursor where the interpreter was.
            let Find::Found(a, next) = self.mem.find(n) else {
                return None;
            };
            let mut at = 0;
            if (a + 4..next).contains(&p) {
                let before = &self.mem.line_text(a)[..usize::from(p - a - 4)];
                at = self.list_number(n, a).len() + list(before).len();
            }
            Some((text, at))
        });
        let ask = match &text {
            Some((text, at)) => Ask::Edit { text, at: *at },
            None if self.auto.is_some() => Ask::Auto(&head),
            None => Ask::Statement,
        };
        let line = match self.con.read_line(ask) {
            Typed::Line(l) => l,
            Typed::Break => {
                self.screen.pos = 0;
                if self.auto.take().is_some() {
                    self.ready();
                }
                return true;
            }
            Typed::Closed => return false,
        };
        self.screen.pos = 0;
        if let Some(a) = self.auto {
            return self.auto_line(a, head.ends_with(b"*"), &line);
        }
        self.enter(&line)
    }

    /// A line of the program as LIST shows it.
    pub(crate) fn listing(&self, n: u16) -> Option<Vec<u8>> {
        let Find::Found(a, _) = self.mem.find(n) else {
            return None;
        };
        let mut l = self.list_number(n, a);
        l.extend(list(self.mem.line_text(a)));
        Some(l)
    }

    /// The number of the line at `a` and a blank, unless the line has its own.
    fn list_number(&self, n: u16, a: u16) -> Vec<u8> {
        let own = match self.mem.line_text(a).first() {
            Some(9) => true,
            Some(b' ') => n == 0,
            _ => false,
        };
        format!("{n}{}", if own { "" } else { " " }).into_bytes()
    }

    /// `star` if the line was there already.
    fn auto_line(&mut self, a: Auto, star: bool, line: &[u8]) -> bool {
        if line.iter().all(|c| matches!(c, b' ' | 9 | 10)) {
            return true;
        }
        if !line.trim_ascii_start()[0].is_ascii_digit() {
            return self.enter(line);
        }
        let line = line.trim_ascii_start();
        let (n, mut at) = linget(line, 0);
        at = at.min(line.len());
        while at > 0 && line[at - 1] == b' ' {
            at -= 1;
        }
        let mut line = &line[at..];
        if star {
            line = line.strip_prefix(b"*").unwrap_or(line);
        }
        let line = line.strip_prefix(b" ").unwrap_or(line);
        let next = n.checked_add(a.step).filter(|&n| n < 65530);
        self.auto = next.map(|line| Auto { line, ..a });
        // A blank line keeps what is there.
        if line.iter().all(|c| matches!(c, b' ' | 9 | 10)) {
            return true;
        }
        let stored = self.store(n, line);
        if let Err(e) = stored {
            self.auto = None;
            return self.finish(Stop::Error(e));
        }
        true
    }

    fn store(&mut self, n: u16, text: &[u8]) -> Result<(), BasicError> {
        let mut ev = Ev::default();
        let code = crunch(text, &mut ev)?;
        for _ in ev.0 {
            self.say(BasicError::OVERFLOW.message());
            self.crdo();
        }
        self.dot = n;
        self.mem.store_line(n, &code)?;
        self.clearc();
        Ok(())
    }

    /// A line that starts with its number.
    pub(crate) fn numbered(&mut self, line: &[u8]) -> Result<(), BasicError> {
        if self.protected {
            return Err(BasicError::ILLEGAL_CALL);
        }
        let (n, end) = linget(line, 0);
        let end = end.min(line.len());
        if line.get(end).is_some_and(u8::is_ascii_digit) {
            return Err(BasicError::SYNTAX);
        }
        let digits = line[..end].iter().rposition(u8::is_ascii_digit);
        let mut text = &line[digits.map_or(0, |i| i + 1)..];
        if text.iter().all(|c| matches!(c, b' ' | 9 | 10)) {
            text = &[];
        }
        // One blank belongs to the number, but not with 0.
        if n != 0 {
            text = text.strip_prefix(b" ").unwrap_or(text);
        }
        self.store(n, text)
    }

    /// Act on a typed line: store a numbered one, run any other. False ends the session.
    pub fn enter(&mut self, line: &[u8]) -> bool {
        self.curlin = DIRECT;
        self.savtxt = KBUF - 1;
        let start = line
            .iter()
            .position(|c| !matches!(c, b' ' | 9 | 10))
            .unwrap_or(line.len());
        let line = &line[start..];
        if line.is_empty() {
            return true;
        }
        if line[0].is_ascii_digit() {
            let result = self.numbered(line);
            return match result {
                Ok(()) => true,
                Err(e) => self.finish(Stop::Error(e)),
            };
        }
        let mut ev = Ev::default();
        let code = match crunch(line, &mut ev) {
            Ok(c) => c,
            Err(e) => return self.finish(Stop::Error(e)),
        };
        if let Err(s) = self.soft(ev, false) {
            return self.finish(s);
        }
        let k = KBUF as usize;
        self.mem.bytes[k - 1] = b':';
        self.mem.bytes[k..k + code.len()].copy_from_slice(&code);
        self.mem.bytes[k + code.len()..k + code.len() + 4].fill(0);
        self.tp = KBUF - 1;
        let stop = self.run();
        self.after_run(stop)
    }

    /// An error outside a statement.
    fn finish(&mut self, stop: Stop) -> bool {
        if let Stop::Error(e) = stop {
            if self.error(e, false) {
                let stop = self.run();
                return self.after_run(stop);
            }
        }
        self.after_run(stop)
    }

    fn after_run(&mut self, stop: Stop) -> bool {
        self.curlin = DIRECT;
        match stop {
            Stop::Exit => return false,
            Stop::Main => {}
            _ => self.ready(),
        }
        true
    }

    /// Run the program as RUN does. Returns false when it asked to leave with SYSTEM, and
    /// whether it ended with an error.
    pub fn run_program(&mut self) -> (bool, bool) {
        self.clearc();
        self.curlin = DIRECT;
        self.tp = TXTTAB - 1;
        self.edit = None;
        let stop = self.run();
        self.curlin = DIRECT;
        let failed = matches!(stop, Stop::Error(_) | Stop::Again(_));
        (stop != Stop::Exit, failed)
    }
}
