//! `screens keys.txt out.bin`: type the keys at the full-screen console and write the screens
//! copied by 0, FFh, as tools/oracle/dos/gwkeys leaves them in SNAPS.BIN.
#[path = "../tests/common/mod.rs"]
mod common;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let keys = std::fs::read(&args[1]).expect("the keys");
    std::fs::write(&args[2], common::screens(&keys).concat()).expect("writing");
}
