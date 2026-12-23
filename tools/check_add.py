#!/usr/bin/env python3
"""Second transcription of $FADDS/$FSUBS/$NORMS/$ROUNS (MATH1.ASM 3283-3427,
MATH2.ASM 1118-1141 and 1779-1807), register by register, compared with the port.
usage: check_add.py <mbfcalc> <workdir>"""
import os, random, struct, subprocess, sys
def rcr(v, bits, cf): return (v >> 1) | cf << (bits - 1), v & 1
def rouns(e, sg, BL, DX, AH):
    AH &= 0xE0; t = AH + 0x80; AH = t & 255
    if t > 255:
        zf = AH == 0; DX = (DX + 1) & 0xFFFF
        if DX:
            if zf: DX &= 0xFFFE
        else:
            BL = (BL + 1) & 255
            if BL == 0:
                BL = 0x80; e = (e + 1) & 255
                if e == 0: return "INF"
    return e << 24 | ((BL & 0x7F) | (sg & 0x80)) << 16 | DX
def norms(e, sg, BL, DX, AH):
    CX = 4
    while not BL & 0x80:
        if BL == 0:
            if e <= 8: return 0
            e -= 8; BL, DX, AH = DX >> 8, (DX & 255) << 8 | AH, 0
            CX -= 1
            if CX == 0: return 0
        else:
            v = (BL << 24 | DX << 8 | AH) << 1
            BL, DX, AH = v >> 24 & 255, v >> 8 & 0xFFFF, v & 255
            e -= 1
            if e == 0: return 0
    return rouns(e, sg, BL, DX, AH)
def fadds(b, f):
    BH, BL, DX = b >> 24, b >> 16 & 255, b & 0xFFFF
    AH, AL, SI = f >> 24, f >> 16 & 255, f & 0xFFFF
    if BH == 0: return f
    if AH == 0: return b
    e, sg, CL = AH, AL, AH - BH
    if CL < 0:
        CL = -CL; e, sg = BH, BL
        BH, BL, AH, AL = AH, AL, BH, BL; DX, SI = SI, DX
    sub = (AL ^ BL) & 0x80
    AL |= 0x80; BL |= 0x80; AH = 0
    while CL:
        if CL >= 25: return e << 24 | ((AL & 0x7F) | (sg & 0x80)) << 16 | SI
        if CL >= 8:
            old = AH; AH = DX & 255
            if old: AH |= 0x20
            DX = DX >> 8 | BL << 8; BL = 0; CL -= 8
            if AH & 0x1F: AH |= 0x20
            continue
        while CL:
            BL, c = rcr(BL, 8, 0); DX, c = rcr(DX, 16, c); AH, c = rcr(AH, 8, c)
            if AH & 0x10: AH |= 0x20
            CL -= 1
    if sub:
        t = -AH; cf = t < 0; AH = t & 255
        t = SI - DX - cf; cf = t < 0; DX = t & 0xFFFF
        t = AL - BL - cf; cf = t < 0; BL = t & 255
        if cf:
            sg ^= 0xFF; v = -(BL << 24 | DX << 8 | AH) & 0xFFFFFFFF
            BL, DX, AH = v >> 24, v >> 8 & 0xFFFF, v & 255
        return norms(e, sg, BL, DX, AH)
    t = DX + SI; DX = t & 0xFFFF; t = BL + AL + (t >> 16); BL = t & 255
    if t > 255:
        e = (e + 1) & 255
        if e == 0: return "INF"
        BL, c = rcr(BL, 8, 1); DX, c = rcr(DX, 16, c); AH, c = rcr(AH, 8, c)
    return rouns(e, sg, BL, DX, AH)
r = random.Random(7); n = 120000; recs = []
for _ in range(n):
    e = r.randrange(1, 256); m = r.getrandbits(24); g = r.getrandbits(24)
    if r.random() < .3: g = (m ^ 0x800000) + r.randint(-3, 3) & 0xFFFFFF
    if r.random() < .3: g &= ~((1 << r.randrange(1, 23)) - 1)
    recs.append((e << 24 | m, max(0, min(255, e + r.randint(-26, 26))) << 24 | g))
os.makedirs(sys.argv[2], exist_ok=True); p = sys.argv[2] + "/ADD.DAT"
open(p, "wb").write(b"".join(struct.pack("<IIII", a, 0x81000000, b, 0x81000000) for a, b in recs))
out = subprocess.run([sys.argv[1], p], capture_output=True, text=True, check=True).stdout.splitlines()
bad = 0
for (a, b), l in zip(recs, out):
    got = l.split("|")[:2]
    minus = a if b >> 24 == 0 else fadds(a, b ^ 0x800000)
    for w, g in zip((fadds(b, a), minus), got):
        w = g if w == "INF" and g in ("FF7FFFFF", "FFFFFFFF") else w if w == "INF" else "0" if w >> 24 == 0 else "%08X" % w
        if w != g: bad += 1; bad < 6 and print("%08X %08X" % (a, b), "asm", w, "port", g)
print("add/sub checks", 2 * n, "mismatches", bad)
