//! Tokenizer. Port of CRUNCH (GWMAIN.ASM), CRUNCX (IBMRES.ASM), LINGET (GWMAIN.ASM)
//! and OCTCNS (GWEVAL.ASM).

use crate::error::BasicError;
use crate::mbf::{fin, Ev, Num};
use crate::tokens::{self as t, Tok};

/// KBFLEN: the crunch buffer is a quarter longer than the 255 byte line buffer.
const KBFLEN: usize = 255 + 255 / 4;

/// DONUM: what a digit means at this point in the line.
#[derive(Clone, Copy, PartialEq)]
enum NumMode {
    Float,
    Line,
    InName,
}

struct Cruncher<'a> {
    src: &'a [u8],
    out: Vec<u8>,
    donum: NumMode,
    /// DORES: inside DATA, copy without crunching.
    data: bool,
}

/// MAKUPL's letter, digit test (TSTANM).
pub(crate) fn is_alnum(c: u8) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit()
}

fn at(src: &[u8], i: usize) -> u8 {
    src.get(i).copied().unwrap_or(0)
}

/// CHRGTR on untokenized text: the index of the next byte that is not blank.
fn chrgtr(src: &[u8], mut i: usize) -> usize {
    loop {
        i += 1;
        if !matches!(at(src, i), b' ' | 9 | 10) {
            return i;
        }
    }
}

/// BAKSP: back up over blanks eaten after a number.
fn baksp(src: &[u8], mut i: usize) -> usize {
    while i > 0 && matches!(at(src, i - 1), b' ' | 9 | 10) {
        i -= 1;
    }
    i
}

/// LINGET on text. Returns the value and the index of the terminating byte. A digit
/// that would pass 65529 is left unread.
pub fn linget(src: &[u8], start: usize) -> (u16, usize) {
    let mut n = 0u16;
    let mut i = start;
    while matches!(at(src, i), b' ' | 9 | 10) {
        i += 1;
    }
    while at(src, i).is_ascii_digit() && n <= 6552 {
        n = n * 10 + u16::from(at(src, i) - b'0');
        i = chrgtr(src, i);
    }
    (n, i)
}

/// OCTCNS: `i` is at the "&". Octal digits may be separated by blanks, hex may not.
pub fn octcns(src: &[u8], i: usize) -> Result<(u16, usize), BasicError> {
    let mut n = 0u16;
    let mut i = chrgtr(src, i);
    match at(src, i).to_ascii_uppercase() {
        b'H' => {
            for _ in 0..5 {
                i += 1;
                match char::from(at(src, i)).to_digit(16) {
                    Some(d) => n = n << 4 | d as u16,
                    None => return Ok((n, i)),
                }
            }
            return Err(BasicError::OVERFLOW);
        }
        b'O' => i = chrgtr(src, i),
        _ => {}
    }
    loop {
        match at(src, i) {
            c @ b'0'..=b'7' => {
                if n > 0x1FFF {
                    return Err(BasicError::OVERFLOW);
                }
                n = n << 3 | u16::from(c - b'0');
            }
            b'8' | b'9' => return Err(BasicError::SYNTAX),
            _ => return Ok((n, i)),
        }
        i = chrgtr(src, i);
    }
}

/// Outcome of searching one reserved word table (TRYAGA/LOPPSI).
fn search(table: &[(&str, Tok)], src: &[u8], i: usize) -> Option<(Tok, usize)> {
    for (word, tok) in table {
        let w = word.as_bytes();
        if !(0..w.len()).all(|k| at(src, i + k).to_ascii_uppercase() == w[k]) {
            continue;
        }
        let end = i + w.len();
        let free = w.ends_with(b"(") || matches!(tok, Tok::S(t::FN | t::USR));
        let next = at(src, end).to_ascii_uppercase();
        if !free && (next == b'.' || is_alnum(next)) {
            return None;
        }
        return Some((*tok, end));
    }
    None
}

