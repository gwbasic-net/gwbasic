//! $FIN: ASCII to number.
use super::arith::*;
use super::tables::DP;
use super::{Ev, Event, Num};

#[derive(Debug)]
pub struct Parsed {
    pub num: Num,
    /// Index of the first character not consumed.
    pub end: usize,
}

/// CHRGTR: advance, skipping blanks, tabs and line feeds. 0 at the end.
fn chrgt(t: &[u8], i: &mut usize) -> u8 {
    loop {
        *i += 1;
        match t.get(*i) {
            Some(b' ' | 9 | 10) => {}
            Some(&c) => return c,
            None => {
                *i = t.len();
                return 0;
            }
        }
    }
}

/// $MUL10
pub(super) fn mul10(n: Num, ev: &mut Ev) -> Num {
    match n {
        Num::Dbl(d) => Num::Dbl(d_mul(DP[1], d, ev)),
        _ => Num::Sng(s_mul(n.to_s(ev), 0x8420_0000, ev)),
    }
}

/// $FIDIG: append a digit, promoting integer to single to double.
fn fidig(n: Num, digit: u8, ev: &mut Ev) -> Num {
    let dig = flt(digit as i16);
    match n {
        Num::Int(i) if i < 3277 && i as i32 * 10 + digit as i32 <= 32767 => {
            Num::Int(i * 10 + digit as i16)
        }
        Num::Sng(s) if s_cmp(s, 0x9474_2400).is_ge() => fidig(Num::Dbl(s_to_d(s)), digit, ev),
        Num::Dbl(_) => {
            let Num::Dbl(d) = mul10(n, ev) else {
                unreachable!()
            };
            Num::Dbl(d_add(d, s_to_d(dig), ev))
        }
        _ => {
            let s = mul10(n, ev).to_s(ev);
            Num::Sng(s_add(s, dig, ev))
        }
    }
}

/// MDP10
fn mdp10(d: u64, p: i32, ev: &mut Ev) -> u64 {
    let k = DP[p.unsigned_abs() as usize];
    if p < 0 {
        d_div(d, k, ev)
    } else {
        d_mul(k, d, ev)
    }
}

/// MDPTEN: multiply by 10^p in double precision, returning to the original type
/// (integers come back single).
pub(super) fn mdpten(n: Num, p: i32, ev: &mut Ev) -> Num {
    let back = |d: u64, ev: &mut Ev| match n {
        Num::Dbl(_) => Num::Dbl(d),
        _ => Num::Sng(d_to_s(d, ev)),
    };
    let d = n.to_d();
    if p >= 0 {
        if n.is_zero() {
            return back(0, ev);
        }
        if p >= 39 {
            return match n {
                Num::Dbl(_) => Num::Dbl(d_inf(false, Event::Overflow, ev)),
                _ => Num::Sng(s_inf(false, Event::Overflow, ev)),
            };
        }
        let r = mdp10(d, p, ev);
        return back(r, ev);
    }
    if p >= -38 {
        let r = mdp10(d, p, ev);
        return back(r, ev);
    }
    if p + 38 < -38 {
        return back(0, ev);
    }
    let r = mdp10(d, p + 38, ev);
    let r = mdp10(r, -38, ev);
    back(r, ev)
}

/// $FIN (or $FINDB when `dbl`), starting at `t[start]`. "&" constants are the
/// caller's job.
pub fn fin(t: &[u8], start: usize, dbl: bool, ev: &mut Ev) -> Parsed {
    let mut one = Ev::default();
    let e = &mut one;
    let mut n = if dbl { Num::Dbl(0) } else { Num::Int(0) };
    let first = t.get(start).copied().unwrap_or(0);
    let minus = first == b'-';
    // `i` sits one before the next character to fetch.
    let mut i = if minus || first == b'+' {
        start
    } else {
        start.wrapping_sub(1)
    };
    let next = |i: &mut usize| {
        if *i == usize::MAX {
            // first fetch from index 0
            if let Some(&c) = t.first() {
                if !matches!(c, b' ' | 9 | 10) {
                    *i = 0;
                    return c;
                }
            }
            *i = 0;
        }
        chrgt(t, i)
    };
    let (mut point, mut places, mut exp) = (false, 0i32, 0i32);
    loop {
        let c = next(&mut i);
        match c {
            b'0'..=b'9' => {
                places += point as i32;
                n = fidig(n, c - b'0', e);
                continue;
            }
            b'.' if !point => {
                point = true;
                if let Num::Int(_) = n {
                    n = Num::Sng(n.to_s(e));
                }
                continue;
            }
            b'E' | b'e' | b'D' | b'd' => {
                let is_e = c & 0x5F == b'E';
                if is_e {
                    let mut j = i;
                    // $CHKEL: ELSE or EQV follows
                    if matches!(next(&mut j) & 0x5F, b'L' | b'Q') {
                        break;
                    }
                }
                if !matches!(n, Num::Dbl(_)) {
                    n = if is_e {
                        Num::Sng(n.to_s(e))
                    } else {
                        Num::Dbl(n.to_d())
                    };
                }
                // $FINEX
                let mut c = next(&mut i);
                let neg = c == b'-';
                if neg || c == b'+' {
                    c = next(&mut i);
                }
                while c.is_ascii_digit() {
                    exp = if exp < 3276 {
                        exp * 10 + (c - b'0') as i32
                    } else {
                        32767
                    };
                    c = next(&mut i);
                }
                if neg {
                    exp = -exp;
                }
            }
            b'%' => i += 1,
            b'#' => {
                n = Num::Dbl(n.to_d());
                i += 1;
            }
            b'!' => {
                n = Num::Sng(n.to_s(e));
                i += 1;
            }
            _ => {}
        }
        break;
    }
    if exp != places {
        n = mdpten(n, exp - places, e);
    }
    if minus {
        n = n.neg();
        if let Num::Sng(s) = n {
            if s_cmp(s, 0x9080_0000).is_eq() {
                n = Num::Int(i16::MIN);
            }
        }
    }
    // $FLGOV = 1: at most one message per number
    ev.0.extend(one.0.first());
    Parsed {
        num: n,
        end: i.min(t.len()),
    }
}
