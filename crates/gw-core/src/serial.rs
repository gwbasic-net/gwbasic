//! The serial ports, COM1: and COM2:. Port of GIOCOM.ASM. What 3.23 does differently, and the
//! machine's part, INICOM to TRMCOM, which is not in the source, follow recordings of 3.23.

use crate::error::BasicError;
use crate::interp::{Interp, Stop, R};

/// "Bad file name"
const BAD_NAME: BasicError = BasicError(64);
/// Bytes the port keeps until the program reads them.
const QUEUE: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parity {
    None,
    Odd,
    Even,
    /// The parity bit is always 1.
    Mark,
    /// Always 0
    Space,
}

/// What the text behind OPEN "COM1: says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub baud: u32,
    pub parity: Parity,
    /// 5 to 8
    pub data: u8,
    /// Half stop bits: 2, 3 or 4.
    pub half_stops: u8,
    /// RS leaves Request To Send off.
    pub rts: bool,
    /// Milliseconds to wait for Clear To Send, Data Set Ready and Carrier Detect. 0: they do
    /// not matter.
    pub cts: u16,
    pub dsr: u16,
    pub cd: u16,
}

/// Why a port did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineError {
    /// There is no such port.
    Missing,
    /// CTS, DSR or CD did not come, or nothing can be sent.
    Timeout,
    Broken,
}

impl From<LineError> for BasicError {
    fn from(e: LineError) -> Self {
        BasicError(match e {
            LineError::Missing => 68,
            LineError::Timeout => 24,
            LineError::Broken => 57,
        })
    }
}
impl From<LineError> for Stop {
    fn from(e: LineError) -> Self {
        Stop::Error(e.into())
    }
}

/// An open port. Dropping it sends what is left and closes it.
pub trait Port {
    /// Bytes that have come in and were not read.
    fn waiting(&mut self) -> usize;
    fn read(&mut self) -> Option<u8>;
    /// All bytes that have ever come in.
    fn received(&mut self) -> u64;
    fn write(&mut self, bytes: &[u8]) -> Result<(), LineError>;
    /// Sleep until something comes in, or for a moment.
    fn wait(&mut self);
}

/// The host's ports.
pub trait Ports {
    /// `number` is 1 or 2.
    fn open(&mut self, number: u8, settings: &Settings) -> Result<Box<dyn Port>, LineError>;
}

/// No ports at all.
pub struct NoPorts;

impl Ports for NoPorts {
    fn open(&mut self, _: u8, _: &Settings) -> Result<Box<dyn Port>, LineError> {
        Err(LineError::Missing)
    }
}

/// A port that is open as a file.
pub(crate) struct Com {
    pub number: u8,
    pub port: Box<dyn Port>,
    how: How,
    /// What PRINT# has written and `send` will send.
    out: Vec<u8>,
    /// For ON COM: the bytes that had come in at the last look.
    seen: u64,
}

/// BIN, ASC and LF. Without BIN and ASC, input is as with BIN and output nearly as with ASC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct How {
    binary: bool,
    text: bool,
    feed: bool,
}

impl Com {
    pub fn new(number: u8, port: Box<dyn Port>, how: How) -> Self {
        Com {
            number,
            port,
            how,
            out: Vec::new(),
            seen: 0,
        }
    }

    /// ASC: Ctrl-Z is the end of the input, and goes out before the port is closed.
    pub fn is_text(&self) -> bool {
        self.how.text
    }

    /// COMSOT: a byte for PRINT#. `pos` is the column, which BIN does not count.
    pub fn put(&mut self, c: u8, pos: &mut u8, width: u8) {
        if !self.how.binary {
            if c >= b' ' {
                if width != 255 && *pos >= width {
                    // 3.23 has a LF here even without the option, and two with it.
                    self.newline(pos);
                    self.out.push(10);
                }
                *pos = pos.wrapping_add(1);
            } else if c == 13 {
                *pos = 0;
            }
        }
        self.out.push(c);
        if c == 13 && self.how.feed {
            self.out.push(10);
        }
    }

    /// The end of a line: CR, with LF for BIN and LF.
    pub fn newline(&mut self, pos: &mut u8) {
        *pos = 0;
        self.out.push(13);
        if self.how.binary || self.how.feed {
            self.out.push(10);
        }
    }

    pub fn send(&mut self) -> Result<(), LineError> {
        if self.out.is_empty() {
            return Ok(());
        }
        self.port.write(&std::mem::take(&mut self.out))
    }

    /// LOC
    pub fn waiting(&mut self) -> usize {
        self.port.waiting().min(QUEUE - 1)
    }

    /// LOF: the room for more.
    pub fn room(&mut self) -> usize {
        match self.waiting() {
            n if n == QUEUE - 1 => 0,
            n => QUEUE - n,
        }
    }

    /// How many bytes came in since the last call.
    pub fn news(&mut self) -> u64 {
        let all = self.port.received();
        all - std::mem::replace(&mut self.seen, all)
    }
}

/// The options' characters, without blanks and in capitals. GETPRM
struct Text<'a>(&'a [u8]);

