//! Program text in the 64K data segment: a chain of lines, each a two byte link to the
//! next, a two byte number, the crunched text and a zero. A zero link ends the program.
//! Port of FNDLIN, CHEAD, MAIN's line insertion and RESEQ (GWMAIN.ASM), and DELETE and
//! DEL (GWLIST.ASM).

use crate::error::BasicError;
use crate::list::token_len;
use crate::tokens as t;
use crate::vars::{PARMS, TEMPST};

/// Where 3.23 puts the first line. The byte before it is always zero.
pub const TXTTAB: u16 = 4718;
/// `memsiz` with the default 512 byte stack above it.
pub const MEMSIZ: u16 = 65020;
/// Highest line number that can be stored.
pub const MAX_LINE: u16 = 65529;

/// The data segment, with the pointers that bound the program.
pub struct Memory {
    pub bytes: Vec<u8>,
    /// First byte after the program, where variables start. After loading a tokenized
    /// file one more byte lies between them.
    pub vartab: u16,
    /// Start of the arrays, right after the simple variables.
    pub arytab: u16,
    /// End of the arrays. The free space starts here.
    pub strend: u16,
    /// Highest free byte. Strings are allocated downwards from `memsiz` to here.
    pub fretop: u16,
    /// Highest byte the program may use.
    pub memsiz: u16,
    /// Next free string temporary, in `TEMPST..DSCTMP`.
    pub temppt: u16,
    /// Active DEF FN parameters, and the end of all parameter blocks in `PARMS..`.
    pub params: Block,
    pub prmtop: u16,
}

/// A stretch of memory holding DEF FN parameters in the format of simple variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub start: u16,
    pub end: u16,
}

/// FNDLIN's three results.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Find {
    /// Address of the line and of the one after it.
    Found(u16, u16),
    /// Address of the first line with a higher number.
    Before(u16),
    /// Address of the zero link that ends the program.
    End(u16),
}

impl Find {
    /// The address FNDLIN leaves in BC.
    pub fn addr(self) -> u16 {
        match self {
            Find::Found(a, _) | Find::Before(a) | Find::End(a) => a,
        }
    }
}

/// A reference RENUM could not resolve, and the line holding it.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Undefined {
    pub target: u16,
    pub line: u16,
}

impl Default for Memory {
    fn default() -> Self {
        Self::new()
    }
}

impl Memory {
    pub fn new() -> Self {
        let mut m = Memory {
            bytes: vec![0; 0x10000],
            vartab: 0,
            arytab: 0,
            strend: 0,
            fretop: MEMSIZ,
            memsiz: MEMSIZ,
            temppt: TEMPST,
            params: Block {
                start: PARMS,
                end: PARMS,
            },
            prmtop: PARMS,
        };
        m.set_word(0x30, TXTTAB);
        m.scratch();
        m
    }

    pub fn word(&self, a: u16) -> u16 {
        u16::from_le_bytes([
            self.bytes[a as usize],
            self.bytes[a.wrapping_add(1) as usize],
        ])
    }

    pub fn set_word(&mut self, a: u16, v: u16) {
        let [lo, hi] = v.to_le_bytes();
        self.bytes[a as usize] = lo;
        self.bytes[a.wrapping_add(1) as usize] = hi;
    }

    /// SCRATH: remove the program.
    pub fn scratch(&mut self) {
        self.bytes[TXTTAB as usize - 1] = 0;
        self.set_word(TXTTAB, 0);
        self.vartab = TXTTAB + 2;
        self.clear_vars();
    }

    pub fn is_empty(&self) -> bool {
        self.word(TXTTAB) == 0
    }

