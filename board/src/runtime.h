// What a compiled BASIC program needs on the board. Everything here starts with gw_.
#include <Arduino.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#ifndef LED_BUILTIN
#define LED_BUILTIN 2
#endif
#ifdef __AVR__
#define GW_FORS 8
#define GW_SUBS 10
#define GW_LINE 81
#else
#include <stdio.h>
#define GW_FORS 32
#define GW_SUBS 64
#define GW_LINE 256
#endif
#ifndef GW_HALT
#define GW_HALT() for (;;) delay(1000)
#endif

static uint16_t gw_ln, gw_pc, gw_col;

static void gw_ch(char c) {
  Serial.write((uint8_t)c);
  if (c == 13 || c == 10) gw_col = 0;
  else gw_col++;
}
static void gw_nl() { gw_ch(13); gw_ch(10); }
// Text in flash
static void gw_prl(const char *p, uint8_t n) { while (n--) gw_ch(pgm_read_byte(p++)); }
#define GW_SAY(s) gw_prl(PSTR(s), sizeof(s) - 1)

static void gw_int(uint16_t n) {
  char b[6]; uint8_t i = 0;
  do b[i++] = '0' + n % 10; while (n /= 10);
  while (i) gw_ch(b[--i]);
}
static void gw_end() { Serial.flush(); GW_HALT(); }
static void gw_fail(const char *p, uint8_t n) {
  if (gw_col) gw_nl();
  gw_prl(p, n); GW_SAY(" in "); gw_int(gw_ln); gw_nl();
  gw_end();
}
#define GW_FAIL(s) gw_fail(PSTR(s), sizeof(s) - 1)

// Lets the chip do its own work, or an ESP restarts itself.
static inline void gw_tick() { yield(); }

// Strings of up to 255 characters
struct Str {
  char *p; uint8_t n;
  Str() : p(0), n(0) {}
  Str(const Str &o) : p(0), n(0) { memcpy(room(o.n), o.p, o.n); }
  Str(Str &&o) : p(o.p), n(o.n) { o.p = 0; o.n = 0; }
  ~Str() { free(p); }
  Str &operator=(Str &&o) {
    char *q = p; p = o.p; o.p = q;
    uint8_t m = n; n = o.n; o.n = m;
    return *this;
  }
  Str &operator=(const Str &o) { Str t(o); return *this = (Str &&)t; }
  char *room(unsigned len) {
    if (len > 255) GW_FAIL("String too long");
    free(p); p = 0; n = len;
    p = (char *)malloc(len ? len : 1);
    if (!p) GW_FAIL("Out of string space");
    return p;
  }
};
static Str gw_lit(const char *p, uint8_t n) {
  Str s; char *q = s.room(n);
  while (n--) *q++ = pgm_read_byte(p++);
  return s;
}
static Str gw_sub(const Str &a, unsigned from, unsigned len) {
  Str s;
  if (from > a.n) from = a.n;
  if (len > a.n - from) len = a.n - from;
  memcpy(s.room(len), a.p + from, len);
  return s;
}
static Str gw_cat(const Str &a, const Str &b) {
  Str s; char *q = s.room((unsigned)a.n + b.n);
  if (a.n) memcpy(q, a.p, a.n);
  if (b.n) memcpy(q + a.n, b.p, b.n);
  return s;
}
static int16_t gw_cmp(const Str &a, const Str &b) {
  uint8_t m = a.n < b.n ? a.n : b.n;
  int c = m ? memcmp(a.p, b.p, m) : 0;
  return c ? (c < 0 ? -1 : 1) : a.n < b.n ? -1 : a.n > b.n;
}

