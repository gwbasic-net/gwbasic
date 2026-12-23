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
| 7 | `RANDOMIZE x` with a single or double takes the XOR of the number's two high words as the seed, so `RANDOMIZE 1` and `RANDOMIZE 1!` differ; a string is "Illegal function call" | converts to integer |
| 8 | An array too large for 64K is "Out of memory" | "Subscript out of range" (`BSERR`) |
| 12 | A CHAIN to a missing line is "Illegal function call" | "Undefined line number" |
| 13 | After loading a tokenized program the Ctrl-Z behind it counts as part of it, so SAVE writes two | `BINLOD` stops at the program's end |
| 14 | An empty name, or an unknown device such as `XYZ:`, is "Bad file number" | "Bad file name" |
| 15 | GET and PUT on a file that is not open say "Bad file mode" | "Bad file number" |
| 9 | RESUME outside a handler also switches ON ERROR off; RESUME sets ERR to 0 | neither |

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
| 10 | `DATE$=` refuses days a month does not have, as DOS does. DOSBox accepts them, so this is not checked against 3.23 | DOS function 2Bh |
| 16 | A DOS name matches a host file in any case, by its full name or cut to 8.3 characters. New files get the 8.3 name in upper case. `C:\` is the directory gwbasic was started in; drive letters are ignored | DOS |
| 17 | FILES is sorted, and leaves out names that start with a dot | order of the DOS directory |
| 18 | ASCII programs may have lines that end with LF alone, as Mac editors write them | `INCHR` expects CR |
| 19 | A POKE that destroys BASIC's own pointers can end gwbasic. The original hangs | |
| 11 | Statements that are not there yet stop with error 73, "Advanced Feature" | |
| 20 | Music runs at 3.23's speed, 3% slower than the source says: 1.5 ticks per 2.5 ms unit, rounded down, 32 ticks to a DOS clock tick. Measured with TIMER. In DOSBox the recorded sound is another 0.5% slower, taken to be the emulator's | `PLYNU3`, comment at `PPAUS2` |
| 21 | PLAY has `<` and `>`, which stay within octaves 0 to 6. From 3.23, not in the source | `PLYTAB` |
| 22 | PLAY(n) is the number of notes that have not started. In 3.23 it drifts, up to 16 too high, after foreground and background music are mixed, and can be -1. This is not copied | |
| 23 | SOUND above 20000 Hz is silent. It still takes its time | |
| 24 | The editor follows 3.23 where it differs from SCNEDT and SCNDRV: Enter goes to the next row, not past the logical line; LIST and EDIT clear the rest of their rows; EDIT after a syntax error puts the cursor where the interpreter was; ^A, ^D, ^U, ^W, ^Z and DEL (127) are shown as characters; Tab from column 8 goes to 17 | `INLIN`, `FUNTAB` |
| 25 | A line that starts with a control character such as ^Z is a "Syntax error". 3.23 takes the byte for a number constant and says "Ok" | |
| 26 | Ctrl-C and Ctrl-Break are the same key. In 3.23 the keyboard interrupt sees them first, which DOSBox's typed keys do not reach, so Break in a running program follows the source and is not checked against 3.23 | `CNTCCN` |
| 27 | After `COLOR 15,8` and similar, with a background of 8, the function keys in the last row are black on white. 3.23 shows them white on black | |

## How it was checked, all against 3.23

- `compare_mbf.py`: 6,000 random operand pairs (seeds 1 to 6) through single and double `+ - * /`, SQR, EXP, LOG,
  SIN, COS, TAN, ATN, `^`, INT, CINT, CSNG and PRINT. No bit differs.
- `compare_fmt.py`: 1,760 PRINT USING fields and 1,280 numeric constants. No difference.
- `compare_crunch.py`: 12,047 lines, comparing the bytes SAVE writes and the listing. No
  difference. Lines with an overflowing `&H` or `&O` constant are left out.
- `error.rs`: ERROR 1 to 85.
- `tests/tokenizer/*.tsv` are goldens from 3.23.
- `tests/sessions/*.in` are typed into 3.23 by `tools/oracle/record.sh`, and what it shows is kept
  in the `.out` file next to it. `cargo test` types the same into the port. The expression stack
  limit was measured this way too, with nested parentheses.
- `tests/files/*.in` are recorded the same way, with the files 3.23 left behind in `NAME.d`. The
  port has to write the same bytes, protected (`SAVE ,P`) files included.
- 1,500 damaged program files were loaded, listed, saved, renumbered and run. None crashed the port.
- `tests/screens/*.keys` are typed at the full screen by `tools/oracle/screens.py`. The port has to show the same
  characters, colors and cursor.
- Random editing: 380 sessions of about 60 keys each, 60 of them in color, with 9 copies of the screen in a
  session. 370 are the same in every cell. Of the others, 4 differ only in the foreground color of empty cells and
  4 are decision 25. Two, off by a row after editing among long lines, are not explained.
- `compare_sound.py`: two programs of 299 and 209 notes, played by 3.23 and recorded from DOSBox's
  speaker. Every note agrees in pitch, length and order, except that the recording cut off the end
  of the last one.
