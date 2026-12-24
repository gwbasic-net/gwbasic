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
| 18 | ASCII programs may have lines that end with LF alone, as Mac editors write them, if there is no CR in the whole file. With a CR anywhere, a LF is part of its line, as in 3.23 | `INCHR` expects CR |
| 19 | A POKE that destroys BASIC's own pointers can end gwbasic. The original hangs | |
| 20 | Music runs at 3.23's speed, 3% slower than the source says: 1.5 ticks per 2.5 ms unit, rounded down, 32 ticks to a DOS clock tick. Measured with TIMER. In DOSBox the recorded sound is another 0.5% slower, taken to be the emulator's | `PLYNU3`, comment at `PPAUS2` |
| 21 | PLAY has `<` and `>`, which stay within octaves 0 to 6. From 3.23, not in the source | `PLYTAB` |
| 22 | PLAY(n) counts background notes as 3.23 does: a note goes when the gap behind it starts, rests count, and near the end it can be too low, even -1. After foreground and background music are mixed 3.23's number drifts up to 16 too high. That is not copied | |
| 23 | SOUND above 20000 Hz is silent. It still takes its time | |
| 24 | The editor follows 3.23 where it differs from SCNEDT and SCNDRV: Enter goes to the next row, not past the logical line; LIST and EDIT clear the rest of their rows; EDIT after a syntax error puts the cursor where the interpreter was; ^A, ^D, ^U, ^W, ^Z and DEL (127) are shown as characters; Tab from column 8 goes to 17 | `INLIN`, `FUNTAB` |
| 25 | A line that starts with a control character such as ^Z is a "Syntax error". 3.23 takes the byte for a number constant and says "Ok" | |
| 26 | Ctrl-C and Ctrl-Break are the same key. In 3.23 the keyboard interrupt sees them first, which DOSBox's typed keys do not reach, so Break in a running program follows the source and is not checked against 3.23 | `CNTCCN` |
| 27 | After `COLOR 15,8` and similar, with a background of 8, the function keys in the last row are black on white. 3.23 shows them white on black | |

| 28 | The cursor of the graphics modes is drawn by the window only. 3.23 puts it into the video memory, where a PEEK or POINT can see it | |
| 29 | The display is an EGA with 256K and a color monitor. There 3.23 refuses SCREEN 3 to 6 and 10 with "Illegal function call", and so does the port | `SCREEN` |
| 30 | A PAINT that never ends, possible with some tiles, can be stopped with Ctrl-C. 3.23 has to be reset | `PAINT` |
| 31 | The characters of the graphics modes look like the PC's, but can differ in some dots, those of SCREEN 9 most | |
| 32 | After a VIEW with a color that is too high, which is an error but changes the VIEW, a few drawings differ from 3.23 | |
| 33 | CALL, USR, INP, OUT and WAIT, but for the EGA's planes in SCREEN 7 to 9, are an "Illegal function call". Without ON ERROR a line before it says why. In 3.23 they work | |
| 34 | ENVIRON has as much room as it needs, and starts with the Mac's variables. 3.23 is soon "Out of memory" | |
| 35 | `SHELL "command"` shows the output on BASIC's screen, and the command cannot ask for input. SHELL alone gives the terminal to a shell until `exit` | |
| 36 | Num Lock and Caps Lock in the first character of KEY 15 to 20 are ignored: a terminal does not tell | |
| 37 | CLOSE sends what PRINT# has written to a port. 3.23 forgets what is still in its buffer | `COMCLS` |
| 38 | A port does not lose bytes when more than 255 wait. LOC stays at 255 then, and "Communication Buffer Overflow" never comes, nor "Device I/O Error" for a wrong parity | `CKCMER` |
| 39 | A second OPEN of the same port is "File already open", as in the source. 3.23 hung in DOSBox | `ERFAO1` |
| 40 | BASIC finds the bytes from a port in bursts, not one by one. So ON COM counts them and has one GOSUB for each, as 3.23 does on a slow line, until all are read | `POLCOM` |
| 41 | Programs from the PCjr can have the tokens of NOISE and TERM. LIST shows these names; 3.23 has none for them and shows bytes from its memory | `RESLSX` |

## Events

BINTRP.MAC, which handles them, is not in Microsoft's release. Measured on 3.23, the keys with real key presses:

- An event is looked for before each statement of a running program, not while INPUT waits, nor in an ON ERROR routine. Then it
  waits for the RESUME. The order is KEY 1 to 20, COM, PEN, STRIG, TIMER, PLAY.
- Its GOSUB stops the event until the RETURN, which switches it on again unless there was an OFF. An event in that
  time is remembered. STOP does the same, but only after an ON.
- ON TIMER(n) and TIMER ON start the time again. Otherwise it goes on in even steps, also while the routine runs.
- A trapped key does not reach INKEY$, and each press counts. F1 to F10 and the cursor keys are trapped with any of Shift, Ctrl
  and Alt, but KEY 15 to 20 only with those given. During INPUT they are ordinary keys. KEY(0) does nothing.
- ON PLAY(n) happens when PLAY(0) goes from n or more to less, for background music only.
- `ON KEY(n) GOSUB` without a line number is the same as GOSUB 0.

## Serial ports

GIOCOM.ASM is the source, without the part that talks to the chip. 3.23 was joined to a script through DOSBox's
null modem (`tools/oracle/serial.py`). It differs from the source in these:

- Lines end with CR alone, or CR and LF with BIN or LF. A line that is full gets CR and LF, with LF one more. Each CR
  in the text gets a LF with LF, but LFs in the text are never dropped. BIN counts no columns.
- An 8 bit byte cannot have parity. The defaults are E and 7, so `"COM1:9600,,8"` is a "Bad file name". So is
  a comma at the end, and a speed that is not one of 75, 110, 150, 300, 600, 1200, 1800, 2400, 4800, 9600 and 19200.
