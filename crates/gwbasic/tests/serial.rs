//! COM1: compared with 3.23, whose other end was tools/oracle/serial.py, and with a pseudo terminal in
//! place of a real line.
#[path = "../../gw-core/tests/common/mod.rs"]
mod common;
use gw_core::serial::{LineError, Port, Ports, Settings};
use gwbasic::hostfs::HostFs;
use gwbasic::serial::Devices;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::FromRawFd;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The other end of the line: after a byte 5 it sends the next of its texts.
#[derive(Default)]
struct Script {
    texts: VecDeque<Vec<u8>>,
    sent: Vec<u8>,
}

struct ScriptPort {
    script: Rc<RefCell<Script>>,
    queue: VecDeque<u8>,
    received: u64,
}

struct ScriptPorts(Rc<RefCell<Script>>);

impl Ports for ScriptPorts {
    fn open(&mut self, number: u8, _: &Settings) -> Result<Box<dyn Port>, LineError> {
        if number != 1 {
            return Err(LineError::Timeout);
        }
        Ok(Box::new(ScriptPort {
            script: self.0.clone(),
            queue: VecDeque::new(),
            received: 0,
        }))
    }
}

impl Port for ScriptPort {
    fn waiting(&mut self) -> usize {
        self.queue.len()
    }
    fn read(&mut self) -> Option<u8> {
        self.queue.pop_front()
    }
    fn received(&mut self) -> u64 {
        self.received
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), LineError> {
        let mut s = self.script.borrow_mut();
        s.sent.extend(bytes);
        for _ in bytes.iter().filter(|b| **b == 5) {
            let text = s.texts.pop_front().unwrap_or_default();
            self.received += text.len() as u64;
            self.queue.extend(text);
        }
        Ok(())
    }
    fn wait(&mut self) {
        panic!("the program waits for something that never comes");
    }
}

fn unescape(line: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut c = line.bytes();
    while let Some(b) = c.next() {
        out.push(match b {
            b'\\' => match c.next().unwrap() {
                b'r' => 13,
                b'n' => 10,
                b'x' => {
                    let hex = [c.next().unwrap(), c.next().unwrap()];
                    u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap()
                }
                other => other,
            },
            _ => b,
        });
    }
    out
}

fn folder(name: &str) -> PathBuf {
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("serial-{name}"));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    work
}

/// Run a program with these ports. Returns what it wrote to R.TXT.
fn run(name: &str, program: &[u8], ports: Box<dyn Ports>) -> String {
    let work = folder(name);
    fs::write(work.join("P.BAS"), program).unwrap();
    let (mut basic, _) = common::start("RUN\"P.BAS\"\n", Box::new(HostFs::new(work.clone())));
    basic.ports = ports;
    basic.repl();
    let text = fs::read(work.join("R.TXT")).unwrap_or_default();
    let text: String = text.iter().map(|&b| char::from(b)).collect();
    text.trim_end_matches('\u{1A}').replace('\r', "")
}

#[test]
fn same_as_3_23() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/serial");
    let mut failed = Vec::new();
    let mut count = 0;
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|e| e != "bas") {
            continue;
        }
        count += 1;
        let name = p.file_stem().unwrap().to_string_lossy().into_owned();
        let script = Rc::new(RefCell::new(Script::default()));
        let texts = fs::read_to_string(p.with_extension("send")).unwrap_or_default();
        script.borrow_mut().texts = texts.lines().map(unescape).collect();
        // The programs wait for the line, which is not needed here.
        let program = fs::read_to_string(&p)
            .unwrap()
            .replace("WHILE TIMER<T+", "WHILE 0*");
        let mut got = run(
            &name,
            program.as_bytes(),
            Box::new(ScriptPorts(script.clone())),
        );
        got += &format!("sent {}\n", script.borrow().sent.escape_ascii());
        let want = fs::read_to_string(p.with_extension("out")).unwrap();
        // The signals are for the reader.
        let want: Vec<_> = want
            .lines()
            .filter(|l| !l.starts_with("signals "))
            .collect();
        let got: Vec<_> = got.lines().collect();
        for i in 0..want.len().max(got.len()) {
            if want.get(i) != got.get(i) {
                println!("{name}: 3.23 {:?}\n  port {:?}", want.get(i), got.get(i));
                failed.push(name.clone());
            }
        }
    }
    assert!(count >= 5);
    failed.dedup();
    assert_eq!(failed, Vec::<String>::new());
}

