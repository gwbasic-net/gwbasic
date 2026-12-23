//! The speaker's sound: the samples of the square wave that the PC's timer chip makes, and when
//! each tone starts. The host brings the clock and the audio output.

use crate::io::Tone;
use crate::play::NoteCount;
use std::collections::VecDeque;

pub const RATE: u32 = 48000;
/// The timer chip's clock in Hertz.
const CLOCK: u64 = 1_193_182;
/// The source counts in 2.5 ms. 3.23 makes 1.5 ticks of each, rounded down, of a timer that
/// runs 32 times as fast as the DOS clock. That is 3% slower. Found from its recorded sound
/// and with its own TIMER.
fn clocks(tone: Tone) -> u64 {
    u64::from(tone.units) * 3 / 2 * 2048
}

pub fn milliseconds(tone: Tone) -> f64 {
    clocks(tone) as f64 * 1000.0 / CLOCK as f64
}
const LEVEL: f64 = 6000.0;
/// Silence before the first tone of a run, so that the next one is always there in time.
const LEAD: u32 = RATE / 40;
/// A tone that comes this late still counts as following the last one directly. In nanoseconds.
const SLACK: u64 = 15_000_000;

/// Makes the samples.
#[derive(Default)]
pub struct Voice {
    tones: VecDeque<Tone>,
    /// Samples left of the current tone, or of the lead.
    left: u32,
    /// What rounding to whole samples left over, in 1/CLOCK of a sample.
    rest: u64,
    /// Part of a wave per sample. 0 is silence.
    step: f64,
    phase: f64,
}

impl Voice {
    pub fn push(&mut self, tone: Tone) {
        if self.left == 0 && self.tones.is_empty() {
            self.step = 0.0;
            self.left = LEAD;
        }
        self.tones.push_back(tone);
    }

    /// The same without the silence, for a host that knows when its samples are heard.
    pub fn follow(&mut self, tone: Tone) {
        self.tones.push_back(tone);
    }

    pub fn clear(&mut self) {
        self.tones.clear();
        self.left = 0;
    }

    pub fn idle(&self) -> bool {
        self.left == 0 && self.tones.is_empty()
    }

    pub fn render(&mut self, out: &mut [i16]) {
        for s in out {
            if self.left == 0 {
                let Some(t) = self.tones.pop_front() else {
                    *s = 0;
                    continue;
                };
                let exact = clocks(t) * u64::from(RATE) + self.rest;
                self.left = (exact / CLOCK) as u32;
                self.rest = exact % CLOCK;
                self.step = step(t.freq);
            }
            self.left -= 1;
            if self.step == 0.0 {
                self.phase = 0.0;
                *s = 0;
                continue;
            }
            let half = (self.phase + 0.5) % 1.0;
            let edge = if self.phase < 0.5 { 1.0 } else { -1.0 };
            let v = edge + smooth(self.phase, self.step) - smooth(half, self.step);
            *s = (v * LEVEL) as i16;
            self.phase = (self.phase + self.step) % 1.0;
        }
    }
}

/// The timer divides 1193182 Hz by a whole number. Above hearing there is nothing to play,
/// and programs use such a tone as a pause.
fn step(freq: u16) -> f64 {
    if freq == 0 || freq > 20000 {
        return 0.0;
    }
    let divisor = 1_193_180 / u32::from(freq);
    CLOCK as f64 / f64::from(divisor) / f64::from(RATE)
}

/// PolyBLEP: rounds the edge at phase 0, which keeps high notes free of false tones.
fn smooth(phase: f64, step: f64) -> f64 {
    if phase < step {
        let x = phase / step;
        x + x - x * x - 1.0
    } else if phase > 1.0 - step {
        let x = (phase - 1.0) / step;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// When the tones start, by a clock in nanoseconds. This is what the program waits for.
#[derive(Default)]
pub struct Timeline {
    /// The starts that had not come at the last look
    starts: VecDeque<u64>,
    count: NoteCount,
    /// When the last tone ends.
    end: Option<u64>,
}

impl Timeline {
    pub fn queue(&mut self, now: u64, tone: Tone) {
        while self.starts.front().is_some_and(|t| *t <= now) {
            self.starts.pop_front();
        }
        let start = match self.end {
            Some(end) if end + SLACK > now => end,
            _ => now,
        };
        self.starts.push_back(start);
        let end = start + clocks(tone) * 1_000_000_000 / CLOCK;
        self.end = Some(end);
        self.count.add(now, start, end, tone.part);
    }

    fn later(&self, now: u64) -> impl Iterator<Item = u64> + '_ {
        self.starts.iter().copied().filter(move |t| *t > now)
    }

    /// Tones that have not started
    pub fn pending(&self, now: u64) -> usize {
        self.later(now).count()
    }

    /// The start of the next one
    pub fn next(&self, now: u64) -> Option<u64> {
        self.later(now).next()
    }

    /// PLAY(n)
    pub fn notes(&mut self, now: u64) -> i16 {
        self.count.look(now)
    }

    pub fn stop(&mut self) {
        *self = Timeline::default();
    }

    /// The end of the last tone. From now on there is none.
    pub fn take_end(&mut self) -> Option<u64> {
        self.end.take()
    }
}
