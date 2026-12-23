//! Compiled programs against the interpreter, which prints what 3.23 prints. Needs a C++ compiler: $CXX or c++.
use gwbasic_board::{compile::compile, lex};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn cxx() -> Option<String> {
    let c = std::env::var("CXX").unwrap_or("c++".into());
    let works = Command::new("sh")
        .args(["-c", &format!("{c} --version")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if works.is_ok_and(|s| s.success()) {
        return Some(c);
    }
    assert!(std::env::var("CI").is_err(), "no C++ compiler");
    println!("skipped: no C++ compiler, set CXX");
    None
}

fn run(cxx: &str, program: &Path, input: &[u8]) -> String {
    let name = program.file_stem().unwrap().to_string_lossy().into_owned();
    let made = compile(&lex::read(&fs::read(program).unwrap()).unwrap(), 9600);
    let made = made.unwrap_or_else(|e| panic!("{name}: {e}"));
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("board-{name}"));
    fs::create_dir_all(&work).unwrap();
    let (cpp, exe) = (work.join("p.cpp"), work.join("p"));
    fs::write(&cpp, made.cpp).unwrap();
    let mock = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mock");
    let line = format!(
        "{cxx} -std=gnu++17 -w -I '{}' -o '{}' '{}'",
        mock.display(),
        exe.display(),
        cpp.display()
    );
    let built = Command::new("sh").args(["-c", &line]).output().unwrap();
    assert!(
        built.status.success(),
        "{name}: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let mut p = Command::new(&exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = p.stdin.take().unwrap().write_all(input);
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success(), "{name} crashed");
    String::from_utf8_lossy(&out.stdout).replace('\r', "")
}

#[test]
fn same_as_recorded() {
    let Some(cxx) = cxx() else { return };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs");
    let mut programs: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bas"))
        .collect();
    programs.sort();
    assert!(programs.len() > 10);
    let failed: Vec<_> = std::thread::scope(|s| {
        let jobs: Vec<_> = programs
            .iter()
            .map(|p| {
                let cxx = &cxx;
                s.spawn(move || {
                    let input = fs::read(p.with_extension("in")).unwrap_or_default();
                    let got = run(cxx, p, &input);
                    let want = fs::read_to_string(p.with_extension("out")).unwrap_or_default();
                    (got != want).then(|| format!("{}\nwant:\n{want}\ngot:\n{got}", p.display()))
                })
            })
            .collect();
        jobs.into_iter().filter_map(|j| j.join().unwrap()).collect()
    });
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
}

fn error(program: &str) -> String {
    let lines = lex::read(program.as_bytes());
    match lines.and_then(|l| compile(&l, 9600)) {
        Ok(_) => "none".into(),
        Err(e) => e,
    }
}

#[test]
fn errors_name_the_line() {
    for (program, want) in [
        ("10 GOTO 50", "Undefined line number 50 in 10"),
        (
            "10 PRINT 1\n20 SCREEN 1",
            "SCREEN does not work on a board, in 20",
        ),
        ("10 FOR I=1 TO 5", "FOR without NEXT in 10"),
        ("10 WHILE 1", "WHILE without WEND in 10"),
        ("10 WEND", "WEND without WHILE in 10"),
        ("10 A$=5", "Type mismatch in 10"),
        ("10 PRINT 1+\"A\"", "Type mismatch in 10"),
        (
            "10 LED=5",
            "LED has a meaning of its own here, use another name, in 10",
        ),
        ("10 PRINT PEEK(0)", "PEEK does not work on a board, in 10"),
        ("10 PRINT (1", "Syntax error in 10"),
        ("PRINT 1", "a line without a number: PRINT 1"),
    ] {
        assert_eq!(error(program), want, "{program}");
    }
}