/// ON COM: how many traps there are depends on the speed of the line, so 3.23's recording cannot be
/// compared. It showed one trap for each byte, none while OFF, and those of STOP later.
#[test]
fn traps() {
    let program = br#"10 OPEN "R.TXT" FOR OUTPUT AS #2:OPEN "COM1:9600,N,8,1" AS #1
20 ON COM(1) GOSUB 500:COM(1) ON:PRINT#1,CHR$(5);:GOSUB 900:PRINT#2,"on";N;LOC(1)
30 COM(1) STOP:PRINT#1,CHR$(5);:GOSUB 900:PRINT#2,"stop";N;LOC(1):COM(1) ON:GOSUB 900:PRINT#2,"on";N;LOC(1)
40 COM(1) OFF:PRINT#1,CHR$(5);:GOSUB 900:COM(1) ON:GOSUB 900:PRINT#2,"off";N;LOC(1)
50 M=1:PRINT#1,CHR$(5);:GOSUB 900:PRINT#2,"left";N;LOC(1)
60 CLOSE:SYSTEM
500 N=N+1:IF M=0 THEN PRINT#2,INPUT$(1,#1);
510 RETURN
900 FOR I=1 TO 30:NEXT:RETURN
"#;
    let script = Rc::new(RefCell::new(Script::default()));
    script.borrow_mut().texts = ["abc", "def", "ghi", "jkl"].map(|t| t.into()).into();
    let got = run("traps", program, Box::new(ScriptPorts(script)));
    let want = "abcon 3  0 \nstop 3  3 \ndefon 6  0 \noff 6  3 \nleft 9  6 \n";
    assert_eq!(got, want);
}

/// A pseudo terminal: its other end, and the name of the device.
fn pseudo_terminal() -> (File, String) {
    // SAFETY: the usual four calls, each checked, and the name is copied at once.
    unsafe {
        let fd = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
        assert!(fd >= 0 && libc::grantpt(fd) == 0 && libc::unlockpt(fd) == 0);
        let name = std::ffi::CStr::from_ptr(libc::ptsname(fd));
        let name = name.to_str().unwrap().to_owned();
        (File::from_raw_fd(fd), name)
    }
}

#[test]
fn a_real_device() {
    let (mut end, name) = pseudo_terminal();
    let other = std::thread::spawn(move || {
        let mut got = Vec::new();
        let mut b = [0];
        // Echo each line in capitals, until there is an empty one.
        loop {
            let start = got.len();
            while end.read(&mut b).is_ok_and(|n| n == 1) && b[0] != 13 {
                got.push(b[0]);
            }
            if got.len() == start {
                return got;
            }
            let mut answer = got[start..].to_ascii_uppercase();
            answer.push(13);
            end.write_all(&answer).unwrap();
        }
    });
    let program = br#"10 OPEN "R.TXT" FOR OUTPUT AS #2:OPEN "COM1:9600,N,8,1" AS #1
20 PRINT#1,"hello":LINE INPUT#1,A$:PRINT#2,A$;LOC(1);EOF(1)
30 ON COM(1) GOSUB 100:COM(1) ON:PRINT#1,"trap"
40 IF LEN(B$)<5 THEN 40
50 PRINT#2,B$:PRINT#1,"":CLOSE:SYSTEM
100 WHILE LOC(1):B$=B$+INPUT$(1,#1):WEND:RETURN
"#;
    let ports = Devices([Some(name), None]);
    assert_eq!(
        run("device", program, Box::new(ports)),
        "HELLO 0 -1 \nTRAP\n"
    );
    assert_eq!(other.join().unwrap(), b"hellotrap");
}

#[test]
fn no_device() {
    let program = br#"10 OPEN "R.TXT" FOR OUTPUT AS #2:ON ERROR GOTO 30
20 OPEN "COM1:" AS #1:OPEN "COM2:" AS #1:CLOSE:SYSTEM
30 PRINT#2,ERR;:RESUME NEXT
"#;
    let ports = Devices([Some("/no/such/device".into()), None]);
    assert_eq!(run("none", program, Box::new(ports)), " 68  68 ");
}
