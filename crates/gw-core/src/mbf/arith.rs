//! Add, subtract, multiply, divide, round, INT, compare and conversion.
use super::{Ev, Event, MathError, Num};
use std::cmp::Ordering;

pub const S_ONE: u32 = 0x8100_0000;
pub const D_ONE: u64 = 0x8100_0000_0000_0000;
const S_HID: u32 = 0x80_0000;
const D_HID: u64 = 0x80_0000_0000_0000;
const D_SIGN: u64 = D_HID;

pub fn s_exp(x: u32) -> u8 {
    (x >> 24) as u8
}
pub fn d_exp(x: u64) -> u8 {
    (x >> 56) as u8
}
pub fn s_neg(x: u32) -> bool {
    x & S_HID != 0
}
pub fn d_neg(x: u64) -> bool {
    x & D_SIGN != 0
}
fn s_man(x: u32) -> u32 {
    x & 0xFF_FFFF | S_HID
}
fn d_man(x: u64) -> u64 {
    x & 0xFF_FFFF_FFFF_FFFF | D_HID
}
fn s_pack(neg: bool, exp: u8, man: u32) -> u32 {
    (exp as u32) << 24 | (man & 0x7F_FFFF) | if neg { S_HID } else { 0 }
}
fn d_pack(neg: bool, exp: u8, man: u64) -> u64 {
    (exp as u64) << 56 | (man & (D_HID - 1)) | if neg { D_SIGN } else { 0 }
}
/// $NEG
pub fn s_negate(x: u32) -> u32 {
    x ^ S_HID
}
pub fn d_negate(x: u64) -> u64 {
    x ^ D_SIGN
}

/// $OVFLS / DOINF, single
pub(super) fn s_inf(neg: bool, what: Event, ev: &mut Ev) -> u32 {
    ev.0.push(what);
    if neg {
        0xFFFF_FFFF
    } else {
        0xFF7F_FFFF
    }
}
/// $OVFLS / DOINF, double
pub(super) fn d_inf(neg: bool, what: Event, ev: &mut Ev) -> u64 {
    ev.0.push(what);
    if neg {
        u64::MAX
    } else {
        !D_SIGN
    }
}

/// $ROUNM: round (BLDX) by the overflow byte, ties to even, and pack.
fn s_roundm(neg: bool, mut exp: u8, mut man: u32, ovf: u8, ev: &mut Ev) -> u32 {
    if ovf >= 0x80 {
        man += 1;
        if ovf == 0x80 {
            man &= !1;
        }
        if man >> 24 != 0 {
            man = S_HID;
            exp = exp.wrapping_add(1);
            if exp == 0 {
                return s_inf(neg, Event::Overflow, ev);
            }
        }
    }
    s_pack(neg, exp, man)
}
/// $ROUNS: as $ROUNM, keeping only the top three overflow bits.
fn s_round(neg: bool, exp: u8, man: u32, ovf: u8, ev: &mut Ev) -> u32 {
    s_roundm(neg, exp, man, ovf & 0xE0, ev)
}

/// $NORMS: normalize (BLDXAH), given as mantissa<<8 | overflow byte.
fn s_norm(neg: bool, mut exp: u8, mut m: u32, ev: &mut Ev) -> u32 {
    let mut moves = 4;
    loop {
        if m >> 31 != 0 {
            return s_round(neg, exp, m >> 8, m as u8, ev);
        }
        if m >> 24 != 0 {
            m <<= 1;
            exp = exp.wrapping_sub(1);
            if exp == 0 {
                return 0;
            }
        } else {
            if exp <= 8 {
                return 0;
            }
            exp -= 8;
            m <<= 8;
            moves -= 1;
            if moves == 0 {
                return 0;
            }
        }
    }
}

/// $ROUND: round and pack a double held as mantissa<<8 | overflow byte.
fn d_round(neg: bool, mut exp: u8, m: u64, ev: &mut Ev) -> u64 {
    let (mut r, carry) = m.overflowing_add(0x80);
    if carry {
        exp = exp.wrapping_add(1);
        r = 1 << 63 | r & 0xFFFF;
        if exp == 0 {
            return d_inf(neg, Event::Overflow, ev);
        }
    }
    if r as u8 == 0 {
        r &= !0x100;
    }
    d_pack(neg, exp, r >> 8)
}

