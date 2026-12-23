# gwbasic

GW-BASIC for macOS in Rust, ported from Microsoft's published 1983 8086 source and checked
against the real GW-BASIC 3.23.

    cargo build --release

    target/release/gwbasic              interactive
    target/release/gwbasic prog.bas     run the program, then go interactive
    target/release/gwbasic -r prog.bas  run the program and exit (status 1 after an error)

## Status

Working: the core interpreter (phase 1) and files (phase 2): OPEN in all modes and both spellings,
sequential and random files, FIELD, LSET, RSET, LOAD, SAVE (tokenized, `,A` and `,P`), MERGE, CHAIN,
COMMON, FILES, KILL, NAME, MKDIR, CHDIR and RMDIR.

The text screen (phase 3): the full-screen editor, COLOR, LOCATE, CLS, WIDTH 40 and 80, SCREEN 0 with its
pages, SCREEN(row, column), KEY and the function keys, INKEY$, CSRLIN and POS.

PLAY, SOUND, BEEP and PLAY(n), with sound on macOS. Elsewhere the music only takes its time.

Graphics (phase 4): SCREEN 1 and 2 with PSET, PRESET, LINE, CIRCLE, PAINT (with tiles), DRAW, GET, PUT, VIEW, WINDOW, POINT,
PMAP, PALETTE and COLOR, in a window of their own. BSAVE, BLOAD, PEEK and POKE reach the screen's memory.

Not there yet: events (ON PLAY, ON TIMER, KEY(n)) and the hardware statements. These stop with
"Advanced Feature". At most three files can be open and
records are at most 128 bytes, as in GW-BASIC started without /F and /S.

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

SCREEN 1 and SCREEN 2 open a window. The keys you type there go to the program, and so do those typed in the terminal.
SCREEN 0 closes it. Closing it yourself is the same as Ctrl-C. A program run with `-r` takes the window with it when it ends, so let it
wait for a key: `A$=INPUT$(1)`.

`cargo build --release --no-default-features` leaves the window out. Then, and over ssh, the terminal shows the text only,
but programs run and can still save their pictures with BSAVE.

If the input or output is a pipe or a file, gwbasic reads and writes plain lines instead.

## Tests

`cargo test` needs nothing else. `tests/sessions`, `tests/files`, `tests/screens` and `tests/graphics` hold what the real 3.23 showed and wrote for the
same input; `tools/oracle/record.sh`, `screens.py` and `graphics.py` record it again, given DOSBox and your own copy of GWBASIC.EXE.

See `docs/decisions.md` for where the port, the source and 3.23 disagree.
