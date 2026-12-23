//! What PLAY and SOUND send to the speaker. The notes and lengths follow the arithmetic in
//! GWSTS.ASM and agree with recordings of 3.23's sound.
mod common;
use gw_core::io::{Sound, Tone};
use std::cell::RefCell;
use std::rc::Rc;

struct Record(Rc<RefCell<Vec<(u16, u16)>>>);
impl Sound for Record {
    fn queue(&mut self, tone: Tone) {
        self.0.borrow_mut().push((tone.freq, tone.units));
    }
    fn pending(&self) -> usize {
        0
    }
    fn notes(&self) -> usize {
        0
    }
    fn wait(&mut self) {}
    fn stop(&mut self) {
        self.0.borrow_mut().push((0, 0));
    }
}

fn tones(line: &str) -> Vec<(u16, u16)> {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let mut basic = common::interp();
    basic.sound = Box::new(Record(heard.clone()));
    basic.enter(line.as_bytes());
    let t = heard.borrow().clone();
    t
}

#[test]
fn articulation() {
    assert_eq!(tones("PLAY \"A\""), [(1760, 175), (0, 25)]);
    assert_eq!(tones("PLAY \"MS A\""), [(1760, 150), (0, 50)]);
    assert_eq!(tones("PLAY \"ML A8.\""), [(1760, 150)]);
    assert_eq!(tones("PLAY \"P4.\""), [(0, 300)]);
    // Too short for a pause behind it.
    assert_eq!(tones("PLAY \"T255 L64 A\""), [(1760, 4)]);
}

#[test]
fn pitch() {
    let hertz = |s: &str| -> Vec<u16> {
        let t = tones(&format!("PLAY \"ML {s}\""));
        t.iter().map(|t| t.0).collect()
    };
    assert_eq!(hertz("O0 C O3 C C# D- O6 B"), [65, 523, 554, 554, 7902]);
    assert_eq!(hertz("N1 N84 N0 N40"), [65, 7902, 0, 622]);
    // The octave stays within 0 to 6.
    assert_eq!(hertz("O6 > C < C O0 < C"), [4186, 2093, 65]);
}

#[test]
fn strings_and_variables() {
    let line = "DIM A$(2):A$(1)=\"ML C\":B%=8:PLAY \"XA$(1);L=B%;D\"";
    assert_eq!(tones(line), [(1047, 200), (1175, 100)]);
    let line = "A$=\"ML C\":PLAY \"X\"+VARPTR$(A$)";
    assert_eq!(tones(line), [(1047, 200)]);
}

#[test]
fn sound_and_beep() {
    assert_eq!(tones("SOUND 440,18.2"), [(440, 400)]);
    assert_eq!(tones("SOUND 440,60000"), [(440, 65535)]);
    assert_eq!(tones("SOUND 440,.01"), []);
    assert_eq!(tones("SOUND 440,0"), [(0, 0)]);
    assert_eq!(tones("BEEP:PRINT CHR$(7)"), [(800, 100), (800, 100)]);
    // CLEAR stops the music and forgets the settings.
    assert_eq!(tones("PLAY \"ML\":CLEAR:PLAY \"A\"").len(), 3);
}
