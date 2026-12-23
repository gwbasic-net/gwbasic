//! Run a program without waiting for its sound, and show what it plays:
//! `tones prog.bas` prints Hertz and milliseconds, `tones prog.bas out.wav` writes a WAV file.
//! To compare with a recording of the real GW-BASIC.
use gw_core::interp::Interp;
use gw_core::io::{Ask, Clock, Console, DateTime, NoFiles, Sound, Tone, Typed};
use gwbasic::sound::{milliseconds, Voice, RATE};
use std::cell::RefCell;
use std::rc::Rc;

struct Nothing;
impl Console for Nothing {
    fn write(&mut self, bytes: &[u8]) {
        eprint!("{}", String::from_utf8_lossy(bytes).replace('\r', "\n"));
    }
    fn read_line(&mut self, _: Ask) -> Typed {
        Typed::Closed
    }
    fn key(&mut self) -> Option<Vec<u8>> {
        None
    }
    fn wait_key(&mut self) -> Option<u8> {
        None
    }
}
impl Clock for Nothing {
    fn elapsed(&self) -> u64 {
        0
    }
    fn now(&self) -> DateTime {
        DateTime {
            year: 1988,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            hundredth: 0,
        }
    }
    fn set(&mut self, _: DateTime) {}
}
struct Record(Rc<RefCell<Vec<Tone>>>);
impl Sound for Record {
    fn queue(&mut self, tone: Tone) {
        self.0.borrow_mut().push(tone);
    }
    fn pending(&self) -> usize {
        0
    }
    fn notes(&mut self) -> i16 {
        0
    }
    fn wait(&mut self) {}
    fn stop(&mut self) {}
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let program = std::fs::read(args.next().ok_or("usage: tones prog.bas [out.wav]")?)?;
    let tones = Rc::new(RefCell::new(Vec::new()));
    let mut basic = Interp::new(Box::new(Nothing), Box::new(Nothing), Box::new(NoFiles));
    basic.sound = Box::new(Record(tones.clone()));
    basic.load_program(&program).map_err(|e| e.message())?;
    basic.run_program();
    let tones = tones.borrow();
    let Some(wav) = args.next() else {
        for t in tones.iter() {
            println!("{} {}", t.freq, milliseconds(*t));
        }
        return Ok(());
    };
    let mut voice = Voice::default();
    tones.iter().for_each(|t| voice.push(*t));
    let mut data = Vec::new();
    while !voice.idle() {
        let mut block = [0i16; 512];
        voice.render(&mut block);
        data.extend(block.iter().flat_map(|s| s.to_le_bytes()));
    }
    let size = data.len() as u32;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend(size.to_le_bytes());
    out.extend(data);
    std::fs::write(wav, out)?;
    Ok(())
}
