//! The command line: modes and exit codes.
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(name: &str, program: Option<&str>, args: &[&str], typed: &str) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gwbasic"));
    cmd.args(args);
    if let Some(p) = program {
        let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::write(&file, p).unwrap();
        cmd.arg(file);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The program may end without reading its input.
    let _ = child.stdin.take().unwrap().write_all(typed.as_bytes());
    child.wait_with_output().unwrap()
}

fn shown(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

#[test]
fn run_and_exit() {
    let o = run("end.bas", Some("10 PRINT 1+1\n20 END\n"), &["-r"], "");
    assert_eq!((shown(&o).as_str(), o.status.code()), (" 2 \n", Some(0)));
}

#[test]
fn run_and_exit_on_error() {
    let o = run("bad.bas", Some("10 X=ASC(\"\")\n"), &["-r"], "PRINT 5\n");
    assert_eq!(shown(&o).trim_end(), "Illegal function call in 10");
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn run_and_stay() {
    let o = run("stay.bas", Some("10 A=7\n"), &[], "PRINT A\nSYSTEM\n");
    assert_eq!(
        (shown(&o).as_str(), o.status.code()),
        ("Ok\n 7 \nOk\n", Some(0))
    );
}

#[test]
fn interactive() {
    let o = run("", None, &[], "10 PRINT 3\nRUN\n");
    assert!(shown(&o).ends_with("Ok\n 3 \nOk\n"), "{}", shown(&o));
}

#[test]
fn bad_arguments() {
    assert_eq!(run("", None, &["-r"], "").status.code(), Some(2));
    assert_eq!(run("", None, &["-x"], "").status.code(), Some(2));
    assert_eq!(
        run("", None, &["-r", "no-such-file"], "").status.code(),
        Some(2)
    );
}
