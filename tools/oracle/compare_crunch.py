#!/usr/bin/env python3
"""Tokenize and list the same lines with PC-BASIC or the real 3.23, and with the port.

usage: compare_crunch.py <pcbasic | gwkeys> <crunch example> <workdir> <seed> [lines]
Seed 0 runs the fixed cases below, other seeds generate random lines."""
import os, random, re, subprocess, sys

pcbasic, ours, work, seed = sys.argv[1:4] + [int(sys.argv[4])]
real = pcbasic.endswith("gwkeys")
count = int(sys.argv[5]) if len(sys.argv) > 5 else 1500
os.makedirs(work, exist_ok=True)

WORDS = """AUTO AND ABS ATN ASC BSAVE BLOAD BEEP COLOR CLOSE CONT CLEAR CSRLIN CINT CSNG CDBL COS CHR$
CALL CLS DELETE DATA DIM DEFSTR DEFINT DEFSNG DEFDBL DEF ELSE END ERASE EDIT ERROR ERL ERR EXP EOF
EQV FOR FN FRE FIX GOTO GOSUB HEX$ INPUT IF INSTR INT INP IMP INKEY$ KEY LOCATE LPRINT LLIST LPOS LET
LINE LOAD LIST LOG LOC LEN LEFT$ LOF MOTOR MERGE MOD MID$ NEXT NEW NOT OPEN OUT ON OR OCT$ OPTION OFF
PRINT POKE POS PEEK PSET PRESET POINT PEN RUN RETURN READ RESTORE REM RESUME RIGHT$ RND RENUM
RANDOMIZE SCREEN STOP SWAP SAVE SPC( STEP SGN SQR SIN STR$ STRING$ SPACE$ SOUND STICK STRIG THEN TRON
TROFF TAB( TO TAN USING USR VAL VARPTR WIDTH WAIT WHILE WEND WRITE XOR CHAIN CVI CVS CVD COMMON COM
CIRCLE CALLS DATE$ DRAW FIELD FILES GET IOCTL KILL LSET LCOPY MKI$ MKS$ MKD$ NAME PUT PAINT PLAY RSET
RESET SYSTEM TIME$ TIMER ERDEV CHDIR MKDIR RMDIR SHELL ENVIRON VIEW WINDOW PMAP PALETTE PCOPY LOCK
UNLOCK EXTERR""".split()
FIXED = """GO TO 100|GO  TO 100|GO   TO 100|GO SUB 100|GO  SUB 100|GO TO100|GOTO100|GOTO 100,200|GO
GOSUB 65529|GOTO 65530|GOTO 1 2 3|ON X GOTO 10 , 20,30|IF A THEN 10 ELSE 20|IF A THEN 10:ELSE 20
WHILE A<5|WHILE(A)|WEND|WHILE +A|' comment "x|A=1'c|REM x:PRINT "y|REM|'|DATA a,print,"b:c",3:PRINT 3
PRINT"abc|PRINT "abc";x|?1|??|? "a"|A=&HFF|A=&hff|A=&O17|A=&17|A=& H1F|A=&HG|A=&|A=&H7FFFG
A1=2|A 1=2|A.B=3|A%=1%|A!=1!|A#=1#|A=1E5|A=1D5|A=.5|A=1.|A=.|A=1..2|A=12345678|A=1.5#|A=-32768|A=32768
A=255|A=256|A=9|A=10|A=0|A=1E38|A=100000!|A=100000#|A=1E-39|A=1.0E+1|ERL=100|IF ERL=100 THEN 5
PRINT ERL,1E20|EDIT .|LIST 10-20|LIST -20|DELETE 10-|RENUM 100,10,5|AUTO 10,10|RESTORE 5|RETURN 10
RUN 10|RUN "x"|FNA(1)|FNORD|DEF FNA(X)=X|USR1(2)|USR(2)|DEFUSR0=5|TAB(5)|TAB (5)|SPC(5)|TOTAL=1|ONE=1
FORMAT=1|STRINGX=1|PRINTER=1|CALLS=1|CALL X|INPUTX=1|INPUT$(1)|TIME$="1"|TIMER|DATE$|FOR I=1TO5|FOR I=1TO 5STEP2
A=BANDC|A=1AND2|A= 1  AND  2|IFA=1THEN2|IF A=1THEN PRINT 1ELSE PRINT 2|A$="a"+B$|A=B+-C|A=B\\C|A=2^3|A<>B
A><B|A=>B|A<=B|a=b|print Abc|LPRINT USING"##";1|OPEN "x" FOR INPUT AS #1|GET #1,2|PUT(1,2),A,PSET
KEY OFF|KEY(1) ON|MID$(A$,1)="x"|:|::|:PRINT|::ELSE|ELSE|ELSE 5|THEN 5|10 20|1 2|_|@|A@B|{}|[1]|~|A;B|A\tB
A=1 E5|A=1E 5|A=1 .5|A=1 2|A=1%2|NAME "a" AS "b"|LINE INPUT A$|LINE(1,2)-(3,4),,BF|A=1E|A=1D|A=1E+|A=E1
A=5E3X|RESUME NEXT|RESUME 0|RESUME 10|ON ERROR GOTO 0|LLIST 5|RANDOMIZE TIMER|MOTOR 1|SCREEN 1:CLS|PRINT.5
PRINTA|PRINT A.PRINT|LEN.X=1|LEFT$(A$,2)|POINT(1,2)|VARPTR(A)|VARPTR$(A)|DATA|DATA:A=1|DATA 1E5,GOTO 5'x"""
cases = [c for l in FIXED.split("\n") for c in l.split("|")]
if seed == 0:
    lines = cases + WORDS + [w + "X" for w in WORDS] + [w + "." for w in WORDS] + \
        [w + "1" for w in WORDS] + [w + " 1" for w in WORDS] + ["A" + w + "B" for w in WORDS] + \
        [w.lower() + '"x"' for w in WORDS] + ["1" + w + "1 " + w for w in WORDS]
