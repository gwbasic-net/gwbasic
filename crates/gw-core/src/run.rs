//! Statements. Port of the statement routines in GWMAIN.ASM, GWEVAL.ASM, BIMISC.ASM,
//! NEXT86.ASM and FIVEO.ASM. Each function names its label where it differs.

use crate::error::BasicError;
use crate::eval::{Val, Var};
use crate::interp::{Auto, Frame, Interp, Out, Stop, DIRECT, R};
use crate::io::{Ask, DateTime, Typed};
use crate::mbf::{self, Ev, Num};
use crate::program::{Find, TXTTAB};
use crate::tokens as t;
use crate::vars::{Name, BUF, DBL, INT, SNG, STR};

const SYNTAX: Stop = Stop::Error(BasicError::SYNTAX);
const ILLEGAL: Stop = Stop::Error(BasicError::ILLEGAL_CALL);

/// Largest line number a range can end with.
const LAST: u16 = 65530;

impl Interp {
    /// GONE: execute the statement at the text pointer.
    pub(crate) fn statement(&mut self) -> R<()> {
        let c = self.cur();
        if self.end() {
            return Ok(());
        }
        if c.is_ascii_uppercase() {
            return self.let_();
        }
        let word = self.mem.byte(self.tp + 1);
        let switch = match c {
            t::KEY => self.mem.byte(self.after(self.tp)) == b'(',
            t::PFX_FUN => matches!(word, 0xA0 | 0xA2),
            // PLAY can also be music.
            t::PFX_XSTMT if word == 0x93 => {
                let p = self.after(self.tp);
                matches!(self.mem.byte(p), t::ON | t::OFF | t::STOP)
            }
            t::PFX_XSTMT => matches!(word, 0x90 | 0x94),
            _ => false,
        };
        if switch {
            return self.event_switch();
        }
        if c == t::PFX_XSTMT {
            return self.word_statement();
        }
        if c == t::PFX_FUN {
            return self.mid();
        }
        if c < t::END {
            return Err(SYNTAX);
        }
        self.chrget();
        match c {
            t::END => self.end_statement(),
            t::FOR => self.for_(),
            t::NEXT => self.next(None),
            t::DATA => {
                self.tp = self.skip(self.tp, false).0;
                Ok(())
            }
            t::REM | t::ELSE => {
                self.tp = self.skip(self.tp, true).0;
                Ok(())
            }
            t::INPUT => self.input(),
            t::DIM => self.each(|i| i.dim()),
            t::READ => self.read(),
            t::LET => self.let_(),
            t::GOTO => self.goto_statement(),
            t::RUN => self.run_statement(),
            t::IF => self.if_(),
            t::RESTORE => self.restore(),
            t::GOSUB => self.gosub(),
            t::RETURN => self.return_(),
            t::STOP => {
                if self.end() {
                    self.savtxt = self.tp;
                    return Err(Stop::Break);
                }
                Ok(())
            }
            t::PRINT => self.print(),
            t::LPRINT => self.lprint(),
            t::CLEAR => self.clear(),
            t::LIST | t::LLIST => {
                let (first, last) = self.line_range()?;
                self.unprotected()?;
                if self.accept(b',') {
                    return self.list_to(first, last.unwrap_or(LAST));
                }
                if c == t::LLIST {
                    self.output = Out::Printer;
                }
                self.con.set_listing(true);
                self.list_lines(first, last.unwrap_or(LAST));
                self.con.set_listing(false);
                self.output = Out::Screen;
                Err(Stop::Ready)
            }
            t::NEW => {
                if self.end() {
                    self.mem.scratch();
                    self.protected = false;
                    self.trace = false;
                    self.clearc();
                    return Err(Stop::Ready);
                }
                Ok(())
            }
            t::ON => self.on(),
            t::DEF => self.def(),
            t::POKE => {
                let a = self.getadr()?;
                self.unprotected_direct()?;
                self.expect(b',')?;
                let v = self.getbyt()?;
                self.poke(self.segment, a, v);
                Ok(())
            }
            t::CONT => self.cont(),
            t::WIDTH => self.width(),
            t::TRON | t::TROFF => {
                self.trace = c == t::TRON;
                Ok(())
            }
            t::SWAP => self.swap(),
            t::ERASE => self.each(|i| i.erase_one()),
            t::EDIT => {
                let n = self.linspc();
                if !self.end() {
                    return Err(ILLEGAL);
                }
                self.dot = n;
                if !matches!(self.mem.find(n), Find::Found(..)) {
                    return Err(BasicError::UNDEFINED_LINE.into());
                }
                if self.protected {
                    // The number is out before BUFLIN refuses the rest.
                    self.say(&format!("{n} "));
                    return Err(ILLEGAL);
                }
                self.edit = Some((n, 0));
                Err(Stop::Main)
            }
            t::ERROR => {
                let n = self.getbyt()?;
                match n {
                    _ if !self.end() => Ok(()),
                    0 => Err(ILLEGAL),
                    n => Err(BasicError(n).into()),
                }
            }
            t::RESUME => self.resume(),
            t::DELETE => {
                let (first, last) = self.line_range()?;
                if !self.end() {
                    return Err(SYNTAX);
                }
                self.mem.delete(first, last)?;
                self.clearc();
                Err(Stop::Ready)
            }
            t::AUTO => self.auto_statement(),
            t::RENUM => self.renum(),
            t::DEFSTR => self.deftype(STR),
            t::DEFINT => self.deftype(INT),
            t::DEFSNG => self.deftype(SNG),
            t::DEFDBL => self.deftype(DBL),
            t::LINE if self.cur() == t::INPUT => self.line_input(),
            t::WHILE => self.while_(),
            t::WEND => self.wend(),
            t::WRITE => self.write_statement(),
            t::OPTION => self.option(),
            t::RANDOMIZE => self.randomize(),
            t::CLS => self.cls(),
            t::COLOR => self.color(),
            t::SCREEN => self.screen_statement(),
            t::BEEP => self.beep(),
            t::SOUND => self.sound_statement(),
            t::LOCATE => self.locate(),
            t::KEY => self.key_statement(),
            t::OPEN => self.open(),
            t::CLOSE => self.close(),
            t::LOAD => self.load_statement(false),
            t::MERGE => self.merge(),
            t::SAVE => self.save(),
            t::LINE => self.line(),
            t::PSET | t::PRESET => self.pset(c == t::PRESET),
            t::BSAVE => self.bsave(),
            t::BLOAD => self.bload(),
            t::WAIT | t::OUT => self.port_statement(c == t::WAIT),
            t::CALL => self.call(),
            t::MOTOR => self.motor(),
            _ => Err(SYNTAX),
        }
    }

