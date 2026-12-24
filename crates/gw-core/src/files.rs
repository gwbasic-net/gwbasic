//! Files. Port of OPEN, CLOSE, GET, PUT, EOF, LOC and LOF (GIO86.ASM, GIODSK.ASM), of
//! INPUT#, FIELD, LSET, RSET, LOAD, MERGE and SAVE (DSKCOM.ASM), of protected files
//! (PENCOD, PDECOD in GIODSK.ASM) and of CHAIN and COMMON (FIVEO.ASM).

use crate::error::BasicError;
use crate::eval::{Val, Var};
use crate::interp::{Column, Interp, Out, Stop, DIRECT, R};
use crate::io::{Access, File, FsError};
use crate::mbf::{Ev, Num};
use crate::program::{Find, TXTTAB};
use crate::serial::Com;
use crate::tokens as t;
use crate::vars::{Name, BUF, DBL, STR};

/// Files 1 to 3, as GWBASIC allows without /F.
const MAX_FILES: u8 = 3;
/// Record length without /S.
const MAX_RECORD: u16 = 128;
/// Where 3.23 has the control block of file 1, its size, and the FIELD buffer in it.
const BLOCK: u16 = 3757;
const BLOCK_SIZE: u16 = 316;
const FIELDS: u16 = 188;
/// Ctrl-Z ends a text file.
const EOT: u8 = 26;

const BAD_NUMBER: Stop = Stop::Error(BasicError::BAD_FILE_NUMBER);
const BAD_MODE: Stop = Stop::Error(BasicError::BAD_FILE_MODE);
const SYNTAX: Stop = Stop::Error(BasicError::SYNTAX);
const ILLEGAL: Stop = Stop::Error(BasicError::ILLEGAL_CALL);

