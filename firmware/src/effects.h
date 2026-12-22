// Effect timing and current limiting. Arduino-free (natively testable).
#pragma once

#include <stdint.h>

#include "protocol.h"

namespace busylight {

constexpr uint32_t kPulsePeriodMs = 2000;
constexpr uint32_t kBlinkPeriodMs = 1000;  // 1 Hz, 50 % duty
constexpr uint8_t kPulseMinLevel = 12;

constexpr uint32_t kMaxCurrentMa = 400;
constexpr uint32_t kMaPerChannel = 20;  // at value 255

// Intensity 0..255 of an effect at time `ms`.
uint8_t effectLevel(Effect effect, uint32_t ms);

// Brightness reduced so that `count` LEDs showing `c` at `bright` draw at most
// `maxMa` (estimate: kMaPerChannel per channel at 255, linear).
uint8_t limitBrightness(Rgb c, uint8_t bright, uint8_t count, uint32_t maxMa = kMaxCurrentMa);

// Estimated current in mA (for tests / diagnostics).
uint32_t estimateCurrentMa(Rgb c, uint8_t bright, uint8_t count);

// c * level / 255, rounded.
Rgb scaleColor(Rgb c, uint8_t level);

}  // namespace busylight
