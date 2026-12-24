//! Statements for hardware that is not there, and those that ask the operating system.
//! The answers are those of 3.23 on a PC without a light pen, joystick, modem or cassette.

use crate::error::BasicError;
use crate::eval::Val;
use crate::interp::{Interp, Stop, R};
use crate::mbf::Num;
use crate::tokens as t;
use crate::vars::STR;

const SYNTAX: Stop = Stop::Error(BasicError::SYNTAX);
const ILLEGAL: Stop = Stop::Error(BasicError::ILLEGAL_CALL);
const TYPE: Stop = Stop::Error(BasicError::TYPE_MISMATCH);
/// "Bad file name"
const BAD_NAME: Stop = Stop::Error(BasicError(64));
/// "Permission Denied"
const DENIED: Stop = Stop::Error(BasicError(70));

impl Interp {
    /// "Illegal function call" for what needs a real PC. Without ON ERROR it says why.
    pub(crate) fn needs_pc(&mut self, what: &str) -> Stop {
        if self.onelin == 0 {
            self.say(&format!("{what} needs the hardware of a PC"));
            self.crdo();
        }
        ILLEGAL
    }

    /// OUT port, byte and WAIT port, mask [, invert]
    pub(crate) fn port_statement(&mut self, wait: bool) -> R<()> {
        let port = self.getadr()?;
        self.expect(b',')?;
        let byte = self.getbyt()?;
        if wait && self.accept(b',') {
            self.getbyt()?;
        }
        if !self.end() {
            return Err(SYNTAX);
        }
        if !wait && self.ega_port(port, byte) {
            return Ok(());
        }
        Err(self.needs_pc(if wait { "WAIT" } else { "OUT" }))
    }

    /// The two registers of an EGA that programs need to get at its planes with POKE, BLOAD
    /// and BSAVE. In SCREEN 7 to 9 only.
    fn ega_port(&mut self, port: u16, byte: u8) -> bool {
        let Some(c) = self.con.canvas().filter(|c| c.is_ega()) else {
            return false;
        };
        match (port, self.ega_index) {
            (0x3C4, _) => self.ega_index.0 = byte,
            (0x3CE, _) => self.ega_index.1 = byte,
            (0x3C5, (2, _)) => c.write_planes = byte & 15,
            (0x3CF, (_, 4)) => c.read_plane = byte & 3,
            _ => return false,
        }
        true
    }

    /// INP of the same.
    fn ega_value(&mut self, port: u16) -> Option<u8> {
        let c = self.con.canvas().filter(|c| c.is_ega())?;
        match (port, self.ega_index) {
            (0x3C4, (i, _)) | (0x3CE, (_, i)) => Some(i),
            (0x3C5, (2, _)) => Some(c.write_planes),
            (0x3CF, (_, 4)) => Some(c.read_plane),
            _ => None,
        }
    }

    /// CALL variable [(variable, ...)]
    pub(crate) fn call(&mut self) -> R<()> {
        self.unprotected_direct()?;
        if !self.cur().is_ascii_uppercase() {
            return Err(SYNTAX);
        }
        if self.ptrget()?.ty == STR {
            return Err(TYPE);
        }
        Err(self.needs_pc("CALL"))
    }

    /// The digit of USR0 to USR9, which can be left out.
    fn usr_number(&mut self) {
        self.chrget();
        if (t::ONECON..=t::ONECON + 9).contains(&self.cur()) {
            self.chrget();
        }
    }

    /// DEF USR[n] = address
    pub(crate) fn def_usr(&mut self) -> R<()> {
        self.usr_number();
        self.expect(t::EQUL)?;
        self.getadr()?;
        Ok(())
    }

    /// USR[n](x)
    pub(crate) fn usr(&mut self) -> R<Val> {
        self.unprotected_direct()?;
        self.usr_number();
        self.parens()?;
        Err(self.needs_pc("USR"))
    }

    /// MOTOR [n]
    pub(crate) fn motor(&mut self) -> R<()> {
        if !self.end() {
            self.getbyt()?;
        }
        Ok(())
    }

    /// INP(port), PEN(n), STICK(n) and STRIG(n)
    pub(crate) fn device_function(&mut self, f: u8, v: Val) -> R<Num> {
        if f == 0x90 {
            let port = self.address(v)?;
            return match self.ega_value(port) {
                Some(n) => Ok(Num::Int(n.into())),
                None => Err(self.needs_pc("INP")),
            };
        }
        let n = self.byte_of(v)?;
        let most = match f {
            0xA0 => 9,
            0xA1 => 3,
            _ => 7,
        };
        if n > most {
            return Err(ILLEGAL);
        }
        // The rows and columns of a pen that was never used are 1.
        Ok(Num::Int((f == 0xA0 && n >= 6).into()))
    }