// Numbers
static int16_t gw_i(int16_t v) { return v; }
static int16_t gw_i(int32_t v) {
  if (v < -32768 || v > 32767) GW_FAIL("Overflow");
  return v;
}
static int16_t gw_i(float v) {
  if (!(v > -32768.5f && v < 32767.5f)) GW_FAIL("Overflow");
  return (int16_t)(v < 0 ? ceilf(v - .5f) : floorf(v + .5f));
}
static int16_t gw_i(double v) {
  if (!(v > -32768.5 && v < 32767.5)) GW_FAIL("Overflow");
  return (int16_t)(v < 0 ? ceil(v - .5) : floor(v + .5));
}
template <class T> static uint32_t gw_u(T v) {
  if (v < 0) GW_FAIL("Illegal function call");
  return (uint32_t)v;
}
static uint8_t gw_b(int16_t v) {
  if (v < 0 || v > 255) GW_FAIL("Illegal function call");
  return v;
}
static uint8_t gw_b1(int16_t v) { if (!v) GW_FAIL("Illegal function call"); return gw_b(v); }
template <class T> static T gw_div(T a, T b) {
  if (b == 0) {
    if (gw_col) gw_nl();
    GW_SAY("Division by zero"); gw_nl();
    return a < 0 ? (T)-1.701412e38f : (T)1.701412e38f;
  }
  return a / b;
}
static int16_t gw_idiv(int16_t a, int16_t b) { if (!b) { gw_div(1.f, 0.f); return a < 0 ? -32767 - 1 : 32767; } return gw_i((int32_t)a / b); }
static int16_t gw_mod(int16_t a, int16_t b) { if (!b) { gw_div(1.f, 0.f); return a; } return (int32_t)a % b; }
static float gw_pow(float a, float b) {
  if (a < 0 && b != floorf(b)) GW_FAIL("Illegal function call");
  if (a == 0 && b < 0) return gw_div(1.f, 0.f);
  // Small whole powers exactly
  if (b == floorf(b) && b >= 0 && b < 32) { float r = 1; for (uint8_t i = b; i; i--) r *= a; return r; }
  return powf(a, b);
}
static float gw_sqr(float v) { if (v < 0) GW_FAIL("Illegal function call"); return sqrtf(v); }
static float gw_log(float v) { if (v <= 0) GW_FAIL("Illegal function call"); return logf(v); }
template <class T> static int16_t gw_sgn(T v) { return v < 0 ? -1 : v > 0; }

// The numbers of 3.23
static uint32_t gw_seed = 0x4FC752UL;
static float gw_rnd(float v) {
  if (v < 0) { union { float f; uint32_t u; } x; x.f = v; gw_seed = x.u & 0xFFFFFF; }
  if (v != 0) gw_seed = (gw_seed * 214013UL + 2531011UL) & 0xFFFFFF;
  return gw_seed / 16777216.f;
}
static void gw_randomize(float v) {
  union { float f; uint32_t u; } x; x.f = v;
  gw_seed = ((x.u ^ x.u >> 13) * 2654435761UL >> 8) & 0xFFFFFF;
}
static uint16_t gw_ix(int16_t i, uint16_t n, uint8_t base) {
  if (i < base || (uint16_t)i >= n) GW_FAIL("Subscript out of range");
  return i;
}

