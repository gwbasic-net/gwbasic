//! gwbasic: interactive, `gwbasic prog.bas` to run a program and stay, `gwbasic -r
//! prog.bas` to run it and leave.
use gw_core::canvas::Canvas;
use gw_core::interp::Interp;
use gw_core::io::{Ask, Clock, Console, DateTime, Typed};
use gw_core::terminal::Terminal;
use gw_term::Term;
use gwbasic::hostfs::HostFs;
use gwbasic::serial::Devices;
use gwbasic::sound::Speaker;
use std::io::{BufRead, IsTerminal, Read, Write};
use std::process::ExitCode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const USAGE: &str = "usage: gwbasic [-r] [-com1 device] [-com2 device] [program.bas]
  gwbasic              interactive
  gwbasic prog.bas     run the program, then go interactive
  gwbasic -r prog.bas  run the program and exit

  -com1 device, -com2 device   the serial port for COM1: and COM2:, such as
                               /dev/cu.usbserial-1410";

/// Plain standard input and output, for pipes and files. If the output goes to a terminal,
/// CLS and LOCATE work through escape sequences.
struct Stdio {
    terminal: bool,
    row: u16,
    column: u16,
    width: u16,
    /// Nobody sees it, but programs can draw and ask for points.
    canvas: Option<Canvas>,
}

impl Stdio {
    fn new() -> Self {
        Stdio {
            terminal: std::io::stdout().is_terminal(),
            row: 1,
            column: 1,
            width: 80,
            canvas: None,
        }
    }
    fn control(&self, sequence: &str) {
        if self.terminal {
            print!("\x1b[{sequence}");
            let _ = std::io::stdout().flush();
        }
    }
}