    /// PCOPY from, to
    pub(crate) fn pcopy(&mut self) -> R<()> {
        let from = self.getbyt()?;
        self.expect(b',')?;
        let to = self.getbyt()?;
        if !self.end() {
            return Err(SYNTAX);
        }
        let pages = crate::canvas::pages(self.graphics.mode, self.screen.width);
        if from >= pages || to >= pages {
            return Err(ILLEGAL);
        }
        if from != to {
            self.con.copy_page(from, to);
        }
        Ok(())
    }

    /// LOCK and UNLOCK, which fail as they do without DOS's SHARE.
    pub(crate) fn lock(&mut self) -> R<()> {
        let n = self.file_number()?;
        self.opened(n)?;
        Err(DENIED)
    }

    /// IOCTL [#]n, string: no device here takes any.
    pub(crate) fn ioctl(&mut self) -> R<()> {
        let n = self.file_number()?;
        self.opened(n)?;
        Err(ILLEGAL)
    }

    /// ERDEV and ERDEV$, IOCTL$([#]n) and ENVIRON$(name or number)
    pub(crate) fn system_value(&mut self, word: u8) -> R<Val> {
        self.chrget();
        let text = self.accept(b'$');
        match word {
            0x95 if text => self.text(b""),
            0x95 => Ok(Val::N(Num::Int(0))),
            _ if !text => Err(SYNTAX),
            0x96 => {
                self.expect(b'(')?;
                self.ioctl()?;
                Err(ILLEGAL)
            }
            _ => match self.parens()? {
                Val::S(d) => {
                    let name = self.mem.str_bytes(d).to_vec();
                    self.mem.free_str(d);
                    if name.is_empty() || name.contains(&b'=') {
                        return Err(ILLEGAL);
                    }
                    let found = self.environment.iter().find_map(|v| {
                        let rest = v.strip_prefix(&name[..])?;
                        rest.strip_prefix(b"=")
                    });
                    let value = found.unwrap_or_default().to_vec();
                    self.text(&value)
                }
                v => {
                    let n = usize::from(self.byte_of(v)?);
                    let i = n.checked_sub(1).ok_or(ILLEGAL)?;
                    let entry = self.environment.get(i).cloned().unwrap_or_default();
                    self.text(&entry)
                }
            },
        }
    }

    /// ENVIRON "name=value". Without a value, or with ";", the name goes.
    pub(crate) fn environ(&mut self) -> R<()> {
        let v = self.formula()?;
        let d = self.string(v)?;
        let text = self.mem.str_bytes(d).to_vec();
        self.mem.free_str(d);
        let at = text.iter().position(|c| *c == b'=').ok_or(ILLEGAL)?;
        if at == 0 {
            return Err(ILLEGAL);
        }
        let name = &text[..=at];
        self.environment.retain(|v| !v.starts_with(name));
        if !matches!(&text[at + 1..], b"" | b";") {
            self.environment.push(text);
        }
        Ok(())
    }

    /// SHELL [command]
    pub(crate) fn shell(&mut self) -> R<()> {
        let mut command = Vec::new();
        if !self.end() {
            let v = self.formula()?;
            let d = self.string(v)?;
            command = self.mem.str_bytes(d).to_vec();
            self.mem.free_str(d);
        }
        let command: String = command.iter().map(|&b| char::from(b)).collect();
        let interactive = command.trim().is_empty();
        self.con.flush();
        if interactive {
            self.con.suspend(true);
        }
        let shown = self.fs.shell(command.trim(), &self.environment);
        if interactive {
            self.con.suspend(false);
        }
        let shown = shown.map_err(|_| ILLEGAL)?;
        if !shown.is_empty() {
            let mut lines = shown.split(|b| *b == b'\n').peekable();
            while let Some(line) = lines.next() {
                let line: Vec<u8> = line.iter().copied().filter(|b| *b != b'\r').collect();
                self.out(&line);
                if lines.peek().is_some() {
                    self.crdo();
                }
            }
        }
        Ok(())
    }

    /// WIDTH device, columns
    pub(crate) fn width_device(&mut self) -> R<()> {
        let v = self.formula()?;
        let d = self.string(v)?;
        let name = self.mem.str_bytes(d).to_ascii_uppercase();
        self.mem.free_str(d);
        self.expect(b',')?;
        let n = self.getbyt()?;
        if !self.end() {
            return Err(SYNTAX);
        }
        match &name[..] {
            b"SCRN:" => self.set_columns(n),
            b"LPT1:" | b"LPT2:" | b"LPT3:" => {
                self.printer.width = n.max(1);
                Ok(())
            }
            // For the next OPEN
            b"COM1:" | b"COM2:" => {
                self.com_width[usize::from(name[3] - b'1')] = n;
                Ok(())
            }
            b"KYBD:" => Err(ILLEGAL),
            _ => Err(BAD_NAME),
        }
    }
}