/// CHKRES: advances over the bytes that match, even when the whole does not.
fn chkres(src: &[u8], i: &mut usize, word: &[u8]) -> bool {
    for &c in word {
        if at(src, *i).to_ascii_uppercase() != c {
            return false;
        }
        *i += 1;
    }
    true
}

/// "GO TO" and "GO SUB". CHRGTR steps over one byte before looking, so the byte after
/// "GO " is never examined; that is why SUBTEX holds only "UB" and why "GO TO" with a
/// single space is spelled out in RESLST.
fn go_words(src: &[u8], i: usize) -> Option<(u8, usize)> {
    let mut p = i;
    if !chkres(src, &mut p, b"GO ") || at(src, p) == 0 {
        return None;
    }
    p = chrgtr(src, p);
    if chkres(src, &mut p, b"TO") {
        return Some((t::GOTO, p));
    }
    chkres(src, &mut p, b"UB").then_some((t::GOSUB, p))
}

impl Cruncher<'_> {
    /// KRNSAV
    fn save(&mut self, b: u8) -> Result<(), BasicError> {
        self.out.push(b);
        if self.out.len() >= KBFLEN - 3 {
            return Err(BasicError::LINE_BUFFER_OVERFLOW);
        }
        Ok(())
    }

    fn save_word(&mut self, tok: u8, v: u16) -> Result<(), BasicError> {
        self.save(tok)?;
        self.save(v as u8)?;
        self.save((v >> 8) as u8)
    }

    /// STUFFH: store `c`, whose last source byte is at `i`, and act on ":", DATA and REM.
    fn stuff(&mut self, c: u8, i: usize) -> Result<usize, BasicError> {
        self.save(c)?;
        match c {
            b':' => {
                self.data = false;
                self.donum = NumMode::Float;
            }
            t::DATA => {
                self.data = true;
                self.donum = NumMode::Line;
            }
            t::REM => return self.copy_until(0, i + 1),
            _ => {}
        }
        Ok(i + 1)
    }

    /// STR1: copy up to and including `end`.
    fn copy_until(&mut self, end: u8, mut i: usize) -> Result<usize, BasicError> {
        loop {
            let c = at(self.src, i);
            if c == 0 {
                return Ok(i);
            }
            if c == end {
                return self.stuff(c, i);
            }
            self.save(c)?;
            i += 1;
        }
    }

    /// NOTFN2: store a one byte token. `i` is at the last source byte of the word.
    fn word(&mut self, tok: u8, i: usize) -> Result<usize, BasicError> {
        self.donum = if t::LINRES.contains(&tok) {
            NumMode::Line
        } else {
            NumMode::Float
        };
        match tok {
            t::ELSE => self.save(b':')?,
            t::WHILE => {
                self.save(t::WHILE)?;
                return self.stuff(t::PLUS, i);
            }
            _ => {}
        }
        self.stuff(tok, i)
    }

    /// RENCRN: two byte tokens.
    fn word2(&mut self, prefix: u8, tok: u8, end: usize) -> Result<usize, BasicError> {
        self.save(prefix)?;
        self.donum = NumMode::Float;
        self.save(tok)?;
        Ok(end)
    }

    fn letter(&mut self, i: usize) -> Result<usize, BasicError> {
        let src = self.src;
        if let Some((tok, p)) = go_words(src, i) {
            // Here the source jumps to NOTFN2 with the pointer already past the word, so
            // the byte after it is lost.
            let last = if at(src, p) == 0 { p - 1 } else { p };
            return self.word(tok, last);
        }
        let hit = search(t::RESLST, src, i).or_else(|| search(t::RESLSX, src, i));
        match hit {
            Some((Tok::S(tok), end)) => self.word(tok, end - 1),
            Some((Tok::F(tok), end)) => self.word2(t::PFX_FUN, tok, end),
            Some((Tok::X(tok), end)) => self.word2(t::PFX_XSTMT, tok, end),
            Some((Tok::G(tok), end)) => self.word2(t::PFX_XFUN, tok, end),
            None => {
                // NOTRFN: a variable name.
                self.donum = NumMode::InName;
                let mut i = i;
                loop {
                    self.save(at(src, i).to_ascii_uppercase())?;
                    i += 1;
                    let c = at(src, i).to_ascii_uppercase();
                    if !is_alnum(c) && c != b'.' {
                        return Ok(i);
                    }
                }
            }
        }
    }

    /// NUMTRY
    fn number(&mut self, i: usize, ev: &mut Ev) -> Result<usize, BasicError> {
        let c = at(self.src, i);
        match self.donum {
            NumMode::InName => self.stuff(c, i),
            NumMode::Line if c == b'.' => self.stuff(c, i),
            NumMode::Line => {
                let (n, end) = linget(self.src, i);
                self.save_word(t::LINCON, n)?;
                Ok(baksp(self.src, end))
            }
            NumMode::Float => {
                let p = fin(self.src, i, false, ev);
                match p.num {
                    Num::Int(n @ 0..=9) => self.save(t::ONECON + n as u8)?,
                    Num::Int(n @ 10..=255) => {
                        self.save(t::IN2CON)?;
                        self.save(n as u8)?;
                    }
                    Num::Int(n) => self.save_word(t::INTCON, n as u16)?,
                    Num::Sng(v) => {
                        self.save(t::SNGCON)?;
                        for b in v.to_le_bytes() {
                            self.save(b)?;
                        }
                    }
                    Num::Dbl(v) => {
                        self.save(t::DBLCON)?;
                        for b in v.to_le_bytes() {
                            self.save(b)?;
                        }
                    }
                }
                Ok(baksp(self.src, p.end))
            }
        }
    }

    /// SRCSPC, NOTRS1, CKSNGQ, NTSNGT
    fn special(&mut self, i: usize) -> Result<usize, BasicError> {
        let c = at(self.src, i);
        let tok = match t::SPCTAB.iter().find(|(s, _)| *s == c) {
            Some((_, tok)) => *tok,
            None if c < b' ' && c != 9 && c != 10 => b' ',
            None => c,
        };
        if self.donum == NumMode::InName {
            self.donum = NumMode::Float;
        }
        match tok {
            t::SNGQ => {
                self.save(b':')?;
                self.save(t::REM)?;
                self.save(t::SNGQ)?;
                self.copy_until(0, i + 1)
            }
            b'&' => {
                let hex = at(self.src, chrgtr(self.src, i)).eq_ignore_ascii_case(&b'H');
                let (n, end) = octcns(self.src, i)?;
                self.save_word(if hex { t::HEXCON } else { t::OCTCON }, n)?;
                Ok(end)
            }
            _ => self.stuff(tok, i),
        }
    }
}

/// Crunch one line, without its line number. The result has no trailing zeros. `ev`
/// collects "Overflow" messages from numeric constants, which do not stop the line.
pub fn crunch(line: &[u8], ev: &mut Ev) -> Result<Vec<u8>, BasicError> {
    let mut k = Cruncher {
        src: line,
        out: Vec::new(),
        donum: NumMode::Float,
        data: false,
    };
    let mut i = 0;
    loop {
        let c = at(line, i);
        i = match c {
            0 => return Ok(k.out),
            b'"' => {
                k.save(c)?;
                k.copy_until(b'"', i + 1)?
            }
            b' ' => k.stuff(c, i)?,
            _ if k.data => k.stuff(c, i)?,
            0x80.. => i + 1,
            b'?' => k.word(t::PRINT, i)?,
            b'a'..=b'z' | b'A'..=b'Z' => k.letter(i)?,
            b'0'..=b'9' | b'.' => k.number(i, ev)?,
            _ => k.special(i)?,
        };
    }
}
