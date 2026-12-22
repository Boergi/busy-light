#include "protocol.h"

#include <stdio.h>
#include <string.h>

namespace busylight {

namespace {

constexpr size_t kMaxTokens = 5;  // command + up to 3 args + 1 to detect extras

struct Tokens {
  char buf[kMaxLineLength + 1];
  const char* tok[kMaxTokens];
  size_t n = 0;
  bool overflow = false;  // more tokens than kMaxTokens
};

char toLower(char c) { return (c >= 'A' && c <= 'Z') ? static_cast<char>(c - 'A' + 'a') : c; }
bool isSpace(char c) { return c == ' ' || c == '\t'; }

// Returns false if the line is too long.
bool tokenize(const char* line, Tokens& t) {
  size_t len = strlen(line);
  if (len > 0 && line[len - 1] == '\r') len--;
  if (len > kMaxLineLength) return false;
  for (size_t i = 0; i < len; i++) t.buf[i] = toLower(line[i]);
  t.buf[len] = '\0';

  char* p = t.buf;
  while (*p) {
    while (isSpace(*p)) *p++ = '\0';
    if (!*p) break;
    if (t.n == kMaxTokens) {
      t.overflow = true;
      break;
    }
    t.tok[t.n++] = p;
    while (*p && !isSpace(*p)) p++;
  }
  return true;
}

// Strict unsigned decimal parse (no sign, no whitespace, no hex).
bool parseUint(const char* s, uint32_t maxValue, uint32_t& out, bool& outOfRange) {
  outOfRange = false;
  if (!s || !*s) return false;
  uint32_t v = 0;
  bool big = false;
  for (const char* p = s; *p; p++) {
    if (*p < '0' || *p > '9') return false;
    if (!big) {
      v = v * 10 + static_cast<uint32_t>(*p - '0');
      if (v > maxValue) big = true;
    }
  }
  if (big) {
    outOfRange = true;
    return false;
  }
  out = v;
  return true;
}

void reply(char* buf, size_t len, const char* text) { snprintf(buf, len, "%s", text); }

// Parses argument `s` into [minValue, maxValue]; writes ERR reply on failure.
bool argUint(const char* s, uint32_t minValue, uint32_t maxValue, uint32_t& out, char* r, size_t rl) {
  bool outOfRange = false;
  if (!parseUint(s, maxValue, out, outOfRange)) {
    reply(r, rl, outOfRange ? "ERR out_of_range" : "ERR invalid_number");
    return false;
  }
  if (out < minValue) {
    reply(r, rl, "ERR out_of_range");
    return false;
  }
  return true;
}

bool checkArgCount(const Tokens& t, size_t expected, char* r, size_t rl) {
  size_t args = t.n - 1;
  if (args < expected) {
    reply(r, rl, "ERR missing_argument");
    return false;
  }
  if (args > expected || t.overflow) {
    reply(r, rl, "ERR too_many_arguments");
    return false;
  }
  return true;
}

}  // namespace

const char* modeName(Mode mode) {
  switch (mode) {
    case Mode::Busy: return "busy";
    case Mode::Free: return "free";
    case Mode::Away: return "away";
    case Mode::Custom: return "custom";
    case Mode::Off:
    default: return "off";
  }
}

const char* effectName(Effect effect) {
  switch (effect) {
    case Effect::Pulse: return "pulse";
    case Effect::Blink: return "blink";
    case Effect::Solid:
    default: return "solid";
  }
}

void setMode(LampState& state, Mode mode) {
  state.mode = mode;
  switch (mode) {
    case Mode::Busy: state.color = {255, 0, 0}; break;
    case Mode::Free: state.color = {0, 255, 0}; break;
    case Mode::Away: state.color = {255, 160, 0}; break;
    case Mode::Off: state.color = {0, 0, 0}; break;
    case Mode::Custom: break;
  }
}

uint8_t handleLine(const char* line, LampState& state, char* r, size_t rl) {
  if (!r || rl == 0) return kChangeNone;
  if (!line) line = "";

  Tokens t;
  if (!tokenize(line, t)) {
    reply(r, rl, "ERR line_too_long");
    return kChangeNone;
  }
  if (t.n == 0) {
    reply(r, rl, "ERR empty_line");
    return kChangeNone;
  }

  const char* cmd = t.tok[0];

  if (strcmp(cmd, "ping") == 0) {
    if (!checkArgCount(t, 0, r, rl)) return kChangeNone;
    reply(r, rl, "PONG busylight " BUSYLIGHT_FW_VERSION);
    return kChangeNone;
  }

  if (strcmp(cmd, "bootloader") == 0) {
    if (!checkArgCount(t, 0, r, rl)) return kChangeNone;
#ifdef BUSYLIGHT_HAS_BOOTLOADER_CMD
    reply(r, rl, "OK");
    return kChangeBootloader;
#else
    reply(r, rl, "ERR unsupported");
    return kChangeNone;
#endif
  }

  if (strcmp(cmd, "state") == 0) {
    if (!checkArgCount(t, 1, r, rl)) return kChangeNone;
    const char* a = t.tok[1];
    Mode m;
    if (strcmp(a, "busy") == 0) m = Mode::Busy;
    else if (strcmp(a, "free") == 0) m = Mode::Free;
    else if (strcmp(a, "away") == 0) m = Mode::Away;
    else if (strcmp(a, "off") == 0) m = Mode::Off;
    else {
      reply(r, rl, "ERR invalid_state");
      return kChangeNone;
    }
    setMode(state, m);
    reply(r, rl, "OK");
    return kChangeLight;
  }

  if (strcmp(cmd, "color") == 0) {
    if (!checkArgCount(t, 3, r, rl)) return kChangeNone;
    uint32_t c[3];
    for (int i = 0; i < 3; i++) {
      if (!argUint(t.tok[1 + i], 0, 255, c[i], r, rl)) return kChangeNone;
    }
    state.color = {static_cast<uint8_t>(c[0]), static_cast<uint8_t>(c[1]), static_cast<uint8_t>(c[2])};
    state.mode = Mode::Custom;
    reply(r, rl, "OK");
    return kChangeLight;
  }

  if (strcmp(cmd, "effect") == 0) {
    if (!checkArgCount(t, 1, r, rl)) return kChangeNone;
    const char* a = t.tok[1];
    if (strcmp(a, "solid") == 0) state.effect = Effect::Solid;
    else if (strcmp(a, "pulse") == 0) state.effect = Effect::Pulse;
    else if (strcmp(a, "blink") == 0) state.effect = Effect::Blink;
    else {
      reply(r, rl, "ERR invalid_effect");
      return kChangeNone;
    }
    reply(r, rl, "OK");
    return kChangeLight;
  }

  if (strcmp(cmd, "bright") == 0) {
    if (!checkArgCount(t, 1, r, rl)) return kChangeNone;
    uint32_t v;
    if (!argUint(t.tok[1], 0, 255, v, r, rl)) return kChangeNone;
    state.bright = static_cast<uint8_t>(v);
    reply(r, rl, "OK");
    return kChangeBright;
  }

  if (strcmp(cmd, "count") == 0) {
    if (!checkArgCount(t, 1, r, rl)) return kChangeNone;
    uint32_t v;
    if (!argUint(t.tok[1], kMinCount, kMaxCount, v, r, rl)) return kChangeNone;
    state.count = static_cast<uint8_t>(v);
    reply(r, rl, "OK");
    return kChangeCount;
  }

  if (strcmp(cmd, "timeout") == 0) {
    if (!checkArgCount(t, 1, r, rl)) return kChangeNone;
    uint32_t v;
    if (!argUint(t.tok[1], 0, kMaxTimeoutSec, v, r, rl)) return kChangeNone;
    state.timeoutSec = v;
    reply(r, rl, "OK");
    return kChangeTimeout;
  }

  if (strcmp(cmd, "get") == 0) {
    if (!checkArgCount(t, 0, r, rl)) return kChangeNone;
    snprintf(r, rl, "OK state=%s color=%u,%u,%u effect=%s bright=%u count=%u timeout=%lu fw=%s",
             modeName(state.mode), state.color.r, state.color.g, state.color.b, effectName(state.effect),
             state.bright, state.count, static_cast<unsigned long>(state.timeoutSec), BUSYLIGHT_FW_VERSION);
    return kChangeNone;
  }

  reply(r, rl, "ERR unknown_command");
  return kChangeNone;
}

}  // namespace busylight