    /// Statements stored as FEh and a number.
    fn word_statement(&mut self) -> R<()> {
        let s = self.mem.byte(self.tp + 1);
        self.chrget();
        match s {
            // SYSTEM
            0x83 if self.end() => Err(Stop::Exit),
            0x83 => Ok(()),
            0x81 => self.files_statement(),
            0x82 => self.field(),
            0x84 => self.name_statement(),
            0x85 | 0x86 => self.lset(s == 0x86),
            0x87 => self.kill(),
            0x88 | 0x89 if !matches!(self.cur(), b'(' | b'@') => self.get_put(s == 0x88),
            0x88 | 0x89 => self.get_put_graphics(s == 0x88),
            0x8F => self.paint(),
            0x91 => self.circle(),
            0x92 => self.draw(),
            0x9C if self.accept(t::PRINT) => self.view_print(),
            0x9C => self.view(),
            0x9D => self.window(),
            0x9F => self.palette(),
            0x8A => {
                self.close_all();
                Ok(())
            }
            // COMMON only means something to CHAIN.
            0x8B => {
                self.tp = self.skip(self.tp, false).0;
                Ok(())
            }
            0x8C => self.chain(),
            0x93 => self.play(),
            0x97..=0x99 => self.directory(s),
            0x8D | 0x8E => self.set_clock(s == 0x8D),
            0x96 => self.ioctl(),
            0x9A => self.shell(),
            0x9B => self.environ(),
            0xA0 if self.end() => Ok(()),
            // LCOPY did something once.
            0xA0 => self.getbyt().map(|_| ()),
            0xA1 => self.call(),
            0xA5 => self.pcopy(),
            0xA7 | 0xA8 => self.lock(),
            _ => Err(SYNTAX),
        }
    }

    /// A comma-separated list of variables.
    pub(crate) fn each(&mut self, f: impl Fn(&mut Self) -> R<()>) -> R<()> {
        loop {
            f(self)?;
            if !self.accept(b',') {
                return Ok(());
            }
        }
    }

    fn let_(&mut self) -> R<()> {
        let v = self.ptrget()?;
        self.expect(t::EQUL)?;
        let val = self.formula()?;
        self.assign(v, val)
    }

    /// LHSMID
    fn mid(&mut self) -> R<()> {
        if self.mem.byte(self.tp + 1) != 0x83 {
            return Err(SYNTAX);
        }
        self.chrget();
        self.expect(b'(')?;
        let v = self.ptrget()?;
        if v.ty != STR {
            return Err(BasicError::TYPE_MISMATCH.into());
        }
        let (_, ptr) = self.mem.desc(v.addr);
        if ptr <= self.mem.strend && ptr > TXTTAB {
            // A literal in the program must not be changed.
            let (len, ptr) = self.mem.copy_str(v.addr)?;
            self.mem.set_desc(v.addr, len, ptr);
        }
        self.expect(b',')?;
        let from = self.getbyt()?;
        if from == 0 {
            return Err(ILLEGAL);
        }
        let count = self.midrst()?;
        self.expect(t::EQUL)?;
        let val = self.formula()?;
        let d = self.string(val)?;
        let (rlen, rptr) = self.mem.free_str(d);
        if count == 0 {
            return Ok(());
        }
        let (len, ptr) = self.mem.desc(v.addr);
        if from > len {
            return Err(ILLEGAL);
        }
        let n = count.min(len - from + 1).min(rlen);
        // Byte by byte upwards, which matters when both sides are the same string.
        for i in 0..u16::from(n) {
            let c = self.mem.byte(rptr + i);
            self.mem.bytes[usize::from(ptr + u16::from(from) - 1 + i)] = c;
        }
        Ok(())
    }

    // ---- ending and jumping ----

    fn end_statement(&mut self) -> R<()> {
        if self.end() {
            self.handling = false;
            self.savtxt = self.tp;
            self.close_all();
            return Err(Stop::End);
        }
        Ok(())
    }

    fn goto_statement(&mut self) -> R<()> {
        let n = self.line_number().ok_or(SYNTAX)?;
        self.goto(n)
    }

    fn run_statement(&mut self) -> R<()> {
        if !self.end() && self.cur() != t::LINCON {
            return self.load_statement(true);
        }
        self.clearc();
        if self.end() {
            self.tp = TXTTAB - 1;
            return Ok(());
        }
        self.goto_statement()
    }

    fn gosub(&mut self) -> R<()> {
        self.getstk(3)?;
        let n = self.line_number().ok_or(SYNTAX)?;
        let (line, text) = (self.curlin, self.tp);
        self.goto(n)?;
        self.frames.push(Frame::Gosub {
            line,
            text,
            trap: None,
        });
        Ok(())
    }

    fn return_(&mut self) -> R<()> {
        while let Some(f) = self.frames.pop() {
            if let Frame::Gosub { line, text, trap } = f {
                if let Some(n) = trap {
                    self.events.returned(n);
                }
                if !self.end() {
                    return self.goto_statement();
                }
                self.curlin = line;
                self.tp = self.skip(text, false).0;
                return Ok(());
            }
        }
        Err(BasicError::RETURN_WITHOUT_GOSUB.into())
    }