impl Text<'_> {
    /// The next character, and 0 at the end.
    fn cur(&self) -> u8 {
        self.0.first().map_or(0, u8::to_ascii_uppercase)
    }
    fn next(&mut self) -> u8 {
        let c = self.cur();
        self.0 = self.0.get(1..).unwrap_or_default();
        c
    }
    fn accept(&mut self, c: u8) -> bool {
        let yes = self.cur() == c;
        if yes {
            self.next();
        }
        yes
    }
    fn expect(&mut self, c: u8) -> Result<(), BasicError> {
        if self.accept(c) {
            Ok(())
        } else {
            Err(BAD_NAME)
        }
    }
    /// VALGET: up to 5 digits. What is above 65535 wraps.
    fn number(&mut self) -> Result<u16, BasicError> {
        let mut n = 0u16;
        for _ in 0..6 {
            if !self.cur().is_ascii_digit() {
                return Ok(n);
            }
            n = n.wrapping_mul(10).wrapping_add((self.next() - b'0').into());
        }
        Err(BAD_NAME)
    }
}

/// PCOMOP: speed, parity, data, stop, then the other options in any order.
pub(crate) fn options(text: &str) -> Result<(Settings, How), BasicError> {
    let bytes: Vec<u8> = text.bytes().filter(|c| *c != b' ').collect();
    let mut t = Text(&bytes);
    let mut s = Settings {
        baud: 300,
        parity: Parity::Even,
        data: 7,
        half_stops: 0,
        rts: true,
        cts: 1000,
        dsr: 1000,
        cd: 0,
    };
    let mut how = How::default();
    let mut cts = None;
    if t.cur() != b',' && t.cur() != 0 {
        s.baud = t.number()?.into();
    }
    // An empty place between commas is the default, but nothing behind the last is an error.
    let mut place = 0;
    while t.cur() != 0 {
        t.expect(b',')?;
        place += 1;
        if t.cur() == b',' && place <= 3 {
            continue;
        }
        match place {
            1 => {
                s.parity = match t.next() {
                    b'N' => Parity::None,
                    b'O' => Parity::Odd,
                    b'E' => Parity::Even,
                    b'M' => Parity::Mark,
                    b'S' => Parity::Space,
                    _ => return Err(BAD_NAME),
                }
            }
            2 => {
                s.data = match t.next() {
                    c @ b'5'..=b'8' => c - b'0',
                    _ => return Err(BAD_NAME),
                }
            }
            3 => {
                s.half_stops = match t.next() {
                    b'1' if t.accept(b'.') => {
                        t.expect(b'5')?;
                        3
                    }
                    b'1' => 2,
                    b'2' => 4,
                    _ => return Err(BAD_NAME),
                }
            }
            _ => match (t.next(), t.next()) {
                (b'R', b'S') => s.rts = false,
                (b'C', b'S') => cts = Some(t.number()?),
                (b'D', b'S') => s.dsr = t.number()?,
                (b'C', b'D') => s.cd = t.number()?,
                (b'L', b'F') => how.feed = true,
                // Only makes parity errors known, which the host hides.
                (b'P', b'E') => {}
                (b'B', b'I') => {
                    t.expect(b'N')?;
                    how.binary = true;
                }
                (b'A', b'S') => {
                    t.expect(b'C')?;
                    how.text = true;
                }
                _ => return Err(BAD_NAME),
            },
        }
    }
    const SPEEDS: [u32; 11] = [75, 110, 150, 300, 600, 1200, 1800, 2400, 4800, 9600, 19200];
    if !SPEEDS.contains(&s.baud)
        || (s.data == 8 && s.parity != Parity::None)
        || (how.binary && how.text)
    {
        return Err(BAD_NAME);
    }
    s.cts = cts.unwrap_or(if s.rts { 1000 } else { 0 });
    if s.half_stops == 0 {
        s.half_stops = match (s.baud, s.data) {
            (111.., _) => 2,
            (_, 5) => 3,
            _ => 4,
        };
    }
    Ok((s, how))
}

impl Interp {
    /// COMOPN. `n` is 1 or 2.
    pub(crate) fn open_com(&mut self, n: u8, text: &str) -> R<Com> {
        if self.files.iter().any(|f| f.com_number() == Some(n)) {
            return Err(BasicError(55).into());
        }
        let (settings, how) = options(text)?;
        Ok(Com::new(n, self.ports.open(n, &settings)?, how))
    }

    /// COMSIN: wait for a byte. Ctrl-Break ends that. None is the end of the input.
    pub(crate) fn com_byte(&mut self, file: u8) -> R<Option<u8>> {
        loop {
            let com = self.opened(file)?.com().ok_or(BasicError::BAD_FILE_MODE)?;
            if let Some(c) = com.port.read() {
                return Ok(Some(c).filter(|c| *c != 26 || !com.is_text()));
            }
            com.port.wait();
            if self.con.broke() {
                return Err(Stop::Break);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let (s, how) = options("").unwrap();
        assert_eq!((s.baud, s.parity, s.data), (300, Parity::Even, 7));
        assert_eq!((s.half_stops, s.rts), (2, true));
        assert_eq!((s.cts, s.dsr, s.cd), (1000, 1000, 0));
        assert_eq!(how, How::default());
    }

    #[test]
    fn stop_bits_and_signals() {
        let get = |t| options(t).unwrap().0;
        assert_eq!(get("110").half_stops, 4);
        assert_eq!(get("110,N,5").half_stops, 3);
        assert_eq!(get("110,N,8,1").half_stops, 2);
        assert_eq!(get("9600,N,8,,RS").cts, 0);
        assert_eq!(get("9600,N,8,,RS,CS70").cts, 70);
        assert_eq!(get("9600,N,8,,DS,CD5").dsr, 0);
        assert_eq!(get("9600,N,8,,DS,CD5").cd, 5);
    }
}