else:
    r = random.Random(seed)
    def num():
        k = r.randrange(6)
        if k == 0: return str(r.randrange(12))
        if k == 1: return str(r.randrange(70000))
        if k == 2: return "&H%X" % r.randrange(65536)
        if k == 3: return "&O%o," % r.randrange(65536)
        if k == 4: return "%d.%d" % (r.randrange(100), r.randrange(100))
        return "%d%s" % (r.randrange(1000), r.choice("%!#"))
    def part():
        k = r.randrange(12)
        if k < 5: return r.choice(WORDS)
        if k < 7: return num()
        if k < 8: return r.choice(["A", "b1", "Foo.x", "TOX", "Z$", "I%", "n#", "q!"])
        if k < 9: return '"' + r.choice(["", "hi", "PRINT 1", "a:b", "it's"]) + r.choice(['"', '"', '"', ""])
        return r.choice("+-*/^\\'><=(),;:.?#$%! ")
    lines = []
    while len(lines) < count:
        l = "".join(part() + r.choice(["", " ", " ", "  "]) for _ in range(r.randrange(1, 12))).strip()
        # "&" before anything but a plain constant stops the load in the oracle.
        if l and (real or "& " not in l) and len(l) < 200: lines.append(l)
# "30 5 X" is line 305, and octal digits split by blanks crash the oracle.
lines = ["A=" + l if l[0].isdigit() else l for l in lines]
nums = range(10, 10 + 10 * len(lines), 10) if len(lines) < 6500 else range(1, len(lines) + 1)
text = "".join(f"{n} {l}\n" for n, l in zip(nums, lines))
mine = subprocess.run([ours], input=text.encode("latin1"), capture_output=True, check=True).stdout
mine = {int(a): (b, c) for a, b, c in (l.split("\t", 2) for l in mine.decode("latin1").split("\n") if l)}
# Lines the port rejects would stop the load in the oracle: report them, do not feed them.
bad = {n for n in mine if mine[n][0].startswith("error")}
with open(f"{work}/P.BAS", "wb") as f:
    f.write("".join(f"{n} {l}\r\n" for n, l in zip(nums, lines) if n not in bad).encode("latin1") + b"\x1a")
for f in ("T.BAS", "L.BAS"):
    if os.path.exists(f"{work}/{f}"): os.remove(f"{work}/{f}")
if pcbasic.endswith("gwkeys"):  # the real 3.23
    open(f"{work}/T.KEY", "w").write('LOAD "P"\nSAVE "T"\nSAVE "L",A\n')
    with open(f"{work}/con.txt", "wb") as f:
        subprocess.run([pcbasic, f"{work}/T.KEY", work], stdout=f, env=dict(os.environ, T="50"))