- PE is a new option.
- INPUT# and LINE INPUT# leave the LF behind a CR for the next one.
- LOF is 256 less LOC. GET and PUT take the number of bytes, at most the record's length.
- FOR APPEND opens, but every PRINT# is a "Bad file mode". FOR OUTPUT allows EOF.
- ON COM sees bytes when they come in, not that some are waiting, as the source does.
- SAVE with `,A` and LIST to a port send CR at the end of lines and then Ctrl-Z. LOAD from a port reads up to it; that and a
  program in binary were not compared.

## Graphics

3.23 has the statements of ADVGRP.ASM and GENGRP.ASM, but the routines that draw were each computer maker's, and are not
in the source. So these are measured:

- Lines are clipped to the VIEW before they are drawn: x first, rounded half away from zero, then the
  usual steps between the rounded ends. The source moves each end to the border by itself (`SCALXY`).
- An arc ends at the point that is really at that angle. The source takes the angle's share of the points around the
  circle (`CGTCNT`), a few degrees off. The line to the center is drawn once, not in each octant that has the end.
- DRAW multiplies by the aspect 213/256 (SCREEN 2: 107/256, or 256/213 the other way) and carries the fractions left
  by aspect and angle, but not those by S, from move to move, also to the next DRAW. `U;` moves 0 and `U` 1.
  Numbers wrap at 65536. `M x,y` counts from the corner of the screen, even in a VIEW.
- With VIEW SCREEN a WINDOW is spread over the whole screen, and the VIEW only cuts off.
- VIEW leaves its border or fill color for the next DRAW.
- PAINT with a tile: more than 64 bytes, none, or all equal to the background is an "Illegal function call". A start on
  the screen but outside the VIEW paints nothing. Too many open ends are "Out of memory" as in the source.
- COLOR in SCREEN 1 takes the palette as odd or even. SCREEN 1 starts with the bright one, and COLOR sets the dark.
- CLS 0, 1 and 2 clear everything, the VIEW, and the text rows.
- WIDTH 80 in SCREEN 1 goes to SCREEN 2, and WIDTH 40 in SCREEN 2 to SCREEN 1.

SCREEN 7, 8 and 9 came with the EGA, after the source. Measured on 3.23:

- The aspect is 213/256 in SCREEN 7, 107/256 in 8 and 187/256 in 9. Tiles have a byte for each of the 4 planes of a
  row, blue first, may be longer than 64 bytes, and a PAINT from outside the screen is no error. GET has the planes of
  a row one after the other, and counts a point as one bit in the first word.
- COLOR's foreground is 1 to 15, for text and for drawing, and stays over CLEAR and SCREEN with the same mode. The
  background is the palette's color 0: up to 15, and 63 in SCREEN 9. SCREEN always sets the palette back.
- SCREEN without pages keeps the active one, and shows it if the mode changes. If the new mode does not have it, or in
  SCREEN 1 and 2 any but 0, that is an "Illegal function call".
- WIDTH goes from 7 to 8 and back, and from 9 to SCREEN 1. It starts at page 0. 3.23 goes on drawing where the old page
  was, which can be a page that is not seen.
- The function keys in the last row are white, whatever COLOR says.
- `ega-*` in `tests/graphics` and `tests/programs` have these. Of 540 random pictures, 534 were the same in every
  plane, and all of 90 tiled ones. The others have a few points of an arc, a turned DRAW or a clipped line elsewhere.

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
- `tests/files/protect.in`: what a protected program refuses. As in 3.23, loading a file that holds only FFh and a
  Ctrl-Z makes the program in memory listable again: `OPEN "O",1,"UN.BAS":PRINT#1,CHR$(255);:CLOSE`, then `LOAD` the
  program and `LOAD "UN"`. PRODIR's checks (POKE, PEEK, CALL, USR, BSAVE and BLOAD in direct mode) come from there too.
- 1,500 damaged program files were loaded, listed, saved, renumbered and run. None crashed the port.
- `tests/screens/*.keys` are typed at the full screen by `tools/oracle/screens.py`. The port has to show the same
  characters, colors and cursor.
- Random editing: 380 sessions of about 60 keys each, 60 of them in color, with 9 copies of the screen in a
  session. 370 are the same in every cell. Of the others, 4 differ only in the foreground color of empty cells and
  4 are decision 25. Two, off by a row after editing among long lines, are not explained.
- `compare_sound.py`: two programs of 299 and 209 notes, played by 3.23 and recorded from DOSBox's
  speaker. Every note agrees in pitch, length and order, except that the recording cut off the end
  of the last one.
- `tests/graphics/*.bas` are drawn by both. `programs.py` keeps what 3.23 wrote and the CRC-32 of its video memory, which
  the port has to match. Most of them are random pictures. In 720 further ones, 710 are the same in every dot,
  coordinate and error. The others are decision 32, half a dot of rounding in long DRAW strings, or a few dots
  in one tile painted over another.
- The window was opened in an X server, with keys typed into it. The macOS side of it is only compiled here.
- `tests/events` has 25 programs with ON TIMER and ON PLAY, `tests/keys` 4 with ON KEY. The times agree within a tick of the clock.
- All 105 games of "BASIC Computer Games" and their variants were played with 25 random answers each. 101 show the same. Of the others,
  `poetry` never ends, two stop with the same Syntax error, and `rocket` has an empty line less in the test's plain
  console, not on the full screen. 47 of them are in `tests/games`.
- 1,959 different programs from public collections, most of them not in this repo because of their licenses, were loaded and saved
  in both. 1,949 give the same files, byte for byte. The others are 3 with LF alone (18) and 7 with NOISE (41).
