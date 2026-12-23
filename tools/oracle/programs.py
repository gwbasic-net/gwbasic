#!/usr/bin/env python3
"""Record what the real GW-BASIC 3.23 does with the programs in tests/SET, one of graphics, events
and programs.

usage: programs.py SET [NAME...]     Needs tools/oracle/dos/gwkeys to work.

NAME.out gets the lines the program wrote to R.TXT, then the CRC-32 of the video memory in each
file that it wrote with BSAVE."""
import os, subprocess, sys, tempfile, zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

here = Path(__file__).resolve().parent
tests = here / "../../tests" / sys.argv[1]


def record(name):
    program = (tests / f"{name}.bas").read_text(encoding="latin-1")
    with tempfile.TemporaryDirectory() as d:
        d = Path(d)
        keys = d / "keys.in"
        work = d / "w"
        work.mkdir()
        # Loaded, not typed: that is faster, and INPUT can have its answers in NAME.keys.
        (work / "P.BAS").write_text(program, encoding="latin-1", newline="\r\n")
        typed = tests / f"{name}.keys"
        answers = typed.read_text(encoding="latin-1") if typed.exists() else ""
        keys.write_text('RUN"P.BAS"\n' + answers, encoding="latin-1")
        subprocess.run([here / "dos/gwkeys", keys, work], env={**os.environ, "T": "100"},
                       stdout=subprocess.DEVNULL)
        out = (work / "R.TXT").read_bytes().rstrip(b"\x1a").replace(b"\r", b"")
        pictures = sorted((p for p in work.glob("P[0-9]*.BAS")), key=lambda p: int(p.stem[1:]))
        for p in pictures:
            # Without the header, which is 7 bytes, and the end mark
            out += b"%s %08x\n" % (p.stem.encode(), zlib.crc32(p.read_bytes()[7:7 + 16384]))
    (tests / f"{name}.out").write_bytes(out)
    return f"{name}: {len(pictures)} pictures, {out.count(10)} lines"


names = sys.argv[2:] or sorted(p.stem for p in tests.glob("*.bas"))
with ThreadPoolExecutor(6) as pool:
    for line in pool.map(record, names):
        print(line)
