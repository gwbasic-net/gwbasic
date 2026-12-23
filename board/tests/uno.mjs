// Run an Uno's .hex file in avr8js and print what it sends over USB. usage: node uno.mjs FILE.hex SECONDS
// Set AVR8JS to the folder of the avr8js package.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
const a = createRequire(import.meta.url)(process.env.AVR8JS);
const program = new Uint16Array(0x4000), bytes = new Uint8Array(program.buffer);
for (const l of readFileSync(process.argv[2], "latin1").split("\n")) {
  if (l[0] !== ":" || l.slice(7, 9) !== "00") continue;
  const n = parseInt(l.slice(1, 3), 16), at = parseInt(l.slice(3, 7), 16);
  for (let i = 0; i < n; i++) bytes[at + i] = parseInt(l.slice(9 + 2 * i, 11 + 2 * i), 16);
}
const cpu = new a.CPU(program), HZ = 16e6;
new a.AVRTimer(cpu, a.timer0Config);
const port = new a.AVRIOPort(cpu, a.portBConfig), usart = new a.AVRUSART(cpu, a.usart0Config, HZ);
let out = "", lamp = null, changes = [];
usart.onByteTransmit = (b) => (out += String.fromCharCode(b));
port.addListener(() => {
  const on = port.pinState(5) === a.PinState.High;
  if (on !== lamp) changes.push(`${on ? "on" : "off"} ${Math.round(cpu.cycles / HZ * 1000)}ms`);
  lamp = on;
});
while (cpu.cycles < HZ * Number(process.argv[3])) {
  for (let i = 0; i < 100000; i++) { a.avrInstruction(cpu); cpu.tick(); }
}
process.stdout.write(out);
if (process.env.LAMP) console.log("lamp:", changes.slice(0, 7).join(", "));
