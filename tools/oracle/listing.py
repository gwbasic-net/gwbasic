#!/usr/bin/env python3
"""LOAD programs in the real GW-BASIC 3.23, SAVE them both ways, and record checksums of the files.

usage: listing.py          Needs tools/oracle/dos/gwkeys to work.

Takes every .bas file below tests/. tests/listing/3.23.tsv gets the name, and the checksums (64 bit FNV-1a) of
what SAVE and SAVE with ,A wrote, and SAVE after the listing was loaded again."""
import os, subprocess, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

here = Path(__file__).resolve().parent
tests = (here / "../../tests").resolve()
SESSION = 20


def fnv(data):
    h = 0xCBF29CE484222325
    for b in data:
        h = (h ^ b) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def source(p):
    data = p.read_bytes()
    # The programs in the repo have LF alone, which 3.23 does not take.
    return data if b"\r" in data or data[:1] >= b"\xfe" else data.replace(b"\n", b"\r\n")


def session(programs):
    with tempfile.TemporaryDirectory() as d:
        d = Path(d)
        keys = "KEY OFF\n"
        for i, p in enumerate(programs):
            (d / f"S{i}.BAS").write_bytes(source(p))
            keys += f'NEW\nLOAD"S{i}"\nSAVE"T{i}"\nSAVE"A{i}",A\n'
            keys += f'NEW\nLOAD"A{i}"\nSAVE"U{i}"\n'
        (d / "keys.in").write_text(keys)
        subprocess.run([here / "dos/gwkeys", d / "keys.in", d], capture_output=True,
                       env={**os.environ, "T": "50"}, check=True)
        return [(str(p.relative_to(tests)), *(fnv((d / f"{c}{i}.BAS").read_bytes()) for c in "TAU"))
                for i, p in enumerate(programs)]


if __name__ == "__main__":
    programs = sorted(tests.rglob("*.bas"))
    parts = [programs[i:i + SESSION] for i in range(0, len(programs), SESSION)]
    with ThreadPoolExecutor(12) as pool:
        rows = [r for part in pool.map(session, parts) for r in part]
    (tests / "listing/3.23.tsv").write_text("".join("\t".join(r) + "\n" for r in rows))
    print(len(rows), "programs")
