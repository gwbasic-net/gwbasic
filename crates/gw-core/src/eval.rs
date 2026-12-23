//! Formula evaluation. Port of FRMEVL, EVAL, the operators, functions and DEF FN from
//! GWEVAL.ASM, of PTRGET from BIPTRG.ASM and of the string functions from BISTRS.ASM.

use crate::crunch::octcns;
use crate::error::BasicError;
use crate::interp::{Interp, Stop, DIRECT, R};
use crate::mbf::{self, Ev, Num};
use crate::program::{Block, TXTTAB};
use crate::tokens as t;
use crate::vars::{Name, DBL, INT, NULLSTR, SNG, STR};

/// The FAC and VALTYP: a number, or the address of a string descriptor.
#[derive(Debug, Clone, Copy)]
pub enum Val {
    N(Num),
    S(u16),
}

/// Where PTRGET found a variable.
#[derive(Debug, Clone, Copy)]
pub struct Var {
    pub ty: u8,
    pub addr: u16,
}

const SYNTAX: Stop = Stop::Error(BasicError::SYNTAX);
const MISMATCH: Stop = Stop::Error(BasicError::TYPE_MISMATCH);
const ILLEGAL: Stop = Stop::Error(BasicError::ILLEGAL_CALL);

/// Statements and functions of a later phase.
pub(crate) const LATER: Stop = Stop::Error(BasicError(73));

/// INEG2: a 16-bit unsigned number as a single.
pub(crate) fn unsigned(n: u16) -> Num {
    let low = mbf::flt((n & 0x7FFF) as i16);
    Num::Sng(if n < 0x8000 {
        low
    } else {
        mbf::s_add(low, 0x9000_0000, &mut Ev::default())
    })
}

impl Interp {
    // ---- formulas ----

    /// FRMEVL
    pub(crate) fn formula(&mut self) -> R<Val> {
        self.lpoper(0)
    }

    /// LPOPER: evaluate as long as operators bind tighter than `old`.
    fn lpoper(&mut self, old: u8) -> R<Val> {
        self.fn_stack += 2;
        self.expr_stack()?;
        let mut left = self.eval()?;
        loop {
            let op = self.cur();
            if !(t::GREA..=t::IDIV).contains(&op) {
                break;
            }
            if op <= t::LESS {
                // DORELS: collect > (1), = (2) and < (4), each at most once
                let (mut bits, start) = (0u8, self.tp);
                while (t::GREA..=t::LESS).contains(&self.cur()) {
                    let new = bits ^ (1 << (self.cur() - t::GREA));
                    if new < bits {
                        return Err(SYNTAX);
                    }
                    bits = new;
                    self.chrget();
                }
                if old >= 100 {
                    // Apply the earlier operator first, it scans the relation again.
                    self.tp = start;
                    break;
                }
                left = self.relation(left, bits)?;
                continue;
            }
            if let (t::PLUS, Val::S(d)) = (op, left) {
                self.chrget();
                left = self.concat(d)?;
                continue;
            }
            let prec = match op {
                t::PLUS | t::MINU => 121,
                t::MUL | t::DIV => 124,
                t::EXP => 127,
                t::AND => 80,
                t::OR => 70,
                t::XOR => 60,
                t::EQV => 50,
                t::IMP => 40,
                t::MOD => 122,
                _ => 123,
            };
            if old >= prec {
                break;
            }
            self.chrget();
            left = self.binary(op, prec, left)?;
        }
        self.fn_stack -= 2;
        Ok(left)
    }

