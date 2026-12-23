#!/usr/bin/env python3
"""PRINT USING and numeric-constant differential test.
usage: compare_fmt.py <pcbasic | gwkeys> <fmtcalc> <workdir> <seed>"""
import os, random, subprocess, sys
pcb, ours, wd, seed = sys.argv[1:5]
r = random.Random(int(seed)); os.makedirs(wd, exist_ok=True)
def number():
    k = r.random()
    if k < .15: return str(r.randint(-32768, 32767))
    if k < .25: return r.choice(["0", "0#", ".5", "-.5", "9.995", "99999", "-99999", "999999.5", "1E16", "-1D16", "1E-5", "9999999", ".05", "-.004"])
    d = "".join(r.choice("0123456789") for _ in range(r.randint(1, 16 if k > .6 else 7)))
    p = r.randint(0, len(d)); s = d[:p] + "." + d[p:]
    if r.random() < .3: s += r.choice(["E", "D"]) + r.choice(["-", "+", ""]) + str(r.randint(0, 20))
    elif r.random() < .3: s += r.choice("!#")
    return ("-" if r.random() < .35 else "") + s
def fmt():
    pre = r.choice(["", "", "", "+", "**", "$$", "**$", "+$$", "+**"])
    left = "#" * r.randint(0 if pre else 1, 9)
    if left and r.random() < .25: left += ","
    s = pre + left + r.choice(["", "." + "#" * r.randint(0, 6)])
    if r.random() < .25 and "$" not in pre and "*" not in pre: s += "^^^^"
    if not pre.startswith("+"): s += r.choice(["", "", "", "-", "+"])
    return s if "#" in s else fmt()  # no digit position is an error, which stops the oracle
cases = [("U", fmt(), number()) for _ in range(220)] + [("V", "", number()) for _ in range(160)]
prog, inp = ['1 ON ERROR GOTO 9100:OPEN "OUT.TXT" FOR OUTPUT AS 1'], []
for i, (k, f, n) in enumerate(cases):
    ln = 10 + i * 2
    if k == "U": prog.append(f'{ln} PRINT#1,USING "{f}";{n}'); inp.append(f"U\t{f}\t{n}")
    else:
        # the constant's own type is seen through the tokenizer
        prog.append(f'{ln} DATA 0'); inp.append(f"V\t{n}")
prog += ["9000 CLOSE:SYSTEM", '9100 PRINT#1,"ERR";ERR:RESUME NEXT']
open(f"{wd}/F.BAS", "w", newline="").write("\r\n".join(prog) + "\r\n")
# constants: tokenize and read the bytes back from the saved program
cons = [(i, c[2]) for i, c in enumerate(cases) if c[0] == "V"]
open(f"{wd}/C.BAS", "w", newline="").write("".join(f"{10+i} A={n}\r\n" for i, n in cons))
open(f"{wd}/S.BAS", "w", newline="").write('10 LOAD "C.BAS"\r\n')
if os.path.exists(f"{wd}/OUT.TXT"): os.remove(f"{wd}/OUT.TXT")
kw = dict(cwd=wd, stdin=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=25)
if pcb.endswith("gwkeys"):  # the real 3.23
    # its own output goes to OUT.TXT, so the program writes RES.TXT
    prog[0] = prog[0].replace("OUT.TXT", "RES.TXT")
    open(f"{wd}/F.BAS", "w", newline="").write("\r\n".join(prog) + "\r\n")
    open(f"{wd}/K.KEY", "w").write('LOAD "C"\nSAVE "T"\nRUN "F"\n')
    subprocess.run([pcb, f"{wd}/K.KEY", wd], stdout=subprocess.DEVNULL)
    os.replace(f"{wd}/RES.TXT", f"{wd}/OUT.TXT")
else:
    subprocess.run([pcb, "F.BAS", "-n", "--output=con.txt"], **kw)
    subprocess.run([pcb, "--convert=B", "C.BAS", "T.BAS"], **kw)
want = [l for l in open(f"{wd}/OUT.TXT", encoding="latin-1", newline="").read().replace("\x1a", "").split("\r\n") if l != ""]
b = open(f"{wd}/T.BAS", "rb").read(); i = 1; consts = []
while b[i] | b[i + 1]:
    i += 4 + 2                              # link, line number, "A", "=" token
    neg = b[i] == 0xEA; i += neg; t = b[i]
    size = {0x1C: 2, 0x1D: 4, 0x1F: 8, 0x0F: 1}.get(t, 0)
    v = int.from_bytes(b[i + 1:i + 1 + size], "little") if size else t - 0x11
    consts.append((neg, t, size, v)); i += 1 + size
    while b[i]: i += 1
    i += 1
for neg, t, size, v in consts:
    ty = {4: "!", 8: "#"}.get(size, "%")
    if ty == "%": s = "%%%04X" % (-v & 0xFFFF if neg else v)
    else: s = ty + ("0" if v >> (size * 8 - 8) == 0 else "%0*X" % (size * 2, v ^ (neg << (size * 8 - 9))))
    want.append(s)
got = subprocess.run([ours], input="\n".join(inp) + "\n", capture_output=True, text=True).stdout.split("\n")[:-1]
print("cases", len(cases), "oracle", len(want), "ours", len(got))
for kind in "UV":
    idx = [i for i, c in enumerate(cases) if c[0] == kind and i < min(len(want), len(got))]
    bad = [i for i in idx if want[i] != got[i]]
    print(kind, len(idx) - len(bad), "/", len(idx))
    for i in bad[:9]: print("  ", repr(cases[i][1]), cases[i][2], "oracle", repr(want[i]), "ours", repr(got[i]))
