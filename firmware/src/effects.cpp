#include "effects.h"

namespace busylight {

namespace {
uint8_t scale8(uint8_t v, uint8_t level) {
  return static_cast<uint8_t>((static_cast<uint32_t>(v) * level + 127) / 255);
}
}  // namespace

uint8_t effectLevel(Effect effect, uint32_t ms) {
  switch (effect) {
    case Effect::Blink:
      return (ms % kBlinkPeriodMs) < kBlinkPeriodMs / 2 ? 255 : 0;
    case Effect::Pulse: {
      // Triangle 0..1..0 over one period, smoothed with smoothstep.
      const uint32_t half = kPulsePeriodMs / 2;
      uint32_t p = ms % kPulsePeriodMs;
      uint32_t x = p < half ? p : kPulsePeriodMs - p;  // 0..half
      float t = static_cast<float>(x) / static_cast<float>(half);
      float s = t * t * (3.0f - 2.0f * t);
      return static_cast<uint8_t>(kPulseMinLevel + s * (255 - kPulseMinLevel) + 0.5f);
    }
    case Effect::Solid:
    default:
      return 255;
  }
}

uint32_t estimateCurrentMa(Rgb c, uint8_t bright, uint8_t count) {
  uint32_t channelSum = static_cast<uint32_t>(c.r) + c.g + c.b;  // <= 765
  // count * sum/255 * bright/255 * mA  (max 60*765*255*20 = 234e6, fits)
  return (static_cast<uint32_t>(count) * channelSum * bright * kMaPerChannel) / (255u * 255u);
}

uint8_t limitBrightness(Rgb c, uint8_t bright, uint8_t count, uint32_t maxMa) {
  uint32_t channelSum = static_cast<uint32_t>(c.r) + c.g + c.b;
  if (count == 0 || channelSum == 0) return bright;
  if (estimateCurrentMa(c, bright, count) <= maxMa) return bright;
  uint32_t allowed = (maxMa * 255u * 255u) / (static_cast<uint32_t>(count) * channelSum * kMaPerChannel);
  return static_cast<uint8_t>(allowed < bright ? allowed : bright);
}

Rgb scaleColor(Rgb c, uint8_t level) {
  return {scale8(c.r, level), scale8(c.g, level), scale8(c.b, level)};
}

}  // namespace busylight
