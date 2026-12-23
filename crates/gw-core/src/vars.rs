//! Variables, arrays and string space in the data segment. Port of PTRGET's table code
//! (BIPTRG.ASM) and of the string allocator, temporaries and collector (BISTRS.ASM).
//!
//! A simple variable is a type byte (the size of its value: 2, 3, 4 or 8), two name
//! characters, a count, that many further characters with the high bit set, and the value.
//! An array has the same head, then a size word, the number of dimensions, the
//! dimensions (last one first) and the elements. A string value is a descriptor: length
//! and address.

use crate::error::BasicError;
use crate::program::{Block, Memory};

/// The crunched direct mode line follows a ":" at KBUF - 1.
pub const KBUF: u16 = 0x0501;
/// Lines read by INPUT and LINE INPUT. BUF - 1 takes a comma.
pub const BUF: u16 = 0x0701;
/// Ten string temporaries, then DSCTMP.
pub const TEMPST: u16 = 0x0900;
pub const DSCTMP: u16 = TEMPST + 30;
/// Three zeros: the empty string an unset variable reads as.
pub const NULLSTR: u16 = 0x0930;
/// DEF FN parameter blocks.
pub const PARMS: u16 = 0x0A00;
const PARMS_END: u16 = 0x0E00;
/// PRMSIZ: limit of one block.
pub const PRMSIZ: u16 = 100;

pub const INT: u8 = 2;
pub const STR: u8 = 3;
pub const SNG: u8 = 4;
pub const DBL: u8 = 8;

/// Name and type as stored in the tables, without the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    pub ty: u8,
    /// Two characters, the count, the rest.
    key: Vec<u8>,
}

impl Name {
    /// `chars` are upper case letters, digits and dots. DEF FN names have the high bit
    /// set on the first.
    pub fn new(ty: u8, chars: &[u8]) -> Self {
        let mut key = vec![chars[0], chars.get(1).copied().unwrap_or(0)];
        let rest = chars.get(2..).unwrap_or(&[]);
        key.push(rest.len() as u8);
        key.extend(rest.iter().map(|c| c | 0x80));
        Name { ty, key }
    }

    /// Type and name as they are in the tables.
    pub fn head(&self) -> Vec<u8> {
        let mut h = vec![self.ty];
        h.extend(&self.key);
        h
    }

    fn len(&self) -> u16 {
        self.key.len() as u16 + 1
    }
}

type R<T> = Result<T, BasicError>;

impl Memory {
    pub fn byte(&self, a: u16) -> u8 {
        self.bytes[a as usize]
    }

    /// The part of CLEARC that empties variables and strings.
    pub fn clear_vars(&mut self) {
        self.arytab = self.vartab;
        self.strend = self.vartab;
        self.fretop = self.memsiz;
        self.reset_temps();
    }

    /// The part of STKINI that drops string temporaries and DEF FN parameters.
    pub fn reset_temps(&mut self) {
        self.temppt = TEMPST;
        self.params = Block {
            start: PARMS,
            end: PARMS,
        };
        self.prmtop = PARMS;
    }

    fn put(&mut self, a: u16, data: &[u8]) {
        self.bytes[a as usize..a as usize + data.len()].copy_from_slice(data);
    }

    /// Does the entry at `a` carry this name? Returns the address after the name.
    fn matches(&self, a: u16, name: &Name) -> Option<u16> {
        let at = a as usize;
        let same =
            self.bytes[at] == name.ty && self.bytes[at + 1..].starts_with(name.key.as_slice());
        same.then(|| a + name.len())
    }

    /// Address after the name of the entry at `a`.
    pub(crate) fn after_name(&self, a: u16) -> u16 {
        a + 4 + u16::from(self.byte(a + 3))
    }

    fn find_in(&self, block: Block, name: &Name) -> Option<u16> {
        let mut a = block.start;
        while a < block.end {
            if let Some(v) = self.matches(a, name) {
                return Some(v);
            }
            a = self.after_name(a) + u16::from(self.byte(a));
        }
        None
    }

    /// Address of a simple variable's value. DEF FN parameters hide variables.
    pub fn find_var(&self, name: &Name) -> Option<u16> {
        let simple = Block {
            start: self.vartab,
            end: self.arytab,
        };
        self.find_in(self.params, name)
            .or_else(|| self.find_in(simple, name))
    }

