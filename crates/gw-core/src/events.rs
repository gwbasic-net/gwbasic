//! ON KEY, ON TIMER, ON PLAY, ON PEN, ON STRIG and ON COM. The module that did this, BINTRP.MAC, is
//! not in Microsoft's release, so it follows what 3.23 does. OEM.H has the number of each.

use crate::error::BasicError;
use crate::interp::{Frame, Interp, Stop, DIRECT, R};
use crate::mbf;
use crate::tokens as t;

const ILLEGAL: Stop = Stop::Error(BasicError::ILLEGAL_CALL);

/// NMKEYT, and the six that KEY 15 to 20 define
const KEYS: usize = 20;
const COM: usize = KEYS;
const PEN: usize = COM + 2;
const STRIG: usize = PEN + 1;
const TIMER: usize = STRIG + 4;
const PLAY: usize = TIMER + 1;
/// In the order they are looked at.
const COUNT: usize = PLAY + 1;

/// F1 to F10, then up, left, right and down, by their scan codes.
const SCANS: [u8; 14] = [59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 72, 75, 77, 80];
/// CHR$(flags): any modifier
pub const ANY: u8 = 0xFF;

#[derive(Debug, Clone, Copy, Default)]
struct Trap {
    /// GOSUB there, or 0
    line: u16,
    on: bool,
    /// It has happened, but the GOSUB waits: after STOP, and until the RETURN.
    stopped: bool,
    /// How often it has happened. Only key presses are counted.
    pending: u16,
}

/// A key to look for: the trap's number, the modifiers and the scan code.
pub type KeyTrap = (u8, u8, u8);

pub(crate) struct Events {
    traps: [Trap; COUNT],
    user: [Option<(u8, u8)>; KEYS - 14],
    /// ON TIMER(n) in hundredths of a second, and when it is next.
    period: u64,
    due: u64,
    /// ON PLAY(n), and how many notes were left at the last look.
    few: i16,
    left: i16,
    /// Nothing is on, which is all that most programs need to know.
    quiet: bool,
}

impl Events {
    pub fn new() -> Self {
        Events {
            traps: [Trap::default(); COUNT],
            user: [None; KEYS - 14],
            period: 0,
            due: 0,
            few: 0,
            left: 0,
            quiet: true,
        }
    }

    /// The handler for trap `n` has returned.
    pub fn returned(&mut self, n: u8) {
        self.traps[usize::from(n)].stopped = false;
    }
}

impl Interp {
    pub(crate) fn reset_events(&mut self) {
        let user = self.events.user;
        self.events = Events {
            user,
            ..Events::new()
        };
        self.con.set_traps(&[]);
    }

    /// Which event the program text names, as `KEY(n)` or `TIMER`. For ON TIMER(n) and ON PLAY(n)
    /// there is a number too. The second value is the number in parentheses.
    fn event_name(&mut self, on: bool) -> R<Option<(usize, u32)>> {
        let c = self.cur();
        let word = self.mem.byte(self.tp + 1);
        let index = match (c, word) {
            (t::KEY, _) => 0,
            (t::PFX_XSTMT, 0x90) => COM,
            (t::PFX_FUN, 0xA0) => PEN,
            (t::PFX_FUN, 0xA2) => STRIG,
            (t::PFX_XSTMT, 0x94) => TIMER,
            (t::PFX_XSTMT, 0x93) => PLAY,
            _ => return Ok(None),
        };
        self.chrget();
        if index == STRIG && !on && self.cur() == t::STOP {
            return Err(BasicError::SYNTAX.into());
        }
        if index == PEN || (!on && index >= TIMER) || (!on && index == STRIG && self.cur() != b'(')
        {
            return Ok(Some((index, 0)));
        }
        self.expect(b'(')?;
        let v = self.formula()?;
        if index == TIMER {
            let seconds = self.single(v)?;
            self.expect(b')')?;
            if mbf::s_neg(seconds) || !(0x81..=0x91).contains(&mbf::s_exp(seconds)) {
                return Err(ILLEGAL);
            }
            let mantissa = seconds & 0x7F_FFFF | 0x80_0000;
            let whole = mantissa >> (0x98 - u32::from(mbf::s_exp(seconds)));
            if whole > 86400 {
                return Err(ILLEGAL);
            }
            return Ok(Some((index, whole)));
        }
        let n = usize::from(self.byte_of(v)?);
        self.expect(b')')?;
        let ok = match index {
            0 => n <= KEYS && (n > 0 || !on),
            COM => n <= 2 && (n > 0 || !on),
            // Buttons 0, 2, 4 and 6. STRIG(n) ON takes the odd ones too.
            STRIG => n <= 7 && (n % 2 == 0 || !on),
            _ => (1..=32).contains(&n),
        };
        if !ok {
            return Err(ILLEGAL);
        }
        // KEY(0) and COM(0) do nothing.
        Ok(Some(match index {
            0 | COM if n == 0 => (COUNT, 0),
            0 | COM => (index + n - 1, 0),
            STRIG => (index + n / 2, 0),
            _ => (index, n as u32),
        }))
    }