// A number as PRINT shows it, without the blank behind. Returns the length.
static uint8_t gw_digits(char *o, bool neg, const char *e, uint8_t width, char mark) {
  // e is d.ddddde+xx
  char d[17]; uint8_t n = 0;
  while (*e != 'e' && *e) { if (*e != '.') d[n++] = *e; e++; }
  int x = atoi(e + 1);
  while (n > 1 && d[n - 1] == '0') n--;
  char *s = o;
  *o++ = neg ? '-' : ' ';
  if (n == 1 && d[0] == '0') { *o++ = '0'; return o - s; }
  if (x >= 0 && x < width) {
    for (uint8_t i = 0; i < n || i <= x; i++) {
      if (i == x + 1) *o++ = '.';
      *o++ = i < n ? d[i] : '0';
    }
  } else if (x < 0 && n - x - 1 <= width) {
    *o++ = '.';
    for (int i = -x - 1; i > 0; i--) *o++ = '0';
    for (uint8_t i = 0; i < n; i++) *o++ = d[i];
  } else {
    *o++ = d[0];
    if (n > 1) *o++ = '.';
    for (uint8_t i = 1; i < n; i++) *o++ = d[i];
    *o++ = mark; *o++ = x < 0 ? '-' : '+';
    if (x < 0) x = -x;
    if (x > 99) { *o++ = '0' + x / 100; x %= 100; }
    *o++ = '0' + x / 10; *o++ = '0' + x % 10;
  }
  return o - s;
}
static uint8_t gw_text(char *o, float v) {
  char b[20]; float a = fabsf(v);
  if (!(a < 1.701412e38f)) a = 1.701412e38f;
#ifdef __AVR__
  dtostre(a, b, 6, 0);
#else
  snprintf(b, sizeof b, "%.6e", (double)a);
#endif
  return gw_digits(o, v < 0, b, 7, 'E');
}
static uint8_t gw_text(char *o, double v) {
#ifdef __AVR__
  return gw_text(o, (float)v);
#else
  char b[30];
  snprintf(b, sizeof b, "%.15e", fabs(v));
  return gw_digits(o, v < 0, b, 16, 'D');
#endif
}
static uint8_t gw_text(char *o, int32_t v) {
  if (v < -9999999L || v > 9999999L) return gw_text(o, (float)v);
  char b[8]; uint8_t i = 0, n = 0;
  uint32_t u = v < 0 ? -v : v;
  do b[i++] = '0' + u % 10; while (u /= 10);
  o[n++] = v < 0 ? '-' : ' ';
  while (i) o[n++] = b[--i];
  return n;
}
static uint8_t gw_text(char *o, int16_t v) { return gw_text(o, (int32_t)v); }

template <class T> static void gw_pr(T v) {
  char b[28]; uint8_t n = gw_text(b, v);
  for (uint8_t i = 0; i < n; i++) gw_ch(b[i]);
  gw_ch(' ');
}
static void gw_pr(const Str &s) { for (uint8_t i = 0; i < s.n; i++) gw_ch(s.p[i]); }
static void gw_zone() { do gw_ch(' '); while (gw_col % 14); }
static void gw_spc(int16_t n) { while (n-- > 0) gw_ch(' '); }
static void gw_tab(int16_t n) { if (n < 1) n = 1; if ((int)gw_col > n - 1) gw_nl(); while ((int)gw_col < n - 1) gw_ch(' '); }

