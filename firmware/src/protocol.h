// Serial command protocol (see ../PROTOCOL.md). Arduino-free so it can be
// unit-tested natively with `pio test -e native`.
#pragma once

#include <stddef.h>
#include <stdint.h>

#define BUSYLIGHT_FW_VERSION "1.1.3"

namespace busylight {

constexpr uint8_t kMinCount = 1;
constexpr uint8_t kMaxCount = 60;
constexpr uint8_t kDefaultCount = 8;
constexpr uint8_t kDefaultBright = 128;
constexpr uint32_t kDefaultTimeoutSec = 30;
constexpr uint32_t kMaxTimeoutSec = 86400;  // 24 h
constexpr size_t kMaxLineLength = 64;       // without line terminator
constexpr size_t kReplyBufferSize = 128;

enum class Mode : uint8_t { Off, Busy, Free, Away, Custom };
enum class Effect : uint8_t { Solid, Pulse, Blink };

struct Rgb {
  uint8_t r;
  uint8_t g;
  uint8_t b;
};

struct LampState {
  Mode mode = Mode::Off;
  Rgb color = {0, 0, 0};
  Effect effect = Effect::Solid;
  uint8_t bright = kDefaultBright;
  uint8_t count = kDefaultCount;
  uint32_t timeoutSec = kDefaultTimeoutSec;
};

// Bit flags returned by handleLine() so the caller knows what to update.
enum Change : uint8_t {
  kChangeNone = 0,
  kChangeLight = 1 << 0,   // mode, color or effect
  kChangeBright = 1 << 1,  // persisted setting
  kChangeCount = 1 << 2,   // persisted setting, strip length
  kChangeTimeout = 1 << 3,
  kChangeBootloader = 1 << 4,  // caller restarts into the USB bootloader after sending the reply
};

// Handles one received line (terminator already removed; a trailing '\r' is
// ignored). Always writes exactly one reply line, without '\n', to `reply`.
// Returns a combination of Change flags (only on success).
uint8_t handleLine(const char* line, LampState& state, char* reply, size_t replyLen);

// Sets a predefined mode including its color (Custom keeps the color).
void setMode(LampState& state, Mode mode);

const char* modeName(Mode mode);
const char* effectName(Effect effect);

}  // namespace busylight