    fn if_(&mut self) -> R<()> {
        let v = self.formula()?;
        self.accept(b',');
        if !matches!(self.cur(), t::GOTO | t::THEN) {
            return Err(SYNTAX);
        }
        if self.number(v)?.sign() == 0 {
            // FALSIF: find the ELSE that belongs to this IF.
            let mut depth = 1;
            while depth > 0 {
                let (p, ifs) = self.skip(self.tp, false);
                self.tp = p;
                if self.cur() == 0 {
                    return Ok(());
                }
                depth += ifs;
                self.chrget();
                if self.cur() == t::ELSE {
                    depth -= 1;
                }
            }
        }
        // DOCOND
        self.chrget();
        if self.cur() == t::LINCON {
            return self.goto_statement();
        }
        self.statement()
    }

    fn on(&mut self) -> R<()> {
        if self.accept(t::ERROR) {
            self.expect(t::GOTO)?;
            let n = self.line_number().unwrap_or(0);
            if n != 0 {
                let Find::Found(a, _) = self.mem.find(n) else {
                    return Err(BasicError::UNDEFINED_LINE.into());
                };
                self.onelin = a;
                return Ok(());
            }
            self.onelin = 0;
            if self.handling {
                return Err(Stop::Again(BasicError(self.errflg)));
            }
            return Ok(());
        }
        if self.on_event()? {
            return Ok(());
        }
        let mut n = self.getbyt()?;
        let sub = self.cur() == t::GOSUB;
        if !sub && self.cur() != t::GOTO {
            return Err(SYNTAX);
        }
        self.chrget();
        loop {
            n = n.wrapping_sub(1);
            if n == 0 {
                return if sub {
                    self.gosub()
                } else {
                    self.goto_statement()
                };
            }
            self.line_number();
            if !self.accept(b',') {
                return Ok(());
            }
        }
    }

    fn resume(&mut self) -> R<()> {
        if !self.handling {
            // 3.23 also switches error trapping off here.
            self.onelin = 0;
            return Err(BasicError::RESUME_WITHOUT_ERROR.into());
        }
        self.errflg = 0;
        let next = self.accept(t::NEXT);
        let line = if next { None } else { self.line_number() };
        if !self.end() {
            return Ok(());
        }
        if let Some(n) = line.filter(|&n| n != 0) {
            self.goto(n)?;
            self.handling = false;
            return Ok(());
        }
        self.handling = false;
        self.curlin = self.errlin;
        self.tp = self.errtxt;
        if next {
            let start = self.tp + if self.cur() == 0 { 5 } else { 1 };
            self.tp = self.skip(start, false).0;
        }
        Ok(())
    }

    // ---- loops ----

    /// SCNCNT: find the NEXT or WEND that closes a loop starting at the text pointer.
    /// Returns the address behind it and its line.
    fn scan_loop(&mut self, open: u8, close: u8, missing: BasicError) -> R<(u16, u16)> {
        let mut p = self.tp;
        let mut line = self.curlin;
        let mut depth = 1;
        loop {
            // To the end of the statement, or to THEN or ELSE.
            loop {
                match self.mem.byte(p) {
                    0 | b':' | t::THEN | t::ELSE => break,
                    b'"' => {
                        p += 1;
                        while !matches!(self.mem.byte(p), 0 | b'"') {
                            p += 1;
                        }
                        if self.mem.byte(p) == b'"' {
                            p += 1;
                        }
                    }
                    _ => p = self.after(p),
                }
            }
            if self.mem.byte(p) == 0 {
                if self.mem.word(p + 1) == 0 || self.curlin == DIRECT && p < TXTTAB - 1 {
                    return Err(missing.into());
                }
                line = self.mem.word(p + 3);
                p += 4;
            }
            p = self.blanks(p + 1);
            let c = self.mem.byte(p);
            if c == t::REM || c == t::DATA {
                p = self.skip(p, c == t::REM).0;
            } else if c == open {
                depth += 1;
                p = self.after(p);
            } else if c == close {
                depth -= 1;
                p = self.after(p);
                if depth == 0 {
                    return Ok((p, line));
                }
                if close == t::NEXT && !self.is_end(p) {
                    // DECNXT: each further name closes another loop.
                    let old = (self.tp, self.curlin);
                    (self.tp, self.curlin) = (p, line);
                    loop {
                        self.ptrget()?;
                        if self.end() {
                            break;
                        }
                        self.expect(b',')?;
                        depth -= 1;
                        if depth == 0 {
                            let found = self.tp;
                            (self.tp, self.curlin) = old;
                            return Ok((found, line));
                        }
                    }
                    p = self.tp;
                    (self.tp, self.curlin) = old;
                }
            }
        }
    }

    fn for_(&mut self) -> R<()> {
        // Array elements are not allowed, the "(" fails the test for "=".
        let v = self.simple_var()?;
        self.expect(t::EQUL)?;
        let val = self.formula()?;
        let first = self.convert(val, v.ty)?;
        let text = self.skip(self.tp, false).0;
        // An unfinished loop of the same FOR is dropped with everything after it.
        for i in (0..self.frames.len()).rev() {
            match self.frames[i] {
                Frame::For { var, text: old, .. } if var == v.addr && old == text => {
                    self.frames.truncate(i);
                    break;
                }
                Frame::Gosub { .. } => break,
                _ => {}
            }
        }
        self.getstk(8)?;
        self.expect(t::TO)?;
        let first = match first {
            Val::N(n @ (Num::Int(_) | Num::Sng(_))) => n,
            _ => return Err(BasicError::TYPE_MISMATCH.into()),
        };
        let end = self.formula()?;
        let Val::N(limit) = self.convert(end, v.ty)? else {
            unreachable!("a number")
        };
        let step = if self.accept(t::STEP) {
            let s = self.formula()?;
            self.convert(s, v.ty)?
        } else {
            self.convert(Val::N(Num::Int(1)), v.ty)?
        };
        let step = self.number(step)?;
        if !self.end() {
            return Err(SYNTAX);
        }
        let (next, line) = self.scan_loop(t::FOR, t::NEXT, BasicError::FOR_WITHOUT_NEXT)?;
        self.frames.push(Frame::For {
            var: v.addr,
            step,
            sign: match step.sign() {
                0 => 2,
                s => s,
            },
            limit,
            line: self.curlin,
            text,
            next,
        });
        self.curlin = line;
        self.tp = next;
        self.next(Some(first))
    }