    /// Addresses of all lines, in order.
    pub fn lines(&self) -> impl Iterator<Item = u16> + '_ {
        let step = |a: u16| (self.word(a) != 0).then_some(a);
        std::iter::successors(step(TXTTAB), move |&a| step(self.word(a)))
    }

    pub fn line_number(&self, addr: u16) -> u16 {
        self.word(addr + 2)
    }

    /// The crunched text of a line, without the closing zero.
    pub fn line_text(&self, addr: u16) -> &[u8] {
        &self.bytes[addr as usize + 4..self.word(addr) as usize - 1]
    }

    pub fn find(&self, n: u16) -> Find {
        let mut a = TXTTAB;
        while self.word(a) != 0 {
            match self.line_number(a) {
                m if m == n => return Find::Found(a, self.word(a)),
                m if m > n => return Find::Before(a),
                _ => a = self.word(a),
            }
        }
        Find::End(a)
    }

    /// Replace the bytes `from..to` and move the rest of the program and its links.
    fn splice(&mut self, from: u16, to: u16, with: &[u8]) -> Result<(), BasicError> {
        let size = self.vartab as usize - (to - from) as usize + with.len();
        if size > self.memsiz as usize {
            return Err(BasicError::OUT_OF_MEMORY);
        }
        let new_end = size as u16;
        let shifted = |a: u16| (a as usize + with.len() - (to - from) as usize) as u16;
        // Links from `to` on point past the change.
        let mut a = to;
        while self.word(a) != 0 {
            let next = self.word(a);
            self.set_word(a, shifted(next));
            a = next;
        }
        let dest = from as usize + with.len();
        self.bytes
            .copy_within(to as usize..self.vartab as usize, dest);
        self.bytes[from as usize..dest].copy_from_slice(with);
        self.vartab = new_end;
        self.clear_vars();
        Ok(())
    }

    /// BINLOD and LINKER: take a tokenized program and rebuild its links.
    pub fn load_binary(&mut self, code: &[u8]) -> Result<(), BasicError> {
        let start = TXTTAB as usize;
        if start + code.len() + 2 > self.memsiz as usize {
            return Err(BasicError::OUT_OF_MEMORY);
        }
        // LINKER goes on until it finds a zero link, whatever the length of the file. So a file with
        // nothing but FFh and a Ctrl-Z brings back the program that was there: the Ctrl-Z makes its
        // first link nonzero again, and it is no longer protected.
        self.bytes[start..start + code.len()].copy_from_slice(code);
        let end = usize::from(self.memsiz) - 2;
        let mut a = start;
        while a + 4 < end && self.word(a as u16) != 0 {
            let mut p = a + 4;
            while p < end && self.bytes[p] != 0 {
                // A prefix such as FDh can be the last character of a comment.
                p += match self.bytes[p] {
                    0x80.. => 1,
                    c => token_len(c),
                };
            }
            let next = p.min(end) + 1;
            self.set_word(a as u16, next as u16);
            a = next;
        }
        if a + 4 >= end {
            self.scratch();
            return Err(BasicError::OUT_OF_MEMORY);
        }
        // 3.23 counts the byte behind the program too, the Ctrl-Z. SAVE writes it again.
        self.vartab = a as u16 + 3;
        self.clear_vars();
        Ok(())
    }

    /// A numbered line typed in direct mode or read from a file. Empty text deletes.
    pub fn store_line(&mut self, n: u16, text: &[u8]) -> Result<(), BasicError> {
        let (from, to) = match self.find(n) {
            Find::Found(a, next) => (a, next),
            _ if text.is_empty() => return Err(BasicError::UNDEFINED_LINE),
            other => (other.addr(), other.addr()),
        };
        if text.is_empty() {
            return self.splice(from, to, &[]);
        }
        let mut line = Vec::with_capacity(text.len() + 5);
        let next = from as usize + text.len() + 5;
        line.extend((next.min(0xFFFF) as u16).to_le_bytes());
        line.extend(n.to_le_bytes());
        line.extend(text);
        line.push(0);
        self.splice(from, to, &line)
    }

    /// DELETE. `last` is None for "DELETE n-", which the manual allows. A last line that
    /// is given must exist.
    pub fn delete(&mut self, first: u16, last: Option<u16>) -> Result<(), BasicError> {
        let from = self.find(first).addr();
        let to = match last.map(|n| self.find(n)) {
            // No line has this number, so this is the end.
            None => self.find(u16::MAX).addr(),
            Some(Find::Found(_, next)) => next,
            Some(_) => return Err(BasicError::ILLEGAL_CALL),
        };
        if from >= to {
            return Err(BasicError::ILLEGAL_CALL);
        }
        self.splice(from, to, &[])
    }

    /// RESEQ. References to missing lines are left alone and returned for the
    /// "Undefined line" messages.
    pub fn renum(&mut self, new: u16, old: u16, inc: u16) -> Result<Vec<Undefined>, BasicError> {
        if inc == 0 {
            return Err(BasicError::ILLEGAL_CALL);
        }
        let from = self.find(old).addr();
        // The new numbers may not reach back over lines that keep theirs.
        if self.find(new).addr() < from {
            return Err(BasicError::ILLEGAL_CALL);
        }
        let mut map = Vec::new();
        let mut next = u32::from(new);
        for a in self.lines() {
            let n = self.line_number(a);
            if a < from {
                map.push((n, n));
                continue;
            }
            if next > u32::from(MAX_LINE) {
                return Err(BasicError::ILLEGAL_CALL);
            }
            map.push((n, next as u16));
            next += u32::from(inc);
        }
        let mut undefined = Vec::new();
        let lines: Vec<u16> = self.lines().collect();
        for (&a, &(line, new)) in lines.iter().zip(&map) {
            for at in line_refs(self.line_text(a)) {
                let at = a + 4 + at as u16;
                let target = self.word(at);
                match map.binary_search_by_key(&target, |m| m.0) {
                    Ok(i) => self.set_word(at, map[i].1),
                    Err(_) => undefined.push(Undefined { target, line }),
                }
            }
            self.set_word(a + 2, new);
        }
        Ok(undefined)
    }
}

/// SCNPGM: offsets of the line numbers a line refers to. The 0 of ON ERROR GOTO 0 is not
/// one. Unlike the source, quoted text and remarks are not searched for tokens.
fn line_refs(text: &[u8]) -> Vec<usize> {
    let mut refs = Vec::new();
    let mut quoted = false;
    // Last two tokens that are not blanks.
    let mut before = [0u8; 2];
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if c == b'"' {
            quoted = !quoted;
        }
        if quoted {
            i += 1;
            continue;
        }
        if c == t::REM {
            break;
        }
        if c == t::LINCON && i + 2 < text.len() {
            let zero = text[i + 1] == 0 && text[i + 2] == 0;
            if !(zero && before == [t::ERROR, t::GOTO]) {
                refs.push(i + 1);
            }
        }
        if c != b' ' {
            before = [before[1], c];
        }
        i += token_len(c);
    }
    refs
}
