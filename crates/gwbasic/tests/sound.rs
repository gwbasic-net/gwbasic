use gw_core::io::{Part, Sound, Tone};
use gwbasic::sound::{Speaker, Voice, RATE};
use std::time::Instant;

/// Rising edges and samples until silence.
fn listen(tones: &[(u16, u16)]) -> (usize, usize) {
    let mut v = Voice::default();
    for &(freq, units) in tones {
        v.push(Tone {
            freq,
            units,
            part: Part::Whole,
        });
    }
    let (mut edges, mut samples, mut last) = (0, 0, 0);
    while !v.idle() {
        let mut s = [0];
        v.render(&mut s);
        edges += usize::from(last <= 0 && s[0] > 0);
        last = s[0];
        samples += 1;
    }
    (edges, samples)
}

#[test]
fn length_and_pitch() {
    let lead = RATE as usize / 40;
    // 400 units are 1.0299 s in 3.23.
    let (edges, samples) = listen(&[(440, 400)]);
    assert!((452..=454).contains(&edges), "{edges}");
    assert_eq!(samples - lead, 49432);
    // Many short tones add up to the same.
    let (_, samples) = listen(&[(440, 2); 200]);
    assert_eq!(samples - lead, 49432);
    // Beyond hearing is silence, but takes its time.
    assert_eq!(listen(&[(32623, 400)]), (0, 49432 + lead));
}

#[test]
fn schedule() {
    let mut s = Speaker::new(Box::new(|_| false));
    let start = Instant::now();
    for freq in [440, 0, 550] {
        s.queue(Tone {
            freq,
            units: 20,
            part: Part::Whole,
        });
    }
    assert_eq!((s.pending(), s.notes()), (2, 2));
    while s.pending() > 0 {
        s.wait();
    }
    let ms = start.elapsed().as_millis();
    assert!((103..200).contains(&ms), "{ms}");
    s.queue(Tone {
        freq: 440,
        units: 9999,
        part: Part::Whole,
    });
    s.stop();
    assert_eq!(s.pending(), 0);
}
