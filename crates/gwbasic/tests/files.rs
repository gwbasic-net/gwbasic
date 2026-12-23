//! Sessions with files, compared with 3.23: what the screen shows and every byte of the
//! files left behind. tests/files/NAME.d holds the files 3.23 wrote.
#[path = "../../gw-core/tests/common/mod.rs"]
mod common;
use gwbasic::hostfs::HostFs;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn contents(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let Ok(entries) = fs::read_dir(dir) else {
        return BTreeMap::new();
    };
    entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read(p).unwrap())
        })
        .collect()
}

#[test]
fn same_as_3_23() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/files");
    let mut names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "in"))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    let mut failed = 0;
    for p in names {
        let name = p.file_stem().unwrap().to_string_lossy().into_owned();
        let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("files-{name}"));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work).unwrap();
        let mut host = HostFs::new(work.clone());
        host.free = Some(262_111_744);
        let text = |ext: &str| -> String {
            let b = fs::read(p.with_extension(ext)).unwrap();
            b.iter().map(|&b| char::from(b)).collect()
        };
        let got = common::session(&text("in"), Box::new(host));
        let want = text("out");
        let (want, got): (Vec<_>, Vec<_>) = (want.lines().collect(), got.lines().collect());
        for i in (0..want.len().max(got.len()))
            .filter(|&i| want.get(i) != got.get(i))
            .take(8)
        {
            failed += 1;
            println!("{name}: line {}", i + 1);
            println!("  3.23 {:?}\n  port {:?}", want.get(i), got.get(i));
        }
        let (want, got) = (contents(&p.with_extension("d")), contents(&work));
        for n in want.keys().chain(got.keys()) {
            if want.get(n) != got.get(n) {
                failed += 1;
                println!(
                    "{name}: file {n}\n  3.23 {:?}\n  port {:?}",
                    want.get(n),
                    got.get(n)
                );
            }
        }
    }
    assert_eq!(failed, 0, "sessions differ");
}
