#!/usr/bin/env python3
"""Compare what a program plays with a recording of the real GW-BASIC, note by note.

  AUDIO=1 T=300 tools/oracle/dos/gwkeys typed.txt work     (typed.txt: the program, then RUN)
  cargo run --example tones prog.bas > notes.txt
  tools/oracle/compare_sound.py work/audio.raw notes.txt
"""
import array, sys

RATE = 44100


def runs(name):
    """Stretches of a steady square wave: start and end in ms, Hertz."""
    data = open(name, "rb").read()
    x = array.array("h", data[: len(data) & -4])[::2]
    middle = max(x) / 2 if min(x) > -max(x) / 2 else 0
    up, last = [], x[0]
    for i, v in enumerate(x):
        if v > middle >= last:
            up.append(i - (v - middle) / (v - last))
        last = v
    i = 0
    while i < len(up) - 1:
        wave = up[i + 1] - up[i]
        j = i + 1
        if wave <= RATE / 30:
            while j < len(up) - 1 and abs(up[j + 1] - up[j] - wave) <= max(1.6, wave * 0.025):
                j += 1
                wave = (up[j] - up[i]) / (j - i)
            if j - i >= 2:
                yield up[i] / RATE * 1e3, up[j] / RATE * 1e3, RATE / wave
        i = j


def main():
    heard = []
    for a, b, f in runs(sys.argv[1]):
        # The recording has small glitches inside notes; 4 ms is shorter than any pause.
        if heard and a - heard[-1][1] < 4:
            last = heard[-1]
            if b - a > last[3]:
                last[2:] = f, b - a
            last[1] = b
        else:
            heard.append([a, b, f, b - a])
    notes, t = [], 0.0
    for line in open(sys.argv[2]):
        f, ms = map(float, line.split())
        if 0 < f <= 20000:
            notes.append((t, ms, f))
        t += ms
    print(f"notes: {len(heard)} recorded, {len(notes)} from the port")
    if len(heard) != len(notes):
        sys.exit(1)
    # The first note overlaps the start of the recording device; measure from the second.
    (t0, *_), (p0, *_) = heard[1], notes[1]
    scale = (heard[-1][0] - t0) / (notes[-1][0] - p0)
    wrong, worst = 0, [0, 0, 0]
    for n, ((a, b, f, _), (t, ms, g)) in enumerate(list(zip(heard, notes))[1:], 2):
        off = abs(f / g - 1) * 100, abs((b - a) / scale - ms), abs((a - t0) / scale - (t - p0))
        worst = [max(p) for p in zip(worst, off)]
        if off[0] > 5 or off[1] > 6 or off[2] > 12:
            wrong += 1
            print(f"note {n}: {f:.0f} Hz {(b - a) / scale:.0f} ms, port {g} Hz {ms:.0f} ms")
    print(f"recording {scale:.4f} times as long; {wrong} wrong; largest difference: "
          f"pitch {worst[0]:.1f}%, length {worst[1]:.1f} ms, start {worst[2]:.1f} ms")
    sys.exit(wrong > 0)


main()