    /// NEXT. FOR enters here with the first value instead of adding the step.
    fn next(&mut self, mut first: Option<Num>) -> R<()> {
        loop {
            let start = self.tp;
            let name = if self.end() {
                None
            } else {
                Some(self.ptrget()?.addr)
            };
            let mut found = None;
            for (i, f) in self.frames.iter().enumerate().rev() {
                match f {
                    Frame::For { var, .. } if name.is_none_or(|n| n == *var) => {
                        found = Some((i, *f));
                        break;
                    }
                    Frame::Gosub { .. } => break,
                    _ => {}
                }
            }
            let Some((
                i,
                Frame::For {
                    var,
                    step,
                    sign,
                    limit,
                    line,
                    text,
                    next,
                },
            )) = found
            else {
                return Err(BasicError::NEXT_WITHOUT_FOR.into());
            };
            if next != start {
                return Err(BasicError::NEXT_WITHOUT_FOR.into());
            }
            self.frames.truncate(i + 1);
            let order = match (step, limit) {
                (Num::Int(step), Num::Int(limit)) => {
                    let addr = Var { ty: INT, addr: var };
                    let now = match (first, self.load(addr)) {
                        (Some(Num::Int(n)), _) => n,
                        (_, Val::N(Num::Int(n))) => {
                            n.checked_add(step).ok_or(BasicError::OVERFLOW)?
                        }
                        _ => unreachable!("integer loop"),
                    };
                    self.mem.set_word(var, now as u16);
                    now.cmp(&limit)
                }
                (Num::Sng(step), Num::Sng(limit)) => {
                    let addr = Var { ty: SNG, addr: var };
                    let now = match (first, self.load(addr)) {
                        (Some(Num::Sng(n)), _) => n,
                        (_, Val::N(Num::Sng(n))) => {
                            let mut ev = Ev::default();
                            let sum = mbf::s_add(step, n, &mut ev);
                            self.soft(ev, false)?;
                            sum
                        }
                        _ => unreachable!("single loop"),
                    };
                    self.assign(addr, Val::N(Num::Sng(now)))?;
                    mbf::s_cmp(now, limit)
                }
                _ => unreachable!("loop types"),
            };
            if order as i16 != sign {
                self.curlin = line;
                self.tp = text;
                return Ok(());
            }
            self.frames.pop();
            first = None;
            if !self.accept(b',') {
                return Ok(());
            }
        }
    }

    fn while_(&mut self) -> R<()> {
        let text = self.tp;
        let (wend, end) = self.scan_loop(t::WHILE, t::WEND, BasicError::WHILE_WITHOUT_WEND)?;
        if let Some(i) = self.find_while(wend) {
            self.frames.truncate(i);
        }
        self.while_test(self.curlin, text, wend, end)
    }

    fn wend(&mut self) -> R<()> {
        if !self.end() {
            return Err(SYNTAX);
        }
        let i = self
            .find_while(self.tp)
            .ok_or(BasicError::WEND_WITHOUT_WHILE)?;
        self.frames.truncate(i + 1);
        let Some(Frame::While { line, text, wend }) = self.frames.pop() else {
            unreachable!("find_while")
        };
        let end = std::mem::replace(&mut self.curlin, line);
        self.while_test(line, text, wend, end)
    }

    /// FNDWND: the loop closed by the WEND ending at `at`.
    fn find_while(&self, at: u16) -> Option<usize> {
        for (i, f) in self.frames.iter().enumerate().rev() {
            match f {
                Frame::While { wend, .. } if *wend == at => return Some(i),
                Frame::Gosub { .. } => return None,
                _ => {}
            }
        }
        None
    }

    /// FNWEND: test the condition and go into the loop or behind it.
    fn while_test(&mut self, line: u16, text: u16, wend: u16, end: u16) -> R<()> {
        self.tp = text;
        let v = self.formula()?;
        if self.number(v)?.sign() != 0 {
            self.frames.push(Frame::While { line, text, wend });
        } else {
            self.curlin = end;
            self.tp = wend;
        }
        Ok(())
    }

    // ---- DATA and input ----

    fn restore(&mut self) -> R<()> {
        if self.end() {
            self.datptr = TXTTAB - 1;
            return Ok(());
        }
        let n = self.line_number().unwrap_or(0);
        let Find::Found(a, _) = self.mem.find(n) else {
            return Err(BasicError::UNDEFINED_LINE.into());
        };
        self.datptr = a - 1;
        Ok(())
    }

    /// Scan one value for a variable of type `ty` at the text pointer. None if it is
    /// not a proper constant.
    fn scan_value(&mut self, ty: u8, read: bool) -> Result<(Val, Ev), Stop> {
        let mut ev = Ev::default();
        if ty == STR {
            if self.cur() == b'"' {
                self.tp += 1;
                return Ok((self.literal(b'"', b'"')?, ev));
            }
            let end = if read { b':' } else { 0 };
            return Ok((self.literal(b',', end)?, ev));
        }
        let start = self.tp as usize;
        let (n, end) = self.fin(&self.mem.bytes, start, ty == DBL, &mut ev)?;
        self.tp = self.blanks(end as u16);
        Ok((Val::N(n), ev))
    }

