//! Differential-test driver for $PUFOT and $FIN. Each input line is either
//! "U<tab>format<tab>number" or "V<tab>number".
use gw_core::mbf::*;
use std::io::BufRead;
/// Just enough of the PRINT USING field scanner for well-formed numeric fields.
fn field(f: &str) -> Using {
    let mut u = Using::default();
    let b = f.as_bytes();
    let mut i = 0;
    if b[0] == b'+' {
        u.flags |= 8;
        u.left += 1;
        i = 1;
    }
    if f[i..].starts_with("**$") {
        u.flags |= 0x30;
        u.left += 3;
        i += 3
    } else if f[i..].starts_with("**") {
        u.flags |= 0x20;
        u.left += 2;
        i += 2
    } else if f[i..].starts_with("$$") {
        u.flags |= 0x10;
        u.left += 2;
        i += 2
    }
    let mut point = false;
    while i < b.len() {
        match b[i] {
            b'#' if point => u.right += 1,
            b'#' => u.left += 1,
            b',' => {
                u.flags |= 0x40;
                u.left += 1
            }
            b'.' => {
                point = true;
                u.right += 1
            }
            b'^' => {
                u.flags |= 1;
                i += 3
            }
            b'-' => u.flags |= 4,
            b'+' => u.flags |= 12,
            _ => unreachable!(),
        }
        i += 1;
    }
    u
}
fn main() {
    for l in std::io::stdin().lock().lines().map(|l| l.unwrap()) {
        let c: Vec<&str> = l.split('\t').collect();
        let n = fin(c[c.len() - 1].as_bytes(), 0, false, &mut Ev::default()).num;
        if c[0] == "U" {
            println!("{}", String::from_utf8_lossy(&puf(n, field(c[1]))));
        } else {
            let (t, h) = match n {
                Num::Int(i) => ("%", format!("{:04X}", i)),
                Num::Sng(s) => (
                    "!",
                    if s_exp(s) == 0 {
                        "0".into()
                    } else {
                        format!("{s:08X}")
                    },
                ),
                Num::Dbl(d) => (
                    "#",
                    if d_exp(d) == 0 {
                        "0".into()
                    } else {
                        format!("{d:016X}")
                    },
                ),
            };
            println!("{t}{h}");
        }
    }
}
