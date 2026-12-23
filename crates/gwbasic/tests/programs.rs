//! Whole programs, run at the full screen with the answers in NAME.keys. What they write to R.TXT, or
//! show if they do not write one, is the same as in 3.23. tools/oracle/programs.py records it.
#[path = "../../gw-core/tests/common/mod.rs"]
mod common;
use gwbasic::hostfs::HostFs;
use std::fs;
use std::path::Path;

fn compare(turn: usize) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/programs");
    let mut programs: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bas"))
        .collect();
    programs.sort();
    let mut failed = Vec::new();
    for p in programs.iter().skip(turn).step_by(TURNS) {
        let name = p.file_stem().unwrap().to_string_lossy().into_owned();
        let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("programs-{name}"));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work).unwrap();
        fs::copy(p, work.join("P.BAS")).unwrap();
        let answers = fs::read(p.with_extension("keys")).unwrap_or_default();
        let mut keys = b"RUN\"P.BAS\"\n".to_vec();
        keys.extend(answers);
        common::full_screen(&keys, Box::new(HostFs::new(work.clone())));
        let text = fs::read(work.join("R.TXT")).unwrap_or_default();
        let latin = |b: &[u8]| -> String { b.iter().map(|&b| char::from(b)).collect() };
        let got = latin(&text).replace('\r', "");
        let got = got.trim_end_matches('\u{1A}');
        let want = latin(&fs::read(p.with_extension("out")).unwrap());
        for (n, (w, g)) in want.lines().zip(got.lines()).enumerate() {
            if w != g {
                println!("{name}:{}\n  3.23 {w:?}\n  port {g:?}", n + 1);
            }
        }
        if got != want {
            failed.push(name);
        }
    }
    assert_eq!(failed, Vec::<String>::new());
}

const TURNS: usize = 3;

#[test]
fn same_as_3_23_part_1() {
    compare(0);
}
#[test]
fn same_as_3_23_part_2() {
    compare(1);
}
#[test]
fn same_as_3_23_part_3() {
    compare(2);
}