/// $NORMD: at most 57 bits of left shift, then $ROUND.
fn d_norm(neg: bool, mut exp: u8, mut m: u64, ev: &mut Ev) -> u64 {
    let mut left: i32 = 57;
    loop {
        if m >> 63 != 0 {
            return d_round(neg, exp, m, ev);
        }
        let n = if m >> 56 != 0 { 1 } else { 8 };
        if exp <= n || left <= n as i32 {
            return 0;
        }
        exp -= n;
        left -= n as i32;
        m <<= n;
    }
}

/// $FLT
pub fn flt(v: i16) -> u32 {
    s_norm(
        v < 0,
        0x90,
        (v.unsigned_abs() as u32) << 16,
        &mut Ev::default(),
    )
}

/// $FADDS: (BXDX) + (FAC)
pub fn s_add(b: u32, fac: u32, ev: &mut Ev) -> u32 {
    if s_exp(b) == 0 {
        return fac;
    }
    if s_exp(fac) == 0 {
        return b;
    }
    let (big, small) = if s_exp(fac) >= s_exp(b) {
        (fac, b)
    } else {
        (b, fac)
    };
    let mut neg = s_neg(big);
    let mut exp = s_exp(big);
    let mut n = exp - s_exp(small);
    if n >= 25 {
        return big;
    }
    let (mut m, mut ah) = (s_man(small), 0u8);
    while n >= 8 {
        let lost = ah != 0;
        ah = m as u8;
        if lost {
            ah |= 0x20;
        }
        m >>= 8;
        n -= 8;
        if ah & 0x1F != 0 {
            ah |= 0x20;
        }
    }
    for _ in 0..n {
        ah = ah >> 1 | (m as u8) << 7;
        m >>= 1;
        if ah & 0x10 != 0 {
            ah |= 0x20;
        }
    }
    let small32 = m << 8 | ah as u32;
    if s_neg(big) != s_neg(small) {
        let (mut r, borrow) = (s_man(big) << 8).overflowing_sub(small32);
        if borrow {
            neg = !neg;
            r = r.wrapping_neg();
        }
        return s_norm(neg, exp, r, ev);
    }
    let (mut r, carry) = (s_man(big) << 8).overflowing_add(small32);
    if carry {
        exp = exp.wrapping_add(1);
        if exp == 0 {
            // The assembly reaches DOINF with BH=0 here, which would always pick
            // +infinity. See docs/decisions.md.
            return s_inf(neg, Event::Overflow, ev);
        }
        r = r >> 1 | 1 << 31;
    }
    s_round(neg, exp, r >> 8, r as u8, ev)
}
/// $FSUBS: (BXDX) - (FAC)
pub fn s_sub(b: u32, fac: u32, ev: &mut Ev) -> u32 {
    if s_exp(fac) == 0 {
        b
    } else {
        s_add(b, s_negate(fac), ev)
    }
}

/// $AEXPS: exponent of a product. Err(true) is overflow, Err(false) underflow.
fn mul_exp(a: u8, b: u8) -> Result<u8, bool> {
    match a as i32 + b as i32 - 129 {
        e if e > 255 => Err(true),
        e if e < 0 => Err(false),
        e => Ok(e as u8),
    }
}
/// $SEXPS equivalent used by $SDIV and $DDIV.
fn div_exp(a: u8, b: u8) -> Result<u8, bool> {
    match a as i32 - b as i32 + 128 {
        e if e > 255 => Err(true),
        e if e < 0 => Err(false),
        e => Ok(e as u8),
    }
}

/// $FMULS: the low 16 bits of the 48-bit product are dropped with no sticky bit.
pub fn s_mul(b: u32, fac: u32, ev: &mut Ev) -> u32 {
    if s_exp(b) == 0 || s_exp(fac) == 0 {
        return 0;
    }
    let neg = s_neg(b) != s_neg(fac);
    let mut exp = match mul_exp(s_exp(b), s_exp(fac)) {
        Ok(e) => e,
        Err(true) => return s_inf(neg, Event::Overflow, ev),
        Err(false) => return 0,
    };
    let mut p = (s_man(b) as u64 * s_man(fac) as u64 >> 16) as u32;
    if p >> 31 != 0 {
        exp = exp.wrapping_add(1);
        if exp == 0 {
            return s_inf(neg, Event::Overflow, ev);
        }
    } else {
        p <<= 1;
    }
    s_round(neg, exp, p >> 8, p as u8, ev)
}