else:
    with open(f"{work}/con.txt", "wb") as f:
        subprocess.run([pcbasic, "-n", "--mount=Z:" + work, "--current-device=Z", "--exec=LOAD \"P\":SAVE \"T\":SAVE \"L\",A:SYSTEM"],
                       stdin=subprocess.DEVNULL, stdout=f, stderr=subprocess.STDOUT, timeout=50)
try:
    raw = open(f"{work}/T.BAS", "rb").read()
    listing = open(f"{work}/L.BAS", "rb").read().decode("latin1")
except FileNotFoundError:
    sys.exit("oracle wrote no file: " + open(f"{work}/con.txt", errors="replace").read()[-400:])
skip = {11: 3, 12: 3, 13: 3, 14: 3, 15: 2, 28: 3, 29: 5, 31: 9}
theirs, i = {}, 1
while raw[i] | raw[i + 1] << 8:
    n = raw[i + 2] | raw[i + 3] << 8
    j = i + 4
    while raw[j]:
        j += skip.get(raw[j], 1)
    theirs[n] = raw[i + 4:j].hex()
    i = j + 1
listed = {}
for l in listing.split("\r\n"):
    head, _, rest = l.partition(" ")
    if head.isdigit(): listed[int(head)] = rest
# Differences already explained in docs/decisions.md. Quoted text is blanked first.
KNOWN = [("number after type mark, quote or :", r"[$:%!#\"] *([^A-Z]* )?[0-9.]"),
         ("word against name$", r"[A-Z]\$[A-Z0-9.]"), ("blank inside number", r"[0-9.&] +[0-9.HEDO]|[0-9][ED] +[-+0-9]"),
         ("GO SUB / GO  TO", r"GO +(SUB|TO)"), ("blank before type mark", r"[0-9.] +[%!#]"), ("line number mode kept by ?", r"\?"),
         ("& and blank", r"& ")]
def known(l):
    l = re.sub(r'"[^"]*"?', '"', l.upper())
    return next((name for name, pat in KNOWN if re.search(pat, l)), None)
def loose(l):
    """Listing without the space after a type mark and with unreliable last digits masked."""
    l = re.sub(r"(\d*\.?\d+(E[+-]\d+)?[!#]?) ?", lambda m: ("N" if re.search("[.E!]", m[1]) else m[1]) + " ", l or "")
    return l.replace(" ", "")
why = {}
tok = lst = 0
for n, l in zip(nums, lines):
    if n in bad:
        print(f"ERR  {l!r}: {mine[n][0]}"); continue
    if n not in theirs and not mine[n][0]: continue
    if mine[n] != (theirs.get(n), listed.get(n)) and known(l):
        why[known(l)] = why.get(known(l), 0) + 1
    elif mine[n][0] != theirs.get(n):
        tok += 1; print(f"TOK  {l!r}\n  port   {mine[n][0]}  {mine[n][1]!r}\n  oracle {theirs.get(n)}  {listed.get(n)!r}")
    elif mine[n][1] != listed.get(n) and loose(mine[n][1]) == loose(listed.get(n)):
        k = "LIST: space after ! or #, last digit"; why[k] = why.get(k, 0) + 1
    elif mine[n][1] != listed.get(n):
        lst += 1; print(f"LIST {l!r}\n  port   {mine[n][1]!r}\n  oracle {listed.get(n)!r}")
if len(sys.argv) > 6:
    with open(sys.argv[6], "w", encoding="latin1") as f:
        f.write(f"# source<TAB>token bytes<TAB>listing. {"GW-BASIC 3.23" if real else "PC-BASIC"} and the port agree on every line.\n")
        for n, l in zip(nums, lines):
            if n not in bad and "\t" not in l and mine[n] == (theirs.get(n), listed.get(n)):
                f.write(f"{l}\t{mine[n][0]}\t{mine[n][1]}\n")
if len(theirs) < len(lines) - len(bad): print(f"oracle loaded only {len(theirs)} lines")
print(f"{len(lines)} lines, known {why}, {len(bad)} rejected, {tok} token differences, {lst} listing differences")
