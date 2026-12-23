//! Character output, PRINT and WRITE. Port of OUTDO, CRDO, PRINT, TABER (GIO86.ASM),
//! PRINUS (BIPRTU.ASM) and WRITE (FIVEO.ASM).

use crate::error::BasicError;
use crate::eval::Val;
use crate::files::Device;
use crate::interp::{Column, Interp, Out, R};
use crate::mbf::{self, Using};
use crate::tokens as t;

/// CLMWID: distance of the comma columns.
const ZONE: u8 = 14;

impl Interp {
    // ---- characters ----

    /// The current output device.
    fn dev(&mut self) -> &mut Column {
        match self.target() {
            Out::Printer => &mut self.printer,
            Out::File(n) => match self.files.iter().position(|f| f.is(n)) {
                Some(i) => &mut self.files[i].column,
                None => &mut self.screen,
            },
            Out::Screen => &mut self.screen,
        }
    }

    /// Files on SCRN: and LPT1: share the column of the device.
    fn target(&mut self) -> Out {
        let Out::File(n) = self.output else {
            return self.output;
        };
        match self.file(n).map(|f| &f.device) {
            Some(Device::Screen) => Out::Screen,
            Some(Device::Printer) => Out::Printer,
            _ => self.output,
        }
    }

    /// OUTDO for each byte. A full line wraps at once.
    pub(crate) fn out(&mut self, s: &[u8]) {
        let to = self.target();
        if let Out::File(n) = to {
            for &c in s {
                self.put_byte(n, c);
            }
            return;
        }
        // CBEEP. Ctrl-Break is seen before the next statement.
        for _ in s.iter().filter(|c| **c == 7 && to == Out::Screen) {
            let _ = self.beep();
        }
        let dev = self.dev();
        for &c in s {
            match c {
                10 | 13 => dev.pos = 0,
                7 | 30 | 31 => {}
                29 => dev.pos = dev.pos.saturating_sub(1),
                9 => dev.pos = (dev.pos / 8 + 1) * 8,
                _ => dev.pos = dev.pos.saturating_add(1),
            }
            if dev.width != 255 && dev.pos >= dev.width {
                dev.pos = 0;
            }
        }
        if to == Out::Printer {
            self.lpt.extend(s);
        } else {
            self.con.write(s);
            if let Some(c) = self.con.column() {
                self.screen.pos = c - 1;
            }
        }
    }

    pub(crate) fn say(&mut self, s: &str) {
        self.out(s.as_bytes());
    }

    /// CRDO
    pub(crate) fn crdo(&mut self) {
        match self.target() {
            Out::File(n) if self.file(n).is_some_and(|f| f.com().is_some()) => {
                let Some(f) = self.file(n) else { return };
                if let Device::Com(com) = &mut f.device {
                    com.newline(&mut f.column.pos);
                }
            }
            Out::File(_) => self.out(&[13, 10]),
            _ => self.out(&[13]),
        }
    }

    /// CRDONZ: a new line unless already at the start of one.
    pub(crate) fn crdonz(&mut self) {
        if self.dev().pos != 0 {
            self.crdo();
        }
    }

    fn spaces(&mut self, n: u8) {
        self.out(&vec![b' '; n.into()]);
    }

    // ---- PRINT ----

    pub(crate) fn lprint(&mut self) -> R<()> {
        self.output = Out::Printer;
        self.print_list()?;
        self.output = Out::Screen;
        Ok(())
    }

    pub(crate) fn print(&mut self) -> R<()> {
        if self.cur() == b'#' {
            return self.to_file(Self::print_list);
        }
        self.print_list()
    }