// String functions
template <class T> static Str gw_str(T v) { char b[28]; uint8_t n = gw_text(b, v); Str s; memcpy(s.room(n), b, n); return s; }
static Str gw_chr(int16_t c) { Str s; *s.room(1) = gw_b(c); return s; }
static int16_t gw_asc(const Str &s) { if (!s.n) GW_FAIL("Illegal function call"); return (uint8_t)s.p[0]; }
static Str gw_fill(int16_t n, int16_t c) { Str s; memset(s.room(gw_b(n)), gw_b(c), n); return s; }
static Str gw_fill(int16_t n, const Str &c) { return gw_fill(n, gw_asc(c)); }
static Str gw_left(const Str &s, int16_t n) { return gw_sub(s, 0, gw_b(n)); }
static Str gw_right(const Str &s, int16_t n) { n = gw_b(n); return gw_sub(s, n < s.n ? s.n - n : 0, n); }
static Str gw_mid(const Str &s, int16_t f, int16_t n) { return gw_sub(s, gw_b1(f) - 1, gw_b(n)); }
static void gw_midset(Str &s, int16_t f, int16_t n, const Str &v) {
  if (gw_b1(f) > s.n) GW_FAIL("Illegal function call");
  for (uint8_t i = 0; i < gw_b(n) && i < v.n && f - 1 + i < s.n; i++) s.p[f - 1 + i] = v.p[i];
}
static int16_t gw_instr(int16_t f, const Str &a, const Str &b) {
  gw_b1(f);
  if (!a.n || f > a.n) return 0;
  for (int i = f - 1; i + b.n <= a.n; i++) if (!b.n || !memcmp(a.p + i, b.p, b.n)) return i + 1;
  return 0;
}
static Str gw_base(float v, uint8_t shift) {
  if (!(v > -32769.f && v < 65536.f)) GW_FAIL("Overflow");
  uint16_t u = (uint16_t)(int32_t)(v < 0 ? v - .5f : v + .5f);
  char b[6]; uint8_t i = 6;
  do { uint8_t d = u & ((1 << shift) - 1); b[--i] = d < 10 ? '0' + d : 'A' + d - 10; } while (u >>= shift);
  Str s; memcpy(s.room(6 - i), b + i, 6 - i); return s;
}
// The number at the start of a text. `all`: false if there is anything else.
static double gw_val(const char *p, uint8_t n, bool *all) {
  char b[32]; uint8_t k = 0; bool e = false, dot = false, digit = false, ok = true;
  for (uint8_t i = 0; i < n; i++) {
    char c = p[i];
    if (c == ' ' || c == 9 || c == 10) continue;
    if (c >= 'a' && c <= 'z') c -= 32;
    if (c == 'D') c = 'E';
    if (c >= '0' && c <= '9') digit = true;
    else if ((c == '+' || c == '-') && (!k || b[k - 1] == 'E')) ;
    else if (c == '.' && !dot && !e) dot = true;
    else if (c == 'E' && digit && !e) e = true;
    else { ok = false; break; }
    if (k < sizeof b - 1) b[k++] = c;
  }
  b[k] = 0;
  if (all) *all = ok;
  return atof(b);
}
static double gw_val(const Str &s) {
  if (s.n > 1 && s.p[0] == '&') {
    uint16_t v = 0; bool h = (s.p[1] | 32) == 'h';
    for (uint8_t i = h || (s.p[1] | 32) == 'o' ? 2 : 1; i < s.n; i++) {
      char c = s.p[i]; if (c >= 'a') c -= 32;
      int d = c >= '0' && c <= '9' ? c - '0' : c >= 'A' && c <= 'F' ? c - 55 : 99;
      if (d >= (h ? 16 : 8)) break;
      v = v * (h ? 16 : 8) + d;
    }
    return (int16_t)v;
  }
  return gw_val(s.p, s.n, 0);
}

// GOSUB and FOR
static struct { uint16_t pc; uint8_t fors; } gw_subs[GW_SUBS];
static struct { void *var; float to, step; uint16_t pc; uint8_t type; } gw_fors[GW_FORS];
static uint8_t gw_ns, gw_nf;
static uint8_t gw_floor() { return gw_ns ? gw_subs[gw_ns - 1].fors : 0; }
static void gw_push(uint16_t pc) {
  if (gw_ns == GW_SUBS) GW_FAIL("Out of memory");
  gw_subs[gw_ns].pc = pc; gw_subs[gw_ns++].fors = gw_nf;
}
static void gw_pop() {
  if (!gw_ns) GW_FAIL("RETURN without GOSUB");
  gw_nf = gw_subs[--gw_ns].fors; gw_pc = gw_subs[gw_ns].pc;
}
static bool gw_past(float v, float to, float step) { return step < 0 ? v < to : step > 0 && v > to; }
// False if the loop is not to run at all.
static bool gw_for(void *var, uint8_t type, float to, float step, uint16_t pc) {
  float v = type ? *(float *)var : *(int16_t *)var;
  for (uint8_t i = gw_floor(); i < gw_nf; i++) if (gw_fors[i].var == var) gw_nf = i;
  if (gw_past(v, to, step)) return false;
  if (gw_nf == GW_FORS) GW_FAIL("Out of memory");
  gw_fors[gw_nf].var = var; gw_fors[gw_nf].type = type; gw_fors[gw_nf].to = to;
  gw_fors[gw_nf].step = step; gw_fors[gw_nf++].pc = pc;
  return true;
}
// True to go round again, from gw_pc.
static bool gw_next(void *var) {
  gw_tick();
  uint8_t i = gw_nf, low = gw_floor();
  if (var) while (i > low && gw_fors[i - 1].var != var) i--;
  if (i <= low) GW_FAIL("NEXT without FOR");
  gw_nf = i--;
  float v;
  if (gw_fors[i].type) v = *(float *)gw_fors[i].var += gw_fors[i].step;
  else v = *(int16_t *)gw_fors[i].var = gw_i((int32_t)*(int16_t *)gw_fors[i].var + gw_i(gw_fors[i].step));
  if (gw_past(v, gw_fors[i].to, gw_fors[i].step)) { gw_nf = i; return false; }
  gw_pc = gw_fors[i].pc;
  return true;
}