    fn binary(&mut self, op: u8, prec: u8, left: Val) -> R<Val> {
        if prec == 127 {
            let a = self.single(left)?;
            let b = self.right(prec, 8)?;
            let b = self.single(b)?;
            let mut ev = Ev::default();
            let n = mbf::pow(a, b, &mut ev)?;
            self.soft(ev, true)?;
            return Ok(Val::N(Num::Sng(n)));
        }
        if prec < 81 || prec == 122 || prec == 123 {
            let a = self.int(left)?;
            let b = self.right(prec, 6)?;
            let b = self.int(b)?;
            let mut ev = Ev::default();
            let n = match op {
                t::MOD => mbf::i_mod(a, b, &mut ev),
                t::IDIV => mbf::i_div(a, b, &mut ev),
                t::AND => Num::Int(a & b),
                t::OR => Num::Int(a | b),
                t::XOR => Num::Int(a ^ b),
                t::EQV => Num::Int(!(a ^ b)),
                _ => Num::Int(!(a & !b)),
            };
            self.soft(ev, false)?;
            return Ok(Val::N(n));
        }
        let Val::N(a) = left else {
            return Err(MISMATCH);
        };
        let size = match a {
            Num::Int(_) => 2,
            Num::Sng(_) => 4,
            Num::Dbl(_) => 8,
        };
        let b = self.right(prec, 6 + size)?;
        let (a, b) = self.same_type(a, b)?;
        let mut ev = Ev::default();
        let e = &mut ev;
        let n = match (a, b) {
            (Num::Int(a), Num::Int(b)) => match op {
                t::PLUS => mbf::i_add(a, b),
                t::MINU => mbf::i_sub(a, b),
                t::MUL => mbf::i_mul(a, b),
                _ => Num::Sng(mbf::s_div(mbf::flt(a), mbf::flt(b), e)),
            },
            (Num::Dbl(a), Num::Dbl(b)) => Num::Dbl(match op {
                t::PLUS => mbf::d_add(a, b, e),
                t::MINU => mbf::d_sub(a, b, e),
                t::MUL => mbf::d_mul(a, b, e),
                _ => mbf::d_div(a, b, e),
            }),
            (Num::Sng(a), Num::Sng(b)) => Num::Sng(match op {
                t::PLUS => mbf::s_add(a, b, e),
                t::MINU => mbf::s_sub(a, b, e),
                t::MUL => mbf::s_mul(a, b, e),
                _ => mbf::s_div(a, b, e),
            }),
            _ => unreachable!("same_type"),
        };
        self.soft(ev, false)?;
        Ok(Val::N(n))
    }

    /// The right operand, with `bytes` of stack holding the left one.
    fn right(&mut self, prec: u8, bytes: u16) -> R<Val> {
        self.fn_stack += bytes;
        let v = self.lpoper(prec)?;
        self.fn_stack -= bytes;
        Ok(v)
    }

    /// APPLOP: bring both operands to the wider type.
    fn same_type(&mut self, a: Num, b: Val) -> R<(Num, Num)> {
        let Val::N(b) = b else {
            return Err(MISMATCH);
        };
        let mut ev = Ev::default();
        let pair = match (a, b) {
            (Num::Int(_), Num::Int(_)) => (a, b),
            (Num::Dbl(_), _) | (_, Num::Dbl(_)) => (Num::Dbl(a.to_d()), Num::Dbl(b.to_d())),
            _ => (Num::Sng(a.to_s(&mut ev)), Num::Sng(b.to_s(&mut ev))),
        };
        Ok(pair)
    }

    fn relation(&mut self, left: Val, bits: u8) -> R<Val> {
        let b = self.right(100, 12)?;
        // STRCMP frees the right operand first.
        let order = match left {
            Val::S(a) => {
                let b = self.string(b)?;
                let order = self.mem.str_bytes(a).cmp(self.mem.str_bytes(b));
                self.mem.free_str(b);
                self.mem.free_str(a);
                order
            }
            Val::N(a) => match self.same_type(a, b)? {
                (Num::Int(a), Num::Int(b)) => a.cmp(&b),
                (Num::Sng(a), Num::Sng(b)) => mbf::s_cmp(a, b),
                (a, b) => mbf::d_cmp(a.to_d(), b.to_d()),
            },
        };
        let hit = bits & (1 << (1 - order as i8)) != 0;
        Ok(Val::N(Num::Int(-i16::from(hit))))
    }

    /// CAT. The right side is a single operand.
    fn concat(&mut self, a: u16) -> R<Val> {
        self.fn_stack += 6;
        let b = self.eval()?;
        self.fn_stack -= 6;
        let b = self.string(b)?;
        let (la, lb) = (self.mem.byte(a), self.mem.byte(b));
        let len = la.checked_add(lb).ok_or(BasicError::STRING_TOO_LONG)?;
        let to = self.mem.space(len)?;
        let mut s = self.mem.str_bytes(a).to_vec();
        s.extend_from_slice(self.mem.str_bytes(b));
        self.mem.free_str(b);
        self.mem.free_str(a);
        self.mem.bytes[to as usize..to as usize + s.len()].copy_from_slice(&s);
        Ok(Val::S(self.mem.put_temp(len, to)?))
    }

    // ---- operands ----

