#!/usr/bin/env python3
"""Record what the real GW-BASIC 3.23 does with COM1, with this script at the other end of the line.

usage: serial.py [NAME...]     Needs tools/oracle/dos/gwkeys to work.

Each tests/serial/NAME.bas is run. When it sends a byte 5 it gets the next line of NAME.send, in which \\r, \\n
and \\x1a stand for those bytes. NAME.out gets the lines the program wrote to R.TXT, then all that it
sent, and how the signals RTS and DTR changed."""
import ast, os, re, socket, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

here = Path(__file__).resolve().parent
tests = here / "../../tests/serial"


def escape(b):
    """Like Rust's escape_ascii."""
    known = {9: "\\t", 13: "\\r", 10: "\\n", 34: '\\"', 39: "\\'", 92: "\\\\"}
    return known.get(b) or (chr(b) if 32 <= b < 127 else f"\\x{b:02x}")


def record(job):
    port, name = job
    program = (tests / f"{name}.bas").read_text(encoding="latin-1")
    send = tests / f"{name}.send"
    lines = send.read_text().splitlines() if send.exists() else []
    lines = [ast.literal_eval(f"b'{x}'") for x in lines]
    got = bytearray()
    over = threading.Event()

    def peer():
        while not over.is_set():
            try:
                s = socket.create_connection(("127.0.0.1", port), 0.2)
                break
            except OSError:
                time.sleep(0.05)
        else:
            return
        s.settimeout(None)
        # DOSBox's protocol: FFh and a byte with RTS in bit 0 and DTR in bit 1, or FFh twice for FFh.
        s.sendall(b"\xff\x03")
        escaped = False
        while data := s.recv(4096):
            for c in data:
                if c == 255 and not escaped:
                    escaped = True
                    continue
                if escaped and c != 255:
                    state = b"<%s%s>" % (b"RTS" if c & 1 else b"", b" DTR" if c & 2 else b"")
                    if not got.endswith(state):
                        got.extend(state)
                else:
                    got.append(c)
                    if c == 5 and lines:
                        s.sendall(lines.pop(0).replace(b"\xff", b"\xff\xff"))
                escaped = False

    t = threading.Thread(target=peer, daemon=True)
    t.start()
    with tempfile.TemporaryDirectory() as d:
        d = Path(d)
        (d / "w").mkdir()
        (d / "w/P.BAS").write_text(program, encoding="latin-1", newline="\r\n")
        (d / "keys").write_text('RUN"P.BAS"\n')
        env = {**os.environ, "T": "40", "SERIAL": f"nullmodem port:{port}"}
        subprocess.run([here / "dos/gwkeys", d / "keys", d / "w"], env=env, capture_output=True)
        over.set()
        t.join(1)
        r = d / "w/R.TXT"
        out = r.read_bytes().rstrip(b"\x1a").replace(b"\r", b"") if r.exists() else b""
    signals = [m.decode() for m in re.findall(rb"<((?:RTS)?(?: DTR)?)>", got)]
    sent = re.sub(rb"<(?:RTS)?(?: DTR)?>", b"", bytes(got))
    out += b"sent %s\n" % "".join(map(escape, sent)).encode()
    out += b"signals %s\n" % ",".join(signals).encode()
    (tests / f"{name}.out").write_bytes(out)
    return f"{name}: {len(got)} bytes sent, {out.count(10)} lines"


if __name__ == "__main__":
    names = sys.argv[1:] or sorted(p.stem for p in tests.glob("*.bas"))
    with ThreadPoolExecutor(6) as pool:
        for line in pool.map(record, enumerate(names, 5100)):
            print(line)
