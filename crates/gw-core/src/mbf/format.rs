//! $FOUT (free format) and $PUFOT (PRINT USING) number output.
//!
//! This follows the assembly's buffer and register use closely, because the
//! edge cases live in the counts. CH counts places to the decimal point and CL
//! places to the next comma; both wrap as bytes.
use super::arith::*;
use super::parse::{mdpten, mul10};
use super::tables::*;
use super::{Ev, Num};

const FB: usize = 64; // $FBUFF

/// PRINT USING field description ($FMTAX, $FMTCX).
#[derive(Clone, Copy, Debug, Default)]
pub struct Using {
    /// Bits: 0x40 commas, 0x20 `*` fill, 0x10 floating `$`, 8 leading `+`,
    /// 4 trailing sign, 1 exponent format.
    pub flags: u8,
    /// Places left of the point.
    pub left: u8,
    /// Places right of the point, counting the point itself.
    pub right: u8,
}

/// $DIV10 multiplies by .1
fn div10(n: Num, ev: &mut Ev) -> Num {
    match n {
        Num::Dbl(d) => Num::Dbl(d_mul(DPM01, d, ev)),
        _ => Num::Sng(s_mul(n.to_s(ev), 0x7D4C_CCCD, ev)),
    }
}
/// $VADDH
fn add_half(n: Num, ev: &mut Ev) -> Num {
    match n {
        Num::Dbl(d) => Num::Dbl(d_add(0x8000_0000_0000_0000, d, ev)),
        _ => Num::Sng(s_add(0x8000_0000, n.to_s(ev), ev)),
    }
}
fn num_cmp(a: Num, b: u64) -> std::cmp::Ordering {
    match a {
        Num::Dbl(d) => d_cmp(d, b),
        _ => s_cmp(a.to_s(&mut Ev::default()), (b >> 32) as u32),
    }
}
fn is_dbl(n: Num) -> bool {
    matches!(n, Num::Dbl(_))
}

/// $FOTNV: scale so the printable digits form the integer part.
fn fotnv(mut n: Num, ev: &mut Ev) -> (Num, i8) {
    let top = |n: Num| match n {
        Num::Dbl(d) => (d >> 32) as u32,
        Num::Sng(s) => s,
        Num::Int(_) => unreachable!(),
    };
    let mut e = 0i32;
    loop {
        let p = FOTB[s_exp(top(n)) as usize] as i32;
        if p == 0 {
            break;
        }
        e -= p;
        n = mdpten(n, p, ev);
    }
    if s_cmp(top(n), (DP[6] >> 32) as u32).is_lt() {
        n = mul10(n, ev);
        e -= 1;
    }
    if let Num::Dbl(d) = n {
        n = Num::Dbl(d_mul(DP[9], d, ev));
        e -= 9;
        // HIDBL, 9999999999999999
        if num_cmp(n, 0xB60E_1BC9_BF03_FFFD).is_gt() {
            n = div10(n, ev);
            e += 1;
        }
    }
    (n, e as i8)
}

/// $SIGD: count trailing zero digits of the bracketed number.
fn sigd(n: Num, ev: &mut Ev) -> i8 {
    let whole = match n {
        Num::Dbl(d) => d_exp(d) >= 0xB8,
        _ => s_exp(n.to_s(ev)) >= 0x98,
    };
    let mut z = if whole { n } else { add_half(n, ev).int() };
    let mut zeros = 0;
    loop {
        let z1 = z;
        z = div10(z, ev).int();
        if num_cmp(mul10(z, ev), z1.to_d()).is_ne() {
            return zeros;
        }
        zeros += 1;
    }
}

struct Out {
    buf: [u8; 512],
    bx: usize,
    /// $DPADR
    dp: usize,
    ch: u8,
    cl: u8,
}