    /// EVAL: a constant, variable, function call or formula in parentheses.
    fn eval(&mut self) -> R<Val> {
        while self.cur() == t::PLUS {
            self.chrget();
        }
        if self.end() {
            return Err(BasicError::MISSING_OPERAND.into());
        }
        let c = self.cur();
        match c {
            // Digits stay as they are behind a word that is no keyword, as in "AS 1".
            b'0'..=b'9' | b'.' => {
                let mut ev = Ev::default();
                let start = usize::from(self.tp);
                let (n, end) = self.fin(&self.mem.bytes, start, false, &mut ev)?;
                self.tp = self.blanks(end as u16);
                self.soft(ev, false)?;
                Ok(Val::N(n))
            }
            b'A'..=b'Z' => self.variable(),
            t::OCTCON..=31 => self.constant(),
            t::PFX_FUN => self.function(),
            t::PFX_XFUN => self.disk_function(),
            t::PFX_XSTMT => self.word_value(),
            t::MINU => {
                self.chrget();
                let v = self.right(125, 4)?;
                Ok(Val::N(self.number(v)?.neg()))
            }
            t::NOT => {
                self.chrget();
                let v = self.right(90, 4)?;
                Ok(Val::N(Num::Int(!self.int(v)?)))
            }
            b'"' => {
                self.tp += 1;
                self.literal(b'"', b'"')
            }
            b'&' => {
                let at = self.tp as usize;
                let (n, end) = octcns(&self.mem.bytes, at)?;
                self.tp = end as u16;
                Ok(Val::N(Num::Int(n as i16)))
            }
            t::ERR => {
                self.chrget();
                Ok(Val::N(Num::Int(self.errflg.into())))
            }
            t::ERL => {
                self.chrget();
                Ok(Val::N(unsigned(self.errlin)))
            }
            t::VARPTR => self.varptr(),
            t::USR => {
                // SCNUSR. No routine can be defined yet, so calling one is an error.
                self.chrget();
                if (t::ONECON..t::ONECON + 10).contains(&self.cur()) {
                    self.chrget();
                }
                self.parens()?;
                Err(ILLEGAL)
            }
            t::INSTR => self.instr(),
            t::INKEY_S => {
                self.chrget();
                let key = self.con.key().unwrap_or_default();
                self.text(&key)
            }
            t::STRING_S => self.string_s(),
            t::INPUT => self.input_s(),
            t::CSRLIN => {
                self.chrget();
                Ok(Val::N(Num::Int(self.con.row() as i16)))
            }
            t::SCREEN => self.screen_function(),
            t::POINT => Err(LATER),
            t::FN => self.fn_call(),
            _ => self.parens(),
        }
    }

    /// PARCHK
    pub(crate) fn parens(&mut self) -> R<Val> {
        self.expect(b'(')?;
        let v = self.right(0, 4)?;
        self.expect(b')')?;
        Ok(v)
    }

    /// CONFAC: a constant stored in the text.
    fn constant(&mut self) -> R<Val> {
        let (c, p) = (self.cur(), self.tp + 1);
        let word = |a| self.mem.word(a);
        let n = match c {
            t::OCTCON | t::HEXCON | t::INTCON => Num::Int(word(p) as i16),
            t::PTRCON | t::LINCON => unsigned(word(p)),
            t::IN2CON => Num::Int(self.mem.byte(p).into()),
            t::ONECON..=27 => Num::Int((c - t::ONECON).into()),
            t::SNGCON => Num::Sng(u32::from(word(p + 2)) << 16 | u32::from(word(p))),
            t::DBLCON => Num::Dbl(self.quad(p)),
            _ => return Err(SYNTAX),
        };
        self.chrget();
        Ok(Val::N(n))
    }

    fn quad(&self, p: u16) -> u64 {
        let b = &self.mem.bytes[p as usize..p as usize + 8];
        u64::from_le_bytes(b.try_into().unwrap())
    }

    /// STRLT2: a string from the text pointer to either end character. It stays where it
    /// is, only a descriptor is made.
    pub(crate) fn literal(&mut self, end1: u8, end2: u8) -> R<Val> {
        let start = self.tp;
        let mut p = start;
        while !matches!(self.mem.byte(p), 0) && ![end1, end2].contains(&self.mem.byte(p)) {
            p += 1;
        }
        let mut len = p - start;
        self.tp = if self.mem.byte(p) == b'"' {
            self.blanks(p + 1)
        } else {
            p
        };
        if end1 == b',' {
            while len > 0 && self.mem.byte(start + len - 1) == b' ' {
                len -= 1;
            }
        }
        Ok(Val::S(self.mem.put_temp(len as u8, start)?))
    }

    /// A new string in string space.
    pub(crate) fn text(&mut self, s: &[u8]) -> R<Val> {
        Ok(Val::S(self.mem.new_str(s)?))
    }

    // ---- variables ----

