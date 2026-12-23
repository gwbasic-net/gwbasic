# gwbasic-board

Write a program in GW-BASIC, and run it on an ESP8266, ESP32 or Arduino, without the computer. The tool
turns the program into C++, and Arduino's own `arduino-cli` makes the binary and puts it on the board.

    brew install arduino-cli                             # once
    cargo build --release                                # in the main folder
    target/release/gwbasic-board setup --board esp8266   # once, a large download
    target/release/gwbasic-board run board/examples/blink.bas --board esp8266

`run` uploads and then shows what the program prints; Ctrl-C ends that, and the program goes on. The others are
`upload`, `build`, `monitor`, `cpp` (shows the C++) and `boards` (lists the boards). With more than one USB device,
add `--port /dev/cu.usbserial-1410`.

## Commands for the board

| | |
|---|---|
| `PINMODE pin,OUTPUT` / `INPUT` / `PULLUP` | what a pin is for |
| `DIGITALWRITE pin,value` | 0 is off, anything else is on |
| `ANALOGWRITE pin,value` | brightness or speed, 0 to 255 |
| `DIGITALREAD(pin)`, `ANALOGREAD(pin)` | read a pin |
| `DELAY ms`, `DELAYMICROS us` | wait |
| `TONE pin,frequency[,ms]`, `NOTONE pin` | sound |
| `MILLIS`, `MICROS`, `TIMER` | time since the start |
| `LED`, `HIGH`, `LOW` | the pin of the board's lamp, 1 and 0 |

Pins are the chip's numbers. On a NodeMCU or D1 mini these differ from the print on the board:

| D0 | D1 | D2 | D3 | D4 | D5 | D6 | D7 | D8 |
|---|---|---|---|---|---|---|---|---|
| 16 | 5 | 4 | 0 | 2 (lamp, on with LOW) | 14 | 12 | 13 | 15 |

D3, D4 and D8 also decide how the ESP8266 starts, so take the others for buttons.

## What works

IF, FOR, WHILE, GOTO, GOSUB, ON, READ/DATA, DIM, DEF FN, SWAP, PRINT, INPUT, LINE INPUT, INKEY$ (over USB), all
arithmetic, and the string and number functions. DIM needs plain numbers. CLS, COLOR, LOCATE, KEY, WIDTH and CLEAR are
left out with a note. Graphics, files, PLAY, PRINT USING, ON ERROR, PEEK and POKE give an error with the line number.
The commands for the board work only here, not in `gwbasic`.

Numbers print as in GW-BASIC, but the last digit can differ, because boards calculate in another format. An Uno has no
double precision, and only 2 KB of memory. DEFINT makes programs smaller and faster.

## Tests

`cargo test -p gwbasic-board` compiles `tests/programs` with the computer's C++ compiler and a stand-in for
the board. The `.out` files are what `gwbasic` prints, except `input` and `pins`, which were checked by hand. `tests/uno.mjs` runs a
real binary for the Uno in the simulator avr8js. No real board has been tried yet.