    /// REASON: make sure `end` leaves room below the strings.
    fn reason(&mut self, end: usize) -> R<()> {
        if end > self.fretop as usize {
            self.collect();
            if end > self.fretop as usize {
                return Err(BasicError::OUT_OF_MEMORY);
            }
        }
        Ok(())
    }

    /// SMKVAR: find a simple variable or create it, set to zero.
    pub fn make_var(&mut self, name: &Name) -> R<u16> {
        if let Some(a) = self.find_var(name) {
            return Ok(a);
        }
        let size = name.len() + u16::from(name.ty);
        self.reason(self.strend as usize + size as usize)?;
        let at = self.arytab;
        self.bytes
            .copy_within(at as usize..self.strend as usize, (at + size) as usize);
        self.arytab += size;
        self.strend += size;
        self.put(at, &[name.ty]);
        self.put(at + 1, &name.key);
        let value = at + name.len();
        self.bytes[value as usize..self.arytab as usize].fill(0);
        Ok(value)
    }

    /// Address of an array's size word.
    pub fn find_array(&self, name: &Name) -> Option<u16> {
        let mut a = self.arytab;
        while a < self.strend {
            if let Some(v) = self.matches(a, name) {
                return Some(v);
            }
            let v = self.after_name(a);
            a = v + 2 + self.word(v);
        }
        None
    }

    /// NOTFDD: create an array. `sizes` holds the number of elements in each dimension,
    /// first subscript first.
    pub fn make_array(&mut self, name: &Name, sizes: &[u16]) -> R<u16> {
        let mut total = u32::from(name.ty);
        for &n in sizes {
            total *= u32::from(n);
            // The source says "Subscript out of range" here, 3.23 does not.
            if total > 0xFFFF {
                return Err(BasicError::OUT_OF_MEMORY);
            }
        }
        let head = 1 + 2 * sizes.len() as u32;
        let end = self.strend as usize + name.len() as usize + 2 + (head + total) as usize;
        self.reason(end)?;
        let at = self.strend;
        self.put(at, &[name.ty]);
        self.put(at + 1, &name.key);
        let v = at + name.len();
        self.bytes[v as usize..end].fill(0);
        self.set_word(v, (head + total) as u16);
        self.bytes[v as usize + 2] = sizes.len() as u8;
        for (i, &n) in sizes.iter().rev().enumerate() {
            self.set_word(v + 3 + 2 * i as u16, n);
        }
        self.strend = end as u16;
        Ok(v)
    }

    /// GETDEF: address of an element. `v` is the array's size word, `index` counts from 0.
    pub fn element(&self, v: u16, ty: u8, index: &[u16]) -> R<u16> {
        let dims = usize::from(self.byte(v + 2));
        if dims != index.len() {
            return Err(BasicError::SUBSCRIPT);
        }
        let mut n = 0u16;
        for (i, &x) in index.iter().rev().enumerate() {
            let size = self.word(v + 3 + 2 * i as u16);
            if x >= size {
                return Err(BasicError::SUBSCRIPT);
            }
            n = n * size + x;
        }
        Ok(v + 3 + 2 * dims as u16 + n * u16::from(ty))
    }

    /// ERASE, given the array's size word.
    pub fn erase(&mut self, name: &Name) -> R<()> {
        let v = self.find_array(name).ok_or(BasicError::ILLEGAL_CALL)?;
        let (from, to) = (v - name.len(), v + 2 + self.word(v));
        self.bytes
            .copy_within(to as usize..self.strend as usize, from as usize);
        self.strend -= to - from;
        Ok(())
    }

    /// FINVLS: start a new parameter block. The caller fills it and makes it active.
    pub fn add_param(&mut self, block: &mut Block, name: &Name) -> R<u16> {
        let size = name.len() + u16::from(name.ty);
        if block.end - block.start + size >= PRMSIZ {
            return Err(BasicError::ILLEGAL_CALL);
        }
        if block.end + size > PARMS_END {
            return Err(BasicError::OUT_OF_MEMORY);
        }
        let at = block.end;
        self.put(at, &[name.ty]);
        self.put(at + 1, &name.key);
        let value = at + name.len();
        self.bytes[value as usize..(at + size) as usize].fill(0);
        block.end += size;
        self.prmtop = block.end;
        Ok(value)
    }

    /// Length and address held by a descriptor.
    pub fn desc(&self, d: u16) -> (u8, u16) {
        (self.byte(d), self.word(d + 1))
    }

