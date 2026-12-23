# gwbasic

GW-BASIC for macOS in Rust, ported from Microsoft's published 1983 8086 source and checked
against the real GW-BASIC 3.23.

    cargo build --release

    target/release/gwbasic              interactive
    target/release/gwbasic prog.bas     run the program, then go interactive
    target/release/gwbasic -r prog.bas  run the program and exit (status 1 after an error)

## Status

Phase 1, the core interpreter, works: arithmetic, strings, arrays, control flow, DEF FN, error
trapping, DATA, INPUT, PRINT USING, LIST, AUTO, RENUM and so on.

Not there yet: files (LOAD and SAVE included; only ASCII programs named on the command line can be
loaded), the full-screen editor, graphics, sound and events. These stop with "Advanced Feature".
EDIT shows the line but cannot edit it.

## Tests

`cargo test` needs nothing else. `tests/sessions` holds what the real 3.23 showed for the same
input; `tools/oracle/record.sh` records it again, given DOSBox and your own copy of GWBASIC.EXE.

See `docs/decisions.md` for where the port, the source and 3.23 disagree.
