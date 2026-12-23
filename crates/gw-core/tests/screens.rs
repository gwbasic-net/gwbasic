//! Keys typed at the full screen: every character, color and the cursor as GW-BASIC 3.23
//! leaves them. Recorded with tools/oracle/screens.py, whose format this writes.
mod common;

use std::fmt::Write;

fn text(copies: &[Vec<u8>]) -> String {
    let mut out = String::new();
    for copy in copies {
        let width = usize::from(copy[1]);
        writeln!(out, "screen {width} cursor {},{}", copy[3] + 1, copy[2] + 1).unwrap();
        for r in 0..25 {
            let cells = &copy[4 + r * width * 2..][..width * 2];
            let mut colors: Vec<(usize, u8)> = Vec::new();
            for c in cells.chunks(2) {
                match colors.last_mut() {
                    Some((n, a)) if *a == c[1] => *n += 1,
                    _ => colors.push((1, c[1])),
                }
            }
            let mut chars = String::new();
            for c in cells.chunks(2) {
                match c[0] {
                    0 => chars.push(' '),
                    b'\\' => chars.push_str("\\5c"),
                    b @ 32..=126 => chars.push(char::from(b)),
                    b => write!(chars, "\\{b:02x}").unwrap(),
                }
            }
            let chars = chars.trim_end_matches(' ');
            if chars.is_empty() && colors == [(width, 7)] {
                continue;
            }
            let colors: Vec<String> = colors.iter().map(|(n, a)| format!("{n}*{a:02x}")).collect();
            writeln!(out, "{:2} {} |{chars}", r + 1, colors.join(" ")).unwrap();
        }
    }
    out
}

#[test]
fn screens_as_in_3_23() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/screens");
    let mut seen = 0;
    for file in std::fs::read_dir(dir).unwrap() {
        let keys = file.unwrap().path();
        if keys.extension().is_none_or(|e| e != "keys") {
            continue;
        }
        let want = std::fs::read_to_string(keys.with_extension("out")).unwrap();
        let got = text(&common::screens(&std::fs::read(&keys).unwrap()));
        for (n, (w, g)) in want.lines().zip(got.lines()).enumerate() {
            assert_eq!(w, g, "{}, line {}", keys.display(), n + 1);
        }
        assert_eq!(
            want.lines().count(),
            got.lines().count(),
            "{}",
            keys.display()
        );
        seen += 1;
    }
    assert!(seen >= 10);
}
