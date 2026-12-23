#!/usr/bin/env python3
"""screens.py NAME...: type tests/screens/NAME.keys into GW-BASIC 3.23 and write what it shows
to tests/screens/NAME.out.

In a .keys file the pair 0, FFh asks for a copy of the screen. The other bytes are keys, as
dos/gwkeys takes them. The .out file has, for each copy, the width and the cursor (row, column),
then the rows that are not empty, and the colors of each row as runs of count*attribute."""
import itertools, pathlib, subprocess, sys, tempfile

HERE = pathlib.Path(__file__).resolve().parent
DIR = HERE.parents[1] / "tests" / "screens"


def text(copies: bytes) -> str:
    out = []
    for k in range(0, len(copies), 4004):
        _, width, col, row = copies[k:k + 4]
        out.append(f"screen {width} cursor {row + 1},{col + 1}\n")
        cells = copies[k + 4:k + 4004]
        for r in range(25):
            line = cells[r * width * 2:(r + 1) * width * 2]
            colors = " ".join(f"{len(list(g))}*{a:02x}" for a, g in itertools.groupby(line[1::2]))
            chars = line[::2].replace(b"\0", b" ").rstrip(b" ")
            if chars or colors != f"{width}*07":
                shown = "".join(chr(c) if 32 <= c < 127 and c != 92 else f"\\{c:02x}" for c in chars)
                out.append(f"{r + 1:2} {colors} |{shown}\n")
    return "".join(out)


if __name__ == "__main__":
    for name in sys.argv[1:]:
        with tempfile.TemporaryDirectory() as d:
            subprocess.run([HERE / "dos" / "gwkeys", DIR / f"{name}.keys", d], check=True,
                           stdout=subprocess.DEVNULL)
            copies = (pathlib.Path(d) / "SNAPS.BIN").read_bytes()
        (DIR / f"{name}.out").write_text(text(copies))
        print(name, len(copies) // 4004, "screens")