    fn read(&mut self) -> R<()> {
        let mut data = self.datptr;
        loop {
            let v = self.ptrget()?;
            // DATLOP: go to the next DATA statement.
            while self.mem.byte(data) != b',' {
                data = self.skip(data, false).0;
                if self.mem.byte(data) == 0 {
                    if self.mem.word(data + 1) == 0 {
                        return Err(BasicError::OUT_OF_DATA.into());
                    }
                    self.datlin = self.mem.word(data + 3);
                    data += 4;
                }
                data = self.blanks(data + 1);
                if self.mem.byte(data) == t::DATA {
                    break;
                }
            }
            let list = std::mem::replace(&mut self.tp, data);
            self.chrget();
            let (val, ev) = self.scan_value(v.ty, true)?;
            self.soft(ev, true)?;
            self.assign(v, val)?;
            if !self.end() && self.cur() != b',' {
                // DATSNE
                self.curlin = self.datlin;
                return Err(SYNTAX);
            }
            data = std::mem::replace(&mut self.tp, list);
            if self.end() {
                self.datptr = data;
                return Ok(());
            }
            self.expect(b',')?;
        }
    }

    /// SCNSEM and QTINP: a ";" that keeps the cursor on the line, then the prompt. Returns
    /// whether Enter moves to a new line, and whether to show "? ".
    fn prompt_part(&mut self) -> R<(bool, bool)> {
        let newline = !self.accept(b';');
        let mut ask = true;
        if self.cur() == b'"' {
            self.tp += 1;
            let v = self.literal(b'"', b'"')?;
            let d = self.string(v)?;
            if self.accept(b',') {
                ask = false;
            } else {
                self.expect(b';')?;
            }
            let s = self.mem.str_bytes(d).to_vec();
            self.mem.free_str(d);
            self.out(&s);
        }
        Ok((newline, ask))
    }

    /// SINLIN: a typed line, put into BUF.
    fn type_line(&mut self, newline: bool) -> R<()> {
        let mut line = match self.con.read_line(Ask::Answer { newline }) {
            Typed::Line(l) => l,
            Typed::Break => {
                self.crdonz();
                return Err(Stop::Break);
            }
            Typed::Closed => return Err(Stop::Exit),
        };
        line.truncate(254);
        self.screen.pos = if newline {
            0
        } else if let Some(c) = self.con.column() {
            c - 1
        } else {
            ((usize::from(self.screen.pos) + line.len()) % 80) as u8
        };
        let b = BUF as usize;
        self.mem.bytes[b - 1] = b',';
        self.mem.bytes[b..b + line.len()].copy_from_slice(&line);
        self.mem.bytes[b + line.len()] = 0;
        Ok(())
    }

    fn line_input(&mut self) -> R<()> {
        self.chrget();
        if self.cur() == b'#' {
            return self.line_input_file();
        }
        let (newline, _) = self.prompt_part()?;
        let v = self.ptrget()?;
        if v.ty != STR {
            return Err(BasicError::TYPE_MISMATCH.into());
        }
        self.type_line(newline)?;
        let list = std::mem::replace(&mut self.tp, BUF);
        let val = self.literal(0, 0)?;
        self.tp = list;
        self.assign(v, val)
    }

    fn input(&mut self) -> R<()> {
        if self.cur() == b'#' {
            return self.input_file();
        }
        let (newline, ask) = self.prompt_part()?;
        if ask {
            self.out(b"? ");
        }
        self.type_line(newline)?;
        let start = self.tp;
        if !self.input_fits()? {
            // RDOINP: start the whole statement again.
            self.say("?Redo from start");
            self.crdo();
            self.tp = self.savtxt;
            return Ok(());
        }
        self.tp = start;
        let mut data = BUF - 1;
        loop {
            let v = self.ptrget()?;
            let list = std::mem::replace(&mut self.tp, data);
            self.chrget();
            let (val, _) = self.scan_value(v.ty, false)?;
            self.assign(v, val)?;
            data = std::mem::replace(&mut self.tp, list);
            if self.end() {
                return Ok(());
            }
            self.expect(b',')?;
        }
    }

    /// The first pass over INPUT's variables: is there one proper value for each?
    fn input_fits(&mut self) -> R<bool> {
        let mut data = BUF - 1;
        loop {
            let ty = self.name_type()?;
            if matches!(self.cur(), b'(' | b'[') {
                self.skip_subscript()?;
            }
            let more = self.cur() == b',';
            if !more && !self.end() {
                return Err(SYNTAX);
            }
            if self.mem.byte(data) != b',' {
                return Ok(false);
            }
            let list = std::mem::replace(&mut self.tp, data);
            self.chrget();
            let ok = match self.scan_value(ty, false) {
                Ok((val, ev)) => {
                    if let Val::S(d) = val {
                        self.mem.free_str(d);
                    }
                    let over = !ev.0.is_empty();
                    if over {
                        self.say(BasicError::OVERFLOW.message());
                        self.crdo();
                    }
                    !over
                }
                Err(Stop::Error(BasicError::OVERFLOW)) => {
                    self.say(BasicError::OVERFLOW.message());
                    self.crdo();
                    false
                }
                Err(Stop::Error(BasicError::SYNTAX)) => false,
                Err(e) => return Err(e),
            };
            data = std::mem::replace(&mut self.tp, list);
            if !ok {
                return Ok(false);
            }
            if !more {
                return Ok(self.mem.byte(data) == 0);
            }
            self.chrget();
        }
    }

    /// SCNOPN: go past a subscript without evaluating it.
    fn skip_subscript(&mut self) -> R<()> {
        let mut depth = 0;
        loop {
            match self.cur() {
                b'(' => depth += 1,
                b'[' if depth == 0 => depth = 1,
                b')' | b']' => depth -= 1,
                b'"' => loop {
                    self.tp += 1;
                    match self.cur() {
                        0 => return Err(SYNTAX),
                        b'"' => break,
                        _ => {}
                    }
                },
                _ if self.end() => return Err(SYNTAX),
                _ => {}
            }
            self.chrget();
            if depth == 0 {
                return Ok(());
            }
        }
    }

    // ---- the rest ----

    fn swap(&mut self) -> R<()> {
        let a = self.ptrget()?;
        let arytab = self.mem.arytab;
        let x = self.mem.bytes[a.addr as usize..(a.addr + u16::from(a.ty)) as usize].to_vec();
        self.expect(b',')?;
        let b = self.ptrget()?;
        if a.ty != b.ty {
            return Err(BasicError::TYPE_MISMATCH.into());
        }
        if self.mem.arytab != arytab {
            return Err(ILLEGAL);
        }
        let from = b.addr as usize;
        self.mem
            .bytes
            .copy_within(from..from + x.len(), a.addr as usize);
        self.mem.bytes[from..from + x.len()].copy_from_slice(&x);
        Ok(())
    }