/// $FDIVS: (BXDX) / (FAC)
pub fn s_div(b: u32, fac: u32, ev: &mut Ev) -> u32 {
    if s_exp(fac) == 0 {
        return s_inf(s_exp(b) != 0 && s_neg(b), Event::DivZero, ev);
    }
    if s_exp(b) == 0 {
        return 0;
    }
    let neg = s_neg(b) != s_neg(fac);
    let mut exp = match div_exp(s_exp(b), s_exp(fac)) {
        Ok(e) => e,
        Err(true) => return s_inf(neg, Event::Overflow, ev),
        Err(false) => return 0,
    };
    let (n, d) = ((s_man(b) as u64) << 39, (s_man(fac) as u64) << 8);
    let mut q = (n / d) as u32 | (n % d != 0) as u32;
    if q >> 31 != 0 {
        exp = exp.wrapping_add(1);
        if exp == 0 {
            return s_inf(neg, Event::Overflow, ev);
        }
    } else {
        q <<= 1;
        if exp == 0 {
            return 0;
        }
    }
    s_roundm(neg, exp, q >> 8, q as u8, ev)
}

/// $SHRA: shift right with the sticky bit at 0x20 of the overflow byte. A byte
/// move keeps only that one bit of the outgoing overflow byte.
fn d_shra(mut m: u64, mut n: u8) -> u64 {
    while n >= 8 {
        let st = m & 0x20;
        m = m >> 8 | st;
        n -= 8;
    }
    for _ in 0..n {
        m >>= 1;
        if m & 0x10 != 0 {
            m |= 0x20;
        }
    }
    m
}

/// $FADDD: (ARG) + (FAC)
pub fn d_add(arg: u64, fac: u64, ev: &mut Ev) -> u64 {
    if d_exp(arg) == 0 {
        return fac;
    }
    if d_exp(fac) == 0 {
        return arg;
    }
    let (big, small) = if d_exp(fac) >= d_exp(arg) {
        (fac, arg)
    } else {
        (arg, fac)
    };
    let mut neg = d_neg(big);
    let mut exp = d_exp(big);
    let n = exp - d_exp(small);
    if n >= 57 {
        return big;
    }
    let (a, b) = (d_man(big) << 8, d_shra(d_man(small) << 8, n));
    if d_neg(big) != d_neg(small) {
        let (mut r, borrow) = a.overflowing_sub(b);
        if borrow {
            neg = !neg;
            r = r.wrapping_neg();
        }
        return d_norm(neg, exp, r, ev);
    }
    let (mut r, carry) = a.overflowing_add(b);
    if carry {
        exp = exp.wrapping_add(1);
        if exp == 0 {
            return d_inf(neg, Event::Overflow, ev);
        }
        r = r >> 1 | 1 << 63;
    }
    d_round(neg, exp, r, ev)
}
/// $FSUBD: (ARG) - (FAC)
pub fn d_sub(arg: u64, fac: u64, ev: &mut Ev) -> u64 {
    if d_exp(fac) == 0 {
        arg
    } else {
        d_add(arg, d_negate(fac), ev)
    }
}

/// $FMULD
pub fn d_mul(arg: u64, fac: u64, ev: &mut Ev) -> u64 {
    if d_exp(fac) == 0 {
        return fac;
    }
    if d_exp(arg) == 0 {
        return 0;
    }
    let neg = d_neg(arg) != d_neg(fac);
    let mut exp = match mul_exp(d_exp(arg), d_exp(fac)) {
        Ok(e) => e,
        Err(true) => return d_inf(neg, Event::Overflow, ev),
        Err(false) => return 0,
    };
    let p = d_man(arg) as u128 * ((d_man(fac) as u128) << 8);
    let mut m = (p >> 56) as u64;
    if p & ((1 << 56) - 1) != 0 {
        m |= 0x20;
    }
    if m >> 63 != 0 {
        exp = exp.wrapping_add(1);
        if exp == 0 {
            return d_inf(neg, Event::Overflow, ev);
        }
    } else {
        m <<= 1;
    }
    d_round(neg, exp, m, ev)
}

