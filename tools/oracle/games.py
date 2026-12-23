#!/usr/bin/env python3
"""Play the programs in tests/games on the real GW-BASIC 3.23.

usage: games.py [NAME...]     Needs tools/oracle/dos/gwkeys to work.

NAME.in has the answers and NAME.out gets everything 3.23 shows. Many games go on asking when the
answers are used up. Those are stopped after T seconds, and the test ignores the last lines."""
import os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

here = Path(__file__).resolve().parent
tests = here / "../../tests/games"


def play(name):
    with tempfile.TemporaryDirectory() as d:
        d = Path(d)
        (d / "P.BAS").write_bytes((tests / f"{name}.bas").read_bytes().replace(b"\n", b"\r\n"))
        keys = d / "keys.in"
        keys.write_bytes(b'RUN"P.BAS"\n' + (tests / f"{name}.in").read_bytes())
        shown = subprocess.run([here / "dos/gwkeys", keys, d], capture_output=True,
                               env={**os.environ, "T": os.environ.get("T", "12")}).stdout
    shown = re.sub(rb"\n?\[gwkeys: exit \d+\]\n?$", b"\n", shown)
    # Without the banner
    (tests / f"{name}.out").write_bytes(b"\n".join(shown.split(b"\n")[3:]))
    return name


names = sys.argv[1:] or sorted(p.stem for p in tests.glob("*.bas"))
with ThreadPoolExecutor(12) as pool:
    for name in pool.map(play, names):
        print(name, end=" ", flush=True)
print()