    fn print_list(&mut self) -> R<()> {
        let width = self.dev().width;
        // PTRWDC: past the last comma column a comma starts a new line.
        let last = (width - width % ZONE).wrapping_sub(ZONE);
        // Does the list end without punctuation?
        let mut open = true;
        loop {
            if self.end() {
                if open {
                    self.crdo();
                }
                return Ok(());
            }
            let c = self.cur();
            open = !matches!(c, b',' | b';' | t::TAB | t::SPC);
            match c {
                t::USING => return self.print_using(),
                b';' => self.chrget(),
                b',' => {
                    self.chrget();
                    let pos = self.dev().pos;
                    if width != 255 && pos >= last {
                        self.crdo();
                    } else {
                        self.spaces(ZONE - pos % ZONE);
                    }
                }
                t::TAB | t::SPC => self.tab(c, width)?,
                _ => match self.formula()? {
                    Val::S(d) => {
                        let s = self.mem.str_bytes(d).to_vec();
                        self.fit(s.len(), width);
                        self.mem.free_str(d);
                        self.out(&s);
                    }
                    Val::N(n) => {
                        let mut s = mbf::fout(n);
                        // The blank after a number is dropped when it would end exactly
                        // at a comma column and a comma follows.
                        let pos = self.dev().pos.wrapping_add(s.len() as u8);
                        let stop = self.cur() == b','
                            && (width == 255 || pos < last)
                            && pos.wrapping_add(1).is_multiple_of(ZONE);
                        if !stop {
                            s.push(b' ');
                        }
                        self.fit(s.len(), width);
                        self.out(&s);
                    }
                },
            }
        }
    }

    /// Start a new line when an item does not fit on this one.
    fn fit(&mut self, len: usize, width: u8) {
        let pos = usize::from(self.dev().pos);
        if width != 255 && pos != 0 && pos + len > usize::from(width) {
            self.crdo();
        }
    }

    /// TABER: TAB( and SPC(.
    fn tab(&mut self, f: u8, width: u8) -> R<()> {
        self.chrget();
        let n = self.getadr()? as i16;
        let mut n = n.max(0) as u16;
        if f == t::TAB {
            n = n.saturating_sub(1);
        }
        if width != 255 {
            n %= u16::from(width);
        }
        self.expect(b')')?;
        let n = n as u8;
        if f == t::SPC {
            self.spaces(n);
            return Ok(());
        }
        let pos = self.dev().pos;
        if n < pos {
            self.crdo();
            self.spaces(n);
        } else {
            self.spaces(n - pos);
        }
        Ok(())
    }

    // ---- PRINT USING ----

    /// PRINUS
    fn print_using(&mut self) -> R<()> {
        self.chrget();
        let v = self.formula()?;
        let d = self.string(v)?;
        self.expect(b';')?;
        let format = self.mem.str_bytes(d).to_vec();
        if format.is_empty() {
            return Err(BasicError::ILLEGAL_CALL.into());
        }
        let mut list = List {
            more: true,
            newline: false,
            printed: false,
        };
        loop {
            list.printed = false;
            if self.using_pass(&format, &mut list)? || !list.more {
                break;
            }
            if !list.printed {
                return Err(BasicError::ILLEGAL_CALL.into());
            }
        }
        if list.newline {
            self.crdo();
        }
        self.mem.free_str(d);
        Ok(())
    }

    /// One pass over the format. True when it met a field but the list has ended.
    fn using_pass(&mut self, f: &[u8], list: &mut List) -> R<bool> {
        let at = |i: usize| f.get(i).copied().unwrap_or(0);
        let mut i = 0;
        while i < f.len() {
            let mut u = Using::default();
            // PLSFIN: a "+" is held back, it may start a numeric field.
            while at(i) == b'+' && i + 1 < f.len() {
                if u.flags != 0 {
                    self.out(b"+");
                }
                u.flags = 8;
                i += 1;
            }
            let c = f[i];
            i += 1;
            let numeric = match c {
                b'#' => {
                    u.left = 1;
                    true
                }
                b'.' if at(i) == b'#' => {
                    i += 1;
                    u.right = 2;
                    true
                }
                b'$' if at(i) == b'$' => {
                    i += 1;
                    u.left = 2;
                    u.flags += 0x10;
                    true
                }
                b'*' if at(i) == b'*' => {
                    i += 1;
                    u.left = 2;
                    u.flags += 0x20;
                    if at(i) == b'$' {
                        i += 1;
                        u.left = 3;
                        u.flags += 0x10;
                    }
                    true
                }
                _ => false,
            };
            if numeric {
                i = scan_number(f, i, &mut u);
                if !list.more {
                    return Ok(true);
                }
                let v = self.formula()?;
                if u.left + u.right > 24 {
                    return Err(BasicError::ILLEGAL_CALL.into());
                }
                let n = self.number(v)?;
                self.out(&mbf::puf(n, u));
                self.next_value(list)?;
                continue;
            }
            if u.flags != 0 {
                self.out(b"+");
            }
            let field = match c {
                b'!' => Some(1),
                b'&' => Some(0),
                b'\\' => {
                    let blanks = f[i..].iter().take_while(|c| **c == b' ').count();
                    let closed = at(i + blanks) == b'\\';
                    if closed {
                        i += blanks + 1;
                    }
                    closed.then_some(blanks + 2)
                }
                _ => None,
            };
            if let Some(size) = field {
                if !list.more {
                    return Ok(true);
                }
                let v = self.formula()?;
                let d = self.string(v)?;
                let mut s = self.mem.str_bytes(d).to_vec();
                self.mem.free_str(d);
                if size != 0 {
                    s.resize(size, b' ');
                }
                self.out(&s);
                self.next_value(list)?;
            } else if c == b'_' && i < f.len() {
                self.out(&[f[i]]);
                i += 1;
            } else {
                self.out(&[c]);
            }
        }
        Ok(false)
    }

