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

PLAY, SOUND, BEEP, PLAY(n), LOCATE and KEY work too, with sound on macOS. Elsewhere the music only takes its time.

Not there yet: the full-screen editor, COLOR, graphics, events (ON PLAY, KEY(n)), BSAVE and BLOAD. These stop with
"Advanced Feature". EDIT shows the line but cannot edit it. At most three files can be open and
records are at most 128 bytes, as in GW-BASIC started without /F and /S.

File names work as in DOS: any case, 8.3 characters, `\` between directories. `C:\` is the
directory you start gwbasic in.

## Tests

`cargo test` needs nothing else. `tests/sessions` and `tests/files` hold what the real 3.23 showed and wrote for the
same input; `tools/oracle/record.sh` records it again, given DOSBox and your own copy of GWBASIC.EXE.

See `docs/decisions.md` for where the port, the source and 3.23 disagree.