/// $DDIV: num / den
pub fn d_div(num: u64, den: u64, ev: &mut Ev) -> u64 {
    let neg = d_neg(num) != d_neg(den);
    if d_exp(den) == 0 {
        return d_inf(neg, Event::DivZero, ev);
    }
    if d_exp(num) == 0 {
        return 0;
    }
    let mut exp = match div_exp(d_exp(num), d_exp(den)) {
        Ok(e) => e,
        Err(true) => return d_inf(neg, Event::Overflow, ev),
        Err(false) => return 0,
    };
    let (n, d) = ((d_man(num) as u128) << 71, (d_man(den) as u128) << 8);
    let mut q = (n / d) as u64 | (n % d != 0) as u64;
    if q >> 63 != 0 {
        exp = exp.wrapping_add(1);
        if exp == 0 {
            return d_inf(neg, Event::Overflow, ev);
        }
    } else {
        q <<= 1;
        if exp == 0 {
            return 0;
        }
    }
    let (mut man, ext) = (q >> 8, q as u8);
    if ext > 0x80 || ext == 0x80 && man & 1 != 0 {
        man += 1;
        if man >> 56 != 0 {
            exp = exp.wrapping_add(1);
            if exp == 0 {
                return d_inf(neg, Event::Overflow, ev);
            }
        }
    }
    d_pack(neg, exp, man)
}

/// $CDS
pub fn s_to_d(x: u32) -> u64 {
    (x as u64) << 32
}
/// $CSD: rounds up whenever the first dropped bit is set, so ties go up.
pub fn d_to_s(x: u64, ev: &mut Ev) -> u32 {
    let ovf = (x >> 24) as u8 | 0x40;
    s_roundm(d_neg(x), d_exp(x), s_man((x >> 32) as u32), ovf, ev)
}

/// $INT
pub fn s_int(x: u32) -> u32 {
    let exp = s_exp(x);
    if exp >= 0x98 || exp == 0 {
        return x;
    }
    let m = floor_shift(s_man(x) as u64, s_neg(x), 0x98 - exp) as u32;
    s_norm(s_neg(x), 0x98, m << 8, &mut Ev::default())
}
/// $DINT
pub fn d_int(x: u64) -> u64 {
    let exp = d_exp(x);
    if exp >= 0xB8 || exp == 0 {
        return x;
    }
    let m = floor_shift(d_man(x), d_neg(x), 0xB8 - exp);
    d_norm(d_neg(x), 0xB8, m << 8, &mut Ev::default())
}
/// The subtract one, shift, add one trick for negative numbers.
fn floor_shift(m: u64, neg: bool, n: u8) -> u64 {
    let k = neg as u64;
    (m - k).checked_shr(n as u32).unwrap_or(0) + k
}
/// $QINT: INT as a signed integer (24 significant bits).
pub fn s_qint(x: u32) -> i32 {
    let exp = s_exp(x);
    if exp == 0 {
        return 0;
    }
    let m = floor_shift(s_man(x) as u64, s_neg(x), 0x98u8.wrapping_sub(exp)) as i32;
    if s_neg(x) {
        -m
    } else {
        m
    }
}
/// $FTDNT as used by $FOTCV: right-adjusted integer part of a positive double.
pub(super) fn d_trunc(x: u64) -> u64 {
    if d_exp(x) == 0 {
        0
    } else {
        d_man(x).checked_shr(0xB8 - d_exp(x) as u32).unwrap_or(0)
    }
}

/// $FCOMP / $COMPM: (a) against (b)
pub fn s_cmp(a: u32, b: u32) -> Ordering {
    d_cmp(s_to_d(a), s_to_d(b))
}
/// $DCMPM
pub fn d_cmp(a: u64, b: u64) -> Ordering {
    let key = |x: u64| -> i128 {
        let mag = (d_exp(x) as i128) << 55 | (x & (D_HID - 1)) as i128;
        match (d_exp(x), d_neg(x)) {
            (0, _) => 0,
            (_, true) => -mag,
            _ => mag,
        }
    };
    key(a).cmp(&key(b))
}

