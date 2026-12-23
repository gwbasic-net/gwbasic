//! ON TIMER, ON PLAY and ON KEY compared with 3.23. The programs in tests/events print when things
//! happened; here a simulated clock moves a little each time somebody looks at it.
//! tests/keys was recorded with real key presses in a DOSBox window.
#[path = "../../gw-core/tests/common/mod.rs"]
mod common;
use gw_core::interp::Interp;
use gw_core::io::{Clock, DateTime, Sound, Tone};
use gw_core::play::NoteCount;
use gwbasic::hostfs::HostFs;
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Microseconds
type Time = Rc<Cell<u64>>;

struct Simulated(Time);
impl Clock for Simulated {
    fn now(&self) -> DateTime {
        let t = self.elapsed();
        DateTime {
            year: 2026,
            month: 12,
            day: 23,
            hour: 7,
            minute: (t / 6000 % 60) as u8,
            second: (t / 100 % 60) as u8,
            hundredth: (t % 100) as u8,
        }
    }
    fn set(&mut self, _: DateTime) {}
    fn elapsed(&self) -> u64 {
        self.0.set(self.0.get() + 100);
        self.0.get() / 10_000
    }
}

struct Music {
    time: Time,
    count: NoteCount,
    starts: Vec<u64>,
    end: u64,
}
impl Sound for Music {
    fn queue(&mut self, tone: Tone) {
        let now = self.time.get();
        let start = self.end.max(now);
        self.end = start + u64::from(tone.units) * 2575;
        self.starts.push(start);
        self.count.add(now, start, self.end, tone.part);
    }
    fn pending(&self) -> usize {
        let now = self.time.get();
        self.starts.iter().filter(|t| **t > now).count()
    }
    fn notes(&mut self) -> i16 {
        self.count.look(self.time.get())
    }
    fn wait(&mut self) {
        self.time.set(self.time.get() + 1000);
    }
    fn stop(&mut self) {
        (self.count, self.end) = (NoteCount::default(), 0);
        self.starts.clear();
    }
}

fn work(set: &str, name: &str) -> (PathBuf, PathBuf) {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/{set}/{name}.bas"));
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{set}-{name}"));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    fs::copy(&file, work.join("P.BAS")).unwrap();
    (file, work)
}

fn result(work: &Path) -> String {
    let text = fs::read_to_string(work.join("R.TXT")).unwrap();
    text.replace('\r', "").trim_end_matches('\u{1A}').into()
}

fn names(set: &str) -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests")
        .join(set);
    let files = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    let mut names: Vec<String> = files
        .filter(|p| p.extension().is_some_and(|e| e == "bas"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The same words, and numbers that differ by a little more than a tick of the PC's clock.
fn alike(a: &str, b: &str) -> bool {
    let (a, b): (Vec<_>, Vec<_>) = (
        a.split_whitespace().collect(),
        b.split_whitespace().collect(),
    );
    a.len() == b.len()
        && a.iter()
            .zip(&b)
            .all(|(a, b)| match (a.parse::<f64>(), b.parse::<f64>()) {
                (Ok(x), Ok(y)) if a.contains('.') || b.contains('.') => (x - y).abs() < 0.17,
                _ => a == b,
            })
}

#[test]
fn timer_and_music() {
    let mut failed = 0;
    let names = names("events");
    assert!(names.len() > 20);
    for name in names {
        let (file, work) = work("events", &name);
        let time = Time::default();
        let mut basic = Interp::new(
            common::silent(),
            Box::new(Simulated(time.clone())),
            Box::new(HostFs::new(work.clone())),
        );
        basic.sound = Box::new(Music {
            time,
            count: NoteCount::default(),
            starts: Vec::new(),
            end: 0,
        });
        let program = fs::read(work.join("P.BAS")).unwrap();
        basic.load_program(&program).unwrap();
        basic.run_program();
        let (got, want) = (
            result(&work),
            fs::read_to_string(file.with_extension("out")).unwrap(),
        );
        if !alike(&got, &want) {
            failed += 1;
            println!("{name}\n3.23\n{want}port\n{got}");
        }
    }
    assert_eq!(failed, 0);
}

#[test]
fn keys() {
    for name in names("keys") {
        let (file, work) = work("keys", &name);
        let mut keys = b"RUN\"P.BAS\"\n".to_vec();
        keys.extend(fs::read(file.with_extension("keys")).unwrap());
        common::full_screen(&keys, Box::new(HostFs::new(work.clone())));
        let want = fs::read_to_string(file.with_extension("out")).unwrap();
        assert_eq!(result(&work), want, "{name}");
    }
}
