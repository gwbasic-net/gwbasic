//! Sessions typed into the port, compared with what GW-BASIC 3.23 showed for the same
//! keys. The .out files are recorded by tools/oracle/record.sh.
mod common;
use gw_core::io::NoFiles;
use std::fs;
use std::path::Path;

/// Long lines wrap on the screen, but 3.23 does not always send a line end for that when
/// its output goes to a file. The port never does, so `ours` has a line of exactly 80
/// columns followed by an empty one, as on the screen.
fn fold(s: &str, ours: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for l in s.lines() {
        let c: Vec<char> = l.chars().collect();
        lines.extend(c.chunks(80).map(|c| c.iter().collect()));
        if c.is_empty() || ours && c.len().is_multiple_of(80) {
            lines.push(String::new());
        }
    }
    lines
}

#[test]
fn same_as_3_23() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/sessions");
    let mut names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "in"))
        .collect();
    names.sort();
    assert!(names.len() >= 11);
    let mut failed = 0;
    for p in names {
        let text = |ext: &str| -> String {
            let b = fs::read(p.with_extension(ext)).unwrap();
            b.iter().map(|&b| char::from(b)).collect()
        };
        let (want, got) = (
            fold(&text("out"), false),
            fold(&common::session(&text("in"), Box::new(NoFiles)), true),
        );
        let n = want.len().max(got.len());
        if let Some(i) = (0..n).find(|&i| want.get(i) != got.get(i)) {
            failed += 1;
            println!("{}: line {}", p.display(), i + 1);
            println!("  3.23 {:?}\n  port {:?}", want.get(i), got.get(i));
        }
    }
    assert_eq!(failed, 0, "sessions differ");
}
