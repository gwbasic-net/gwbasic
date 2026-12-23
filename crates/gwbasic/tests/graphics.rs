//! Drawings compared with 3.23: the numbers each program in tests/graphics wrote to R.TXT, and
//! the CRC-32 of each picture it saved. tools/oracle/programs.py records them.
#[path = "../../gw-core/tests/common/mod.rs"]
mod common;
use gwbasic::hostfs::HostFs;
use std::fs;
use std::path::Path;

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, b| {
        (0..8).fold(crc ^ u32::from(*b), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

/// The part of the pictures that belongs to `turn`, so that they are compared in parallel.
fn compare(turn: usize) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/graphics");
    let mut programs: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bas"))
        .collect();
    programs.sort();
    assert!(programs.len() >= TURNS);
    let mut failed = 0;
    for p in programs.iter().skip(turn).step_by(TURNS) {
        let name = p.file_stem().unwrap().to_string_lossy();
        let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("graphics-{name}"));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work).unwrap();
        fs::copy(p, work.join("P.BAS")).unwrap();
        common::full_screen(b"RUN\"P.BAS\"\n", Box::new(HostFs::new(work.clone())));
        fs::remove_file(work.join("P.BAS")).unwrap();
        let text = fs::read(work.join("R.TXT")).unwrap();
        let text: String = text.iter().map(|&b| char::from(b)).collect();
        let mut got: Vec<String> = text
            .trim_end_matches('\u{1A}')
            .lines()
            .map(String::from)
            .collect();
        for n in 0.. {
            let Ok(picture) = fs::read(work.join(format!("P{n}.BAS"))) else {
                break;
            };
            got.push(format!(
                "P{n} {:08x}",
                crc32(&picture[7..picture.len() - 1])
            ));
        }
        let want = fs::read_to_string(p.with_extension("out")).unwrap();
        let want: Vec<_> = want.lines().map(String::from).collect();
        for i in 0..want.len().max(got.len()) {
            if want.get(i) != got.get(i) {
                failed += 1;
                println!("{name}: 3.23 {:?}\n  port {:?}", want.get(i), got.get(i));
            }
        }
    }
    assert_eq!(failed, 0, "drawings differ");
}

const TURNS: usize = 4;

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
#[test]
fn same_as_3_23_part_4() {
    compare(3);
}
