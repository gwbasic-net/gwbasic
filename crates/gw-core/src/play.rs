//! SOUND, BEEP and PLAY. Port of PLAYS, SOUNDS and SNDINI in GWSTS.ASM and of the macro
//! language driver in MACLNG.ASM. "<" and ">" are not in the 1983 source; 3.23 has them.

use crate::error::BasicError;
use crate::eval::{Val, Var};
use crate::interp::{Interp, Stop, R};
use crate::io::{Part, Tone};
use crate::mbf::{self, Ev, Num};
use crate::vars::BUF;
use std::collections::VecDeque;

const ILLEGAL: Stop = Stop::Error(BasicError::ILLEGAL_CALL);

/// How many tones wait behind the one that sounds.
const MUSIC_QUEUE: usize = 32;

/// NOTXLT: A-, A, A#, B, C-, C, C# ... G#. 0 is a note there is no key for.
const KEYS: [u8; 15] = [9, 10, 11, 12, 0, 1, 2, 3, 4, 5, 0, 6, 7, 8, 9];

/// NOTTAB: the top octave in Hertz. The others are halved from it.
const TOP: [u16; 12] = [
    4186, 4435, 4699, 4978, 5274, 5588, 5920, 6272, 6645, 7040, 7459, 7902,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scale {
    Legato = 1,
    Staccato = 2,
    Normal = 3,
}

/// What PLAY remembers between statements.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Music {
    beats: u8,
    length: u8,
    octave: u8,
    scale: Scale,
    pub(crate) background: bool,
}

impl Music {
    /// SNDINI
    pub const START: Music = Music {
        beats: 120,
        length: 4,
        octave: 4,
        scale: Scale::Normal,
        background: false,
    };
}

/// A macro string being read.
pub(crate) struct Macro {
    text: Vec<u8>,
    pub(crate) at: usize,
}

impl Macro {
    /// FETCHR: next character, without blanks, in upper case.
    pub(crate) fn next(&mut self) -> Option<u8> {
        loop {
            let c = *self.text.get(self.at)?;
            self.at += 1;
            if c != b' ' {
                return Some(if c >= 96 { c - 32 } else { c });
            }
        }
    }
    pub(crate) fn left(&self) -> usize {
        self.text.len() - self.at
    }
    /// FETCHZ
    pub(crate) fn need(&mut self) -> R<u8> {
        self.next().ok_or(ILLEGAL)
    }
    /// VALSC2: digits, starting with `c`. A semicolon behind them is used up.
    fn digits(&mut self, c: u8) -> R<u16> {
        let mut n = 0u16;
        let mut c = Some(c);
        while let Some(d) = c {
            if d == b';' {
                break;
            }
            if !d.is_ascii_digit() {
                self.at -= 1;
                break;
            }
            // The source has an error for numbers above 65535. 3.23 goes on with the low 16 bits.
            n = n.wrapping_mul(10).wrapping_add((d - b'0').into());
            c = self.next();
        }
        Ok(n)
    }
}

/// PLAY(n) as 3.23 counts, for any clock. The source leaves this to the computer maker. A note
/// goes from the count when its gap starts, except that the last one goes at once. So the
/// count can be too low, even -1, until the music ends.
#[derive(Debug, Default)]
pub struct NoteCount {
    /// Start, when it was queued, and what it is
    waiting: VecDeque<(u64, u64, Part)>,
    end: u64,
    count: i16,
}

impl NoteCount {
    /// Queue a tone at the time `now`.
    pub fn add(&mut self, now: u64, start: u64, end: u64, part: Part) {
        self.look(now);
        self.count += i16::from(matches!(part, Part::Whole | Part::Note));
        self.waiting.push_back((start, now, part));
        self.end = end;
        self.look(now);
    }

    pub fn look(&mut self, now: u64) -> i16 {
        while let Some(&(start, _, part)) = self.waiting.front().filter(|t| t.0 <= now) {
            self.waiting.pop_front();
            let last = self.waiting.front().is_none_or(|next| next.1 > start);
            match part {
                Part::Uncounted => {}
                _ if self.count == 1 => self.count = 0,
                Part::Whole | Part::Gap if !last => self.count -= 1,
                _ => {}
            }
        }
        if self.waiting.is_empty() && now >= self.end {
            self.count = 0;
        }
        self.count
    }
}

impl Interp {
    /// SNDINI
    pub(crate) fn reset_music(&mut self) {
        self.music = Music::START;
        self.sound.stop();
    }