    fn def(&mut self) -> R<()> {
        match self.cur() {
            t::FN => self.def_fn(),
            t::USR => self.def_usr(),
            _ => {
                for c in b"SEG" {
                    self.expect(*c)?;
                }
                self.segment = None;
                if !self.end() {
                    self.expect(t::EQUL)?;
                    self.segment = Some(self.getadr()?);
                }
                Ok(())
            }
        }
    }

    /// DEFCON: DEFINT, DEFSNG, DEFDBL and DEFSTR.
    fn deftype(&mut self, ty: u8) -> R<()> {
        self.each(|i| {
            let first = i.letter()?;
            let last = if i.accept(t::MINU) {
                i.letter()?
            } else {
                first
            };
            if last < first {
                return Err(SYNTAX);
            }
            i.deftbl[first..=last].fill(ty);
            Ok(())
        })
    }

    fn letter(&mut self) -> R<usize> {
        let c = self.cur();
        if !c.is_ascii_uppercase() {
            return Err(SYNTAX);
        }
        self.chrget();
        Ok(usize::from(c - b'A'))
    }

    fn option(&mut self) -> R<()> {
        for c in b"BASE" {
            self.expect(*c)?;
        }
        let base = match self.cur() {
            c @ (b'0' | b'1') => u16::from(c - b'0'),
            _ => return Err(SYNTAX),
        };
        if base != self.base {
            if self.base_set || self.mem.arytab != self.mem.strend {
                return Err(BasicError::DUPLICATE.into());
            }
            self.base = base;
            self.base_set = true;
        }
        self.chrget();
        Ok(())
    }

    fn randomize(&mut self) -> R<()> {
        let seed = if self.end() {
            loop {
                self.say("Random number seed (-32768 to 32767)? ");
                self.type_line(true)?;
                let start = self.blanks(BUF) as usize;
                let mut ev = Ev::default();
                let (n, end) = self.fin(&self.mem.bytes, start, false, &mut ev)?;
                self.soft(ev, true)?;
                if self.mem.bytes[end] == 0 {
                    break n.to_i()? as u16;
                }
            }
        } else {
            // The source converts to integer. 3.23 folds a float's two high words instead.
            match self.formula()? {
                Val::N(Num::Int(n)) => n as u16,
                Val::N(Num::Sng(n)) => (n >> 16 ^ n) as u16,
                Val::N(Num::Dbl(n)) => (n >> 48 ^ n >> 32) as u16,
                Val::S(_) => return Err(ILLEGAL),
            }
        };
        self.rnd.0 = self.rnd.0 & 0xFF | u32::from(seed) << 8;
        self.rnd.next(Num::Int(1), &mut Ev::default());
        Ok(())
    }

    fn clear(&mut self) -> R<()> {
        if self.end() {
            self.clearc();
            return Ok(());
        }
        if self.cur() != b',' {
            // The string space of old versions, ignored.
            self.intidx()?;
            if self.end() {
                self.clearc();
                return Ok(());
            }
        }
        self.expect(b',')?;
        let mut top = self.topmem;
        let mut stack = self.stack;
        if !self.end() && self.cur() != b',' {
            top = self.memory_size()?;
            if top > 65534 {
                return Err(BasicError::OUT_OF_MEMORY.into());
            }
        }
        if self.accept(b',') && !self.end() {
            stack = self.memory_size()?;
        }
        if !self.end() {
            return Err(SYNTAX);
        }
        // CLEART: 240 is what the stack needs at least.
        let low = top.checked_sub(stack).filter(|_| stack > 240);
        let low = low.filter(|&low| low > self.mem.vartab + 20);
        let low = low.ok_or(BasicError::OUT_OF_MEMORY)?;
        self.topmem = top;
        self.stack = stack;
        self.mem.memsiz = low - 2;
        self.clearc();
        Ok(())
    }

    /// GETMPM
    fn memory_size(&mut self) -> R<u16> {
        match self.getadr()? {
            0 => Err(ILLEGAL),
            n => Ok(n),
        }
    }

    /// WIDTH
    fn width(&mut self) -> R<()> {
        if self.cur() == b'#' {
            return self.width_file();
        }
        if self.accept(t::LPRINT) {
            self.printer.width = self.getbyt()?.max(1);
            return Ok(());
        }
        // The source looks for a string by its type.
        let start = self.tp;
        if let Val::S(d) = self.formula()? {
            self.mem.free_str(d);
            self.tp = start;
            return self.width_device();
        }
        self.tp = start;
        let n = self.getbyt()?;
        if self.accept(b',') && !self.end() && self.getbyt()? != 25 {
            return Err(ILLEGAL);
        }
        if !self.end() {
            return Err(SYNTAX);
        }
        self.set_columns(n)
    }

    pub(crate) fn set_columns(&mut self, n: u8) -> R<()> {
        if n != 40 && n != 80 {
            return Err(ILLEGAL);
        }
        if n != self.screen.width && self.graphics.mode != 0 {
            self.pages = (0, 0);
            self.start_graphics(match (self.graphics.mode, n) {
                (8, _) => 7,
                (7, _) => 8,
                (_, 40) => 1,
                _ => 2,
            });
        } else if n != self.screen.width {
            self.pages = (0, 0);
            self.text_rows = None;
            self.con.set_width(n);
            self.screen.width = n;
            self.screen.pos = 0;
        }
        Ok(())
    }

    /// SCNINT: an optional byte in a list. The comma behind it is used up.
    fn optional(&mut self) -> R<Option<u8>> {
        if self.end() || self.accept(b',') {
            return Ok(None);
        }
        let n = self.getbyt()?;
        if !self.accept(b',') && !self.end() {
            return Err(ILLEGAL);
        }
        Ok(Some(n))
    }

