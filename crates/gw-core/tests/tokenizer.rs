use gw_core::{crunch::crunch, error::BasicError, list::list, mbf::Ev};

fn tok(s: &str) -> Vec<u8> {
    crunch(s.as_bytes(), &mut Ev::default()).unwrap()
}
fn relist(s: &str) -> String {
    String::from_utf8(list(&tok(s))).unwrap()
}

/// Token bytes and listings, plus a round trip through LIST for every line.
#[test]
fn golden_lines() {
    let files = [
        include_str!("../../../tests/tokenizer/seed0.tsv"),
        include_str!("../../../tests/tokenizer/seed1.tsv"),
    ];
    let mut n = 0;
    for line in files
        .iter()
        .flat_map(|f| f.lines())
        .filter(|l| !l.starts_with('#'))
    {
        let f: Vec<&str> = line.split('\t').collect();
        let code = tok(f[0]);
        let hex: String = code.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, f[1], "tokens of {:?}", f[0]);
        assert_eq!(
            String::from_utf8(list(&code)).unwrap(),
            f[2],
            "listing of {:?}",
            f[0]
        );
        n += 1;
    }
    assert!(n > 2000, "only {n} golden lines");
}

/// A listing typed back in must list the same.
#[test]
fn listing_is_stable() {
    for line in include_str!("../../../tests/tokenizer/seed0.tsv")
        .lines()
        .skip(1)
    {
        let listed = line.split('\t').nth(2).unwrap();
        assert_eq!(relist(listed), listed);
    }
}

/// Cases PC-BASIC gets wrong, checked on GW-BASIC 3.23.
#[test]
fn follows_3_23() {
    assert_eq!(tok("GO SUB 100"), b"\x8d \x0e\x64\x00");
    assert_eq!(tok("GO SUB100"), b"\x8d\x0e\x64\x00");
    assert_eq!(tok("PRINT \"a\"5"), b"\x91 \"a\"\x16");
    assert_eq!(relist("IF A=100000THEN 5"), "IF A=100000! THEN 5");
    assert_eq!(tok("A=1 2"), b"A\xe7\x0f\x0c");
}

#[test]
fn errors() {
    let err = |s: &str| crunch(s.as_bytes(), &mut Ev::default()).unwrap_err();
    assert_eq!(err("A=&H12345"), BasicError::OVERFLOW);
    assert_eq!(err("A=&O200000"), BasicError::OVERFLOW);
    assert_eq!(err("A=&18"), BasicError::SYNTAX);
    assert_eq!(err(&"A".repeat(315)), BasicError::LINE_BUFFER_OVERFLOW);
}