    /// The name part of PTRGET. `bit` is 80h for DEF FN names.
    pub(crate) fn name(&mut self, bit: u8) -> R<Name> {
        let first = self.cur();
        if !first.is_ascii_uppercase() {
            return Err(SYNTAX);
        }
        let start = self.tp as usize;
        let mut end = start + 1;
        while matches!(self.mem.bytes[end], b'A'..=b'Z' | b'0'..=b'9' | b'.') {
            end += 1;
        }
        if end - start > 40 {
            return Err(SYNTAX);
        }
        let mut chars = self.mem.bytes[start..end].to_vec();
        chars[0] |= bit;
        let mark = match self.mem.bytes[end] {
            b'%' => Some(INT),
            b'$' => Some(STR),
            b'!' => Some(SNG),
            b'#' => Some(DBL),
            _ => None,
        };
        let ty = mark.unwrap_or(self.deftbl[(first - b'A') as usize]);
        self.tp = self.blanks((end + usize::from(mark.is_some())) as u16);
        Ok(Name::new(ty, &chars))
    }

    /// PTRGET: address of a variable's value, creating it if needed.
    pub(crate) fn ptrget(&mut self) -> R<Var> {
        let name = self.name(0)?;
        let addr = if self.subscripted() {
            self.array(&name, false)?
        } else {
            self.mem.make_var(&name)?
        };
        Ok(Var { ty: name.ty, addr })
    }

    /// PTRGET without creating a simple variable. Arrays are created all the same.
    pub(crate) fn ptrget_old(&mut self) -> R<(u8, Option<u16>)> {
        let name = self.name(0)?;
        let addr = if self.subscripted() {
            Some(self.array(&name, false)?)
        } else {
            self.mem.find_var(&name)
        };
        Ok((name.ty, addr))
    }

    fn subscripted(&self) -> bool {
        matches!(self.cur(), b'(' | b'[')
    }

    /// DIM of one variable.
    pub(crate) fn dim(&mut self) -> R<()> {
        let name = self.name(0)?;
        if self.subscripted() {
            self.array(&name, true)?;
        } else {
            self.mem.make_var(&name)?;
        }
        Ok(())
    }

    /// The array to ERASE.
    pub(crate) fn erase_one(&mut self) -> R<()> {
        let name = self.name(0)?;
        Ok(self.mem.erase(&name)?)
    }

    /// ISARY: address of an array element.
    fn array(&mut self, name: &Name, dim: bool) -> R<u16> {
        let mut index = Vec::new();
        loop {
            self.chrget();
            self.fn_stack += 16;
            let i = self.intidx()?;
            self.fn_stack -= 16;
            index.push(i.checked_sub(self.base).ok_or(BasicError::SUBSCRIPT)?);
            match self.cur() {
                b',' => {}
                b')' | b']' => break,
                _ => return Err(SYNTAX),
            }
        }
        self.chrget();
        let a = match self.mem.find_array(name) {
            Some(_) if dim => return Err(BasicError::DUPLICATE.into()),
            Some(a) => a,
            None => {
                let default = 11 - self.base;
                let sizes: Vec<u16> = index
                    .iter()
                    .map(|&i| if dim { i + 1 } else { default })
                    .collect();
                self.mem.make_array(name, &sizes)?
            }
        };
        if dim {
            return Ok(a);
        }
        Ok(self.mem.element(a, name.ty, &index)?)
    }

    pub(crate) fn variable(&mut self) -> R<Val> {
        let (ty, addr) = self.ptrget_old()?;
        Ok(match addr {
            Some(addr) => self.load(Var { ty, addr }),
            // FINZER
            None => match ty {
                STR => Val::S(NULLSTR),
                INT => Val::N(Num::Int(0)),
                SNG => Val::N(Num::Sng(0)),
                _ => Val::N(Num::Dbl(0)),
            },
        })
    }

    /// RETVAR
    pub(crate) fn load(&self, v: Var) -> Val {
        let a = v.addr;
        match v.ty {
            STR => Val::S(a),
            INT => Val::N(Num::Int(self.mem.word(a) as i16)),
            SNG => Val::N(Num::Sng(
                u32::from(self.mem.word(a + 2)) << 16 | u32::from(self.mem.word(a)),
            )),
            _ => Val::N(Num::Dbl(self.quad(a))),
        }
    }

    /// INPCOM: convert to the variable's type and store. Strings that live in the program
    /// or that are fresh temporaries are not copied.
    pub(crate) fn assign(&mut self, v: Var, val: Val) -> R<()> {
        let val = self.convert(val, v.ty)?;
        let a = v.addr as usize;
        match val {
            Val::N(Num::Int(n)) => self.mem.bytes[a..a + 2].copy_from_slice(&n.to_le_bytes()),
            Val::N(Num::Sng(n)) => self.mem.bytes[a..a + 4].copy_from_slice(&n.to_le_bytes()),
            Val::N(Num::Dbl(n)) => self.mem.bytes[a..a + 8].copy_from_slice(&n.to_le_bytes()),
            Val::S(d) => {
                let (len, ptr) = self.mem.desc(d);
                let volatile = ptr <= TXTTAB;
                let (len, ptr) = if volatile || (ptr > self.mem.strend && !self.mem.is_temp(d)) {
                    self.mem.free_temp(d);
                    self.mem.copy_str(d)?
                } else {
                    self.mem.free_temp(d);
                    (len, ptr)
                };
                self.mem.set_desc(v.addr, len, ptr);
            }
        }
        Ok(())
    }

