//! gwbasic-board: compile a GW-BASIC program and put it on an Arduino, ESP8266 or ESP32.

use gwbasic_board::{compile, lex};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "\
usage: gwbasic-board COMMAND [program.bas] [--board NAME] [--port DEVICE] [--baud N]

  setup    download what the board needs, once: gwbasic-board setup --board esp8266
  build    compile the program, which also says how much memory it takes
  upload   compile it and put it on the board
  run      the same, and then show what it prints. Ctrl-C ends that
  monitor  only show what the board prints
  cpp      print the C++ that the program becomes
  boards   list the names for --board

Without --port, the only USB serial device is used. --baud is the speed of PRINT and INPUT,
115200 if not given. Needs arduino-cli (on a Mac: brew install arduino-cli).";

/// Name, Arduino's name, and what it is
const BOARDS: &[(&str, &str, &str)] = &[
    (
        "esp8266",
        "esp8266:esp8266:nodemcuv2",
        "ESP8266 NodeMCU (ESP-12E)",
    ),
    ("d1mini", "esp8266:esp8266:d1_mini", "ESP8266 Wemos D1 mini"),
    (
        "esp01",
        "esp8266:esp8266:generic",
        "ESP8266 generic, such as ESP-01",
    ),
    ("esp32", "esp32:esp32:esp32", "ESP32"),
    ("esp32s3", "esp32:esp32:esp32s3", "ESP32-S3"),
    ("esp32c3", "esp32:esp32:esp32c3", "ESP32-C3"),
    ("uno", "arduino:avr:uno", "Arduino Uno"),
    ("nano", "arduino:avr:nano", "Arduino Nano"),
    ("mega", "arduino:avr:mega", "Arduino Mega 2560"),
];

const INDEXES: &str = "https://arduino.esp8266.com/stable/package_esp8266com_index.json,\
https://espressif.github.io/arduino-esp32/package_esp32_index.json";

#[derive(Default)]
struct Options {
    program: Option<PathBuf>,
    board: Option<String>,
    port: Option<String>,
    baud: Option<u32>,
}

impl Options {
    fn fqbn(&self) -> Result<String, String> {
        let name = self.board.as_deref();
        let name = name.ok_or("which board? Add --board esp8266, or see gwbasic-board boards")?;
        if name.contains(':') {
            return Ok(name.into());
        }
        let found = BOARDS.iter().find(|(n, ..)| *n == name);
        let found = found.ok_or_else(|| format!("no board {name}, see gwbasic-board boards"))?;
        Ok(found.1.into())
    }

    fn baud(&self) -> u32 {
        self.baud.unwrap_or(115200)
    }

    fn port(&self) -> Result<String, String> {
        if let Some(p) = &self.port {
            return Ok(p.clone());
        }
        let is_usb = |n: &str| {
            ["cu.usb", "cu.wchusb", "cu.SLAB", "ttyUSB", "ttyACM"]
                .iter()
                .any(|s| n.starts_with(s))
        };
        let mut found: Vec<_> = std::fs::read_dir("/dev")
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| is_usb(n))
            .collect();
        match found.len() {
            1 => Ok(format!("/dev/{}", found.remove(0))),
            0 => Err(
                "no board found on USB. If it is plugged in, the cable may be for charging only, \
                      or the Mac may need a driver for the board's USB chip"
                    .into(),
            ),
            _ => Err(format!(
                "more than one device, add --port with one of: {}",
                found.join(" ")
            )),
        }
    }
}

fn arduino(args: &[&str]) -> Result<(), String> {
    let program = std::env::var("ARDUINO_CLI").unwrap_or("arduino-cli".into());
    let done = Command::new(program)
        .args(args)
        .args(["--additional-urls", INDEXES])
        .status()
        .map_err(|_| "arduino-cli is missing. On a Mac: brew install arduino-cli")?;
    if done.success() {
        return Ok(());
    }
    Err(format!("arduino-cli {} did not work", args[0]))
}

fn translate(o: &Options) -> Result<String, String> {
    let p = o.program.as_ref().ok_or("which program?")?;
    let file = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let made = compile::compile(&lex::read(&file)?, o.baud())?;
    for n in made.notes {
        eprintln!("note: {n}");
    }
    Ok(made.cpp)
}

/// Compile into a folder next to the other temporary files. Returns the folder of the binary.
fn build(o: &Options) -> Result<PathBuf, String> {
    let fqbn = o.fqbn()?;
    let cpp = translate(o)?;
    let name = o.program.as_deref().and_then(Path::file_stem);
    let name: String = name
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let sketch = std::env::temp_dir()
        .join("gwbasic-board")
        .join(fqbn.replace(':', "-"))
        .join(format!("b_{name}"));
    let out = sketch.join("out");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    // Arduino changes .ino files before it compiles them, but not .cpp files.
    let ino = sketch.join(format!("b_{name}.ino"));
    std::fs::write(ino, "// See program.cpp\n").map_err(|e| e.to_string())?;
    std::fs::write(sketch.join("program.cpp"), cpp).map_err(|e| e.to_string())?;
    let (s, d) = (sketch.to_string_lossy(), out.to_string_lossy());
    arduino(&["compile", "--fqbn", &fqbn, "--output-dir", &d, &s]).map_err(|e| {
        format!("{e}. If the board's files are missing: gwbasic-board setup --board ...")
    })?;
    Ok(out)
}

fn upload(o: &Options) -> Result<(), String> {
    let port = o.port()?;
    let out = build(o)?;
    let dir = out.to_string_lossy();
    arduino(&[
        "upload",
        "--fqbn",
        &o.fqbn()?,
        "--port",
        &port,
        "--input-dir",
        &dir,
    ])
}

fn monitor(o: &Options) -> Result<(), String> {
    let baud = format!("baudrate={}", o.baud());
    arduino(&["monitor", "--port", &o.port()?, "--config", &baud])
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let mut o = Options::default();
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--board" | "-b" => o.board = Some(value()?),
            "--port" | "-p" => o.port = Some(value()?),
            "--baud" => o.baud = Some(value()?.parse().map_err(|_| "--baud needs a number")?),
            _ if !a.starts_with('-') && o.program.is_none() => o.program = Some(a.into()),
            _ => return Err(format!("what is {a}?\n\n{USAGE}")),
        }
    }
    match command.as_str() {
        "setup" => {
            let fqbn = o.fqbn()?;
            let core: Vec<_> = fqbn.split(':').take(2).collect();
            arduino(&["core", "update-index"])?;
            arduino(&["core", "install", &core.join(":")])
        }
        "build" => {
            let out = build(&o)?;
            println!("The binary is in {}", out.display());
            Ok(())
        }
        "upload" => upload(&o),
        "run" => upload(&o).and_then(|()| monitor(&o)),
        "monitor" => monitor(&o),
        "cpp" => translate(&o).map(|c| print!("{c}")),
        "boards" => {
            for (n, fqbn, what) in BOARDS {
                println!("{n:<9} {what:<34} {fqbn}");
            }
            println!("Any other: --board with Arduino's own name, such as esp8266:esp8266:huzzah");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