impl Out {
    fn new() -> Out {
        Out {
            buf: [0; 512],
            bx: FB + 1,
            dp: 0,
            ch: 0,
            cl: 0,
        }
    }
    fn put(&mut self, c: u8) {
        self.buf[self.bx] = c;
        self.bx += 1;
    }
    /// $CHRGT over the buffer
    fn next(&mut self) -> u8 {
        loop {
            self.bx += 1;
            if self.buf[self.bx] != b' ' {
                return self.buf[self.bx];
            }
        }
    }
    fn text(&self, start: usize) -> Vec<u8> {
        self.buf[start..]
            .iter()
            .copied()
            .take_while(|&c| c != 0)
            .collect()
    }
    /// $FOTED
    fn foted(&mut self) {
        self.ch = self.ch.wrapping_sub(1);
        if self.ch == 0 {
            self.dp = self.bx;
            self.put(b'.');
            self.cl = 0;
        } else {
            self.cl = self.cl.wrapping_sub(1);
            if self.cl == 0 {
                self.put(b',');
                self.cl = 3;
            }
        }
    }
    /// $FOTZ
    fn zeros(&mut self, n: u8) {
        for _ in 0..n {
            self.put(b'0');
        }
    }
    /// $FOTZC
    fn zeros_commas(&mut self, n: u8) {
        for i in 0..n {
            if i > 0 {
                self.foted();
            }
            self.put(b'0');
        }
    }
    fn digits(&mut self, mut v: u64, count: u32) {
        for k in (0..count).rev() {
            let p = 10u64.pow(k);
            self.foted();
            let d = v / p;
            self.put(b'0' + d as u8);
            v -= d * p;
        }
        self.foted();
        self.buf[self.bx] = 0;
    }
    /// $FOTCV: 7 or 16 digits, rounding by adding .5 unless already whole
    fn fotcv(&mut self, n: Num, ev: &mut Ev) {
        let r = if n.int() == n { n } else { add_half(n, ev) };
        match r {
            Num::Dbl(d) => self.digits(d_trunc(d), 16),
            _ => self.digits(s_qint(r.to_s(ev)) as u64, 7),
        }
    }
    /// $PUEXP
    fn exponent(&mut self, e: i8, dbl: bool) {
        self.put(if dbl { b'D' } else { b'E' });
        self.put(if e < 0 { b'-' } else { b'+' });
        let a = e.unsigned_abs();
        self.put(b'0' + a / 10);
        self.put(b'0' + a % 10);
        self.buf[self.bx] = 0;
    }
    /// $FOTZS: suppress leading zeros. Returns the start and, if the sign is to
    /// trail, the sign character.
    fn fotzs(&mut self, flags: u8) -> (usize, Option<u8>) {
        self.bx = FB + 1;
        let mut sign = self.buf[self.bx];
        let mut fill = b' ';
        if flags & 0x20 != 0 {
            fill = b'*';
            if sign == b' ' && flags & 4 == 0 {
                sign = b'*';
            }
        }
        let c = loop {
            self.buf[self.bx] = fill;
            let c = self.next();
            if !matches!(c, b',' | b'0') {
                break c;
            }
        };
        // The assembly's jump table sends "e", not "E", to the leading zero case.
        if matches!(c, 0 | b':' | b'.' | b'e' | b'D') {
            self.bx -= 1;
            self.buf[self.bx] = b'0';
        }
        if flags & 0x10 != 0 {
            self.bx -= 1;
            self.buf[self.bx] = b'$';
        }
        if flags & 4 != 0 {
            return (self.bx, Some(sign));
        }
        self.bx -= 1;
        self.buf[self.bx] = sign;
        (self.bx, None)
    }
    /// $PUFXE: fit the number to its field or flag it with "%"
    fn pufxe(&mut self, u: Using) -> Vec<u8> {
        let end = self.bx;
        let (_, trailing) = self.fotzs(u.flags);
        self.bx = end;
        if let Some(s) = trailing {
            self.put(s);
        }
        self.buf[self.bx] = 0;
        self.bx = FB + 1;
        loop {
            if self.dp == self.bx + u.left as usize {
                return self.text(self.bx);
            }
            if matches!(self.buf[self.bx], b' ' | b'*') {
                self.bx += 1;
                continue;
            }
            self.bx -= 1;
            let saved = self.bx;
            let mut held = Vec::new();
            let c = loop {
                let c = self.next();
                if !matches!(c, b'-' | b'+' | b'$') {
                    break c;
                }
                held.push(c);
            };
            if c == b'0' {
                self.bx += 1;
                if self.next().is_ascii_digit() {
                    self.bx -= 1;
                    while let Some(h) = held.pop() {
                        self.bx -= 1;
                        self.buf[self.bx] = h;
                    }
                    continue;
                }
            }
            self.buf[saved] = b'%';
            return self.text(saved);
        }
    }
    /// $PUIZ
    fn puiz(&mut self, u: Using) -> Vec<u8> {
        if u.right == 0 {
            self.bx -= 1;
        } else {
            self.zeros(u.right - 1);
            self.buf[self.bx] = 0;
        }
        self.pufxe(u)
    }
    /// DPCOM
    fn dpcom(&mut self, printable: i8, dl: i8, cl: i8, commas: bool) {
        let left = printable.wrapping_add(dl).wrapping_sub(cl).wrapping_add(1);
        self.ch = left as u8;
        self.cl = if commas {
            ((left as i32 - 1).rem_euclid(3) + 1) as u8
        } else {
            0
        };
    }
}

