#!/usr/bin/env python3
"""Differential MBF test: PC-BASIC or the real 3.23 (black box) against the port.
usage: compare_mbf.py <pcbasic | gwkeys> <mbfcalc> <workdir> [count] [seed]"""
import collections, os, random, struct, subprocess, sys
pcb, ours, wd = sys.argv[1:4]
n = int(sys.argv[4]) if len(sys.argv) > 4 else 400
rnd = random.Random(int(sys.argv[5]) if len(sys.argv) > 5 else 1)
os.makedirs(wd, exist_ok=True)
def sng():
    k = rnd.random()
    if k < .15: e = rnd.randrange(1, 256)
    elif k < .75: e = rnd.randrange(0x74, 0x90)
    else: e = rnd.randrange(0x7F, 0x86)
    m = rnd.getrandbits(23)
    if rnd.random() < .25: m &= ~((1 << rnd.randrange(8, 23)) - 1)
    return e << 24 | (rnd.random() < .3) << 23 | m
def rec():
    # high four bytes double as a plausible double exponent; low four are the single
    e = rnd.randrange(1, 256) if rnd.random() < .15 else rnd.randrange(0x60, 0xB8)
    return struct.pack("<II", sng(), e << 24 | rnd.getrandbits(24))
open(f"{wd}/IN.DAT", "wb").write(b"".join(rec() for _ in range(2 * n)))
bas = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "mbf.bas")).read()
open(f"{wd}/MBF.BAS", "w", newline="").write(bas.replace("\n", "\r\n"))
if os.path.exists(f"{wd}/OUT.TXT"): os.remove(f"{wd}/OUT.TXT")
if pcb.endswith("gwkeys"):  # the real 3.23
    open(f"{wd}/NONE.KEY", "w").close()
    subprocess.run([pcb, f"{wd}/NONE.KEY", wd], env=dict(os.environ, GWARGS="MBF.BAS", T="55"), stdout=subprocess.DEVNULL)
else:
    subprocess.run([pcb, "MBF.BAS", "-n", "--double=False", "--output=con.txt"], cwd=wd, stdin=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=550)
want = open(f"{wd}/OUT.TXT", encoding="latin-1", newline="").read().replace("\x1a", "").replace("\r\n", "\n").splitlines()
got = subprocess.run([ours, f"{wd}/IN.DAT"], capture_output=True, text=True, check=True).stdout.splitlines()
names = "s+ s- s* s/ SQR EXP LOG SIN COS TAN ATN s^ sINT CINT sPRINT d+ d- d* d/ dINT CSNG dPRINT".split()
raw = open(f"{wd}/IN.DAT", "rb").read()
bad, ex, tot = collections.Counter(), collections.defaultdict(list), collections.Counter()
print("records: oracle", len(want), "ours", len(got))
for i, (w, g) in enumerate(zip(want, got)):
    a, b = struct.unpack_from("<QQ", raw, i * 16)
    for nm, x, y in zip(names, w.split("|"), g.split("|")):
        tot[nm] += 1
        # the oracle traps overflow as an error where the port returns infinity
        # 02000001 and 02800001 are 1/infinity, from a negative power that underflows
        if x == "ERR" and (set(y[2:]) <= set("F7") or y in ("02000001", "02800001")): continue
        if x != y:
            bad[nm] += 1
            ex[nm].append((f"{a:016X}", f"{b:016X}", "oracle " + x, "ours " + y))
def val(x, size):
    from fractions import Fraction as F
    x = int(x, 16); mb = size * 8 - 8
    if x >> mb == 0: return F(0)
    m = x & ((1 << mb) - 1); neg = m >> (mb - 1)
    return (-1) ** neg * F((m | 1 << (mb - 1)), 1 << mb) * F(2) ** ((x >> mb) - 128)
def referee():
    """Exact rational arithmetic decides which side is nearer the true value."""
    from decimal import Decimal
    from fractions import Fraction as F
    ops = {"+": lambda a, b: a + b, "-": lambda a, b: a - b, "*": lambda a, b: a * b, "/": lambda a, b: a / b}
    for nm in names:
        if not ex[nm] or not (nm[1:] in ops or nm in ("SQR", "sPRINT", "dPRINT")): continue
        c = collections.Counter()
        for a, b, w, g in ex[nm]:
            w, g = w[7:], g[5:]
            if "ERR" in (w, g): c["error"] += 1; continue
            dbl = nm[0] == "d"; k = 8 if dbl else 4
            A, B = (val(x if dbl else x[8:], k) for x in (a, b))
            if "PRINT" in nm: W, G = (F(Decimal(x.strip().replace("D", "E"))) for x in (w, g)); t = A
            else:
                W, G = val(w, k), val(g, k)
                if nm == "SQR": W, G, t = W * W, G * G, A
                else: t = ops[nm[1:]](A, B)
            dw, dg = abs(W - t), abs(G - t)
            c["ours nearer" if dg < dw else "oracle nearer" if dw < dg else "tie"] += 1
        print("referee", nm, dict(c))
referee()
for nm in names:
    print(f"{nm:7} {tot[nm]-bad[nm]}/{tot[nm]}")
    for e in ex[nm][:4]: print("     ", *e)
sys.exit(1 if bad else 0)
