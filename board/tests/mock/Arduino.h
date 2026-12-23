// Stands in for a board in the tests: USB is stdin and stdout, and time is counted, not waited for.
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define PROGMEM
#define PSTR(s) (s)
#define pgm_read_byte(p) (*(const char *)(p))
#define LED_BUILTIN 2
#define GW_HALT() exit(0)
enum { LOW, HIGH, INPUT = 0, OUTPUT, INPUT_PULLUP };
static unsigned long now_us;
static inline unsigned long micros() { return now_us += 7; }
static inline unsigned long millis() { return micros() / 1000; }
static inline void yield() {}
static inline void delay(unsigned long ms) { now_us += ms * 1000; }
static inline void delayMicroseconds(unsigned us) { now_us += us; }
static inline void pinMode(int p, int m) { printf("[pin %d mode %d]", p, m); }
static inline void digitalWrite(int p, int v) { printf("[pin %d = %d at %lu]", p, v, now_us / 1000); }
static inline void analogWrite(int p, int v) { printf("[pin %d ~ %d]", p, v); }
static inline int digitalRead(int p) { return p & 1; }
static inline int analogRead(int p) { return p * 100; }
static inline void tone(int p, unsigned f, unsigned long ms = 0) { printf("[tone %d %u %lu]", p, f, ms); }
static inline void noTone(int p) { printf("[no tone %d]", p); }
static struct {
  int c = -2;
  void begin(long) {}
  void write(uint8_t b) { putchar(b); }
  void flush() { fflush(stdout); }
  bool available() { if (c == -2) c = getchar(); if (c == EOF) { flush(); exit(0); } return true; }
  int read() { available(); int r = c; c = -2; return r; }
} Serial;
void setup();
void loop();
int main() { setup(); loop(); }