    /// ON event GOSUB line. False if it is something else, like ON n GOTO.
    pub(crate) fn on_event(&mut self) -> R<bool> {
        let Some((index, n)) = self.event_name(true)? else {
            return Ok(false);
        };
        self.expect(t::GOSUB)?;
        let line = self.line_number().unwrap_or(0);
        if !self.end() {
            return Err(BasicError::SYNTAX.into());
        }
        if line != 0 && !matches!(self.mem.find(line), crate::program::Find::Found(..)) {
            return Err(BasicError::UNDEFINED_LINE.into());
        }
        self.events.traps[index].line = line;
        match index {
            TIMER => {
                self.events.period = u64::from(n) * 100;
                self.events.due = self.clock.elapsed() + self.events.period;
            }
            PLAY => {
                self.events.few = n as i16;
                self.events.left = self.notes_left();
            }
            _ => {}
        }
        Ok(true)
    }

    /// event ON, OFF or STOP
    pub(crate) fn event_switch(&mut self) -> R<()> {
        let Some((index, _)) = self.event_name(false)? else {
            return Err(BasicError::SYNTAX.into());
        };
        let c = self.cur();
        if !matches!(c, t::ON | t::OFF | t::STOP) {
            return Err(BasicError::SYNTAX.into());
        }
        self.chrget();
        if !self.end() {
            return Err(BasicError::SYNTAX.into());
        }
        // What happened until now belongs to the old state.
        self.look()?;
        let Some(trap) = self.events.traps.get_mut(index) else {
            return Ok(());
        };
        match c {
            t::ON => {
                (trap.on, trap.stopped) = (true, false);
                if index == TIMER {
                    self.events.due = self.clock.elapsed() + self.events.period;
                }
                if index == PLAY {
                    self.events.left = self.notes_left();
                }
            }
            t::STOP => trap.stopped = true,
            _ => {
                *trap = Trap {
                    line: trap.line,
                    ..Trap::default()
                }
            }
        }
        self.events.quiet = !self.events.traps.iter().any(|t| t.on);
        self.key_traps();
        Ok(())
    }

    /// KEY n, CHR$(modifiers)+CHR$(scan code), for n from 15
    pub(crate) fn define_key(&mut self, n: u8, text: &[u8]) {
        if let (Some(k), [flags, scan]) = (
            self.events.user.get_mut(usize::from(n).wrapping_sub(15)),
            text,
        ) {
            *k = Some((*flags, *scan));
            self.key_traps();
        }
    }

    fn key_traps(&mut self) {
        let list: Vec<KeyTrap> = (0..KEYS)
            .filter(|&i| self.events.traps[i].on)
            .filter_map(|i| {
                let (flags, scan) = match SCANS.get(i) {
                    Some(s) => (ANY, *s),
                    None => self.events.user[i - 14]?,
                };
                Some((i as u8, flags, scan))
            })
            .collect();
        self.con.set_traps(&list);
    }

    fn notes_left(&mut self) -> i16 {
        match self.music.background {
            true => self.sound.notes(),
            false => 0,
        }
    }

    /// A note was added to the background music, after a look_at_music.
    pub(crate) fn note_added(&mut self) {
        if self.events.traps[PLAY].on {
            self.events.left += 1;
            self.look_at_music();
        }
    }

    pub(crate) fn look_at_music(&mut self) {
        let (e, left) = (self.notes_left(), self.events.left);
        if self.events.traps[PLAY].on && left >= self.events.few && e < self.events.few {
            self.events.traps[PLAY].pending = 1;
        }
        self.events.left = e;
    }

    /// See what has happened.
    fn look(&mut self) -> R<()> {
        while let Some(n) = self.con.trapped() {
            self.events.traps[usize::from(n)].pending += 1;
        }
        // Every byte that comes in counts, but not once all of them have been read.
        for f in &mut self.files {
            let Some(com) = f.com() else { continue };
            let trap = &mut self.events.traps[COM + usize::from(com.number) - 1];
            let news = com.news();
            if trap.on {
                trap.pending = trap.pending.saturating_add(news.min(1000) as u16);
            }
            if com.port.waiting() == 0 {
                trap.pending = 0;
            }
        }
        if self.events.traps[TIMER].on && self.events.period > 0 {
            let now = self.clock.elapsed();
            if now >= self.events.due {
                self.events.traps[TIMER].pending = 1;
                let late = (now - self.events.due) / self.events.period;
                self.events.due += (late + 1) * self.events.period;
            }
        }
        self.look_at_music();
        Ok(())
    }

    /// Between two statements: GOSUB to the handler of an event that has happened. Not in
    /// direct mode, and not in an ON ERROR routine, where they wait for the RESUME.
    pub(crate) fn events(&mut self) -> R<()> {
        if self.events.quiet || self.curlin == DIRECT {
            return Ok(());
        }
        self.look()?;
        if self.handling {
            return Ok(());
        }
        let ready = |t: &Trap| t.on && !t.stopped && t.pending > 0 && t.line != 0;
        let Some(n) = self.events.traps.iter().position(ready) else {
            return Ok(());
        };
        self.getstk(3)?;
        let trap = &mut self.events.traps[n];
        trap.pending -= 1;
        trap.stopped = true;
        let (line, text, to) = (self.curlin, self.tp, trap.line);
        self.goto(to)?;
        self.frames.push(Frame::Gosub {
            line,
            text,
            trap: Some(n as u8),
        });
        Ok(())
    }
}