// INPUT: a line from USB, and its parts between commas
static char gw_line[GW_LINE]; static uint8_t gw_len, gw_at;
static int gw_key() { while (!Serial.available()) { gw_tick(); delay(1); } return Serial.read(); }
static void gw_readline() {
  static bool cr = false;
  gw_len = gw_at = 0;
  for (;;) {
    int c = gw_key();
    if (c == 10 && cr && !gw_len) { cr = false; continue; }
    cr = c == 13;
    if (c == 13 || c == 10) break;
    if (c == 8 || c == 127) { if (gw_len) gw_len--; }
    else if (gw_len < GW_LINE - 1) gw_line[gw_len++] = c;
  }
  gw_col = 0;
}
static Str gw_part() {
  while (gw_at < gw_len && gw_line[gw_at] == ' ') gw_at++;
  uint8_t a = gw_at, z; char q = ',';
  if (a < gw_len && gw_line[a] == '"') { q = '"'; a++; gw_at++; }
  while (gw_at < gw_len && gw_line[gw_at] != q) gw_at++;
  z = gw_at;
  if (q == '"') { while (gw_at < gw_len && gw_line[gw_at] != ',') gw_at++; }
  else while (z > a && gw_line[z - 1] == ' ') z--;
  if (gw_at < gw_len) gw_at++;
  Str s; memcpy(s.room(z - a), gw_line + a, z - a); return s;
}
// Does the line fit the variables? types has n or s for each.
static bool gw_fits(const char *types, uint8_t n) {
  uint8_t commas = 0; bool quoted = false, ok = true;
  for (uint8_t i = 0; i < gw_len; i++) {
    if (gw_line[i] == '"') quoted = !quoted;
    if (gw_line[i] == ',' && !quoted) commas++;
  }
  if (commas != n - 1) ok = false;
  for (uint8_t i = 0; ok && i < n; i++) {
    Str s = gw_part();
    if (pgm_read_byte(types + i) == 'n') gw_val(s.p, s.n, &ok);
  }
  gw_at = 0;
  if (!ok) { GW_SAY("?Redo from start"); gw_nl(); }
  return ok;
}
static Str gw_whole() { Str s; memcpy(s.room(gw_len), gw_line, gw_len); return s; }
static Str gw_inkey() { gw_tick(); Str s; if (Serial.available()) *s.room(1) = Serial.read(); return s; }
static Str gw_chars(int16_t n) { Str s; char *p = s.room(gw_b(n)); while (n-- > 0) *p++ = gw_key(); return s; }

// READ. Each item in flash ends with a 0.
static uint16_t gw_dp;
static Str gw_read(const char *data, uint16_t size) {
  if (gw_dp >= size) GW_FAIL("Out of DATA");
  uint8_t n = 0; while (pgm_read_byte(data + gw_dp + n)) n++;
  Str s = gw_lit(data + gw_dp, n); gw_dp += n + 1; return s;
}
static double gw_readn(const char *data, uint16_t size) {
  Str s = gw_read(data, size); bool ok; double v = gw_val(s.p, s.n, &ok);
  if (!ok) GW_FAIL("Syntax error");
  return v;
}
template <class T> static void gw_swap(T &a, T &b) { T t = (T &&)a; a = (T &&)b; b = (T &&)t; }
static float gw_timer() { return millis() / 1000.f; }