impl From<FsError> for BasicError {
    fn from(e: FsError) -> Self {
        BasicError(match e {
            FsError::NotFound => 53,
            FsError::NoPath => 76,
            FsError::Access => 75,
            FsError::Exists => 58,
            FsError::Full => 61,
            FsError::BadName => 64,
            FsError::Other => 57,
        })
    }
}
impl From<FsError> for Stop {
    fn from(e: FsError) -> Self {
        Stop::Error(e.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Input,
    Output,
    Append,
    Random,
}

pub(crate) enum Device {
    Disk(Box<dyn File>),
    Screen,
    Printer,
    Keyboard,
    /// NUL
    Nothing,
    Com(Com),
}

/// What a file name stands for.
enum Target {
    Disk(String),
    Device(Device),
    /// COM1: or COM2:, and its options
    Com(u8, String),
}

/// FDB: an open file.
pub(crate) struct Open {
    num: u8,
    mode: Mode,
    pub(crate) device: Device,
    key: String,
    /// Next byte to read or write.
    at: u64,
    /// Bytes read ahead from `ahead_at`, or written and not yet on disk, up to `at`.
    ahead: Vec<u8>,
    ahead_at: u64,
    /// BAKCHR: a character that was given back.
    back: Option<u8>,
    pub(crate) column: Column,
    /// FD_SIZ: record length.
    record: u16,
    /// FD_LOG: last record.
    last: u64,
    /// FD_OPS: position in the record for PRINT# and INPUT#.
    inside: u16,
    /// The last GET found nothing.
    missed: bool,
}

impl Open {
    pub(crate) fn is(&self, n: u8) -> bool {
        self.num == n
    }

    pub(crate) fn com(&mut self) -> Option<&mut Com> {
        match &mut self.device {
            Device::Com(c) => Some(c),
            _ => None,
        }
    }

    pub(crate) fn com_number(&self) -> Option<u8> {
        match &self.device {
            Device::Com(c) => Some(c.number),
            _ => None,
        }
    }

    fn size(&mut self) -> u64 {
        match &mut self.device {
            Device::Disk(f) => f.size().max(if self.mode == Mode::Output {
                self.at
            } else {
                0
            }),
            _ => 0,
        }
    }

    /// The next byte of a sequential file, without going past it.
    fn peek(&mut self) -> R<Option<u8>> {
        let Device::Disk(f) = &mut self.device else {
            return Ok(None);
        };
        let i = (self.at - self.ahead_at) as usize;
        if i >= self.ahead.len() {
            self.ahead.resize(4096, 0);
            let n = f.read(self.at, &mut self.ahead)?;
            self.ahead.truncate(n);
            self.ahead_at = self.at;
        }
        let i = (self.at - self.ahead_at) as usize;
        Ok(self.ahead.get(i).copied().filter(|&c| c != EOT))
    }

    fn flush(&mut self) -> Result<(), FsError> {
        let Device::Disk(f) = &mut self.device else {
            return Ok(());
        };
        let data = std::mem::take(&mut self.ahead);
        let from = self.at - data.len() as u64;
        if data.is_empty() {
            return Ok(());
        }
        f.write(from, &data)
    }
}

/// Variables CHAIN keeps: the table entry, and the text of its strings.
struct Kept {
    entry: Vec<u8>,
    /// Offset of each descriptor in `entry`, with its text.
    strings: Vec<(usize, Vec<u8>)>,
    array: bool,
}

impl Interp {
    // ---- finding files ----

    /// POFNUM: a file number with or without "#".
    pub(crate) fn file_number(&mut self) -> R<u8> {
        self.accept(b'#');
        match self.getbyt()? {
            n @ 1..=MAX_FILES => Ok(n),
            _ => Err(BAD_NUMBER),
        }
    }

    pub(crate) fn file(&mut self, n: u8) -> Option<&mut Open> {
        self.files.iter_mut().find(|f| f.num == n)
    }

    pub(crate) fn opened(&mut self, n: u8) -> R<&mut Open> {
        self.file(n).ok_or(BAD_NUMBER)
    }

    /// FILINP and FILGET: "#n," for reading or writing.
    fn file_for(&mut self, mode: Mode) -> R<u8> {
        let n = self.file_number()?;
        let m = self.opened(n)?.mode;
        if m != mode && m != Mode::Random {
            return Err(BAD_MODE);
        }
        self.expect(b',')?;
        Ok(n)
    }

    /// The text of a file name.
    fn file_name(&mut self) -> R<String> {
        let v = self.formula()?;
        self.name_of(v)
    }

    fn name_of(&mut self, v: Val) -> R<String> {
        let d = self.string(v)?;
        let s = self
            .mem
            .str_bytes(d)
            .iter()
            .map(|&c| char::from(c))
            .collect();
        self.mem.free_str(d);
        Ok(s)
    }

    /// PARDEV: a device, or a disk file without its drive letter.
    fn named(&mut self, name: &str, access: Access) -> R<Target> {
        let up = name.to_ascii_uppercase();
        let device = match up.as_str() {
            "SCRN:" => Device::Screen,
            "LPT1:" | "PRN" => Device::Printer,
            "KYBD:" => Device::Keyboard,
            "CONS:" | "CON" if access == Access::Read => Device::Keyboard,
            "CONS:" | "CON" => Device::Screen,
            "NUL" => Device::Nothing,
            "" => return Err(BAD_NUMBER),
            _ => {
                for n in 1..=2 {
                    if up.starts_with(&format!("COM{n}:")) {
                        return Ok(Target::Com(n, name[5..].into()));
                    }
                }
                let bare = match up.find(':') {
                    Some(1) if up.as_bytes()[0].is_ascii_uppercase() => &name[2..],
                    Some(_) if up.starts_with("LPT") => return Err(BasicError(68).into()),
                    Some(_) => return Err(BAD_NUMBER),
                    None => name,
                };
                if bare.contains(['*', '?']) {
                    return Err(FsError::BadName.into());
                }
                return Ok(Target::Disk(bare.into()));
            }
        };
        Ok(Target::Device(device))
    }

    /// CHKFOP: writing to a file, or removing it, needs it closed.
    fn check_closed(&self, key: &str) -> R<()> {
        if self.files.iter().any(|f| f.key == key) {
            return Err(BasicError(55).into());
        }
        Ok(())
    }

    // ---- OPEN and CLOSE ----

    pub(crate) fn open(&mut self) -> R<()> {
        let v = self.formula()?;
        let (name, mode, n);
        if self.accept(b',') {
            let m = self.name_of(v)?;
            mode = match m.bytes().next().map(|c| c.to_ascii_uppercase()) {
                Some(b'O') => Mode::Output,
                Some(b'I') => Mode::Input,
                Some(b'A') => Mode::Append,
                Some(b'R') => Mode::Random,
                _ => return Err(BAD_MODE),
            };
            n = self.file_number()?;
            self.expect(b',')?;
            name = self.file_name()?;
        } else {
            name = self.name_of(v)?;
            mode = self.open_mode()?;
            self.expect(b'A')?;
            self.expect(b'S')?;
            n = self.file_number()?;
        }
        let mut record = MAX_RECORD;
        let old = self.accept(b',');
        if old || self.cur() == t::PFX_FUN {
            if !old {
                if self.mem.byte(self.tp + 1) != 0x92 {
                    return Err(SYNTAX);
                }
                self.chrget();
                self.expect(t::EQUL)?;
            }
            record = self.intidx()?;
            if record == 0 || record > MAX_RECORD {
                return Err(ILLEGAL);
            }
        }
        if !self.end() {
            return Err(SYNTAX);
        }
        self.open_file(n, &name, mode, record)
    }

    fn open_mode(&mut self) -> R<Mode> {
        if !self.accept(t::FOR) {
            return Ok(Mode::Random);
        }
        if self.accept(t::INPUT) {
            return Ok(Mode::Input);
        }
        let (word, mode): (&[u8], _) = match self.cur() {
            b'A' => (b"APPEND", Mode::Append),
            b'R' => (b"RANDOM", Mode::Random),
            _ => (b"OUTPUT", Mode::Output),
        };
        for c in word {
            self.expect(*c)?;
        }
        Ok(mode)
    }

    fn open_file(&mut self, n: u8, name: &str, mode: Mode, record: u16) -> R<()> {
        if self.file(n).is_some() {
            return Err(BasicError(55).into());
        }
        let access = match mode {
            Mode::Input => Access::Read,
            Mode::Output => Access::Create,
            Mode::Append | Mode::Random => Access::Update,
        };
        let (device, key) = match self.named(name, access)? {
            Target::Device(d) => {
                let fits = match d {
                    Device::Keyboard => mode == Mode::Input,
                    Device::Screen | Device::Printer => mode != Mode::Input,
                    _ => true,
                };
                if !fits {
                    return Err(BAD_MODE);
                }
                (d, String::new())
            }
            Target::Com(port, options) => {
                (Device::Com(self.open_com(port, &options)?), String::new())
            }
            Target::Disk(name) => {
                let key = self.fs.key(&name);
                if mode == Mode::Output || mode == Mode::Append {
                    self.check_closed(&key)?;
                }
                (Device::Disk(self.fs.open(&name, access)?), key)
            }
        };
        let width = match device {
            Device::Screen => self.screen.width,
            Device::Printer => self.printer.width,
            Device::Com(ref c) => self.com_width[usize::from(c.number - 1)],
            _ => 255,
        };
        let mut f = Open {
            num: n,
            // 3.23 opens a port for APPEND, but then nothing can be done with it.
            mode: if mode == Mode::Append && !matches!(device, Device::Com(_)) {
                Mode::Output
            } else {
                mode
            },
            device,
            key,
            at: 0,
            ahead: Vec::new(),
            ahead_at: 0,
            back: None,
            column: Column { pos: 0, width },
            record,
            last: 0,
            inside: 0,
            missed: true,
        };
        if mode == Mode::Append {
            // APPFIN: go on at the Ctrl-Z in the last 128 bytes, or behind them.
            if let Device::Disk(d) = &mut f.device {
                let size = d.size();
                let from = size.saturating_sub(1) / 128 * 128;
                let mut tail = vec![0; (size - from) as usize];
                d.read(from, &mut tail)?;
                let end = tail.iter().position(|&c| c == EOT).unwrap_or(tail.len());
                f.at = from + end as u64;
            }
        }
        if mode == Mode::Random {
            let a = usize::from(BLOCK + BLOCK_SIZE * u16::from(n - 1) + FIELDS);
            self.mem.bytes[a..a + usize::from(MAX_RECORD)].fill(0);
        }
        self.files.push(f);
        Ok(())
    }

    /// CLSFIL. Does nothing when the file is not open.
    fn close_file(&mut self, n: u8) -> R<()> {
        let Some(i) = self.files.iter().position(|f| f.num == n) else {
            return Ok(());
        };
        let mut f = self.files.remove(i);
        let input = f.mode == Mode::Input;
        if let Some(c) = f.com() {
            if c.is_text() && !input {
                c.port.write(&[EOT])?;
            }
            return Ok(());
        }
        if f.mode == Mode::Output {
            f.ahead.push(EOT);
            f.at += 1;
            f.flush()?;
        }
        Ok(())
    }

    /// CLSALL. A disk that is full now has already been reported or cannot be helped.
    pub(crate) fn close_all(&mut self) {
        while let Some(f) = self.files.first() {
            let n = f.num;
            let _ = self.close_file(n);
        }
    }

    pub(crate) fn close(&mut self) -> R<()> {
        if self.end() {
            self.close_all();
            return Ok(());
        }
        loop {
            self.accept(b'#');
            let n = self.getbyt()?;
            self.close_file(n)?;
            if !self.accept(b',') {
                return Ok(());
            }
        }
    }

    // ---- writing ----

    /// DSKSOT: one byte to a file. Errors wait in `io_error` for the end of the item.
    pub(crate) fn put_byte(&mut self, n: u8, c: u8) {
        let buffer = usize::from(BLOCK + BLOCK_SIZE * u16::from(n.max(1) - 1) + FIELDS);
        let Some(f) = self.files.iter_mut().find(|f| f.num == n) else {
            return;
        };
        if let Device::Com(com) = &mut f.device {
            com.put(c, &mut f.column.pos, f.column.width);
            return;
        }
        let result = if f.mode == Mode::Random {
            if f.inside >= f.record {
                Err(BasicError(50))
            } else {
                self.mem.bytes[buffer + usize::from(f.inside)] = c;
                f.inside += 1;
                Ok(())
            }
        } else {
            f.ahead.push(c);
            f.at += 1;
            if f.ahead.len() >= 128 {
                f.flush().map_err(BasicError::from)
            } else {
                Ok(())
            }
        };
        if c == 13 {
            f.column.pos = 0;
        } else if c >= b' ' {
            f.column.pos = f.column.pos.wrapping_add(1);
        }
        if let Err(e) = result {
            self.io_error.get_or_insert(e);
        }
    }

    /// Run a PRINT or WRITE with its output going to the file named by "#n,".
    pub(crate) fn to_file(&mut self, print: impl Fn(&mut Self) -> R<()>) -> R<()> {
        let n = self.file_for(Mode::Output)?;
        self.output = Out::File(n);
        self.io_error = None;
        let done = print(self);
        self.output = Out::Screen;
        if let Some(c) = self.opened(n)?.com() {
            c.send()?;
        }
        done?;
        self.io_error.take().map_or(Ok(()), |e| Err(e.into()))
    }

    // ---- reading ----

    /// INDSKC: the next character, or None at the end.
    fn get_byte(&mut self, n: u8) -> R<Option<u8>> {
        let buffer = usize::from(BLOCK + BLOCK_SIZE * u16::from(n - 1) + FIELDS);
        let f = self
            .files
            .iter_mut()
            .find(|f| f.num == n)
            .ok_or(BAD_NUMBER)?;
        if let Some(c) = f.back.take() {
            return Ok(Some(c));
        }
        if f.com().is_some() {
            return self.com_byte(n);
        }
        if matches!(f.device, Device::Keyboard) {
            return self.con.wait_key().map(Some).ok_or(Stop::Break);
        }
        if f.mode == Mode::Random {
            if f.inside >= f.record {
                return Err(BasicError(50).into());
            }
            f.inside += 1;
            return Ok(Some(self.mem.bytes[buffer + usize::from(f.inside) - 1]));
        }
        let c = f.peek()?;
        f.at += u64::from(c.is_some());
        Ok(c)
    }

    fn give_back(&mut self, n: u8, c: u8) {
        if let Some(f) = self.file(n) {
            f.back = Some(c);
        }
    }

    /// INPDOR: read one item into BUF. `first` and `second` are the characters that end
    /// it: comma and blank for a number, comma twice for a string, zeros for a line.
    fn read_item(&mut self, n: u8, mut first: u8, mut second: u8) -> R<u8> {
        const PAST_END: Stop = Stop::Error(BasicError(62));
        let mut c = self.get_byte(n)?.ok_or(PAST_END)?;
        while c == b' ' && first != 0 {
            c = self.get_byte(n)?.ok_or(PAST_END)?;
        }
        let mut text = Vec::new();
        let mut next = Some(c);
        if c == b'"' && second == b',' {
            (first, second) = (b'"', b'"');
            next = self.get_byte(n)?;
        }
        // What is left to do behind the item: skip blanks, or the rest of a line end.
        let mut blanks = false;
        let mut line_end = false;
        'item: while let Some(c) = next {
            if first != b'"' {
                if c == 13 {
                    line_end = true;
                    break;
                }
                if c == 10 {
                    // LPISLF: CR behind LF belongs to the text.
                    let mut c = c;
                    while c == 10 {
                        if second != b',' {
                            text.push(c);
                            if text.len() == 255 {
                                break 'item;
                            }
                        }
                        match self.get_byte(n)? {
                            Some(d) => c = d,
                            None => break 'item,
                        }
                    }
                    if c == 13 && second != 0 {
                        next = self.get_byte(n)?;
                        continue;
                    }
                    next = Some(c);
                    if c != 13 {
                        continue;
                    }
                }
            }
            let c = next.unwrap_or(0);
            if c != 0 {
                if c == first || c == second {
                    blanks = c == b'"' || c == b' ';
                    break;
                }
                text.push(c);
                if text.len() == 255 {
                    break;
                }
            }
            next = self.get_byte(n)?;
        }
        while blanks {
            match self.get_byte(n)? {
                Some(b' ') => {}
                Some(13) => (blanks, line_end) = (false, true),
                Some(b',') | None => blanks = false,
                Some(c) => {
                    self.give_back(n, c);
                    blanks = false;
                }
            }
        }
        // A port is not asked for the LF, which may never come.
        if line_end && self.opened(n)?.com().is_none() {
            match self.get_byte(n) {
                Ok(Some(10) | None) => {}
                Ok(Some(c)) => self.give_back(n, c),
                Err(e) => return Err(e),
            }
        }
        let b = BUF as usize;
        self.mem.bytes[b..b + text.len()].copy_from_slice(&text);
        self.mem.bytes[b + text.len()] = 0;
        Ok(text.len() as u8)
    }

    /// FILIND: INPUT #n, list
    pub(crate) fn input_file(&mut self) -> R<()> {
        let n = self.file_for(Mode::Input)?;
        self.each(|i| {
            let v = i.ptrget()?;
            if v.ty == STR {
                let len = i.read_item(n, b',', b',')?;
                let d = i.mem.put_temp(len, BUF)?;
                return i.assign(v, Val::S(d));
            }
            i.read_item(n, b',', b' ')?;
            let mut ev = Ev::default();
            let start = i.blanks(BUF) as usize;
            let (num, _) = i.fin(&i.mem.bytes, start, v.ty == DBL, &mut ev)?;
            i.soft(ev, true)?;
            i.assign(v, Val::N(num))
        })
    }

    /// DLINE: LINE INPUT #n, a$
    pub(crate) fn line_input_file(&mut self) -> R<()> {
        let n = self.file_for(Mode::Input)?;
        let v = self.string_var()?;
        let len = self.read_item(n, 0, 0)?;
        let d = self.mem.put_temp(len, BUF)?;
        self.assign(v, Val::S(d))
    }

    fn string_var(&mut self) -> R<Var> {
        let v = self.ptrget()?;
        if v.ty != STR {
            return Err(BasicError::TYPE_MISMATCH.into());
        }
        Ok(v)
    }

    /// The file part of INPUT$(count, #n).
    pub(crate) fn input_s_file(&mut self, count: u8) -> R<Vec<u8>> {
        let n = self.file_number()?;
        if self.opened(n)?.mode == Mode::Output {
            return Err(BAD_MODE);
        }
        self.expect(b')')?;
        let mut s = Vec::new();
        for _ in 0..count {
            s.push(self.get_byte(n)?.ok_or(BasicError(62))?);
        }
        Ok(s)
    }

    // ---- EOF, LOC and LOF ----

    pub(crate) fn file_function(&mut self, f: u8, v: Val) -> R<Num> {
        let n = self.byte_of(v)?;
        if n == 0 {
            // The program file is closed here, and 3.23 says 0.
            return Ok(Num::Int(0));
        }
        if self.opened(n)?.com().is_some() {
            return self.com_function(f, n);
        }
        let f_ = self.opened(n)?;
        Ok(match f {
            0xA3 => {
                if f_.mode == Mode::Output {
                    return Err(BAD_MODE);
                }
                let end = match (f_.mode, &f_.device) {
                    (_, Device::Keyboard) => false,
                    (Mode::Random, _) => f_.missed,
                    _ => f_.back.is_none() && f_.peek()?.is_none(),
                };
                Num::Int(-i16::from(end))
            }
            0xA4 => {
                // Sequential files count blocks of 128 bytes.
                let n = match f_.mode {
                    Mode::Random => f_.last,
                    Mode::Output => f_.at / 128,
                    _ => f_.at.div_ceil(128).max(1),
                };
                Num::Int(n as i16)
            }
            _ => {
                if matches!(f_.device, Device::Screen | Device::Keyboard) {
                    return Err(BAD_MODE);
                }
                let size = f_.size();
                match i16::try_from(size) {
                    Ok(n) => Num::Int(n),
                    Err(_) => {
                        let text = size.to_string();
                        crate::mbf::fin(text.as_bytes(), 0, true, &mut Ev::default()).num
                    }
                }
            }
        })
    }

    /// COMEOF, COMLOC and COMLOF
    fn com_function(&mut self, f: u8, n: u8) -> R<Num> {
        let file = self.opened(n)?;
        let back = i16::from(file.back.is_some());
        let com = file.com().ok_or(BAD_MODE)?;
        let (waiting, room) = (com.waiting() as i16 + back, com.room() as i16);
        Ok(Num::Int(match f {
            0xA3 if com.is_text() => {
                // Waits for the next byte, because it may be the Ctrl-Z.
                match self.get_byte(n)? {
                    Some(c) => {
                        self.give_back(n, c);
                        0
                    }
                    None => -1,
                }
            }
            0xA3 => -i16::from(waiting == 0),
            0xA4 => waiting,
            _ => room,
        }))
    }

    /// COMRND: GET and PUT take a number of bytes, not of a record.
    fn com_record(&mut self, n: u8, put: bool, count: Option<u64>) -> R<()> {
        let record = self.opened(n)?.record;
        let count = count.unwrap_or(record.into());
        if count > record.into() {
            return Err(ILLEGAL);
        }
        let a = usize::from(BLOCK + BLOCK_SIZE * u16::from(n - 1) + FIELDS);
        for i in a..a + count as usize {
            if put {
                let c = self.mem.bytes[i];
                let com = self.opened(n)?.com().ok_or(BAD_MODE)?;
                com.port.write(&[c])?;
            } else {
                self.mem.bytes[i] = self.get_byte(n)?.unwrap_or(EOT);
            }
        }
        Ok(())
    }

    /// VARPTR(#n)
    pub(crate) fn file_block(&mut self) -> R<u16> {
        let n = self.file_number()?;
        Ok(BLOCK + BLOCK_SIZE * u16::from(n - 1))
    }

    // ---- random files ----

    /// DPUTG: GET and PUT.
    pub(crate) fn get_put(&mut self, put: bool) -> R<()> {
        self.accept(b'#');
        let n = self.getbyt()?;
        if n == 0 || n > MAX_FILES {
            return Err(BAD_NUMBER);
        }
        // 3.23 reports the mode even when the file is not open.
        if self.file(n).is_none_or(|f| f.mode != Mode::Random) {
            return Err(BAD_MODE);
        }
        let mut record = None;
        if self.accept(b',') {
            let v = self.formula()?;
            record = Some(whole(self.number(v)?).ok_or(BasicError(63))?);
        }
        if self.opened(n)?.com().is_some() {
            return self.com_record(n, put, record);
        }
        let a = usize::from(BLOCK + BLOCK_SIZE * u16::from(n - 1) + FIELDS);
        let f = self.files.iter_mut().find(|f| f.num == n).ok_or(BAD_MODE)?;
        f.last = record.unwrap_or(f.last + 1);
        f.inside = 0;
        f.back = None;
        let len = usize::from(f.record);
        let at = (f.last - 1) * u64::from(f.record);
        let buffer = &mut self.mem.bytes[a..a + len];
        let Device::Disk(d) = &mut f.device else {
            return Ok(());
        };
        if put {
            d.write(at, buffer)?;
        } else {
            buffer.fill(0);
            f.missed = d.read(at, buffer)? == 0;
        }
        Ok(())
    }

    pub(crate) fn field(&mut self) -> R<()> {
        let n = self.file_number()?;
        let f = self.opened(n)?;
        if f.mode != Mode::Random {
            return Err(BAD_MODE);
        }
        let record = f.record;
        let start = BLOCK + BLOCK_SIZE * u16::from(n - 1) + FIELDS;
        let mut used = 0u16;
        while self.accept(b',') {
            let len = self.getbyt()?;
            self.expect(b'A')?;
            self.expect(b'S')?;
            let v = self.string_var()?;
            let at = start + used;
            used += u16::from(len);
            if used > record {
                return Err(BasicError(50).into());
            }
            self.mem.set_desc(v.addr, len, at);
        }
        Ok(())
    }

    /// LSET and RSET
    pub(crate) fn lset(&mut self, right: bool) -> R<()> {
        let v = self.string_var()?;
        self.expect(t::EQUL)?;
        let val = self.formula()?;
        let d = self.string(val)?;
        let s = self.mem.str_bytes(d).to_vec();
        self.mem.free_str(d);
        let (len, ptr) = self.mem.desc(v.addr);
        if len == 0 {
            return Ok(());
        }
        if ptr > TXTTAB && ptr < self.mem.vartab {
            // MAKDSC: a literal in the program must not be changed.
            let (len, ptr) = self.mem.copy_str(v.addr)?;
            self.mem.set_desc(v.addr, len, ptr);
        }
        let ptr = usize::from(self.mem.desc(v.addr).1);
        let len = usize::from(len);
        let n = s.len().min(len);
        let to = &mut self.mem.bytes[ptr..ptr + len];
        to.fill(b' ');
        let from = if right { len - n } else { 0 };
        to[from..from + n].copy_from_slice(&s[..n]);
        Ok(())
    }

    // ---- directories ----

    /// A name for KILL, NAME and FILES: a drive letter is dropped.
    fn disk_name(&mut self) -> R<String> {
        let name = self.file_name()?;
        if name.is_empty() {
            return Err(BAD_NUMBER);
        }
        Ok(match name.find(':') {
            Some(1) => name[2..].into(),
            _ => name,
        })
    }

    pub(crate) fn kill(&mut self) -> R<()> {
        let name = self.disk_name()?;
        for key in self.fs.matches(&name)? {
            self.check_closed(&key)?;
        }
        Ok(self.fs.remove(&name)?)
    }

    pub(crate) fn name_statement(&mut self) -> R<()> {
        let from = self.disk_name()?;
        self.expect(b'A')?;
        self.expect(b'S')?;
        let to = self.disk_name()?;
        self.check_closed(&self.fs.key(&from))?;
        Ok(self.fs.rename(&from, &to)?)
    }

    pub(crate) fn directory(&mut self, statement: u8) -> R<()> {
        let name = self.disk_name()?;
        Ok(match statement {
            0x97 => self.fs.change_dir(&name),
            0x98 => self.fs.make_dir(&name),
            _ => self.fs.remove_dir(&name),
        }?)
    }

    pub(crate) fn files_statement(&mut self) -> R<()> {
        let name = if self.end() {
            "*.*".into()
        } else {
            self.disk_name()?
        };
        let here = self.fs.current();
        self.say(&here);
        self.crdo();
        for e in self.fs.list(&name)? {
            let (dot, ext) = match (e.name.as_str(), e.ext.as_str()) {
                // "." and ".."
                ("", dots) => ("", dots),
                (_, "") => (" ", ""),
                (_, ext) => (".", ext),
            };
            let width = 4 - dot.len();
            let kind = if e.dir { "<DIR>" } else { "" };
            self.say(&format!("{:<8}{dot}{ext:<width$}{kind:<5}", e.name));
            if self.screen.width - self.screen.pos < 18 {
                self.crdo();
            } else {
                self.say(" ");
            }
        }
        self.crdonz();
        let free = self.fs.free();
        self.say(&format!(" {free} Bytes free"));
        self.crdo();
        self.crdo();
        Ok(())
    }

    // ---- programs ----

    /// PRGFIL and NAMBAS: a program's file name, with BAS unless it has an extension.
    pub(crate) fn program_name(&mut self) -> R<String> {
        let name = self.file_name()?;
        let last = name.rfind(['\\', '/']).map_or(0, |i| i + 1);
        let device = name.ends_with(':');
        Ok(if device || name.is_empty() || name[last..].contains('.') {
            name
        } else {
            name + ".BAS"
        })
    }

    fn read_program(&mut self) -> R<Vec<u8>> {
        let name = self.program_name()?;
        self.read_file(&name)
    }

    pub(crate) fn read_file(&mut self, name: &str) -> R<Vec<u8>> {
        let name = match self.named(name, Access::Read)? {
            Target::Disk(name) => name,
            Target::Com(port, options) => return self.receive(port, &options),
            Target::Device(_) => return Err(BAD_MODE),
        };
        let mut f = self.fs.open(&name, Access::Read)?;
        let mut data = vec![0; f.size() as usize];
        let n = f.read(0, &mut data)?;
        data.truncate(n);
        Ok(data)
    }

    /// A program in ASCII from a port, up to the Ctrl-Z.
    fn receive(&mut self, port: u8, options: &str) -> R<Vec<u8>> {
        let mut com = self.open_com(port, options)?;
        let mut data = Vec::new();
        loop {
            match com.port.read() {
                Some(EOT) => return Ok(data),
                Some(c) => data.push(c),
                None => com.port.wait(),
            }
            if self.con.broke() {
                return Err(Stop::Break);
            }
        }
    }

    /// Text for SAVE and LIST to a file or device.
    pub(crate) fn write_to(&mut self, name: &str, data: &[u8]) -> R<()> {
        match self.named(name, Access::Create)? {
            Target::Disk(name) => {
                self.check_closed(&self.fs.key(&name))?;
                Ok(self.fs.open(&name, Access::Create)?.write(0, data)?)
            }
            Target::Com(port, options) => {
                let mut com = self.open_com(port, &options)?;
                // Lines end with CR alone, but a program in binary has to stay as it is.
                let text = !matches!(data.first(), Some(0xFE | 0xFF));
                let data: Vec<u8> = match text {
                    true => data.iter().copied().filter(|c| *c != 10).collect(),
                    false => data.to_vec(),
                };
                Ok(com.port.write(&data)?)
            }
            Target::Device(d) => {
                self.output = match d {
                    Device::Printer => Out::Printer,
                    Device::Screen => Out::Screen,
                    Device::Nothing => return Ok(()),
                    _ => return Err(BAD_MODE),
                };
                let text: Vec<u8> = data
                    .iter()
                    .copied()
                    .filter(|c| !matches!(c, 10 | 26))
                    .collect();
                self.out(&text);
                self.output = Out::Screen;
                Ok(())
            }
        }
    }

    /// The lines as an ASCII file.
    fn program_text(&self, first: u16, last: u16) -> Vec<u8> {
        let mut data = Vec::new();
        for a in self.mem.lines() {
            let n = self.mem.line_number(a);
            if (first..=last).contains(&n) {
                for c in self.listing(n).unwrap_or_default() {
                    data.push(c);
                    if c == 10 {
                        data.push(13);
                    }
                }
                data.extend(b"\r\n");
            }
        }
        data.push(EOT);
        data
    }

    /// LIST range, "file"
    pub(crate) fn list_to(&mut self, first: u16, last: u16) -> R<()> {
        let name = self.file_name()?;
        let text = self.program_text(first, last);
        self.write_to(&name, &text)?;
        Err(Stop::Ready)
    }

    pub(crate) fn save(&mut self) -> R<()> {
        let name = self.program_name()?;
        let mut how = 0;
        if !self.end() {
            self.expect(b',')?;
            how = self.cur();
            self.chrget();
            if !matches!(how, b'A' | b'P') || !self.end() {
                return Err(SYNTAX);
            }
        }
        if how != b'P' && self.protected {
            // The file is already open by then, and stays empty.
            self.write_to(&name, &[EOT])?;
            return Err(ILLEGAL);
        }
        if how == b'A' {
            let text = self.program_text(0, u16::MAX);
            self.write_to(&name, &text)?;
            return Err(Stop::Ready);
        }
        let program = &self.mem.bytes[usize::from(TXTTAB)..usize::from(self.mem.vartab)];
        let mut data = vec![if how == b'P' { 0xFE } else { 0xFF }];
        data.extend(program);
        if how == b'P' {
            encode(&mut data[1..]);
        }
        data.push(EOT);
        self.write_to(&name, &data)
    }

    /// PROCHK
    pub(crate) fn unprotected(&self) -> R<()> {
        if self.protected {
            return Err(ILLEGAL);
        }
        Ok(())
    }

    /// PRODIR: what a protected program may do, but not the user in direct mode.
    pub(crate) fn unprotected_direct(&self) -> R<()> {
        if self.curlin == DIRECT {
            self.unprotected()?;
        }
        Ok(())
    }

    /// Replace the program by the contents of a file.
    pub fn load_program(&mut self, data: &[u8]) -> Result<(), BasicError> {
        self.mem.scratch();
        self.protected = false;
        self.clearc();
        match data.first() {
            Some(&kind @ (0xFE | 0xFF)) => {
                let mut code = data[1..].to_vec();
                if kind == 0xFE {
                    self.protected = true;
                    decode(&mut code);
                }
                self.mem.load_binary(&code)?;
                self.clearc();
                Ok(())
            }
            _ => self.merge_text(data),
        }
    }

    /// Enter the numbered lines of an ASCII file. A LF inside a line belongs to it, and then a CR
    /// behind it does not count. But when there is no CR at all, LF ends the lines.
    fn merge_text(&mut self, data: &[u8]) -> Result<(), BasicError> {
        let text = data.split(|&c| c == EOT).next().unwrap_or_default();
        let mut lines = vec![Vec::new()];
        let only_lf = !text.contains(&13);
        let mut before = 0;
        for &c in text {
            match (before, c) {
                (_, 10) if only_lf => lines.push(Vec::new()),
                (13, 10) | (10, 13) => {
                    // The pair is done: what comes next starts anew.
                    before = 0;
                    continue;
                }
                (_, 13) => lines.push(Vec::new()),
                _ => lines.last_mut().expect("never empty").push(c),
            }
            before = c;
        }
        for line in &lines {
            let start = line.iter().position(|c| !matches!(c, b' ' | 9 | 10));
            let Some(line) = start.map(|i| &line[i..]) else {
                continue;
            };
            if !line[0].is_ascii_digit() {
                return Err(BasicError(66));
            }
            if line.len() > 255 {
                return Err(BasicError::LINE_BUFFER_OVERFLOW);
            }
            self.numbered(line)?;
        }
        Ok(())
    }

    /// ",R" behind a program name keeps files open and runs.
    fn keep_open(&mut self) -> R<bool> {
        if self.end() {
            return Ok(false);
        }
        self.expect(b',')?;
        self.expect(b'R')?;
        if !self.end() {
            return Err(SYNTAX);
        }
        Ok(true)
    }

    /// LOAD "f" and RUN "f"
    pub(crate) fn load_statement(&mut self, run: bool) -> R<()> {
        let data = self.read_program_first()?;
        self.keep_files = data.1;
        self.curlin = DIRECT;
        let loaded = self.load_program(&data.0);
        self.keep_files = false;
        loaded?;
        if run || data.1 {
            self.tp = TXTTAB - 1;
            return Ok(());
        }
        Err(Stop::Ready)
    }

    /// The file is opened before ",R" is looked at.
    fn read_program_first(&mut self) -> R<(Vec<u8>, bool)> {
        let data = self.read_program()?;
        let keep = self.keep_open()?;
        Ok((data, keep))
    }

    pub(crate) fn merge(&mut self) -> R<()> {
        let data = self.read_program()?;
        if !self.end() {
            return Err(SYNTAX);
        }
        if matches!(data.first(), Some(0xFE | 0xFF)) {
            return Err(BAD_MODE);
        }
        self.curlin = DIRECT;
        self.merge_text(&data)?;
        Err(Stop::Ready)
    }

    // ---- CHAIN ----

    pub(crate) fn chain(&mut self) -> R<()> {
        let merge = self.accept(t::MERGE);
        let data = self.read_program()?;
        let mut line = 0;
        let mut all = false;
        let mut delete = None;
        if !self.end() {
            self.expect(b',')?;
            if self.cur() != b',' {
                line = self.getadr()?;
            }
            if !self.end() {
                self.expect(b',')?;
                if self.cur() != t::DELETE {
                    for c in b"ALL" {
                        self.expect(*c)?;
                    }
                    all = true;
                    if !self.end() {
                        self.expect(b',')?;
                        if self.cur() != t::DELETE {
                            return Err(SYNTAX);
                        }
                    }
                }
                if self.accept(t::DELETE) {
                    delete = Some(self.line_range()?);
                }
            }
        }
        if merge && matches!(data.first(), Some(0xFE | 0xFF)) {
            return Err(BAD_MODE);
        }
        let common = if all { None } else { Some(self.common()?) };
        let kept = self.keep(|name, array| match &common {
            None => true,
            Some(c) => c.contains(&(name.to_vec(), array)),
        });
        let (base, base_set, types) = (self.base, self.base_set, self.deftbl);
        let old = self.curlin;
        self.keep_files = true;
        let loaded = match delete {
            Some((first, last)) => self.mem.delete(first, last),
            None => Ok(()),
        }
        .and_then(|()| {
            if merge {
                self.merge_text(&data)
            } else {
                self.load_program(&data)
            }
        });
        self.clearc();
        self.keep_files = false;
        loaded?;
        (self.base, self.base_set) = (base, base_set);
        if merge {
            self.deftbl = types;
        }
        self.restore_kept(kept)?;
        self.tp = TXTTAB - 1;
        if line != 0 {
            // 3.23 reports a missing line with this error, in the old line.
            let Find::Found(a, _) = self.mem.find(line) else {
                self.curlin = old;
                return Err(ILLEGAL);
            };
            self.tp = a - 1;
        }
        Ok(())
    }

    /// CLPSCN: the names in all COMMON statements, and whether they are arrays.
    fn common(&mut self) -> R<Vec<(Vec<u8>, bool)>> {
        let (tp, curlin) = (self.tp, self.curlin);
        let mut found = Vec::new();
        for a in self.mem.lines().collect::<Vec<_>>() {
            self.curlin = self.mem.line_number(a);
            let mut p = a + 4;
            loop {
                p = self.blanks(p);
                if self.mem.byte(p) == t::PFX_XSTMT && self.mem.byte(p + 1) == 0x8B {
                    self.tp = self.blanks(p + 2);
                    while !self.end() {
                        let name: Name = self.name(0)?;
                        let array = self.accept(b'(');
                        if array {
                            if self.cur() != b')' {
                                self.getbyt()?;
                            }
                            self.expect(b')')?;
                        }
                        found.push((name.head(), array));
                        if !self.end() {
                            self.expect(b',')?;
                        }
                    }
                    p = self.tp;
                } else {
                    let rem = matches!(self.mem.byte(p), t::REM);
                    p = self.skip(p, rem).0;
                }
                if self.mem.byte(p) == 0 {
                    break;
                }
                p += 1;
            }
        }
        (self.tp, self.curlin) = (tp, curlin);
        Ok(found)
    }

    fn keep(&self, wanted: impl Fn(&[u8], bool) -> bool) -> Vec<Kept> {
        let mut kept = Vec::new();
        let m = &self.mem;
        let mut a = m.vartab;
        while a < m.strend {
            let array = a >= m.arytab;
            let value = m.after_name(a);
            let ty = m.byte(a);
            let (first, end) = if array {
                let head = 3 + 2 * u16::from(m.byte(value + 2));
                (value + head, value + 2 + m.word(value))
            } else {
                (value, value + u16::from(ty))
            };
            if wanted(&m.bytes[usize::from(a)..usize::from(value)], array) {
                let mut strings = Vec::new();
                if ty == STR {
                    for d in (first..end).step_by(3) {
                        strings.push((usize::from(d - a), m.str_bytes(d).to_vec()));
                    }
                }
                kept.push(Kept {
                    entry: m.bytes[usize::from(a)..usize::from(end)].to_vec(),
                    strings,
                    array,
                });
            }
            a = end;
        }
        kept
    }

    fn restore_kept(&mut self, kept: Vec<Kept>) -> R<()> {
        let mut places = Vec::new();
        for k in kept {
            let at = self.mem.strend;
            let end = usize::from(at) + k.entry.len();
            if end > usize::from(self.mem.fretop) {
                return Err(BasicError::OUT_OF_MEMORY.into());
            }
            self.mem.bytes[usize::from(at)..end].copy_from_slice(&k.entry);
            self.mem.strend = end as u16;
            if !k.array {
                self.mem.arytab = end as u16;
            }
            for (offset, text) in k.strings {
                self.mem.set_desc(at + offset as u16, 0, 0);
                places.push((at + offset as u16, text));
            }
        }
        for (d, text) in places.into_iter().filter(|p| !p.1.is_empty()) {
            let ptr = self.mem.space(text.len() as u8)?;
            self.mem.bytes[usize::from(ptr)..usize::from(ptr) + text.len()].copy_from_slice(&text);
            self.mem.set_desc(d, text.len() as u8, ptr);
        }
        Ok(())
    }

    /// WIDTH #n, w
    pub(crate) fn width_file(&mut self) -> R<()> {
        let n = self.file_number()?;
        self.opened(n)?;
        self.expect(b',')?;
        let w = self.getbyt()?;
        if w == 0 {
            return Err(ILLEGAL);
        }
        self.opened(n)?.column.width = w;
        Ok(())
    }
}

/// A record number: the whole part, from 1 to 32 bits.
fn whole(n: Num) -> Option<u64> {
    let d = n.to_d();
    let e = (d >> 56) as i32 - 128;
    if d >> 55 & 1 != 0 || !(1..=32).contains(&e) {
        return None;
    }
    Some((d & ((1 << 55) - 1) | 1 << 55) >> (56 - e))
}

/// $EXPCN and $LOGP, coefficients of EXP and LOG that double as the keys.
const EXPCN: [u8; 12] = [
    0x07, 0x7C, 0x88, 0x59, 0x74, 0xE0, 0x97, 0x26, 0x77, 0xC4, 0x1D, 0x1E,
];
const LOGP: [u8; 14] = [
    0x04, 0x9A, 0xF7, 0x19, 0x83, 0x24, 0x63, 0x43, 0x83, 0x75, 0xCD, 0x8D, 0x84, 0xA9,
];

/// The two counters of PENCOD and PDECOD, 11 and 13 down to 1.
fn counters() -> impl Iterator<Item = (u8, u8)> {
    (0..).map(|i: usize| (11 - (i % 11) as u8, 13 - (i % 13) as u8))
}

fn encode(program: &mut [u8]) {
    for (b, (cl, ch)) in program.iter_mut().zip(counters()) {
        let x = b.wrapping_sub(ch) ^ EXPCN[usize::from(cl)] ^ LOGP[usize::from(ch)];
        *b = x.wrapping_add(cl);
    }
}

fn decode(program: &mut [u8]) {
    for (b, (cl, ch)) in program.iter_mut().zip(counters()) {
        let x = b.wrapping_sub(cl) ^ LOGP[usize::from(ch)] ^ EXPCN[usize::from(cl)];
        *b = x.wrapping_add(ch);
    }
}
