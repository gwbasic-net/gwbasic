//! The speaker: a square wave, as the PC's timer chip makes it.
//!
//! Two parts share one stream of tones. `Speaker` works out from the clock when each tone
//! starts, which is what the program waits for. `Voice` turns the tones into samples, a
//! little later. Neither waits for the other, so the tempo does not depend on how large the
//! audio buffers are, and there is no gap between two tones.

use gw_core::io::{Sound, Tone};
use gw_core::play::NoteCount;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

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
/// A tone that comes this late still counts as following the last one directly.
const SLACK: Duration = Duration::from_millis(15);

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

pub type Shared = Arc<Mutex<Voice>>;

pub fn lock(v: &Mutex<Voice>) -> MutexGuard<'_, Voice> {
    v.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts the audio output. False if there is none; the tones then only take their time.
type Open = Box<dyn FnOnce(&Shared) -> bool>;

pub struct Speaker {
    voice: Shared,
    open: Option<Open>,
    audible: bool,
    /// When tones start that had not started at the last look.
    starts: VecDeque<Instant>,
    count: NoteCount,
    /// The zero of `count`'s clock
    origin: Instant,
    /// When the last tone ends.
    end: Option<Instant>,
}

impl Speaker {
    pub fn new(open: Open) -> Self {
        Speaker {
            voice: Shared::default(),
            open: Some(open),
            audible: false,
            starts: VecDeque::new(),
            count: NoteCount::default(),
            origin: Instant::now(),
            end: None,
        }
    }

    /// The system's audio output.
    pub fn system() -> Self {
        Speaker::new(Box::new(|v| {
            #[cfg(target_os = "macos")]
            return crate::coreaudio::open(crate::coreaudio::TOOLBOX, v);
            #[cfg(not(target_os = "macos"))]
            {
                let _ = v;
                false
            }
        }))
    }

    fn later(&self) -> impl Iterator<Item = &Instant> {
        let now = Instant::now();
        self.starts.iter().filter(move |t| **t > now)
    }
}

impl Sound for Speaker {
    fn queue(&mut self, tone: Tone) {
        if let Some(open) = self.open.take() {
            self.audible = open(&self.voice);
        }
        let now = Instant::now();
        while self.starts.front().is_some_and(|t| *t <= now) {
            self.starts.pop_front();
        }
        let start = match self.end {
            Some(end) if end + SLACK > now => end,
            _ => now,
        };
        self.starts.push_back(start);
        let end = start + Duration::from_nanos(clocks(tone) * 1_000_000_000 / CLOCK);
        self.end = Some(end);
        let time = |t: Instant| t.duration_since(self.origin).as_nanos() as u64;
        self.count.add(time(now), time(start), time(end), tone.part);
        if self.audible {
            lock(&self.voice).push(tone);
        }
    }

    fn pending(&self) -> usize {
        self.later().count()
    }

    fn notes(&mut self) -> i16 {
        self.count.look(self.origin.elapsed().as_nanos() as u64)
    }

    fn wait(&mut self) {
        let next = self.later().next().copied();
        if let Some(t) = next {
            let left = t.saturating_duration_since(Instant::now());
            // Not long, so that Ctrl-Break is noticed.
            std::thread::sleep(left.min(Duration::from_millis(10)));
        }
    }

    fn stop(&mut self) {
        self.starts.clear();
        self.count = NoteCount::default();
        self.end = None;
        lock(&self.voice).clear();
    }

    fn finish(&mut self) {
        if let Some(end) = self.end.take() {
            std::thread::sleep(end.saturating_duration_since(Instant::now()));
            while self.audible && !lock(&self.voice).idle() {
                std::thread::sleep(Duration::from_millis(5));
            }
            if self.audible {
                // What is in the last buffers.
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}