/// $FOUT: free-format output with a leading space or minus sign.
pub fn fout(n: Num) -> Vec<u8> {
    let sign = if n.sign() < 0 { b'-' } else { b' ' };
    if n.is_zero() {
        return b" 0".to_vec();
    }
    let n = if sign == b'-' { n.neg() } else { n };
    let mut o = Out::new();
    o.put(sign);
    if let Num::Int(i) = n {
        for c in i.to_string().bytes() {
            o.put(c);
        }
        return o.text(FB + 1);
    }
    // $FOFMT
    let ev = &mut Ev::default();
    let dbl = is_dbl(n);
    let width: i8 = if dbl { 17 } else { 8 };
    let (n, e) = fotnv(n, ev);
    let sci = Some(e.wrapping_add(width) - 2);
    let (places, exp) = if e > 0 {
        (3, sci)
    } else if e + (width - 1) >= 0 {
        (e + width + 1, None)
    } else if e + width + sigd(n, ev) <= 0 {
        (3, sci)
    } else {
        (e + width + 1, None)
    };
    let exp = exp.filter(|&x| x != 0);
    // $FOTAN
    let c = places - 1;
    if c < 0 {
        o.put(b'.');
        o.zeros(c.unsigned_abs());
        o.put(b'0');
        o.ch = 0;
    } else if c == 0 {
        o.put(b'.');
        o.put(b'0');
        o.ch = 0;
    } else {
        o.ch = c as u8;
    }
    o.fotcv(n, ev);
    while o.buf[o.bx - 1] == b'0' {
        o.bx -= 1;
    }
    if o.buf[o.bx - 1] == b'.' {
        o.bx -= 1;
    }
    o.buf[o.bx] = 0;
    if let Some(x) = exp {
        o.exponent(x, dbl);
    }
    o.text(FB + 1)
}

/// $PUFOT: PRINT USING output of one number.
pub fn puf(n: Num, u: Using) -> Vec<u8> {
    let mut o = Out::new();
    let neg = n.sign() < 0;
    o.put(if neg {
        b'-'
    } else if u.flags & 8 != 0 {
        b'+'
    } else {
        b' '
    });
    let n = if neg { n.neg() } else { n };
    let commas = u.flags & 0x40 != 0;
    let ev = &mut Ev::default();
    if u.flags & 1 != 0 {
        return pufe(o, n, u, ev);
    }
    if let Num::Int(i) = n {
        // $PUI
        o.zeros(u.left.saturating_sub(5));
        (o.ch, o.cl) = (6, if commas { 3 } else { 0 });
        o.digits(i as u64, 5);
        return o.puiz(u);
    }
    // $PUF
    if num_cmp(n, DP[16]).is_ge() {
        let mut s = vec![b'%'];
        s.extend(fout(n));
        return s;
    }
    let width: i8 = if is_dbl(n) { 16 } else { 7 };
    let (mut n, dl) = if n.is_zero() { (n, 0) } else { fotnv(n, ev) };
    let (left, right) = (u.left as i32, u.right as i32);
    let w = width as i32;
    if dl >= 0 {
        o.zeros((left - w - dl as i32).max(0) as u8);
        o.dpcom(width, dl, 0, commas);
        o.fotcv(n, ev);
        if dl > 0 {
            o.zeros_commas(dl as u8);
            o.foted();
        }
        return o.puiz(u);
    }
    let want = (right - 1).max(0);
    let cl = (want + dl as i32).min(0);
    for _ in cl..0 {
        n = div10(n, ev);
    }
    if dl as i32 - cl + w < 0 {
        o.zeros(u.left);
        o.dp = o.bx;
        o.put(b'.');
        o.zeros((want - w) as u8);
        (o.ch, o.cl) = (0, 0);
    } else {
        o.zeros((left - w - dl as i32 + cl).max(0) as u8);
        o.dpcom(width, dl, cl as i8, commas);
    }
    o.fotcv(n, ev);
    if right == 0 {
        o.bx = o.dp;
    } else {
        o.zeros((right + dl as i32 - 1).max(0) as u8);
    }
    o.pufxe(u)
}

/// $PUFE: the ^^^^ formats
fn pufe(mut o: Out, n: Num, u: Using, ev: &mut Ev) -> Vec<u8> {
    let n = if let Num::Int(i) = n {
        Num::Sng(flt(i))
    } else {
        n
    };
    let dbl = is_dbl(n);
    let width: i32 = if dbl { 16 } else { 7 };
    let zero = n.is_zero();
    let (mut n, e) = if zero { (n, 0) } else { fotnv(n, ev) };
    let mut e = e as i32;
    // One place left of the point is given up to a leading sign.
    let sign_place = (u.left != 0 && u.flags & 4 == 0) as i32;
    let have = u.left as i32 + (u.right as i32 - 1).max(0) - sign_place - width;
    if have < 0 {
        for _ in have..0 {
            n = div10(n, ev);
        }
        n = add_half(n, ev).int();
        let limit = DP[(if dbl { 16 } else { 7 } + have).max(0) as usize];
        if num_cmp(n, limit).is_ge() {
            e += 1;
            n = div10(n, ev);
        }
    }
    o.ch = ((-have).max(0) + u.left as i32 + 1 - sign_place) as u8;
    o.cl = 0;
    o.fotcv(n, ev);
    if have > 0 {
        o.zeros_commas(have as u8);
        o.foted();
    }
    if u.right == 0 {
        if o.buf[o.bx - 1] == b'.' {
            o.bx -= 1;
        }
        o.dp = o.bx;
    }
    let x = if zero {
        0
    } else {
        e + width - u.left as i32 + sign_place
    };
    o.exponent(x as i8, dbl);
    o.pufxe(u)
}
