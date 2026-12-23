//! Differential-test driver: reads 16-byte records (two packed doubles; singles
//! use the first four bytes of each) and prints one line of results per record,
//! in the same layout as tools/oracle/mbf.bas.
use gw_core::mbf::*;
use std::io::Write;
fn hs(x: u32) -> String {
    if s_exp(x) == 0 {
        "0".into()
    } else {
        format!("{x:08X}")
    }
}
fn hd(x: u64) -> String {
    if d_exp(x) == 0 {
        "0".into()
    } else {
        format!("{x:016X}")
    }
}
fn main() {
    let data = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let mut out = std::io::BufWriter::new(std::io::stdout());
    for r in data.as_chunks::<16>().0 {
        let (da, db) = (
            u64::from_le_bytes(r[..8].try_into().unwrap()),
            u64::from_le_bytes(r[8..].try_into().unwrap()),
        );
        let (a, b) = (da as u32, db as u32);
        let e = &mut Ev::default();
        let f = |r: Result<u32, MathError>| r.map(hs).unwrap_or("ERR".into());
        let t = |n: Num| String::from_utf8(fout(n)).unwrap();
        let cols = [
            hs(s_add(b, a, e)),
            hs(s_sub(a, b, e)),
            hs(s_mul(b, a, e)),
            hs(s_div(a, b, e)),
            f(sqr(a)),
            hs(exp(a, e)),
            f(log(a, e)),
            hs(sin(a, e)),
            hs(cos(a, e)),
            hs(tan(a, e)),
            hs(atn(a, e)),
            f(pow(a, b, e)),
            hs(s_int(a)),
            Num::Sng(a)
                .to_i()
                .map(|i| i.to_string())
                .unwrap_or("ERR".into()),
            t(Num::Sng(a)),
            hd(d_add(db, da, e)),
            hd(d_sub(da, db, e)),
            hd(d_mul(db, da, e)),
            hd(d_div(da, db, e)),
            hd(d_int(da)),
            hs(d_to_s(da, e)),
            t(Num::Dbl(da)),
        ];
        writeln!(out, "{}", cols.join("|")).unwrap();
    }
}