impl Num {
    pub fn is_zero(self) -> bool {
        match self {
            Num::Int(i) => i == 0,
            Num::Sng(s) => s_exp(s) == 0,
            Num::Dbl(d) => d_exp(d) == 0,
        }
    }
    /// $SIGNS
    pub fn sign(self) -> i16 {
        match self {
            _ if self.is_zero() => 0,
            Num::Int(i) => i.signum(),
            Num::Sng(s) => {
                if s_neg(s) {
                    -1
                } else {
                    1
                }
            }
            Num::Dbl(d) => {
                if d_neg(d) {
                    -1
                } else {
                    1
                }
            }
        }
    }
    /// $VNEG
    pub fn neg(self) -> Num {
        match self {
            Num::Int(i16::MIN) => Num::Sng(s_negate(flt(i16::MIN))),
            Num::Int(i) => Num::Int(-i),
            Num::Sng(s) => Num::Sng(s_negate(s)),
            Num::Dbl(d) => Num::Dbl(d_negate(d)),
        }
    }
    /// $VABS
    pub fn abs(self) -> Num {
        let minus = match self {
            Num::Int(i) => i < 0,
            Num::Sng(s) => s_neg(s),
            Num::Dbl(d) => d_neg(d),
        };
        if minus {
            self.neg()
        } else {
            self
        }
    }
    /// $VINT
    pub fn int(self) -> Num {
        match self {
            Num::Int(_) => self,
            Num::Sng(s) => Num::Sng(s_int(s)),
            Num::Dbl(d) => Num::Dbl(d_int(d)),
        }
    }
    /// FIXER
    pub fn fix(self) -> Num {
        if !matches!(self, Num::Int(_)) && self.sign() < 0 {
            self.neg().int().neg()
        } else {
            self.int()
        }
    }
    /// FRCSNG
    pub fn to_s(self, ev: &mut Ev) -> u32 {
        match self {
            Num::Int(i) => flt(i),
            Num::Sng(s) => s,
            Num::Dbl(d) => d_to_s(d, ev),
        }
    }
    /// FRCDBL
    pub fn to_d(self) -> u64 {
        match self {
            Num::Int(i) => s_to_d(flt(i)),
            Num::Sng(s) => s_to_d(s),
            Num::Dbl(d) => d,
        }
    }
    /// FRCINT / CINT: rounds on the top 16 mantissa bits only.
    pub fn to_i(self) -> Result<i16, MathError> {
        let x = match self {
            Num::Int(i) => return Ok(i),
            Num::Sng(s) => s,
            Num::Dbl(d) => (d >> 32) as u32,
        };
        let (exp, neg) = (s_exp(x), s_neg(x));
        if exp < 0x80 {
            return Ok(0);
        }
        let n = exp - 0x80;
        if n > 16 {
            return Err(MathError::Overflow);
        }
        if n == 16 {
            let exact = x & 0xFF_FF80 == 0x80_0000;
            return if exact {
                Ok(i16::MIN)
            } else {
                Err(MathError::Overflow)
            };
        }
        let top = s_man(x) >> 8;
        let sh = 16 - n as u32;
        let v = (top >> sh) + (top >> (sh - 1) & 1);
        match (v, neg) {
            (0x8000, true) => Ok(i16::MIN),
            (0x8000, false) => Err(MathError::Overflow),
            (v, true) => Ok(-(v as i16)),
            (v, false) => Ok(v as i16),
        }
    }
}

/// IADD: float on overflow
pub fn i_add(a: i16, b: i16) -> Num {
    match a.checked_add(b) {
        Some(v) => Num::Int(v),
        None => Num::Sng(s_add(flt(a), flt(b), &mut Ev::default())),
    }
}
/// ISUB
pub fn i_sub(a: i16, b: i16) -> Num {
    match a.checked_sub(b) {
        Some(v) => Num::Int(v),
        None => Num::Sng(s_sub(flt(a), flt(b), &mut Ev::default())),
    }
}
/// IMULT
pub fn i_mul(a: i16, b: i16) -> Num {
    match a.checked_mul(b) {
        Some(v) => Num::Int(v),
        None => Num::Sng(s_mul(flt(a), flt(b), &mut Ev::default())),
    }
}
/// IDIV
pub fn i_div(a: i16, b: i16, ev: &mut Ev) -> Num {
    match (a, b) {
        (_, 0) => Num::Sng(s_inf(a < 0, Event::DivZero, ev)),
        (i16::MIN, -1) => Num::Int(a).neg(),
        _ => Num::Int(a / b),
    }
}
/// IMOD
pub fn i_mod(a: i16, b: i16, ev: &mut Ev) -> Num {
    match b {
        0 if a == 0 => Num::Int(0),
        0 => Num::Sng(s_inf(a < 0, Event::DivZero, ev)),
        _ => Num::Int(a.wrapping_rem(b)),
    }
}