    /// GTPRMS: a list of bytes, of which some may be left out.
    pub(crate) fn params(&mut self, most: usize) -> R<Vec<Option<u8>>> {
        let mut list = Vec::new();
        if self.end() {
            return Ok(list);
        }
        loop {
            if self.end() {
                return Err(BasicError::MISSING_OPERAND.into());
            }
            list.push(match self.cur() {
                b',' => None,
                _ => Some(self.getbyt()?),
            });
            if self.end() {
                break;
            }
            if !self.accept(b',') {
                return Err(ILLEGAL);
            }
        }
        if list.len() > most {
            return Err(ILLEGAL);
        }
        list.resize(most, None);
        Ok(list)
    }

    /// CLS, with 0 for everything, 1 for the graphics and 2 for the text window.
    fn cls(&mut self) -> R<()> {
        let what = self.params(1)?.first().copied().flatten();
        if what > Some(2) {
            return Err(ILLEGAL);
        }
        if self.graphics.mode != 0 {
            self.clear_graphics(what);
            self.center_graphics();
            return Ok(());
        }
        if what == Some(1) {
            // There are no graphics.
            return Ok(());
        }
        self.con.clear();
        self.screen.pos = 0;
        Ok(())
    }

    /// COLOR foreground, background, border, for text.
    fn color(&mut self) -> R<()> {
        if self.graphics.mode != 0 {
            return self.graphics_color();
        }
        let old = self.color;
        let new = self.params(3)?;
        if new.is_empty() || new[0] > Some(31) || new[1] > Some(15) || new[2] > Some(15) {
            return Err(ILLEGAL);
        }
        let front = new[0].unwrap_or(old & 15 | (old & 0x80) >> 3);
        let back = new[1].unwrap_or(old >> 4 & 7);
        self.color = front & 15 | (back & 7) << 4 | (front & 16) << 3;
        self.con.set_color(self.color);
        Ok(())
    }

    /// SETMOD: 40 columns in SCREEN 1 and 7, the same as before in SCREEN 0, and 80 in the others.
    fn start_graphics(&mut self, mode: u8) {
        match mode {
            0 => {}
            1 | 7 => self.screen.width = 40,
            _ => self.screen.width = 80,
        }
        self.text_rows = None;
        self.con.set_width(self.screen.width);
        self.con.set_graphics(mode);
        if self.pages != (0, 0) {
            self.con.set_pages(self.pages.0, self.pages.1);
        }
        self.graphics.ink = 15;
        self.ega_index = (0, 0);
        self.screen.pos = 0;
        self.set_graphics_mode(mode);
    }

    /// SCREEN mode, color, active page, visible page
    fn screen_statement(&mut self) -> R<()> {
        let new = self.params(4)?;
        if new.is_empty() {
            return Err(ILLEGAL);
        }
        let old = self.graphics.mode;
        let mode = new[0].unwrap_or(old);
        // 3.23 refuses 10 on a color monitor, and the others mean other makers' adapters.
        if !matches!(mode, 0..=2 | 7..=9) {
            return Err(ILLEGAL);
        }
        let columns = self.screen.width;
        let count = crate::canvas::pages(mode, columns);
        let mut active = new[2].unwrap_or(self.pages.0);
        // Without a visible page it is the active one, also when the mode changes.
        let mut visible = match new[3].or(new[2]) {
            Some(n) => n,
            None if mode != old => active,
            None => self.pages.1,
        };
        if active >= count || visible >= count {
            return Err(ILLEGAL);
        }
        if mode != 0 {
            if mode != old {
                self.pages = (active, visible);
                self.start_graphics(mode);
                return Ok(());
            }
            self.reset_palette();
            if let Some(c) = self.con.canvas() {
                c.all_planes();
            }
            if (active, visible) != self.pages {
                self.pages = (active, visible);
                self.con.set_pages(active, visible);
            }
            return Ok(());
        }
        if old != 0 {
            self.pages = (active, visible);
            self.start_graphics(0);
        }
        self.color = 7;
        self.con.set_color(7);
        // Another video mode, so everything is cleared.
        let color = new[1].map_or(self.color_burst, |c| c != 0);
        if color != self.color_burst {
            self.color_burst = color;
            self.pages = (0, 0);
            active = new[2].unwrap_or(0);
            visible = new[3].or(new[2]).unwrap_or(0);
            self.text_rows = None;
            self.con.set_width(self.screen.width);
            self.screen.pos = 0;
        }
        if (active, visible) != self.pages {
            self.pages = (active, visible);
            self.con.set_pages(active, visible);
        }
        Ok(())
    }

    /// The rows LOCATE and SCREEN can use. KEY ON and VIEW PRINT leave the last one out.
    pub(crate) fn rows(&self) -> std::ops::RangeInclusive<u8> {
        match self.text_rows {
            Some((top, bottom)) => top..=bottom,
            None => 1..=if self.keys_on { 24 } else { 25 },
        }
    }

    /// VIEW PRINT [top TO bottom]. Not in the 1983 source.
    fn view_print(&mut self) -> R<()> {
        let mut rows = None;
        if !self.end() {
            let top = self.getbyt()?;
            self.expect(t::TO)?;
            let bottom = self.getbyt()?;
            if top == 0 || top > bottom || bottom > 24 {
                return Err(ILLEGAL);
            }
            rows = Some((top, bottom));
        }
        self.text_rows = rows;
        let (top, bottom) = self.text_rows.unwrap_or((1, 24));
        self.con.set_rows(top, bottom);
        self.screen.pos = 0;
        Ok(())
    }

