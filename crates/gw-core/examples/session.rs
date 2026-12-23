//! Types a file into the interpreter and prints what it shows, like tools/oracle/dos/gwkeys.
#[path = "../tests/common/mod.rs"]
mod common;
fn main() {
    let file = std::env::args()
        .nth(1)
        .expect("a file with the lines to type");
    let input = std::fs::read(file).unwrap();
    let input: String = input.iter().map(|&b| char::from(b)).collect();
    print!(
        "{}",
        common::session(&input, Box::new(gw_core::io::NoFiles))
    );
}