    /// FNSTRF: what follows a printed value.
    fn next_value(&mut self, list: &mut List) -> R<()> {
        if self.end() {
            (list.more, list.newline) = (false, true);
            return Ok(());
        }
        list.printed = true;
        if !matches!(self.cur(), b';' | b',') {
            return Err(BasicError::SYNTAX.into());
        }
        self.chrget();
        list.more = !self.end();
        Ok(())
    }

    // ---- WRITE ----

    pub(crate) fn write_statement(&mut self) -> R<()> {
        if self.cur() == b'#' {
            return self.to_file(Self::write_list);
        }
        self.write_list()
    }

    fn write_list(&mut self) -> R<()> {
        while !self.end() {
            match self.formula()? {
                Val::S(d) => {
                    let mut s = vec![b'"'];
                    s.extend(self.mem.str_bytes(d));
                    s.push(b'"');
                    self.mem.free_str(d);
                    self.out(&s);
                }
                Val::N(n) => {
                    let s = mbf::fout(n);
                    self.out(s.strip_prefix(b" ").unwrap_or(&s));
                }
            }
            if self.end() {
                break;
            }
            if !self.accept(b';') {
                self.expect(b',')?;
            }
            self.out(b",");
            if self.end() {
                return Err(BasicError::MISSING_OPERAND.into());
            }
        }
        self.crdo();
        Ok(())
    }

    /// LIST and LLIST of the lines from `first` to `last`.
    pub(crate) fn list_lines(&mut self, first: u16, last: u16) {
        let lines: Vec<u16> = self
            .mem
            .lines()
            .map(|a| self.mem.line_number(a))
            .filter(|n| (first..=last).contains(n))
            .collect();
        for n in lines {
            if self.con.broke() {
                break;
            }
            if let Some(l) = self.listing(n) {
                self.out(&l);
                self.crdo();
            }
            self.dot = n;
        }
    }
}

/// How far PRINT USING got through its values.
struct List {
    more: bool,
    newline: bool,
    printed: bool,
}

/// NUMNUM to ENDNUS: the rest of a numeric field. Returns where it ends.
fn scan_number(f: &[u8], mut i: usize, u: &mut Using) -> usize {
    while u.right == 0 && i < f.len() {
        match f[i] {
            b'#' => u.left += 1,
            b',' => {
                u.left += 1;
                u.flags |= 0x40;
            }
            b'.' => u.right = 1,
            _ => break,
        }
        i += 1;
    }
    if u.right != 0 {
        while f.get(i) == Some(&b'#') {
            u.right += 1;
            i += 1;
        }
    }
    if f[i..].starts_with(b"^^^^") {
        u.flags += 1;
        i += 4;
    }
    if u.flags & 8 != 0 {
        u.left += 1;
        return i;
    }
    match f.get(i) {
        Some(b'-') => u.flags += 4,
        Some(b'+') => u.flags += 12,
        _ => return i,
    }
    i + 1
}