    /// DONOTE and the POLKEY behind it. A foreground tone lets the program go on when it
    /// starts, not when it ends. A background tone needs a free place in the queue.
    fn tone(&mut self, freq: u16, units: u16, part: Part) -> R<()> {
        if units == 0 {
            return Ok(());
        }
        let background = self.music.background && part != Part::Uncounted;
        let part = if background { part } else { Part::Uncounted };
        let tone = Tone { freq, units, part };
        if background {
            self.wait_for_sound(MUSIC_QUEUE - 1)?;
            self.look_at_music();
            self.sound.queue(tone);
            if part != Part::Gap {
                self.note_added();
            }
            return Ok(());
        }
        self.sound.queue(tone);
        self.wait_for_sound(0)
    }

    /// Wait until no more than `most` tones have yet to start.
    fn wait_for_sound(&mut self, most: usize) -> R<()> {
        while self.sound.pending() > most {
            if self.con.broke() {
                self.sound.stop();
                return Err(Stop::Break);
            }
            self.sound.wait();
        }
        Ok(())
    }

    /// BEEPS
    pub(crate) fn beep(&mut self) -> R<()> {
        self.tone(800, 100, Part::Uncounted)
    }

    /// SOUNDS
    pub(crate) fn sound_statement(&mut self) -> R<()> {
        let freq = self.intidx()?;
        if freq < 37 {
            return Err(ILLEGAL);
        }
        self.expect(b',')?;
        let v = self.formula()?;
        if !self.end() {
            return Err(BasicError::SYNTAX.into());
        }
        let ticks = self.single(v)?;
        if mbf::s_exp(ticks) == 0 {
            self.sound.stop();
            return Ok(());
        }
        if mbf::s_exp(ticks) >= 0x91 {
            return Err(ILLEGAL);
        }
        let mut ev = Ev::default();
        let units = mbf::s_mul(ticks, Num::Int(22).to_s(&mut ev), &mut ev);
        let units = if mbf::s_exp(units) >= 0x91 {
            u16::MAX
        } else {
            self.address(Val::N(Num::Sng(units)))?
        };
        self.tone(freq, units, Part::Whole)
    }

    /// PLAY(n): notes waiting in the background. The argument means nothing.
    pub(crate) fn play_function(&mut self) -> R<Val> {
        self.chrget();
        let v = self.parens()?;
        self.byte_of(v)?;
        let n = match self.music.background {
            true => self.sound.notes(),
            false => 0,
        };
        Ok(Val::N(Num::Int(n)))
    }

    /// PLAYS
    pub(crate) fn play(&mut self) -> R<()> {
        self.macro_statement(Self::play_command)
    }

    /// The statement's string, given to `command` one letter at a time.
    pub(crate) fn macro_statement(
        &mut self,
        command: impl FnMut(&mut Self, u8, &mut Macro) -> R<()>,
    ) -> R<()> {
        let v = self.formula()?;
        let text = self.macro_text(v)?;
        let (tp, stack) = (self.tp, self.fn_stack);
        let result = self.macro_commands(text, command);
        self.tp = tp;
        self.fn_stack = stack;
        result
    }

    fn macro_text(&mut self, v: Val) -> R<Macro> {
        let d = self.string(v)?;
        let text = self.mem.str_bytes(d).to_vec();
        self.mem.free_str(d);
        Ok(Macro { text, at: 0 })
    }

    /// MACLNG: the string, and those that X calls.
    fn macro_commands(
        &mut self,
        first: Macro,
        mut command: impl FnMut(&mut Self, u8, &mut Macro) -> R<()>,
    ) -> R<()> {
        let mut stack = vec![first];
        while let Some(m) = stack.last_mut() {
            let Some(c) = m.next() else {
                stack.pop();
                self.fn_stack = self.fn_stack.saturating_sub(4);
                continue;
            };
            if c == b'X' {
                let v = self.macro_var(m)?;
                self.fn_stack += 4;
                self.getstk(2)?;
                let called = self.macro_text(v)?;
                stack.push(called);
            } else {
                command(self, c, m)?;
            }
        }
        Ok(())
    }

    /// SCNVAR: the value of the variable named up to the next semicolon, or given as
    /// VARPTR$ does.
    fn macro_var(&mut self, m: &mut Macro) -> R<Val> {
        if let Some(&[ty, low, high]) = m.text.get(m.at..m.at + 3) {
            if ty < 9 {
                m.at += 3;
                let addr = u16::from_le_bytes([low, high]);
                return Ok(self.load(Var { ty, addr }));
            }
        }
        let mut c = m.need()?;
        if !c.is_ascii_uppercase() {
            return Err(ILLEGAL);
        }
        let mut name = Vec::new();
        while c != b';' {
            name.push(c);
            c = m.need()?;
            if name.len() == 40 {
                return Err(ILLEGAL);
            }
        }
        name.push(0);
        let at = usize::from(BUF);
        self.mem.bytes[at..at + name.len()].copy_from_slice(&name);
        self.tp = BUF;
        self.variable()
    }

