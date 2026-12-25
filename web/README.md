# gwbasic in a browser

`dist/gwbasic.html` is one file with everything in it. Double-click it, or put it on any web server. It is the same
interpreter as on the Mac, compiled to WebAssembly. The page asks the network for nothing, unless you give it the address of a program.

- **Screen:** text, SCREEN 1, 2, 7, 8 and 9 and the full-screen editor, all drawn on a canvas.
- **Sound:** BEEP, SOUND and PLAY, with the same samples as on the Mac. They start with the first key or click, as browsers want it.
- **Files:** drive C: is in the browser's storage, up to 4.5 MB. SAVE, LOAD, OPEN, FILES, MKDIR and the rest use it. "Files"
  lists it, runs programs, and copies files from and to your computer. You can also drop them on the page. A ZIP file with programs and
  the files they need gets a folder of its own. Run and Load go to the program's folder first, so that it finds its files.
- **From the web:** "Open from the web" under Files gets a .BAS or .ZIP file from its address, if the site allows that to other pages,
  as GitHub does. It is loaded and listed. It never runs by itself, and never replaces a file.
- **Keys:** as in the main README. Ctrl-V or Cmd-V pastes. Shift-Tab leaves the screen for the buttons. The browser keeps
  some keys for itself, such as Ctrl-W and Ctrl-N on Windows.

A program that you have not saved is gone when the page is closed or loaded again. Clearing the browser's data deletes
drive C:, so download what you want to keep.

Not there: COM1: and COM2: ("Device Unavailable"), SHELL ("Illegal function call") and the printer. Formulas and DEF FN
that go very deep are "Out of memory" earlier than on the Mac when CLEAR has made the stack large.

## Building

    make web

needs Rust and Node 20 or later. Binaryen's `wasm-opt` comes through npx, or from `$WASM_OPT`.

| | |
|---|---|
| `src/host.rs` | the module's calls to and from the page |
| `src/memfs.rs` | drive C: |
| `src/text.rs` | the text screen as a picture |
| `page/` | the page; `engine.js` is the other half of `host.rs`, `web.js` gets programs from the web and out of ZIP files |
| `programs/` | what is on drive C: at the first visit |
| `build.mjs` | puts it all into `dist/gwbasic.html`, which is in git so that it can be used without building it |

BASIC waits for keys, and a page must not. Binaryen's Asyncify makes the module able to stop in the middle of `sleep`,
let the page go on, and continue there. That works without the special headers that threads would need, so the page can be
opened as a file.

## Tests

`cargo test -p gwbasic-web` plays the recorded file sessions on the disk in memory. `node web/tests/recorded.mjs` runs
the finished module on what 3.23 showed and wrote in `tests/screens`, `tests/programs` and `tests/graphics`.
`node web/tests/browser.mjs chromium` (or `firefox`, `webkit`) uses the page as a person would; it needs
playwright-core.