    // ---- conversions ----

    /// DOCNVF
    pub(crate) fn convert(&mut self, v: Val, ty: u8) -> R<Val> {
        Ok(match ty {
            STR => Val::S(self.string(v)?),
            INT => Val::N(Num::Int(self.int(v)?)),
            SNG => Val::N(Num::Sng(self.single(v)?)),
            _ => Val::N(Num::Dbl(self.number(v)?.to_d())),
        })
    }

    /// CHKSTR
    pub(crate) fn string(&self, v: Val) -> R<u16> {
        match v {
            Val::S(d) => Ok(d),
            Val::N(_) => Err(MISMATCH),
        }
    }

    /// CHKNUM
    pub(crate) fn number(&self, v: Val) -> R<Num> {
        match v {
            Val::N(n) => Ok(n),
            Val::S(_) => Err(MISMATCH),
        }
    }

    /// FRCSNG
    pub(crate) fn single(&mut self, v: Val) -> R<u32> {
        let mut ev = Ev::default();
        let n = self.number(v)?.to_s(&mut ev);
        self.soft(ev, false)?;
        Ok(n)
    }

    /// FRCINT
    pub(crate) fn int(&self, v: Val) -> R<i16> {
        Ok(self.number(v)?.to_i()?)
    }

    /// FRQINT: an address, -32768 to 65535.
    pub(crate) fn address(&mut self, v: Val) -> R<u16> {
        let n = self.number(v)?;
        if let Num::Int(i) = n {
            return Ok(i as u16);
        }
        // Only with this exponent: 32768 to 65535, which wraps around.
        let s = self.single(v)?;
        let s = if mbf::s_exp(s) == 0x90 && !mbf::s_neg(s) {
            mbf::s_sub(s, 0x9100_0000, &mut Ev::default())
        } else {
            s
        };
        Ok(Num::Sng(s).to_i()? as u16)
    }

    /// CONINT: 0 to 255.
    pub(crate) fn byte_of(&self, v: Val) -> R<u8> {
        u8::try_from(self.int(v)?).map_err(|_| ILLEGAL)
    }

    /// GETBYT
    pub(crate) fn getbyt(&mut self) -> R<u8> {
        let v = self.formula()?;
        self.byte_of(v)
    }

    /// FRMQNT
    pub(crate) fn getadr(&mut self) -> R<u16> {
        let v = self.formula()?;
        self.address(v)
    }

    /// INTID2: 0 to 32767.
    pub(crate) fn intidx(&mut self) -> R<u16> {
        let v = self.formula()?;
        u16::try_from(self.int(v)?).map_err(|_| ILLEGAL)
    }

    // ---- functions ----

    fn varptr(&mut self) -> R<Val> {
        self.chrget();
        let as_text = self.accept(b'$');
        self.expect(b'(')?;
        if self.cur() == b'#' {
            let a = self.file_block()?;
            self.expect(b')')?;
            return Ok(Val::N(Num::Int(a as i16)));
        }
        let (ty, addr) = self.ptrget_old()?;
        self.expect(b')')?;
        let a = addr.ok_or(ILLEGAL)?;
        if as_text {
            let [low, high] = a.to_le_bytes();
            return self.text(&[ty, low, high]);
        }
        Ok(Val::N(Num::Int(a as i16)))
    }

