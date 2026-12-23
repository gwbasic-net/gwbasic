//! SQR, ^, EXP, LOG, SIN, COS, TAN, ATN, RND.
use super::arith::*;
use super::tables::*;
use super::{Ev, Event, MathError};
use std::cmp::Ordering::*;

type R = Result<u32, MathError>;

/// $POLY: Horner, coefficients highest degree first.
fn poly(x: u32, c: &[u32], ev: &mut Ev) -> u32 {
    c[1..].iter().fold(c[0], |f, &k| {
        let p = s_mul(x, f, ev);
        s_add(k, p, ev)
    })
}
/// $POLYX: x * P(x^2)
fn polyx(x: u32, c: &[u32], ev: &mut Ev) -> u32 {
    let x2 = s_mul(x, x, ev);
    let p = poly(x2, c, ev);
    s_mul(x, p, ev)
}

/// $SQR: digit-by-digit root, rounded half up.
pub fn sqr(x: u32) -> R {
    if s_neg(x) {
        return Err(MathError::IllegalCall);
    }
    let e = s_exp(x);
    if e == 0 {
        return Ok(x);
    }
    let odd = e & 1;
    let mut input = ((x & 0xFF_FFFF | 0x80_0000) as u64) << (40 - odd);
    let (mut rem, mut root) = (0u64, 0u64);
    for _ in 0..25 {
        rem = rem << 2 | input >> 62;
        input <<= 2;
        let t = root << 2 | 1;
        root <<= 1;
        if rem >= t {
            rem -= t;
            root |= 1;
        }
    }
    let man = ((root >> 1) + (root & 1)) as u32;
    Ok((((e >> 1) + 0x40 + odd) as u32 * 0x100_0000) | man & 0x7F_FFFF)
}

/// $EXP
pub fn exp(x: u32, ev: &mut Ev) -> u32 {
    let y = s_mul(0x8138_AA3B, x, ev);
    let e = s_exp(y);
    if e < 0x68 {
        return S_ONE;
    }
    let n = if e < 0x88 { s_qint(y) } else { 127 };
    if e >= 0x88 || n == 127 {
        return if s_neg(y) {
            0
        } else {
            s_inf(false, Event::Overflow, ev)
        };
    }
    let frac = s_sub(y, flt(n as i16), ev);
    let p = poly(frac, &EXPCN, ev);
    s_mul(((n + 0x81) as u32) << 24, p, ev)
}

/// $LOG
pub fn log(x: u32, ev: &mut Ev) -> R {
    if s_exp(x) == 0 || s_neg(x) {
        return Err(MathError::IllegalCall);
    }
    if x == S_ONE {
        return Ok(0);
    }
    let raw = s_exp(x) as i16 - 128;
    let f = x & 0xFF_FFFF | 0x8000_0000;
    let p = poly(f, &LOGP, ev);
    let q = poly(f, &LOGQ, ev);
    let l = s_div(p, q, ev);
    let l = s_add(l, flt(raw), ev);
    Ok(s_mul(0x8031_7218, l, ev))
}

/// $FPWR: x ^ y
pub fn pow(x: u32, y: u32, ev: &mut Ev) -> R {
    if s_exp(y) == 0 {
        return Ok(S_ONE);
    }
    if s_exp(x) == 0 {
        return Ok(if s_neg(y) {
            s_inf(false, Event::DivZero, ev)
        } else {
            0
        });
    }
    if s_neg(x) && (s_exp(y) >= 0x99 || s_cmp(s_int(y), y) != Equal) {
        return Err(MathError::IllegalCall);
    }
    if !s_neg(y) {
        return pow_pos(x, y, ev);
    }
    let y = s_negate(y);
    let r = pow_pos(x, y, ev)?;
    if s_exp(r) == 0 {
        return Ok(s_inf(s_neg(x) && s_qint(y) & 1 != 0, Event::Overflow, ev));
    }
    Ok(s_div(S_ONE, r, ev))
}
/// FP30A
fn pow_pos(x: u32, y: u32, ev: &mut Ev) -> R {
    let whole = s_int(y);
    if s_cmp(whole, y) == Equal && s_cmp(whole, 0x9000_0000) == Less {
        // XTON, Knuth's binary method
        let (mut n, mut acc, mut z) = (s_qint(whole) as u16, S_ONE, x);
        loop {
            if n & 1 != 0 {
                acc = s_mul(z, acc, ev);
            }
            n >>= 1;
            if n == 0 {
                return Ok(acc);
            }
            z = s_mul(z, z, ev);
        }
    }
    let odd = s_neg(x) && s_qint(whole) & 1 != 0;
    let l = log(x & !0x80_0000, ev)?;
    let t = s_mul(y, l, ev);
    let r = exp(t, ev);
    Ok(if odd { s_negate(r) } else { r })
}

