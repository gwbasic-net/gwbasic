# gwbasic

GW-BASIC for macOS in Rust, ported from Microsoft's published 1983 8086 source and checked
against the real GW-BASIC 3.23.

Try it in your browser: https://gwbasic.net

    cargo build --release

    target/release/gwbasic              interactive
    target/release/gwbasic prog.bas     run the program, then go interactive
    target/release/gwbasic -r prog.bas  run the program and exit (status 1 after an error)

`make universal` builds one binary for Apple silicon and Intel, `make install` puts gwbasic into `/usr/local/bin`. You need
Rust (https://rustup.rs) and Apple's command line tools (`xcode-select --install`).

## Status

All statements and functions of GW-BASIC 3.23 are there, with these limits. "Done" means that it was compared with
3.23.

| Statements and functions | |
|---|---|
| Numbers in Microsoft's binary format, strings, arrays, all operators and functions, DEF FN, PRINT USING, RND | done |
| FOR, WHILE, IF, GOTO, GOSUB, ON, DATA, ON ERROR, RESUME, ERROR, ERR, ERL, SWAP, ERASE, CLEAR, RANDOMIZE | done |
| LIST, LLIST, EDIT, AUTO, RENUM, DELETE, NEW, RUN, CONT, STOP, TRON, TROFF | done |
| LOAD, SAVE (also `,A` and `,P`), MERGE, CHAIN, COMMON, OPEN, CLOSE, RESET, INPUT#, PRINT#, WRITE#, FIELD, GET, PUT, LSET, RSET, EOF, LOC, LOF, FILES, KILL, NAME, MKDIR, CHDIR, RMDIR | done; at most 3 files with records up to 128 bytes, as without /F and /S |
| CLS, COLOR, LOCATE, WIDTH, SCREEN 0 with its pages, PCOPY, VIEW PRINT, KEY, INKEY$, INPUT$, CSRLIN, POS, SCREEN(row,column) | done |
| SCREEN 1, 2, 7, 8 and 9, PSET, PRESET, LINE, CIRCLE, PAINT, DRAW, GET, PUT, VIEW, WINDOW, POINT, PMAP, PALETTE | done, in a window |
| SCREEN 3 to 6 and 10 | "Illegal function call", as in 3.23 on an EGA with a color monitor |
| BEEP, SOUND, PLAY, PLAY(n) | done; the sound is for macOS |
| ON KEY, ON TIMER, ON PLAY, with ON, OFF and STOP | done |
| DATE$, TIME$, TIMER | done; setting them does not change the Mac's clock |
| PEEK, POKE, DEF SEG, BSAVE, BLOAD, VARPTR | done for the addresses below |
| ENVIRON, ENVIRON$, SHELL | done; SHELL runs the Mac's commands, not those of DOS |
| LPRINT, LLIST, "LPT1:" | partial: accepted, but nothing is printed |
| PEN, STICK, STRIG, MOTOR, ERDEV, EXTERR, LCOPY, and ON PEN, ON STRIG | accepted; there is no such device, so the values are those of a PC without one, and the events never come |
| IOCTL, LOCK, UNLOCK | the same errors as in 3.23 without such a device and without SHARE |
| OPEN "COM1:" and "COM2:", COM(n) and ON COM(n) | done, for the device given with `-com1` or `-com2`; see Serial ports |
| CALL, USR, INP, OUT, WAIT | not supported: "Illegal function call", after a line that says why. INP and OUT know the two EGA registers below |

### Memory

| Address | |
|---|---|
| no DEF SEG, or segment &H1000 | BASIC's 64K, with the program, variables and strings; the places of BASIC's own data are not those of 3.23 |
| &HB800:0 to &H3FFF | the screen: characters and colors with their pages, or the CGA's picture |
| &HA000:0 to &HFFFF | the pages of SCREEN 7 to 9, one plane at a time. `OUT &H3CE,4:OUT &H3CF,n` chooses the plane that PEEK and BSAVE read, 0 to 3, and `OUT &H3C4,2:OUT &H3C5,n` those that POKE and BLOAD write: 1, 2, 4 and 8, added up |
| 0:&H410, &H413 | equipment, 640K of memory |
| 0:&H41A, &H41C, &H41E to &H43D | the keyboard buffer: its start, its end, the keys. `POKE 1050,PEEK(1052)` empties it, and POKEs can put keys in |
| 0:&H449, &H44A | screen mode, columns |
| 0:&H450, &H451 | cursor column and row |
| 0:&H44C | bytes of a page |
| 0:&H462, &H463 | visible page, port of the display |
| 0:&H484, &H485 | the last row, from 0, and the height of a character |
| 0:&H46C to &H46F | the timer, 18.2 ticks a second since midnight |
| &HF000:&HFFFE | 252, an AT |

The rest of the memory reads as 0, and a POKE there does nothing. &H40:n is the same as 0:&H400+n.

### Known differences

The important ones; `docs/decisions.md` has all.

- A program runs as fast as the Mac can. Loops that only wait are over at once: use TIMER, SOUND or PLAY to wait.
- Characters above 127 can look a little different in the graphics modes.
- Ctrl-Break is Ctrl-C.

File names work as in DOS: any case, 8.3 characters, `\` between directories. `C:\` is the
directory you start gwbasic in.

## The screen

In a terminal window of at least 80 by 25 characters gwbasic takes the whole screen, as the original does. Move to
any line with the cursor keys, change it, and press Enter.

| Key | Does |
|---|---|
| Insert, Ctrl-R | insert or overwrite |
| Delete, Backspace | delete the character at, or before, the cursor |
| Home, Ctrl-L (Ctrl-Home) | to the first row; clear the screen |
| End, Ctrl-N | to the end of the line |
| Ctrl-E (Ctrl-End) | clear to the end of the line |
| Ctrl-B, Ctrl-F (Ctrl-Left, Ctrl-Right) | previous, next word |
| Esc | clear the line |
| Ctrl-C | Break |
| F1 to F10 | LIST, RUN, LOAD", SAVE", CONT, ,"LPT1:", TRON, TROFF, KEY, SCREEN 0,0,0 |
| Alt with a letter | a keyword: A AUTO, B BSAVE, C COLOR, D DELETE, E ELSE, F FOR, G GOTO, H HEX$, I INPUT, K KEY, L LOCATE, M MOTOR, N NEXT, O OPEN, P PRINT, R RUN, S SCREEN, T THEN, U USING, V VAL, W WIDTH, X XOR |

macOS keeps some of these for itself. On a MacBook hold fn for F1 to F10. In Terminal, switch on "Use Option as Meta
key" in the profile's keyboard settings for the Alt keys. SYSTEM leaves gwbasic.

## Graphics

The graphics modes open a window:

| | points | colors | pages |
|---|---|---|---|
| SCREEN 1 | 320 x 200 | 4 of 16 | 1 |
| SCREEN 2 | 640 x 200 | 2 of 16 | 1 |
| SCREEN 7 | 320 x 200 | 16 | 8 |
| SCREEN 8 | 640 x 200 | 16 | 4 |
| SCREEN 9 | 640 x 350 | 16 of 64 | 2 |

 The keys you type there go to the program, and so do those typed in the terminal.
SCREEN 0 closes it. Closing it yourself is the same as Ctrl-C. A program run with `-r` takes the window with it when it ends, so let it
wait for a key: `A$=INPUT$(1)`.

`cargo build --release --no-default-features` leaves the window out. Then, and over ssh, the terminal shows the text only,
but programs run and can still save their pictures with BSAVE.

If the input or output is a pipe or a file, gwbasic reads and writes plain lines instead.

## Serial ports

COM1: and COM2: are the Mac's serial devices, which you name when you start gwbasic. Without that,
OPEN is a "Device Unavailable". `ls /dev/cu.*` shows the devices:

    gwbasic -com1 /dev/cu.usbserial-1410 terminal.bas

    10 OPEN "COM1:9600,N,8,1" AS #1
    20 IF LOC(1)>0 THEN PRINT INPUT$(LOC(1),#1);
    30 A$=INKEY$: IF A$<>"" THEN PRINT #1,A$;
    40 GOTO 20

Speed (75 to 19200), parity (N, E, O, M, S), data and stop bits, and RS, CS, DS, CD, LF, BIN, ASC and PE are as in
GW-BASIC. As there, OPEN fails with "Device Timeout" when the other end does not raise CTS and DSR. For a cable with
only three wires, add `,CS,DS`: `OPEN "COM1:9600,N,8,1,CS,DS" AS #1`.

## In a browser

`web/dist/gwbasic.html` is all of this in one page: open the file, there is no server and nothing to install. See
[web/README.md](web/README.md).

## Programs for ESP8266, ESP32 and Arduino

`board/` has a tool that puts a GW-BASIC program on a board, where it runs without the computer. See [board/README.md](board/README.md).

## Tests

`cargo test` needs nothing else. `tests/sessions`, `tests/files`, `tests/screens`, `tests/graphics`, `tests/events`, `tests/keys`, `tests/serial` and `tests/programs` hold what the real 3.23 showed and wrote for the
same input; `tools/oracle/record.sh`, `screens.py`, `programs.py` and `serial.py` record it again, given DOSBox and your own copy of GWBASIC.EXE.

`tests/games` has 47 of the "BASIC Computer Games", played with random answers in both.

Every program in `tests` is also loaded, listed and saved, and has to give the files 3.23 wrote (`tests/listing/3.23.tsv`, from
`tools/oracle/listing.py`).

See `docs/decisions.md` for where the port, the source and 3.23 disagree.

## License

MIT, see [LICENSE](LICENSE). [NOTICE](NOTICE) has the terms of what it is made from: Microsoft's GW-BASIC source, the
fonts, and the programs used as tests. This is a tribute, not a product of Microsoft, and has no connection with it.
