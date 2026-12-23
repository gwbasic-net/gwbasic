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

/// Games from "BASIC Computer Games", with the same random answers. See tools/oracle/games.py.
#[test]
fn games() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/games");
    let latin = |p: &Path| -> String {
        let bytes = fs::read(p).unwrap();
        bytes.iter().map(|&b| char::from(b)).collect()
    };
    let (mut played, mut failed) = (0, 0);
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|e| e != "bas") {
            continue;
        }
        played += 1;
        let name = p.file_stem().unwrap().to_string_lossy().into_owned();
        let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("games-{name}"));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work).unwrap();
        fs::copy(&p, work.join("P.BAS")).unwrap();
        let input = format!("RUN\"P.BAS\"\n{}", latin(&p.with_extension("in")));
        let got = common::session(&input, Box::new(HostFs::new(work)));
        let want = latin(&p.with_extension("out"));
        let (got, want): (Vec<_>, Vec<_>) = (got.lines().collect(), want.lines().collect());
        // 3.23 was stopped while it waited for an answer, and the port at the end of them.
        let end = got.len().min(want.len()) - 2;
        if got.len().abs_diff(want.len()) > 12 || end < 20 {
            failed += 1;
            println!("{name}: {} lines, 3.23 {}", got.len(), want.len());
        } else if let Some(n) = (0..end).find(|&n| got[n] != want[n]) {
            failed += 1;
            println!(
                "{name}:{}\n  3.23 {:?}\n  port {:?}",
                n + 1,
                want[n],
                got[n]
            );
        }
    }
    assert!(played >= 20);
    assert_eq!(failed, 0);
}

/// Not part of the usual run: FOLDER=dir cargo test --test programs folder -- --ignored
/// Runs each NAME/P.BAS there with the lines of NAME/answers and leaves what is shown in NAME/ours.
#[test]
#[ignore]
fn folder() {
    let mut threads = Vec::new();
    for e in fs::read_dir(std::env::var("FOLDER").unwrap()).unwrap() {
        let d = e.unwrap().path();
        threads.push(std::thread::spawn(move || {
            let latin = |b: Vec<u8>| -> String { b.iter().map(|&b| char::from(b)).collect() };
            let answers = latin(fs::read(d.join("answers")).unwrap());
            let input = format!("RUN\"P.BAS\"\n{answers}");
            let shown = common::session(&input, Box::new(HostFs::new(d.clone())));
            let bytes: Vec<u8> = shown.chars().map(|c| c as u8).collect();
            fs::write(d.join("ours"), bytes).unwrap();
        }));
    }
    for t in threads {
        let _ = t.join();
    }
}
