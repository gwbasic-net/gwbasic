//! The recorded sessions with files, on the disk in memory: tests/files has what 3.23 showed and
//! the files it left behind.
#[path = "../../crates/gw-core/tests/common/mod.rs"]
mod common;
use gw_core::io::{Access, FileSystem, FsError};
use gwbasic_web::memfs::{Change, MemFs, SIZE};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn contents(disk: &MemFs) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    for (name, what) in disk.changes() {
        if let (Change::File(data), Some(name)) = (what, name.strip_prefix('\\')) {
            if !name.contains('\\') {
                files.insert(name.to_string(), data);
            }
        }
    }
    files
}

#[test]
fn same_as_3_23() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/files");
    let mut seen = 0;
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|e| e != "in") {
            continue;
        }
        seen += 1;
        let name = p.display();
        let mut disk = MemFs::default();
        disk.free = Some(262_111_744);
        let text = |ext: &str| -> String {
            let b = fs::read(p.with_extension(ext)).unwrap();
            b.iter().map(|&b| char::from(b)).collect()
        };
        let got = common::session(&text("in"), Box::new(disk.clone()));
        for (n, (w, g)) in text("out").lines().zip(got.lines()).enumerate() {
            assert_eq!(w, g, "{name}, line {}", n + 1);
        }
        assert_eq!(text("out").lines().count(), got.lines().count(), "{name}");
        let want: BTreeMap<String, Vec<u8>> = match fs::read_dir(p.with_extension("d")) {
            Err(_) => BTreeMap::new(),
            Ok(d) => d
                .map(|e| e.unwrap().path())
                .filter(|p| p.is_file())
                .map(|p| {
                    let name = p.file_name().unwrap().to_string_lossy().into_owned();
                    (name, fs::read(p).unwrap())
                })
                .collect(),
        };
        assert!(want == contents(&disk), "{name}: other files");
    }
    assert!(seen >= 3);
}

#[test]
fn a_full_disk() {
    let mut disk = MemFs::default();
    let mut f = disk.open("BIG", Access::Create).unwrap();
    assert_eq!(f.write(SIZE as u64, b"x"), Err(FsError::Full));
    f.write(SIZE as u64 - 1000, b"x").unwrap();
    assert!(disk.free() < 1000);
    assert_eq!(disk.put("\\B.BAS", Some(&[0; 1000])), Err(FsError::Full));
    // The same file again takes the place of the old one.
    disk.put("\\BIG", Some(&[0; SIZE - 1000])).unwrap();
    disk.remove("BIG").unwrap();
    assert_eq!(disk.free(), SIZE as u64);
}
