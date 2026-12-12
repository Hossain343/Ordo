/* Ordo portable C11 checked runtime. No platform SDK or allocation required.
 * Define ORDO_EXTERNAL_HAL and supply the five ordo_* functions for real
 * hardware. The built-in HAL is a deterministic simulator, never raw pointer
 * access. */
#include <inttypes.h>
#include <math.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#if !defined(ORDO_EXTERNAL_HAL) && !defined(ORDO_VIRTUAL_TIME)
#include <threads.h>
#include <time.h>
#endif

typedef enum {
  T_U8,
  T_U16,
  T_U32,
  T_U64,
  T_I8,
  T_I16,
  T_I32,
  T_I64,
  T_F32,
  T_F64,
  T_BOOL,
  T_STR,
  T_PTR,
  T_VOID,
  T_INTEGER
} Type;
typedef enum { V_INT, V_FLOAT, V_BOOL, V_STR, V_NULL, V_VOID } Kind;
typedef struct {
  Kind kind;
  uint64_t n;
  bool neg;
  double f;
  const char *s;
  size_t len;
} V;
typedef struct {
  Type type;
  bool init;
  V value;
} Slot;
static uint64_t o_steps;
static unsigned o_depth;
static inline void o_fail(int l, int c, const char *s) {
  fprintf(stderr, "%d:%d: %s\n", l, c, s);
  exit(1);
}
static inline void o_enter(int l, int c) {
  if (++o_depth > 128)
    o_fail(l, c, "call depth limit (128) exceeded");
}
static inline void o_leave(void) { --o_depth; }
static unsigned o_frames;
static inline void o_frame_enter(int l, int c) {
  if (++o_frames > 64)
    o_fail(l, c, "evaluation nesting limit (64) exceeded");
}
static inline void o_tick(int l, int c) {
  if (++o_steps > UINT64_C(1000000))
    o_fail(l, c, "execution step limit exceeded");
}
static inline V o_int(uint64_t n, bool neg) {
  V v = {0};
  v.kind = V_INT;
  v.n = n;
  v.neg = neg && n != 0;
  return v;
}
static inline V o_float(double f, int l, int c) {
  if (!isfinite(f))
    o_fail(l, c, "floating point overflow");
  V v = {0};
  v.kind = V_FLOAT;
  v.f = f;
  return v;
}
static inline V o_bool(bool b) {
  V v = {0};
  v.kind = V_BOOL;
  v.n = b;
  return v;
}
static inline V o_str(const char *s, size_t n) {
  V v = {0};
  v.kind = V_STR;
  v.s = s;
  v.len = n;
  return v;
}
static inline V o_null(void) {
  V v = {0};
  v.kind = V_NULL;
  return v;
}
static inline V o_void(void) {
  V v = {0};
  v.kind = V_VOID;
  return v;
}
static inline bool o_truth(V v, int l, int c) {
  if (v.kind != V_BOOL)
    o_fail(l, c, "expected bool condition");
  return v.n != 0;
}
static inline V o_coerce(V v, Type t, int l, int c) {
  if (t <= T_I64 || t == T_PTR || t == T_INTEGER) {
    if (v.kind == V_NULL)
      v = o_int(0, false);
    if (v.kind == V_BOOL)
      v = o_int(v.n, false);
    if (v.kind != V_INT)
      o_fail(l, c, "expected integer");
    uint64_t max = UINT64_MAX, negative = 0;
    switch (t) {
    case T_U8:
      max = UINT8_MAX;
      break;
    case T_U16:
      max = UINT16_MAX;
      break;
    case T_U32:
      max = UINT32_MAX;
      break;
    case T_I8:
      max = INT8_MAX;
      negative = UINT64_C(128);
      break;
    case T_I16:
      max = INT16_MAX;
      negative = UINT64_C(32768);
      break;
    case T_I32:
      max = INT32_MAX;
      negative = UINT64_C(2147483648);
      break;
    case T_I64:
      max = INT64_MAX;
      negative = UINT64_C(9223372036854775808);
      break;
    case T_INTEGER:
      negative = UINT64_MAX;
      break;
    default:
      break;
    }
    if (v.n > (v.neg ? negative : max))
      o_fail(l, c, "integer value out of range");
    return v;
  }
  if (t == T_F32 || t == T_F64) {
    double f;
    if (v.kind == V_INT)
      f = v.neg ? -(double)v.n : (double)v.n;
    else if (v.kind == V_FLOAT)
      f = v.f;
    else {
      o_fail(l, c, "expected number");
      return o_void();
    }
    if (t == T_F32)
      f = (double)(float)f;
    return o_float(f, l, c);
  }
  if (t == T_BOOL && v.kind == V_INT && !v.neg && v.n <= 1)
    return o_bool(v.n != 0);
  if ((t == T_BOOL && v.kind == V_BOOL) || (t == T_STR && v.kind == V_STR) ||
      (t == T_VOID && v.kind == V_VOID))
    return v;
  o_fail(l, c, "incompatible value conversion");
  return o_void();
}
static inline void o_set(Slot *s, V v, int l, int c) {
  s->value = o_coerce(v, s->type, l, c);
  s->init = true;
}
static inline V o_get(Slot *s, int l, int c) {
  if (!s->init)
    o_fail(l, c, "uninitialized variable");
  return s->value;
}
static inline V o_unary(const char *op, V a, int l, int c) {
  if (op[0] == '!')
    return o_bool(!o_truth(a, l, c));
  if (a.kind == V_INT)
    return o_int(a.n, !a.neg);
  if (a.kind == V_FLOAT)
    return o_float(-a.f, l, c);
  o_fail(l, c, "invalid unary operand");
  return o_void();
}
static inline int o_cmp(V a, V b) {
  if (a.neg != b.neg)
    return a.neg ? -1 : 1;
  int r = a.n < b.n ? -1 : (a.n > b.n ? 1 : 0);
  return a.neg ? -r : r;
}
static inline bool o_comparison(const char *op, int cmp) {
  if (!strcmp(op, "=="))
    return cmp == 0;
  if (!strcmp(op, "!="))
    return cmp != 0;
  if (!strcmp(op, "<"))
    return cmp < 0;
  if (!strcmp(op, ">"))
    return cmp > 0;
  if (!strcmp(op, "<="))
    return cmp <= 0;
  return cmp >= 0;
}
static inline V o_binary(const char *op, V a, V b, int l, int c) {
  bool compare = !strcmp(op, "==") || !strcmp(op, "!=") || !strcmp(op, "<") ||
                 !strcmp(op, ">") || !strcmp(op, "<=") || !strcmp(op, ">=");
  if (a.kind == V_NULL)
    a = o_int(0, false);
  if (b.kind == V_NULL)
    b = o_int(0, false);
  if (a.kind == V_INT && b.kind == V_INT) {
    if (compare)
      return o_bool(o_comparison(op, o_cmp(a, b)));
    if (op[0] == '+' || op[0] == '-') {
      if (op[0] == '-' && b.n)
        b.neg = !b.neg;
      if (a.neg == b.neg) {
        if (UINT64_MAX - a.n < b.n)
          o_fail(l, c, "arithmetic overflow");
        return o_int(a.n + b.n, a.neg);
      }
      return a.n >= b.n ? o_int(a.n - b.n, a.neg) : o_int(b.n - a.n, b.neg);
    }
    if (op[0] == '*') {
      if (b.n && a.n > UINT64_MAX / b.n)
        o_fail(l, c, "arithmetic overflow");
      return o_int(a.n * b.n, a.neg != b.neg);
    }
    if (op[0] == '/' || op[0] == '%') {
      if (!b.n)
        o_fail(l, c, "division by zero");
      return op[0] == '/' ? o_int(a.n / b.n, a.neg != b.neg)
                          : o_int(a.n % b.n, a.neg);
    }
  }
  if ((a.kind == V_INT || a.kind == V_FLOAT) &&
      (b.kind == V_INT || b.kind == V_FLOAT)) {
    double x = a.kind == V_FLOAT ? a.f : (a.neg ? -(double)a.n : (double)a.n);
    double y = b.kind == V_FLOAT ? b.f : (b.neg ? -(double)b.n : (double)b.n);
    if (compare)
      return o_bool(o_comparison(op, x < y ? -1 : (x > y ? 1 : 0)));
    switch (op[0]) {
    case '+':
      return o_float(x + y, l, c);
    case '-':
      return o_float(x - y, l, c);
    case '*':
      return o_float(x * y, l, c);
    case '/':
      if (y == 0)
        o_fail(l, c, "division by zero");
      return o_float(x / y, l, c);
    }
  }
  if (a.kind == b.kind && (!strcmp(op, "==") || !strcmp(op, "!="))) {
    bool eq = false;
    if (a.kind == V_BOOL)
      eq = a.n == b.n;
    else if (a.kind == V_STR)
      eq = a.len == b.len && !memcmp(a.s, b.s, a.len);
    return o_bool(!strcmp(op, "==") ? eq : !eq);
  }
  o_fail(l, c, "invalid binary operands");
  return o_void();
}
static inline void o_print(V v) {
  switch (v.kind) {
  case V_INT:
    if (v.neg)
      putchar('-');
    printf("%" PRIu64, v.n);
    break;
  case V_FLOAT:
    printf("%.6f", v.f);
    break;
  case V_BOOL:
    fputs(v.n ? "true" : "false", stdout);
    break;
  case V_STR:
    fwrite(v.s, 1, v.len, stdout);
    break;
  case V_NULL:
    fputs("null", stdout);
    break;
  case V_VOID:
    fputs("void", stdout);
    break;
  }
  putchar('\n');
}
#ifdef ORDO_EXTERNAL_HAL
extern uint8_t ordo_pin_read(uint8_t pin);
extern void ordo_pin_write(uint8_t pin, bool state);
extern uint32_t ordo_mem_read(uint64_t address);
extern void ordo_mem_write(uint64_t address, uint32_t value);
extern void ordo_sleep(uint64_t microseconds);
#else
static bool o_pins[256];
static struct {
  uint64_t address;
  uint32_t value;
} o_memory[1024];
static size_t o_memory_len;
static inline uint8_t ordo_pin_read(uint8_t pin) {
  uint8_t v = o_pins[pin];
  fprintf(stderr, "gpio read %u -> %u\n", (unsigned)pin, (unsigned)v);
  return v;
}
static inline void ordo_pin_write(uint8_t pin, bool state) {
  o_pins[pin] = state;
  fprintf(stderr, "gpio write %u = %u\n", (unsigned)pin, (unsigned)state);
}
static inline uint32_t ordo_mem_read(uint64_t a) {
  uint32_t v = 0;
  for (size_t i = 0; i < o_memory_len; i++)
    if (o_memory[i].address == a)
      v = o_memory[i].value;
  fprintf(stderr, "memory read %" PRIu64 " -> %" PRIu32 "\n", a, v);
  return v;
}
static inline void ordo_mem_write(uint64_t a, uint32_t v) {
  size_t i;
  for (i = 0; i < o_memory_len; i++)
    if (o_memory[i].address == a)
      break;
  if (i == 1024)
    o_fail(1, 1, "simulated memory capacity exceeded");
  if (i == o_memory_len)
    o_memory_len++;
  o_memory[i].address = a;
  o_memory[i].value = v;
  fprintf(stderr, "memory write %" PRIu64 " = %" PRIu32 "\n", a, v);
}
static inline void ordo_sleep(uint64_t us) {
  fprintf(stderr, "sleep %" PRIu64 "us\n", us);
#ifndef ORDO_VIRTUAL_TIME
  struct timespec delay = {(time_t)(us / UINT64_C(1000000)),
                           (long)((us % UINT64_C(1000000)) * 1000)};
  while (thrd_sleep(&delay, &delay) == -1) {
  }
#endif
}
#endif
static uint64_t o_elapsed;
static inline V o_command(const char *name, V a, V b, int l, int c) {
  if (!strcmp(name, "pin_read")) {
    a = o_coerce(a, T_U8, l, c);
    return o_int(ordo_pin_read((uint8_t)a.n), false);
  }
  if (!strcmp(name, "pin_write")) {
    a = o_coerce(a, T_U8, l, c);
    b = o_coerce(b, T_BOOL, l, c);
    ordo_pin_write((uint8_t)a.n, b.n != 0);
    return o_void();
  }
  if (!strcmp(name, "sleep")) {
    a = o_coerce(a, T_U64, l, c);
    if (UINT64_MAX - o_elapsed < a.n)
      o_fail(l, c, "timer overflow");
    o_elapsed += a.n;
    ordo_sleep(a.n);
    return o_void();
  }
  a = o_coerce(a, T_PTR, l, c);
  if (a.n % 4)
    o_fail(l, c, "memory addresses must be 4-byte aligned");
  if (!strcmp(name, "mem_read"))
    return o_int(ordo_mem_read(a.n), false);
  b = o_coerce(b, T_U32, l, c);
  ordo_mem_write(a.n, (uint32_t)b.n);
  return o_void();
}