    /// LOCATE row, column, cursor, start, stop
    fn locate(&mut self) -> R<()> {
        let rows = self.rows();
        let row = match self.optional()? {
            Some(n) if !rows.contains(&n) => return Err(ILLEGAL),
            Some(n) => n,
            None => self.con.row() as u8,
        };
        let col = match self.optional()? {
            Some(n) if n == 0 || n > self.screen.width => return Err(ILLEGAL),
            Some(n) => n,
            None => self.screen.pos + 1,
        };
        let cursor = self.optional()?;
        let shape = [self.optional()?, self.optional()?];
        if !self.end() {
            return Err(SYNTAX);
        }
        // CSRATR
        if cursor > Some(1) || shape.iter().any(|s| *s > Some(31)) {
            return Err(ILLEGAL);
        }
        if let Some(on) = cursor {
            self.con.show_cursor(on == 1);
        }
        self.con.locate(row, col);
        self.screen.pos = col - 1;
        Ok(())
    }

    /// KEYS
    fn key_statement(&mut self) -> R<()> {
        match self.cur() {
            c @ (t::ON | t::OFF) => {
                self.keys_on = c == t::ON;
                self.con.set_keys(&self.keys, self.keys_on);
                self.chrget();
                return Ok(());
            }
            t::LIST => {
                for n in 0..self.keys.len() {
                    self.say(&format!("F{} ", n + 1));
                    let mut text = self.keys[n].clone();
                    for c in &mut text {
                        if matches!(*c, 10 | 13) {
                            *c = 27;
                        }
                    }
                    self.out(&text);
                    self.crdo();
                }
                self.chrget();
                return Ok(());
            }
            _ => {}
        }
        let n = usize::from(self.getbyt()?);
        if n == 0 {
            return Err(ILLEGAL);
        }
        self.expect(b',')?;
        let v = self.formula()?;
        let d = self.string(v)?;
        let mut text = self.mem.str_bytes(d).to_vec();
        self.mem.free_str(d);
        if n > self.keys.len() {
            if text.len() != 2 {
                return Err(ILLEGAL);
            }
            self.define_key(n as u8, &text);
            return Ok(());
        }
        text.truncate(15);
        self.keys[n - 1] = text;
        self.con.set_keys(&self.keys, self.keys_on);
        Ok(())
    }

    /// LINSPC: a line number, "." for the current one, or 0.
    fn linspc(&mut self) -> u16 {
        if self.accept(b'.') {
            return self.dot;
        }
        self.line_number().unwrap_or(0)
    }

    /// SCNLIN: the range of LIST and DELETE. No last line means to the end.
    pub(crate) fn line_range(&mut self) -> R<(u16, Option<u16>)> {
        if self.end() || self.cur() == b',' {
            return Ok((0, None));
        }
        let first = self.linspc();
        if self.end() || self.cur() == b',' {
            return Ok((first, Some(first)));
        }
        self.expect(t::MINU)?;
        if self.end() || self.cur() == b',' {
            return Ok((first, None));
        }
        Ok((first, Some(self.linspc())))
    }

    fn auto_statement(&mut self) -> R<()> {
        let (mut line, mut step) = (10, 10);
        if !self.end() {
            line = self.linspc();
            if !self.end() {
                self.expect(b',')?;
                step = self.auto_step;
                if !self.end() {
                    step = self.line_number().unwrap_or(0);
                    if !self.end() {
                        return Err(SYNTAX);
                    }
                }
            }
        }
        if step == 0 {
            return Err(ILLEGAL);
        }
        self.auto_step = step;
        self.auto = Some(Auto { line, step });
        Err(Stop::Main)
    }

    fn renum(&mut self) -> R<()> {
        let (mut new, mut old, mut step) = (10, 0, 10);
        if !self.end() {
            if self.cur() != b',' {
                new = self.linspc();
            }
            if !self.end() {
                self.expect(b',')?;
                old = self.linspc();
                if !self.end() {
                    self.expect(b',')?;
                    step = self.line_number().unwrap_or(0);
                    if !self.end() {
                        return Err(SYNTAX);
                    }
                }
            }
        }
        for u in self.mem.renum(new, old, step)? {
            self.say(&format!("Undefined line {} in {}", u.target, u.line));
            self.crdo();
        }
        self.clearc();
        Err(Stop::Ready)
    }

    /// DATE$ = and TIME$ =
    fn set_clock(&mut self, date: bool) -> R<()> {
        self.expect(t::EQUL)?;
        let v = self.formula()?;
        let d = self.string(v)?;
        let text = String::from_utf8_lossy(self.mem.str_bytes(d)).into_owned();
        self.mem.free_str(d);
        let parts: Vec<u16> = text
            .split(|c: char| if date { "-/".contains(c) } else { c == ':' })
            .map(|p| p.trim().parse().unwrap_or(u16::MAX))
            .collect();
        let now = self.clock.now();
        let new = if date {
            let &[month, day, year] = &parts[..] else {
                return Err(ILLEGAL);
            };
            let year = match year {
                0..=77 => year + 2000,
                78..=99 => year + 1900,
                _ => year,
            };
            let ok = (1..=12).contains(&month)
                && (1..=days(month, year)).contains(&day)
                && (1980..=2099).contains(&year);
            if !ok {
                return Err(ILLEGAL);
            }
            DateTime {
                year,
                month: month as u8,
                day: day as u8,
                ..now
            }
        } else {
            let part = |i: usize| parts.get(i).copied().unwrap_or(0);
            if parts.len() > 4 || part(0) > 23 || part(1) > 59 || part(2) > 59 {
                return Err(ILLEGAL);
            }
            DateTime {
                hour: part(0) as u8,
                minute: part(1) as u8,
                second: part(2) as u8,
                hundredth: 0,
                ..now
            }
        };
        self.clock.set(new);
        Ok(())
    }
}

impl Interp {
    /// A variable that cannot be an array element.
    fn simple_var(&mut self) -> R<Var> {
        let name: Name = self.name(0)?;
        let addr = self.mem.make_var(&name)?;
        Ok(Var { ty: name.ty, addr })
    }

    fn name_type(&mut self) -> R<u8> {
        Ok(self.name(0)?.ty)
    }
}

/// Days of a month. GW-BASIC leaves this test to DOS.
fn days(month: u16, year: u16) -> u16 {
    match month {
        2 if year.is_multiple_of(4) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
