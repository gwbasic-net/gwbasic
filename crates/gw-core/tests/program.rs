use gw_core::{
    crunch::crunch,
    error::BasicError,
    list::list,
    mbf::Ev,
    program::{Find, Memory, Undefined, TXTTAB},
};

const BASE: &str = "10 PRINT 1\n20 GOTO 10\n30 GOTO 99\n40 ON ERROR GOTO 0\n50 ON ERROR GOTO 20";

fn enter(m: &mut Memory, line: &str) -> Result<(), BasicError> {
    let (n, text) = line.split_once(' ').unwrap_or((line, ""));
    m.store_line(
        n.parse().unwrap(),
        &crunch(text.as_bytes(), &mut Ev::default()).unwrap(),
    )
}
fn load(text: &str) -> Memory {
    let mut m = Memory::new();
    text.lines().for_each(|l| enter(&mut m, l).unwrap());
    m
}
fn show(m: &Memory) -> Vec<String> {
    m.lines()
        .map(|a| {
            let text = String::from_utf8(list(m.line_text(a))).unwrap();
            format!("{} {text}", m.line_number(a))
        })
        .collect()
}

#[test]
fn stored_like_the_original() {
    let m = load("20 GOTO 10\n10 A=1");
    let at = TXTTAB as usize;
    let link = |n: u16| n.to_le_bytes();
    let mut want = Vec::new();
    want.extend(link(TXTTAB + 8));
    want.extend(b"\x0a\0A\xe7\x12\0");
    want.extend(link(TXTTAB + 18));
    want.extend(b"\x14\0\x89 \x0e\x0a\0\0\0\0");
    assert_eq!(m.bytes[at..at + want.len()], want);
    assert_eq!(m.vartab, TXTTAB + 20);
}

#[test]
fn insert_replace_delete_line() {
    let mut m = load("20 A\n10 B\n10 CC\n0 ZERO\n65529 X\n10 D");
    assert_eq!(show(&m), ["0 ZERO", "10 D", "20 A", "65529 X"]);
    enter(&mut m, "10").unwrap();
    assert_eq!(enter(&mut m, "10"), Err(BasicError::UNDEFINED_LINE));
    assert_eq!(show(&m), ["0 ZERO", "20 A", "65529 X"]);
    assert_eq!(m.find(10), Find::Before(m.find(20).addr()));
    assert_eq!(m.find(65530), Find::End(m.vartab - 2));
}

#[test]
fn delete_range() {
    let del = |a, b| {
        let mut m = load(BASE);
        m.delete(a, b).map(|()| show(&m).len())
    };
    assert_eq!(del(15, Some(30)), Ok(3));
    assert_eq!(del(40, None), Ok(3));
    assert_eq!(del(0, None), Ok(0));
    assert_eq!(del(10, Some(35)), Err(BasicError::ILLEGAL_CALL));
    assert_eq!(del(40, Some(20)), Err(BasicError::ILLEGAL_CALL));
}

/// Same results as PC-BASIC in tests of these four commands.
#[test]
fn renum() {
    let mut m = load(BASE);
    assert_eq!(
        m.renum(100, 30, 5),
        Ok(vec![Undefined {
            target: 99,
            line: 30
        }])
    );
    let want = [
        "10 PRINT 1",
        "20 GOTO 10",
        "100 GOTO 99",
        "105 ON ERROR GOTO 0",
    ];
    assert_eq!(show(&m)[..4], want);
    assert_eq!(show(&m)[4], "110 ON ERROR GOTO 20");
    let mut m = load(BASE);
    m.renum(1000, 0, 10).unwrap();
    assert_eq!(show(&m)[1], "1010 GOTO 1000");
    assert_eq!(show(&m)[4], "1040 ON ERROR GOTO 1010");
    for (new, old, inc) in [(5, 30, 10), (65500, 10, 20), (10, 0, 0)] {
        let mut m = load(BASE);
        assert_eq!(m.renum(new, old, inc), Err(BasicError::ILLEGAL_CALL));
        assert_eq!(show(&m), show(&load(BASE)));
    }
}

#[test]
fn messages() {
    assert_eq!(BasicError(2).message(), "Syntax error");
    assert_eq!(BasicError(30).message(), "WEND without WHILE");
    assert_eq!(BasicError(53).message(), "File not found");
    assert_eq!(BasicError(28).message(), "Unprintable error");
}

/// Random edits against a sorted map, checking every link.
#[test]
fn random_edits_keep_the_chain_sound() {
    let mut m = Memory::new();
    let mut model = std::collections::BTreeMap::new();
    let mut seed = 1u32;
    let mut rnd = |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) % n
    };
    for _ in 0..5000 {
        let n = rnd(200) as u16;
        let text = vec![b'A'; rnd(40) as usize];
        let had = model.contains_key(&n);
        let r = m.store_line(n, &text);
        if text.is_empty() {
            assert_eq!(r.is_ok(), had);
            model.remove(&n);
        } else {
            r.unwrap();
            model.insert(n, text);
        }
        let got: Vec<_> = m
            .lines()
            .map(|a| (m.line_number(a), m.line_text(a).to_vec()))
            .collect();
        assert_eq!(got, model.clone().into_iter().collect::<Vec<_>>());
    }
}

/// Whatever is in memory behind a file that was cut off, loading it ends.
#[test]
fn cut_off_files() {
    let mut memory = Memory::new();
    let mut seed = 1u32;
    for round in 0..300 {
        let from = usize::from(TXTTAB);
        // Every third round has no zero anywhere.
        for b in &mut memory.bytes[from..] {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            *b = (seed >> 16) as u8 | u8::from(round % 3 == 0);
        }
        let loaded = memory.load_binary(&[0x1A]);
        assert!(loaded.is_ok() || memory.is_empty());
        assert!(round % 3 != 0 || loaded.is_err());
        assert!(memory.lines().count() < 20_000);
    }
}