    /// ISFUN: functions stored as FFh and a number.
    fn function(&mut self) -> R<Val> {
        let f = self.mem.byte(self.tp + 1);
        self.chrget();
        // LEFT$, RIGHT$, MID$
        if (0x81..=0x83).contains(&f) {
            return self.substring(f);
        }
        if f == 0x88 && self.cur() != b'(' {
            // RNDMON
            let n = self.rnd.next(Num::Int(1), &mut Ev::default());
            return Ok(Val::N(Num::Sng(n)));
        }
        self.fn_stack += 4;
        let mut v = self.parens()?;
        self.fn_stack -= 4;
        let mut ev = Ev::default();
        // SQR to ATN take a single.
        if (0x87..=0x8E).contains(&f) {
            v = Val::N(Num::Sng(self.number(v)?.to_s(&mut ev)));
        }
        let e = &mut ev;
        let x = match v {
            Val::N(Num::Sng(x)) => x,
            _ => 0,
        };
        let n = match f {
            0x84 => Num::Int(self.number(v)?.sign()),
            0x85 => self.number(v)?.int(),
            0x86 => self.number(v)?.abs(),
            0x87 => Num::Sng(mbf::sqr(x)?),
            0x88 => Num::Sng(self.rnd.next(Num::Sng(x), e)),
            0x89 => Num::Sng(mbf::sin(x, e)),
            0x8A => Num::Sng(mbf::log(x, e)?),
            0x8B => Num::Sng(mbf::exp(x, e)),
            0x8C => Num::Sng(mbf::cos(x, e)),
            0x8D => Num::Sng(mbf::tan(x, e)),
            0x8E => Num::Sng(mbf::atn(x, e)),
            0x8F => {
                // FRE
                if let Val::S(d) = v {
                    self.mem.free_str(d);
                    self.mem.collect();
                }
                unsigned(self.mem.fretop.wrapping_sub(self.mem.strend))
            }
            0x91 => Num::Int(i16::from(self.screen.pos) + 1),
            0x92 => {
                let d = self.string(v)?;
                Num::Int(self.mem.free_str(d).0.into())
            }
            0x93 => {
                let s = mbf::fout(self.number(v)?);
                return self.text(&s);
            }
            0x94 => self.val(v)?,
            0x95 => {
                let d = self.string(v)?;
                Num::Int(self.first_char(d)?.into())
            }
            0x96 => {
                let c = self.byte_of(v)?;
                return self.text(&[c]);
            }
            0x97 => {
                let a = self.address(v)?;
                Num::Int(self.peek(a).into())
            }
            0x98 => {
                let n = self.byte_of(v)?;
                return self.text(&vec![b' '; n.into()]);
            }
            0x99 => {
                let s = format!("{:o}", self.address(v)?);
                return self.text(s.as_bytes());
            }
            0x9A => {
                let s = format!("{:X}", self.address(v)?);
                return self.text(s.as_bytes());
            }
            0x9B => Num::Int(i16::from(self.printer.pos) + 1),
            0x9C => Num::Int(self.int(v)?),
            0x9D => Num::Sng(self.number(v)?.to_s(e)),
            0x9E => Num::Dbl(self.number(v)?.to_d()),
            0x9F => self.number(v)?.fix(),
            0xA3..=0xA5 => self.file_function(f, v)?,
            _ => return Err(LATER),
        };
        self.soft(ev, true)?;
        Ok(Val::N(n))
    }

    /// PEEK of BASIC's own segment. Other segments read as zero until phase 6.
    fn peek(&self, a: u16) -> u8 {
        match self.segment {
            None => self.mem.byte(a),
            Some(_) => 0,
        }
    }

    /// CVI, CVS, CVD, MKI$, MKS$, MKD$ (DSKCOM.ASM).
    fn disk_function(&mut self) -> R<Val> {
        let f = self.mem.byte(self.tp + 1);
        if !(0x81..=0x86).contains(&f) {
            return Err(LATER);
        }
        self.chrget();
        let v = self.parens()?;
        let bytes = match f {
            0x84 => self.int(v)?.to_le_bytes().to_vec(),
            0x85 => self.single(v)?.to_le_bytes().to_vec(),
            0x86 => self.number(v)?.to_d().to_le_bytes().to_vec(),
            _ => {
                let ty = [INT, SNG, DBL][usize::from(f - 0x81)];
                let d = self.string(v)?;
                let (len, addr) = self.mem.free_str(d);
                if len < ty {
                    return Err(ILLEGAL);
                }
                return Ok(self.load(Var { ty, addr }));
            }
        };
        self.text(&bytes)
    }

    /// DATE$, TIME$ and TIMER, which are extended statements that also have a value.
    fn word_value(&mut self) -> R<Val> {
        let now = self.clock.now();
        let s = match self.mem.byte(self.tp + 1) {
            0x8D => format!("{:02}-{:02}-{:04}", now.month, now.day, now.year),
            0x8E => format!("{:02}:{:02}:{:02}", now.hour, now.minute, now.second),
            0x94 => {
                self.chrget();
                let minutes = u64::from(now.hour) * 60 + u64::from(now.minute);
                let seconds = minutes * 60 + u64::from(now.second);
                let hundredths = seconds * 100 + u64::from(now.hundredth);
                let text = format!("{}.{:02}", hundredths / 100, hundredths % 100);
                let mut ev = Ev::default();
                let n = mbf::fin(text.as_bytes(), 0, false, &mut ev).num;
                return Ok(Val::N(Num::Sng(n.to_s(&mut ev))));
            }
            0x93 => return self.play_function(),
            _ => return Err(LATER),
        };
        self.chrget();
        self.text(s.as_bytes())
    }

