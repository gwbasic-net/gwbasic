# Decisions

Order of authority: what a real GW-BASIC 3.23 does, then the 1983 assembly. The assembly is the
reference for how; 3.23 settles what, because it is five years newer than the source. PC-BASIC
was the stand-in oracle until 2026-12-23 and is no longer used for decisions.

3.23 runs under DOSBox (`tools/oracle/dos/gwkeys`), with typed input, so errors do not end a
session. `GWBASIC.EXE` is Microsoft's and is not in this repo.

## Where 3.23 differs from the 1983 source

| # | Behavior in 3.23, and in the port | 1983 source |
|---|---|---|
| 1 | `GO SUB100` is `GOSUB 100` | `GPUTRS` loses the character after the word |
| 2 | TIMER, ERDEV, CHDIR, MKDIR, RMDIR, SHELL, ENVIRON, VIEW, WINDOW, PMAP, PALETTE, PCOPY, LOCK, UNLOCK and EXTERR are reserved words | the first eleven have slots in `STMDSX` but no spelling, the rest are absent |
| 3 | `DELETE n-` deletes to the end | looks for line 65530 and fails |
| 4 | Error 70 is "Permission Denied"; 75, 76 and 77 exist | "Disk write protected"; table ends at 74 |

## Settled by 3.23 in favor of the source, where PC-BASIC differs

- `PRINT 9895.64` gives `9895.639`: output is scaled in single precision (`$FOTNV`).
- PRINT USING: values of 1E16 and up fall back to free format after `%`; overflow with a
  floating `$` loses its sign; a leading zero is kept after a floating `$` (`$0.70`).
- CSNG rounds up when the first dropped byte is exactly 80h.
- Two negative singles that overflow when added give **plus** infinity; doubles keep the sign.
- A negative power that underflows is an Overflow with the result 5.877472E-39.
- Numbers after `$ % ! #`, a string or `:` are stored as constants; blanks inside a number are
  skipped; `& H1F` is hex; `?` ends line number mode; LIST separates `100000!` from a word.
- `DELETE a-b` needs line b to exist.
- `TAB` with a negative argument counts as 0, so it starts a new line.
- The message is spelled "FOR Without NEXT".
- GOSUB nests 33 deep with the default stack, then Out of memory.

## Deliberate differences

| # | Behavior | Reference |
|---|---|---|
| 5 | Line references are never turned into pointers (`PTRCON`) inside the program. Only a PEEK of a running program could tell | `SCCLIN`, `SCCPTR` |
| 6 | RENUM ignores bytes inside strings and remarks. The source scans them too, so a control character there can be taken for a line number | `SCNPGM` |

## How it was checked, all against 3.23

- `compare_mbf.py`: 6,000 random operand pairs through single and double `+ - * /`, SQR, EXP, LOG,
  SIN, COS, TAN, ATN, `^`, INT, CINT, CSNG and PRINT. No bit differs.
- `compare_fmt.py`: 1,760 PRINT USING fields and 1,280 numeric constants. No difference.
- `compare_crunch.py`: 12,047 lines, comparing the bytes SAVE writes and the listing. No
  difference. Lines with an overflowing `&H` or `&O` constant are left out.
- `error.rs`: ERROR 1 to 85.
- `tests/tokenizer/*.tsv` are goldens from 3.23.