/// RR1: fractional part
fn frac(x: u64, ev: &mut Ev) -> u64 {
    d_negate(d_sub(d_int(x), x, ev))
}
/// RR: angle in turns, 0 <= r < 1
fn reduce(x: u32, ev: &mut Ev) -> u64 {
    let t = d_mul(IN2PI, s_to_d(x), ev);
    frac(t, ev)
}
/// SIN30 onward. The assembly tests the address of the FAC, not its contents,
/// so the exponent is bumped even for zero.
fn sin30(turns: u64, ev: &mut Ev) -> u32 {
    let four = turns.wrapping_add(2 << 56);
    let quad = d_int(four);
    let (ah, al) = (d_exp(quad), (quad >> 48) as u8);
    let mut f = d_negate(d_sub(quad, four, ev));
    if ah & 1 != 0 || al & 0x40 != 0 {
        f = d_sub(D_ONE, f, ev);
    }
    f = if d_exp(f) < 2 { 0 } else { f - (2 << 56) };
    let s = d_to_s(f, ev);
    let r = if s_exp(s) < 0x74 {
        s_mul(0x8349_0FDB, s, ev)
    } else {
        polyx(s, &SINCN, ev)
    };
    if ah == 0x82 {
        s_negate(r)
    } else {
        r
    }
}
/// $SIN
pub fn sin(x: u32, ev: &mut Ev) -> u32 {
    if s_exp(x) < 0x77 {
        return x;
    }
    let t = reduce(x & !0x80_0000, ev);
    let r = sin30(t, ev);
    if s_neg(x) {
        s_negate(r)
    } else {
        r
    }
}
/// $COS: a quarter turn ahead of SIN
pub fn cos(x: u32, ev: &mut Ev) -> u32 {
    let t = reduce(x & !0x80_0000, ev);
    let t = d_add(0x7F00_0000_0000_0000, t, ev);
    let t = frac(t, ev);
    sin30(t, ev)
}
/// $TAN
pub fn tan(x: u32, ev: &mut Ev) -> u32 {
    let s = sin(x, ev);
    let c = cos(x, ev);
    s_div(s, c, ev)
}
/// $ATAN
pub fn atn(x: u32, ev: &mut Ev) -> u32 {
    let mut f = x & !0x80_0000;
    let inverted = s_exp(f) >= 0x81;
    if inverted {
        f = s_div(S_ONE, f, ev);
    }
    let shifted = s_cmp(f, 0x7F09_30A2) != Less;
    if shifted {
        let den = s_add(0x815D_B3D7, f, ev);
        let num = poly(f, &ATNC1, ev);
        f = s_div(num, den, ev);
    }
    f = polyx(f, &ATNC2, ev);
    if shifted {
        f = s_add(0x8006_0A92, f, ev);
    }
    if inverted {
        f = s_sub(0x8149_0FDB, f, ev);
    }
    if s_neg(x) {
        s_negate(f)
    } else {
        f
    }
}

/// $RND state: 24-bit linear congruential generator.
#[derive(Clone, Copy, Debug)]
pub struct Rnd(pub u32);
impl Rnd {
    pub fn next(&mut self, arg: super::Num, ev: &mut Ev) -> u32 {
        let sign = arg.sign();
        if sign < 0 {
            self.0 = arg.to_s(ev) & 0xFF_FFFF;
        }
        if sign != 0 {
            self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011) & 0xFF_FFFF;
        }
        rnd_float(self.0)
    }
}
/// $NORMS of the seed with exponent 0
fn rnd_float(seed: u32) -> u32 {
    if seed == 0 {
        return 0;
    }
    let n = seed.leading_zeros() - 8;
    (0x80 - n) << 24 | (seed << n) & 0x7F_FFFF
}
