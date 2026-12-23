//! The speaker: a square wave, as the PC's timer chip makes it.
//!
//! Two parts share one stream of tones. `Timeline` works out from the clock when each tone
//! starts, which is what the program waits for. `Voice` turns the tones into samples, a
//! little later. Neither waits for the other, so the tempo does not depend on how large the
//! audio buffers are, and there is no gap between two tones.

use gw_core::io::{Sound, Tone};
use gw_core::speaker::Timeline;
pub use gw_core::speaker::{milliseconds, Voice, RATE};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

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
    timeline: Timeline,
    /// The zero of the timeline's clock
    origin: Instant,
}

impl Speaker {
    pub fn new(open: Open) -> Self {
        Speaker {
            voice: Shared::default(),
            open: Some(open),
            audible: false,
            timeline: Timeline::default(),
            origin: Instant::now(),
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

    fn now(&self) -> u64 {
        self.origin.elapsed().as_nanos() as u64
    }

    /// How long it is until a time of the timeline
    fn until(&self, time: u64) -> Duration {
        Duration::from_nanos(time.saturating_sub(self.now()))
    }
}

impl Sound for Speaker {
    fn queue(&mut self, tone: Tone) {
        if let Some(open) = self.open.take() {
            self.audible = open(&self.voice);
        }
        self.timeline.queue(self.now(), tone);
        if self.audible {
            lock(&self.voice).push(tone);
        }
    }

    fn pending(&self) -> usize {
        self.timeline.pending(self.now())
    }

    fn notes(&mut self) -> i16 {
        self.timeline.notes(self.now())
    }

    fn wait(&mut self) {
        if let Some(t) = self.timeline.next(self.now()) {
            // Not long, so that Ctrl-Break is noticed.
            std::thread::sleep(self.until(t).min(Duration::from_millis(10)));
        }
    }

    fn stop(&mut self) {
        self.timeline.stop();
        lock(&self.voice).clear();
    }

    fn finish(&mut self) {
        if let Some(end) = self.timeline.take_end() {
            std::thread::sleep(self.until(end));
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
