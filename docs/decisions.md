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

## How it was checked

- `tools/oracle/compare_mbf.py`: random operands, PC-BASIC against the port, with exact
  rational arithmetic as referee. Every `s/`, `d*`, `d/` and SQR difference favored the port.
- `tools/check_add.py`: a second, register-level transcription of single add and
  subtract. 240,000 checks, no mismatches.
- `tools/oracle/compare_fmt.py`: PRINT USING fields and numeric constants.
- Not yet checked against a second transcription: double add, EXP, LOG, trig, PRINT USING.
