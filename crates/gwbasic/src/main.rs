//! gwbasic: interactive, `gwbasic prog.bas` to run a program and stay, `gwbasic -r
//! prog.bas` to run it and leave.
use gw_core::error::BasicError;
use gw_core::interp::Interp;
use gw_core::io::{Clock, Console, DateTime, Typed};
use std::io::{BufRead, Read, Write};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const USAGE: &str = "usage: gwbasic [-r] [program.bas]
  gwbasic              interactive
  gwbasic prog.bas     run the program, then go interactive
  gwbasic -r prog.bas  run the program and exit";

/// Plain standard input and output, until the full-screen editor is there.
struct Stdio;

impl Console for Stdio {
    fn write(&mut self, bytes: &[u8]) {
        let text: String = bytes
            .iter()
            .map(|&b| if b == 13 { '\n' } else { char::from(b) })
            .collect();
        let mut out = std::io::stdout().lock();
        // A closed pipe shows up at the next read.
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
    }
    fn read_line(&mut self, text: &[u8], _newline: bool) -> Typed {
        if !text.is_empty() {
            self.write(text);
            self.write(b"\r");
        }
        let mut line = Vec::new();
        match std::io::stdin().lock().read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => Typed::Closed,
            Ok(_) => {
                while matches!(line.last(), Some(b'\n' | b'\r')) {
                    line.pop();
                }
                Typed::Line(line)
            }
        }
    }
    fn key(&mut self) -> Option<Vec<u8>> {
        None
    }
    fn wait_key(&mut self) -> Option<u8> {
        let mut b = [0];
        std::io::stdin().lock().read_exact(&mut b).ok()?;
        Some(if b[0] == b'\n' { 13 } else { b[0] })
    }
}

/// The local time plus the milliseconds DATE$ = and TIME$ = moved it by.
struct System {
    shift: i64,
}

fn unix_ms() -> i64 {
    let t = SystemTime::now().duration_since(UNIX_EPOCH);
    t.map_or(0, |d| d.as_millis() as i64)
}

impl Clock for System {
    fn now(&self) -> DateTime {
        let ms = unix_ms() + self.shift;
        let secs = ms.div_euclid(1000) as libc::time_t;
        // SAFETY: tm is plain data, and localtime_r only writes to it.
        let t = unsafe {
            let mut t: libc::tm = std::mem::zeroed();
            libc::localtime_r(&secs, &mut t);
            t
        };
        DateTime {
            year: (t.tm_year + 1900) as u16,
            month: (t.tm_mon + 1) as u8,
            day: t.tm_mday as u8,
            hour: t.tm_hour as u8,
            minute: t.tm_min as u8,
            second: t.tm_sec.min(59) as u8,
            hundredth: (ms.rem_euclid(1000) / 10) as u8,
        }
    }
    fn set(&mut self, to: DateTime) {
        // SAFETY: as above; mktime reads and normalizes the struct.
        let secs = unsafe {
            let mut t: libc::tm = std::mem::zeroed();
            t.tm_year = i32::from(to.year) - 1900;
            t.tm_mon = i32::from(to.month) - 1;
            t.tm_mday = to.day.into();
            t.tm_hour = to.hour.into();
            t.tm_min = to.minute.into();
            t.tm_sec = to.second.into();
            t.tm_isdst = -1;
            libc::mktime(&mut t)
        };
        self.shift = secs as i64 * 1000 + i64::from(to.hundredth) * 10 - unix_ms();
    }
}

fn start(run_only: bool, file: Option<String>) -> ExitCode {
    let clock = System { shift: 0 };
    let mut basic = Interp::new(Box::new(Stdio), Box::new(clock));
    if let Some(file) = file {
        let loaded = std::fs::read(&file)
            .map_err(|e| e.to_string())
            .and_then(|text| {
                if matches!(text.first(), Some(0xFE | 0xFF)) {
                    return Err("tokenized programs cannot be loaded yet".into());
                }
                basic
                    .load_text(&text)
                    .map_err(|e: BasicError| e.message().into())
            });
        if let Err(e) = loaded {
            eprintln!("gwbasic: {file}: {e}");
            return ExitCode::from(2);
        }
        let (stay, failed) = basic.run_program();
        if run_only {
            if failed {
                println!();
            }
            return ExitCode::from(u8::from(failed));
        }
        if !stay {
            return ExitCode::SUCCESS;
        }
    } else {
        println!("GW-BASIC in Rust {}", env!("CARGO_PKG_VERSION"));
    }
    basic.repl();
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let mut run_only = false;
    let mut file = None;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "-r" => run_only = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            _ if a.starts_with('-') || file.is_some() => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            _ => file = Some(a),
        }
    }
    if run_only && file.is_none() {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    // Formulas recurse as deep as CLEAR's stack size allows.
    let run = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || start(run_only, file));
    run.expect("a thread").join().unwrap_or(ExitCode::from(101))
}