    /// VALSC3: a number, or "=variable;".
    pub(crate) fn macro_number(&mut self, c: u8, m: &mut Macro) -> R<u16> {
        match c {
            b'=' => {
                let v = self.macro_var(m)?;
                Ok(self.int(v)? as u16)
            }
            b'+' | b'-' => {
                let c2 = m.need()?;
                let n = self.macro_number(c2, m)?;
                Ok(if c == b'-' { n.wrapping_neg() } else { n })
            }
            _ => m.digits(c),
        }
    }

    /// PLYTAB
    fn play_command(&mut self, c: u8, m: &mut Macro) -> R<()> {
        match c {
            b'A'..=b'G' => {
                let i = usize::from(c - b'A') * 2 + 1;
                let i = match m.next() {
                    Some(b'#' | b'+') => i + 1,
                    Some(b'-') => i - 1,
                    None => i,
                    Some(_) => {
                        m.at -= 1;
                        i
                    }
                };
                match KEYS[i] {
                    0 => Err(ILLEGAL),
                    key => self.play_note(key, self.music.octave, m),
                }
            }
            b'M' => {
                match m.need()? {
                    b'L' => self.music.scale = Scale::Legato,
                    b'S' => self.music.scale = Scale::Staccato,
                    b'N' => self.music.scale = Scale::Normal,
                    b'F' => self.music.background = false,
                    b'B' => self.music.background = true,
                    _ => return Err(ILLEGAL),
                }
                Ok(())
            }
            b'<' => {
                self.music.octave = self.music.octave.saturating_sub(1);
                Ok(())
            }
            b'>' => {
                self.music.octave = (self.music.octave + 1).min(6);
                Ok(())
            }
            b'N' | b'O' | b'P' | b'T' | b'L' => {
                // All of them need an argument. For T the missing one counts as 1, which
                // is too small.
                let c2 = m.need()?;
                if c2.is_ascii_uppercase() {
                    return Err(ILLEGAL);
                }
                // The commands look at the low byte only.
                let n = self.macro_number(c2, m)? as u8;
                match (c, n) {
                    (b'N', 0) => self.play_note(0, 0, m),
                    (b'N', 1..=84) => self.play_note((n - 1) % 12 + 1, (n - 1) / 12, m),
                    (b'P', 0) => Ok(()),
                    (b'P', 1..=64) => self.play_length(0, n, m),
                    (b'O', 0..=6) => {
                        self.music.octave = n;
                        Ok(())
                    }
                    (b'L', 1..=64) => {
                        self.music.length = n;
                        Ok(())
                    }
                    (b'T', 32..) => {
                        self.music.beats = n;
                        Ok(())
                    }
                    _ => Err(ILLEGAL),
                }
            }
            _ => Err(ILLEGAL),
        }
    }

    /// PLYNU3: a note from 1 to 12, or 0 for a pause, with its own length if one follows.
    fn play_note(&mut self, key: u8, octave: u8, m: &mut Macro) -> R<()> {
        let own = match m.next() {
            Some(c) => m.digits(c)? as u8,
            None => 0,
        };
        let length = match own {
            0 => self.music.length,
            1..=64 => own,
            _ => return Err(ILLEGAL),
        };
        let freq = match key {
            0 => 0,
            _ => {
                let f = TOP[usize::from(key) - 1];
                let halvings = 6 - octave;
                // The last bit shifted out rounds.
                let carry = halvings > 0 && f >> (halvings - 1) & 1 == 1;
                (f >> halvings) + u16::from(carry)
            }
        };
        self.play_length(freq, length, m)
    }

    /// PPAUS2: 1/length of a note at the current tempo, in units of 2.5 ms.
    fn play_length(&mut self, freq: u16, length: u8, m: &mut Macro) -> R<()> {
        let mut units = 96000 / (u32::from(self.music.beats) * u32::from(length));
        if units == 0 {
            return Ok(());
        }
        // PLYDOT
        loop {
            match m.next() {
                None => break,
                Some(b'.') => {
                    // Both halves of the product are shifted without a carry between
                    // them, so many dots make the note short again.
                    let n = units * 3;
                    units = (n & 0xFFFF) / 2;
                    if n >> 17 != 0 {
                        return Err(ILLEGAL);
                    }
                }
                Some(_) => {
                    m.at -= 1;
                    break;
                }
            }
        }
        let scale = self.music.scale;
        if freq == 0 || scale == Scale::Legato {
            return self.tone(freq, units as u16, Part::Whole);
        }
        let shift = scale as u32;
        let sound = (units * ((1 << shift) - 1)) >> shift;
        let gap = (units >> shift) as u16;
        let part = if gap > 0 { Part::Note } else { Part::Whole };
        self.tone(freq, sound.max(1) as u16, part)?;
        self.tone(0, gap, Part::Gap)
    }
}
