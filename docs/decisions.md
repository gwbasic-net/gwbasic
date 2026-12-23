# Decisions

Order of authority: the 1983 assembly first, then PC-BASIC as a black box. No golden
from a real GW-BASIC 3.23 exists yet, so items marked **open** may change when one does.

## MBF math (MATH1.ASM, MATH2.ASM)

| # | Behavior | Reference | Oracle | Status |
|---|---|---|---|---|
| 1 | Scaling for output happens in single precision, so `PRINT 9895.64` gives `9895.639` | `$FOTNV`, `$MUL10` | `9895.64` | **open** |
| 2 | PRINT USING of values >= 1E16 falls back to free format after `%` | `$PUF` | prints all digits | **open** |
| 3 | PRINT USING overflow with floating `$` loses the sign: `%$15619` | `$PUFXE` starts at `$FBUFF+1`, the sign is at `$FBUFF` | `%+$15619` | **open** |
| 4 | A leading zero is kept after floating `$`: `$0.70` | `$FOTZS`, FZ50 | `$.70` | **open** |
| 5 | CSNG rounds up when the first dropped byte is exactly 80h | `$CSD` ORs 40h into the overflow byte | ties to even | **open** |
| 6 | Same-sign single overflow keeps the sign of the operands. Read literally, `$FADDS` reaches DOINF with BH=0, which would always give +infinity | `$FADDS` FA80, `DOINF` | keeps the sign | follows the oracle, not the assembly |
| 7 | SQR, EXP, LOG, trig and `^` follow the assembly's algorithms and coefficients. The oracle differs in the last bits; for SQR exact arithmetic favors the port in every difference seen | `$SQR` and others | differs | assembly |
| 8 | A constant forced with `!` is made single before its exponent is applied | `$FINS` | differs by 1 ulp | assembly |

## Tokenizer and LIST (GWMAIN.ASM, GWLIST.ASM, IBMRES.ASM)

| # | Behavior | Reference | Oracle | Status |
|---|---|---|---|---|
| 9 | `GO SUB x` and `GO  TO x` lose the character after the word, so `GO SUB100` becomes `GOSUB 0` | `GPUTRS` enters `NOTFN2` with the pointer already past the word | keeps it | **open**, harmful if 3.23 does not do it |
| 10 | A number after `$ % ! #`, a string or `:` is stored as a constant | `NOTRS1`, `COLIS` reset `DONUM` to 0 | stored as plain digits. Same listing, different bytes in a SAVE | **open** |
| 11 | LIST puts a space between `!` or `#` ending a constant and the next word: `100000! THEN` | `NUMLIN` leaves `TEMPA` at 1 | no space | **open** |
| 12 | Blanks inside a number are skipped: `A=1 2` is `A=12`, integer | `FIN` reads through CHRGET | 12, single | **open** |
| 13 | `?` ends line number mode, like PRINT | `NOTFN2` | mode stays on | **open** |
| 14 | `& H1F` is hex | `NTSNGT` uses CHRGTR | octal 0, then text | **open** |
| 15 | TIMER, ERDEV, CHDIR, MKDIR, RMDIR, SHELL, ENVIRON, VIEW, WINDOW, PMAP and PALETTE have slots in `STMDSX` but no spelling in the 1983 tables. PCOPY, LOCK, UNLOCK and EXTERR are not in the source at all | `RESLSX` | present | added, token values confirmed by the oracle |

## Program store (GWMAIN.ASM, GWLIST.ASM)

| # | Behavior | Reference | Oracle | Status |
|---|---|---|---|---|
| 16 | `DELETE n-` deletes to the end. The source looks for line 65530 and fails | `DELETE`, `SCNLIN` | works | follows the oracle and the 3.x manual |
| 17 | `DELETE a-b` needs line b to exist | `FCERRG` | b may be missing | **open** |
| 18 | Line references are never turned into pointers (`PTRCON`) inside the program. Only a PEEK of a running program could tell | `SCCLIN`, `SCCPTR` | not compared | deliberate |
| 19 | RENUM ignores bytes inside strings and remarks. The source scans them too, so a control character there can be taken for a line number | `SCNPGM` | not compared | deliberate |

## How it was checked

- `tools/oracle/compare_crunch.py`: about 12,000 lines. Every difference is listed above or is
  in a line that is not valid BASIC. Lines both sides agree on are in `tests/tokenizer/`.

- `tools/oracle/compare_mbf.py`: random operands, PC-BASIC against the port, with exact
  rational arithmetic as referee. Every `s/`, `d*`, `d/` and SQR difference favored the port.
- `tools/check_add.py`: a second, register-level transcription of single add and
  subtract. 240,000 checks, no mismatches.
- `tools/oracle/compare_fmt.py`: PRINT USING fields and numeric constants.
- Not yet checked against a second transcription: double add, EXP, LOG, trig, PRINT USING.