    /// ASC2
    fn first_char(&mut self, d: u16) -> R<u8> {
        let (len, ptr) = self.mem.free_str(d);
        if len == 0 {
            return Err(ILLEGAL);
        }
        Ok(self.mem.byte(ptr))
    }

    /// VAL. Always a double, or an integer zero for an empty string.
    fn val(&mut self, v: Val) -> R<Num> {
        let d = self.string(v)?;
        let s = self.mem.str_bytes(d).to_vec();
        self.mem.free_str(d);
        if s.is_empty() {
            return Ok(Num::Int(0));
        }
        let start = s
            .iter()
            .position(|c| !matches!(c, b' ' | 9 | 10))
            .unwrap_or(s.len());
        let mut ev = Ev::default();
        let n = self.fin(&s, start, true, &mut ev)?.0;
        self.soft(ev, true)?;
        Ok(n)
    }

    /// FIN including "&" constants. Returns the number and where it ended.
    pub(crate) fn fin(
        &self,
        s: &[u8],
        start: usize,
        dbl: bool,
        ev: &mut Ev,
    ) -> Result<(Num, usize), BasicError> {
        if s.get(start) == Some(&b'&') {
            let (n, end) = octcns(s, start)?;
            return Ok((Num::Int(n as i16), end));
        }
        let p = mbf::fin(s, start, dbl, ev);
        Ok((p.num, p.end))
    }

    fn substring(&mut self, f: u8) -> R<Val> {
        self.expect(b'(')?;
        let v = self.formula()?;
        self.expect(b',')?;
        let d = self.string(v)?;
        let n = self.getbyt()?;
        if f != 0x83 {
            self.expect(b')')?;
            let len = self.mem.byte(d);
            let skip = if f == 0x81 { 0 } else { len.saturating_sub(n) };
            return self.cut(d, skip, n.min(len));
        }
        if n == 0 {
            return Err(ILLEGAL);
        }
        let count = self.midrst()?;
        let len = self.mem.byte(d);
        if n > len {
            return self.cut(d, 0, 0);
        }
        self.cut(d, n - 1, count.min(len - (n - 1)))
    }

    /// LEFT2: a copy of part of a string.
    fn cut(&mut self, d: u16, skip: u8, len: u8) -> R<Val> {
        let to = self.mem.space(len)?;
        let from = usize::from(self.mem.desc(d).1) + usize::from(skip);
        self.mem
            .bytes
            .copy_within(from..from + usize::from(len), to.into());
        self.mem.free_str(d);
        Ok(Val::S(self.mem.put_temp(len, to)?))
    }

    /// MIDRST: the optional third argument of MID$, and ")".
    pub(crate) fn midrst(&mut self) -> R<u8> {
        let mut n = 255;
        if self.cur() != b')' {
            self.expect(b',')?;
            n = self.getbyt()?;
        }
        self.expect(b')')?;
        Ok(n)
    }

    fn string_s(&mut self) -> R<Val> {
        self.chrget();
        self.expect(b'(')?;
        let n = self.getbyt()?;
        self.expect(b',')?;
        let v = self.formula()?;
        self.expect(b')')?;
        let c = match v {
            Val::S(d) => self.first_char(d)?,
            v => self.byte_of(v)?,
        };
        self.text(&vec![c; n.into()])
    }

    fn instr(&mut self) -> R<Val> {
        self.chrget();
        self.expect(b'(')?;
        let mut v = self.formula()?;
        let mut from = 1;
        if let Val::N(_) = v {
            from = self.byte_of(v)?;
            if from == 0 {
                return Err(ILLEGAL);
            }
            self.expect(b',')?;
            v = self.formula()?;
        }
        let a = self.string(v)?;
        self.expect(b',')?;
        let v = self.formula()?;
        self.expect(b')')?;
        let b = self.string(v)?;
        let skip = usize::from(from) - 1;
        let (s, find) = (self.mem.str_bytes(a), self.mem.str_bytes(b));
        let at = if skip >= s.len() {
            0
        } else if find.is_empty() {
            from.into()
        } else {
            s[skip..]
                .windows(find.len())
                .position(|w| w == find)
                .map_or(0, |i| i + skip + 1)
        };
        self.mem.free_str(b);
        self.mem.free_str(a);
        Ok(Val::N(Num::Int(at as i16)))
    }

