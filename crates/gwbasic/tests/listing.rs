//! LOAD, SAVE and SAVE ,A of every program in tests/, compared with the files 3.23 wrote. The
//! listing is loaded again too, which gives the same program unless a number had too many digits, or the like.
#[path = "../../gw-core/tests/common/mod.rs"]
mod common;
use gwbasic::hostfs::HostFs;
use std::fs;
use std::path::Path;

/// FNV-1a, as in tools/oracle/listing.py
fn checksum(data: &[u8]) -> String {
    let h = data.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{h:016x}")
}

#[test]
fn same_files_as_3_23() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let table = fs::read_to_string(tests.join("listing/3.23.tsv")).unwrap();
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join("listing");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let mut keys = String::new();
    for (i, row) in table.lines().enumerate() {
        let name = row.split('\t').next().unwrap();
        fs::copy(tests.join(name), work.join(format!("S{i}.BAS"))).unwrap();
        keys += &format!("NEW\nLOAD\"S{i}\"\nSAVE\"T{i}\"\nSAVE\"A{i}\",A\n");
        keys += &format!("NEW\nLOAD\"A{i}\"\nSAVE\"U{i}\"\n");
    }
    common::session(&keys, Box::new(HostFs::new(work.clone())));
    let mut failed = Vec::new();
    let mut count = 0;
    for (i, row) in table.lines().enumerate() {
        let columns: Vec<_> = row.split('\t').collect();
        let read = |c: char| fs::read(work.join(format!("{c}{i}.BAS"))).unwrap_or_default();
        let got = [read('T'), read('A'), read('U')].map(|f| checksum(&f));
        if got[..] != columns[1..] {
            failed.push(format!("{}: differs from 3.23", columns[0]));
        }
        count += 1;
    }
    assert!(count > 200, "only {count} programs");
    assert!(failed.is_empty(), "{failed:#?}");
}
