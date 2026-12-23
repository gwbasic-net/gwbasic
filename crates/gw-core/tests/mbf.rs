//! MBF arithmetic. Expected values come from the assembly's own constants, exact
//! arithmetic, or PC-BASIC where it and the assembly agree.
use gw_core::mbf::*;

fn ev() -> Ev {
    Ev::default()
}
fn num(s: &str) -> Num {
    fin(s.as_bytes(), 0, false, &mut ev()).num
}
fn show(s: &str) -> String {
    String::from_utf8(fout(num(s))).unwrap()
}
fn using(flags: u8, left: u8, right: u8, s: &str) -> String {
    String::from_utf8(puf(num(s), Using { flags, left, right })).unwrap()
}

#[test]
fn constants_choose_their_type() {
    assert_eq!(num("32767"), Num::Int(32767));
    assert_eq!(num("32768"), Num::Sng(0x9000_0000));
    assert_eq!(num("-32768"), Num::Int(-32768));
    assert_eq!(num("1."), Num::Sng(S_ONE));
    assert!(matches!(num("1234567"), Num::Sng(_)));
    assert!(matches!(num("12345678"), Num::Dbl(_)));
    assert_eq!(num("1D0"), Num::Dbl(D_ONE));
    assert_eq!(num("1#"), Num::Dbl(D_ONE));
}
#[test]
fn e_before_else_is_not_an_exponent() {
    let p = fin(b"1ELSE", 0, false, &mut ev());
    assert_eq!((p.num, p.end), (Num::Int(1), 1));
}
#[test]
fn powers_of_ten_match_the_assembly_table() {
    for (i, &d) in tables::DP.iter().enumerate().take(17) {
        assert_eq!(num(&format!("1D{i}")), Num::Dbl(d), "10^{i}");
    }
}
#[test]
fn free_format() {
    for (i, o) in [
        ("0", " 0"),
        ("-5", "-5"),
        (".1", " .1"),
        ("1E10", " 1E+10"),
        (".01", " .01"),
        ("1E-5", " .00001"),
        ("1234567", " 1234567"),
        ("1E7", " 1E+07"),
        ("1.5#", " 1.5"),
        ("1D20", " 1D+20"),
        ("-.5", "-.5"),
    ] {
        assert_eq!(show(i), o, "{i}");
    }
    assert_eq!(
        fout(Num::Sng(s_div(S_ONE, flt(3), &mut ev()))),
        b" .3333334"
    );
}
/// $FOTNV scales in single precision and loses the last digit. See docs/decisions.md.
#[test]
fn free_format_scaling_loss_follows_the_assembly() {
    assert_eq!(show("9895.64"), " 9895.639");
}
#[test]
fn overflow_and_division_by_zero_give_infinity() {
    let mut e = ev();
    assert_eq!(s_div(S_ONE, 0, &mut e), 0xFF7F_FFFF);
    assert_eq!(s_mul(0xFF00_0000, 0xFF80_0000, &mut e), 0xFFFF_FFFF);
    assert_eq!(e.0, [Event::DivZero, Event::Overflow]);
    assert_eq!(fout(Num::Sng(0xFF7F_FFFF)), b" 1.701412E+38");
}
#[test]
fn single_divide_rounds_to_nearest() {
    // The oracle returns ...BCC here; exact arithmetic says ...BCB.
    assert_eq!(
        s_div(0x7666_333F, 0x8202_22EB, &mut ev()) & 0x7F_FFFF,
        exact_quotient(0x7666_333F, 0x8202_22EB)
    );
}
fn exact_quotient(a: u32, b: u32) -> u32 {
    let m = |x: u32| (x & 0x7F_FFFF | 0x80_0000) as u64;
    let (n, d) = (m(a) << 24, m(b));
    let (n, d) = if n / d >= 1 << 24 { (n, d * 2) } else { (n, d) };
    ((n + d / 2) / d) as u32 & 0x7F_FFFF
}
#[test]
fn integers_float_on_overflow() {
    assert_eq!(i_add(32767, 1), Num::Sng(flt(i16::MIN) ^ 0x80_0000));
    assert_eq!(i_mul(7, -6), Num::Int(-42));
    assert_eq!(i_div(-7, 2, &mut ev()), Num::Int(-3));
    assert_eq!(i_mod(-7, 2, &mut ev()), Num::Int(-1));
    assert_eq!(i_div(i16::MIN, -1, &mut ev()), Num::Sng(0x9000_0000));
}
#[test]
fn int_fix_cint() {
    assert_eq!(num("-1.5").int(), num("-2."));
    assert_eq!(num("-1.5").fix(), num("-1."));
    assert_eq!(num("2.5").to_i(), Ok(3));
    assert_eq!(num("-2.5").to_i(), Ok(-3));
    assert_eq!(num("32767.5").to_i(), Err(MathError::Overflow));
}
#[test]
fn functions() {
    let e = &mut ev();
    assert_eq!(sqr(flt(9)), Ok(flt(3)));
    assert_eq!(sqr(flt(-1)), Err(MathError::IllegalCall));
    assert_eq!(pow(flt(2), flt(10), e), Ok(flt(1024)));
    assert_eq!(pow(flt(-2), flt(3), e), Ok(flt(-8)));
    assert_eq!(pow(flt(-8), 0x7F00_0000, e), Err(MathError::IllegalCall));
    assert_eq!(log(S_ONE, e), Ok(0));
    assert_eq!(exp(0, e), S_ONE);
    assert_eq!(log(0, e), Err(MathError::IllegalCall));
    assert_eq!(sin(0, e), 0);
    assert!(e.0.is_empty());
}
#[test]
fn rnd_zero_repeats_and_negative_reseeds() {
    let e = &mut ev();
    let mut r = Rnd(0);
    let a = r.next(Num::Int(1), e);
    assert_eq!(r.next(Num::Int(0), e), a);
    let x = r.next(Num::Int(-3), e);
    r.next(Num::Int(1), e);
    assert_eq!(r.next(Num::Int(-3), e), x);
}
#[test]
fn print_using() {
    assert_eq!(using(0, 3, 3, "12.345"), " 12.35");
    assert_eq!(using(0, 2, 0, "123"), "%123");
    assert_eq!(using(0x40, 8, 3, "1234567"), "%1,234,567.00");
    assert_eq!(using(4, 3, 0, "-7"), "  7-");
    assert_eq!(using(8, 4, 0, "7"), "  +7");
    assert_eq!(using(0x20, 5, 0, "42"), "***42");
}