    /// SCRENF: the character at a place on the screen, or its color.
    fn screen_function(&mut self) -> R<Val> {
        self.chrget();
        self.expect(b'(')?;
        let row = self.getbyt()?;
        // Not the row with the function keys.
        if !(1..=if self.keys_on { 24 } else { 25 }).contains(&row) {
            return Err(ILLEGAL);
        }
        self.expect(b',')?;
        let col = self.getbyt()?;
        if !(1..=self.screen.width).contains(&col) {
            return Err(ILLEGAL);
        }
        let color = self.accept(b',') && self.getbyt()? != 0;
        self.expect(b')')?;
        let (ch, attr) = self.con.cell(row, col);
        Ok(Val::N(Num::Int(if color { attr } else { ch }.into())))
    }

    /// FIXINP: INPUT$ from the keyboard.
    fn input_s(&mut self) -> R<Val> {
        self.chrget();
        self.expect(b'$')?;
        self.expect(b'(')?;
        let n = self.getbyt()?;
        if n == 0 {
            return Err(ILLEGAL);
        }
        if self.accept(b',') {
            let s = self.input_s_file(n)?;
            return self.text(&s);
        }
        self.expect(b')')?;
        let mut s = Vec::new();
        for _ in 0..n {
            s.push(self.con.wait_key().ok_or(Stop::Break)?);
        }
        self.text(&s)
    }

    // ---- DEF FN ----

    /// GETFNM: the variable that holds a function's definition.
    fn fn_name(&mut self) -> R<Var> {
        self.expect(t::FN)?;
        let name = self.name(0x80)?;
        let addr = self.mem.make_var(&name)?;
        Ok(Var { ty: name.ty, addr })
    }

    /// DEF FN: remember where the parameter list or "=" is.
    pub(crate) fn def_fn(&mut self) -> R<()> {
        let f = self.fn_name()?;
        if self.curlin == DIRECT {
            return Err(BasicError::ILLEGAL_DIRECT.into());
        }
        self.mem.set_word(f.addr, self.tp);
        if self.cur() == b'(' {
            loop {
                self.chrget();
                self.param()?;
                match self.cur() {
                    b')' => break,
                    b',' => {}
                    _ => return Err(SYNTAX),
                }
            }
        }
        self.tp = self.skip(self.tp, false).0;
        Ok(())
    }

    /// A parameter in a definition. It is created as an ordinary variable too.
    fn param(&mut self) -> R<Name> {
        let name = self.name(0)?;
        self.mem.make_var(&name)?;
        Ok(name)
    }

    /// FNDOER
    fn fn_call(&mut self) -> R<Val> {
        let f = self.fn_name()?;
        let mut def = self.mem.word(f.addr);
        if def == 0 {
            return Err(BasicError::UNDEFINED_FUNCTION.into());
        }
        let used = self.fn_stack;
        let mut args = Vec::new();
        if self.mem.byte(def) == b'(' {
            if self.cur() != b'(' {
                return Err(SYNTAX);
            }
            loop {
                // Both lists are now at "(" or ",".
                self.chrget();
                let call = std::mem::replace(&mut self.tp, def);
                self.chrget();
                let name = self.param()?;
                def = std::mem::replace(&mut self.tp, call);
                let v = self.formula()?;
                let v = self.convert(v, name.ty)?;
                self.fn_stack += 14;
                self.getstk(4)?;
                args.push((name, v));
                match self.cur() {
                    b')' => break,
                    b',' if self.mem.byte(def) == b',' => {}
                    _ => return Err(SYNTAX),
                }
            }
        }
        let start = self.mem.prmtop;
        let mut block = Block { start, end: start };
        let some = !args.is_empty();
        while let Some((name, v)) = args.pop() {
            let addr = self.mem.add_param(&mut block, &name)?;
            self.assign(Var { ty: name.ty, addr }, v)?;
        }
        if some {
            self.chrget();
            if self.mem.byte(def) != b')' {
                return Err(SYNTAX);
            }
            def = self.after(def);
        }
        let old = std::mem::replace(&mut self.mem.params, block);
        self.fn_stack = used + 14 + (old.end - old.start);
        self.getstk(2)?;
        let call = std::mem::replace(&mut self.tp, def);
        self.expect(t::EQUL)?;
        let mut v = self.formula()?;
        if !self.end() {
            return Err(SYNTAX);
        }
        if let Val::S(d) = v {
            if !self.mem.is_temp(d) {
                let (len, ptr) = self.mem.copy_str(d)?;
                v = Val::S(self.mem.put_temp(len, ptr)?);
            }
        }
        self.tp = call;
        self.mem.params = old;
        self.mem.prmtop = start;
        self.fn_stack = used;
        self.convert(v, f.ty)
    }
}