impl Console for Stdio {
    fn plane(&self, offset: u16) -> u8 {
        self.canvas.as_ref().map_or(0, |c| c.peek_plane(offset))
    }
    fn set_pages(&mut self, active: u8, visible: u8) {
        if let Some(c) = &mut self.canvas {
            c.set_pages(active, visible);
        }
    }
    fn copy_page(&mut self, from: u8, to: u8) {
        if let Some(c) = &mut self.canvas {
            c.copy_page(from, to);
        }
    }
    fn canvas(&mut self) -> Option<&mut Canvas> {
        self.canvas.as_mut()
    }
    fn set_graphics(&mut self, mode: u8) {
        self.canvas = (mode > 0).then(|| Canvas::new(mode));
    }
    fn video(&self, offset: u16) -> u8 {
        self.canvas.as_ref().map_or(0, |c| c.peek(offset))
    }
    fn set_video(&mut self, offset: u16, byte: u8) {
        if let Some(c) = &mut self.canvas {
            c.poke(offset, byte);
        }
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.column += u16::from(b >= 32);
            if matches!(b, 10 | 13) || self.column > self.width {
                self.column = 1;
                self.row = (self.row + 1).min(24);
            }
        }
        let text: String = bytes
            .iter()
            .filter(|b| **b != 7)
            .map(|&b| if b == 13 { '\n' } else { char::from(b) })
            .collect();
        let mut out = std::io::stdout().lock();
        // A closed pipe shows up at the next read.
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
    }
    fn read_line(&mut self, ask: Ask) -> Typed {
        let text = match ask {
            Ask::Edit { text, .. } | Ask::Auto(text) => text,
            _ => b"",
        };
        // AUTO's line number is part of the result.
        let auto = if let Ask::Auto(n) = ask { n } else { b"" };
        if !text.is_empty() {
            self.write(text);
            if auto.is_empty() {
                self.write(b"\r");
            }
        }
        let mut line = Vec::new();
        match std::io::stdin().lock().read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => Typed::Closed,
            Ok(_) => {
                while matches!(line.last(), Some(b'\n' | b'\r')) {
                    line.pop();
                }
                self.column = 1;
                self.row = (self.row + 1).min(24);
                Typed::Line([auto, &line].concat())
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
    fn clear(&mut self) {
        self.control("2J");
        self.locate(1, 1);
        if let Some(c) = &mut self.canvas {
            c.clear_rows(0, 25);
        }
    }
    fn row(&self) -> u16 {
        self.row
    }
    fn set_width(&mut self, columns: u8) {
        self.width = columns.into();
        self.clear();
    }
    fn locate(&mut self, row: u8, column: u8) {
        (self.row, self.column) = (row.into(), column.into());
        self.control(&format!("{row};{column}H"));
    }
    fn show_cursor(&mut self, on: bool) {
        self.control(if on { "?25h" } else { "?25l" });
    }
}

/// The local time plus the milliseconds DATE$ = and TIME$ = moved it by.
struct System {
    shift: i64,
    start: Instant,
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
    fn elapsed(&self) -> u64 {
        (self.start.elapsed().as_millis() / 10) as u64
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

/// What connects BASIC's thread with the graphics window.
#[cfg(feature = "graphics")]
type Window = gw_gfx::Connection;
#[cfg(not(feature = "graphics"))]
type Window = ();

/// The full screen if there is a terminal to show it.
#[allow(unused_variables)]
fn console(keep: bool, window: Window) -> Box<dyn Console> {
    if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        if let Ok(t) = Term::new(keep) {
            #[cfg(feature = "graphics")]
            let t = window.beside(t);
            return Box::new(Terminal::new(t));
        }
    }
    Box::new(Stdio::new())
}

fn start(run_only: bool, file: Option<String>, ports: Devices, window: Window) -> ExitCode {
    let here = std::env::current_dir().unwrap_or_else(|_| ".".into());
    // Before the screen is taken over, so that this message can be read.
    let data = match &file {
        Some(f) => match std::fs::read(f) {
            Ok(d) => Some(d),
            Err(e) => {
                eprintln!("gwbasic: {f}: {e}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let clock = System {
        shift: 0,
        start: Instant::now(),
    };
    let mut basic = Interp::new(
        console(run_only, window),
        Box::new(clock),
        Box::new(HostFs::new(here)),
    );
    basic.sound = Box::new(Speaker::system());
    basic.ports = Box::new(ports);
    // Strings hold up to 255 characters.
    basic.environment = std::env::vars_os()
        .map(|(name, value)| [name.as_encoded_bytes(), b"=", value.as_encoded_bytes()].concat())
        .filter(|v| v.len() < 256)
        .collect();
    if let (Some(data), Some(file)) = (data, file) {
        if let Err(e) = basic.load_program(&data) {
            drop(basic);
            eprintln!("gwbasic: {file}: {}", e.message());
            return ExitCode::from(2);
        }
        let (stay, failed) = basic.run_program();
        if run_only {
            if failed {
                basic.print_line("");
            }
            basic.finish_sound();
            return ExitCode::from(u8::from(failed));
        }
        if !stay {
            return ExitCode::SUCCESS;
        }
    } else {
        basic.print_line(concat!("GW-BASIC in Rust ", env!("CARGO_PKG_VERSION")));
    }
    basic.repl();
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let mut run_only = false;
    let mut file = None;
    let mut ports = Devices::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-com1" | "-com2" => {
                let Some(device) = args.next() else {
                    eprintln!("{USAGE}");
                    return ExitCode::from(2);
                };
                ports.0[usize::from(a.ends_with('2'))] = Some(device);
            }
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
    #[cfg(feature = "graphics")]
    let (host, window, guard) = gw_gfx::link();
    #[cfg(not(feature = "graphics"))]
    let window = ();
    // Formulas recurse as deep as CLEAR's stack size allows.
    let run = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            #[cfg(feature = "graphics")]
            let _guard = guard;
            start(run_only, file, ports, window)
        })
        .expect("a thread");
    // Windows belong to the main thread.
    #[cfg(feature = "graphics")]
    host.serve();
    run.join().unwrap_or(ExitCode::from(101))
}