    pub fn set_desc(&mut self, d: u16, len: u8, ptr: u16) {
        self.bytes[d as usize] = len;
        self.set_word(d + 1, ptr);
    }

    pub fn str_bytes(&self, d: u16) -> &[u8] {
        let (len, ptr) = self.desc(d);
        &self.bytes[ptr as usize..ptr as usize + len as usize]
    }

    /// GETSPA: room for `len` bytes of string.
    pub fn space(&mut self, len: u8) -> R<u16> {
        let fits = |m: &Memory| {
            m.fretop
                .checked_sub(u16::from(len))
                .filter(|&top| top >= m.strend)
        };
        let top = match fits(self) {
            Some(top) => top,
            None => {
                self.collect();
                fits(self).ok_or(BasicError::OUT_OF_STRING_SPACE)?
            }
        };
        self.fretop = top;
        Ok(top + 1)
    }

    /// PUTNEW: a temporary descriptor for a string.
    pub fn put_temp(&mut self, len: u8, ptr: u16) -> R<u16> {
        let d = self.temppt;
        if d >= DSCTMP {
            return Err(BasicError::FORMULA_TOO_COMPLEX);
        }
        self.set_desc(d, len, ptr);
        self.temppt += 3;
        Ok(d)
    }

    pub fn is_temp(&self, d: u16) -> bool {
        (TEMPST..DSCTMP).contains(&d)
    }

    /// FRETMS: release `d` if it is the newest temporary.
    pub fn free_temp(&mut self, d: u16) -> bool {
        let last = self.temppt > TEMPST && self.temppt - 3 == d;
        if last {
            self.temppt = d;
        }
        last
    }

    /// FRETMP: also give back the string if it was the newest temporary and is the lowest
    /// in string space. The bytes stay readable until the next allocation.
    pub fn free_str(&mut self, d: u16) -> (u8, u16) {
        let (len, ptr) = self.desc(d);
        if self.free_temp(d) && ptr.wrapping_sub(1) == self.fretop {
            self.fretop += u16::from(len);
        }
        (len, ptr)
    }

    /// STRCPY: copy a string into string space.
    pub fn copy_str(&mut self, d: u16) -> R<(u8, u16)> {
        let to = self.space(self.byte(d))?;
        let (len, from) = self.desc(d);
        self.bytes
            .copy_within(from as usize..from as usize + len as usize, to as usize);
        Ok((len, to))
    }

    /// A temporary holding `s`.
    pub fn new_str(&mut self, s: &[u8]) -> R<u16> {
        let len = u8::try_from(s.len()).map_err(|_| BasicError::STRING_TOO_LONG)?;
        let to = self.space(len)?;
        self.put(to, s);
        self.put_temp(len, to)
    }

    /// GARBA2: compact string space. The source moves one string per scan, highest first;
    /// sorting the descriptors gives the same layout.
    pub fn collect(&mut self) {
        let mut found: Vec<(u16, u16)> = Vec::new();
        let (low, high) = (self.strend, self.memsiz);
        let mut look = |m: &Memory, d: u16| {
            let (len, ptr) = m.desc(d);
            if len != 0 && ptr > low && ptr <= high {
                found.push((ptr, d));
            }
        };
        for d in (TEMPST..self.temppt).step_by(3) {
            look(self, d);
        }
        for (start, end) in [(self.vartab, self.arytab), (PARMS, self.prmtop)] {
            let mut a = start;
            while a < end {
                let (ty, v) = (self.byte(a), self.after_name(a));
                if ty == STR {
                    look(self, v);
                }
                a = v + u16::from(ty);
            }
        }
        let mut a = self.arytab;
        while a < self.strend {
            let (ty, v) = (self.byte(a), self.after_name(a));
            let end = v + 2 + self.word(v);
            if ty == STR {
                let first = v + 3 + 2 * u16::from(self.byte(v + 2));
                (first..end).step_by(3).for_each(|d| look(self, d));
            }
            a = end;
        }
        found.sort_unstable_by(|a, b| b.cmp(a));
        let mut top = self.memsiz;
        let mut last = (0u16, 0u16);
        for (ptr, d) in found {
            let len = self.byte(d);
            if ptr != last.0 {
                top -= u16::from(len);
                self.bytes
                    .copy_within(ptr as usize..ptr as usize + len as usize, top as usize + 1);
                last = (ptr, top + 1);
            }
            self.set_word(d + 1, last.1);
        }
        self.fretop = top;
    }
}
