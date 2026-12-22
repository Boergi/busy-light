#include "leds.h"

#include <Adafruit_NeoPixel.h>

#if defined(ARDUINO_ARCH_ESP32)
#include "esp_cpu.h"
#include "soc/gpio_reg.h"
#endif

#include "effects.h"

namespace leds {

namespace {

constexpr uint32_t kFrameIntervalMs = 20;  // ~50 fps
constexpr uint32_t kBootDurationMs = 1500;

Adafruit_NeoPixel strip(busylight::kDefaultCount, STRIP_PIN, STRIP_COLOR_ORDER + NEO_KHZ800);
#if ONBOARD_LED_PIN >= 0
Adafruit_NeoPixel onboard(1, ONBOARD_LED_PIN, ONBOARD_COLOR_ORDER + NEO_KHZ800);
#endif

uint32_t lastFrameMs = 0;
// WS2812 halten ihre Farbe selbst: nur bei Änderung senden (sonst flackert eine Kette mit
// grenzwertigem Signal 50-mal pro Sekunde neu), zur Sicherheit alle kRefreshMs noch einmal.
constexpr uint32_t kRefreshMs = 10000;
busylight::Rgb lastOut = {0, 0, 0};
uint32_t lastSentMs = 0;
bool sentOnce = false;

#if defined(ARDUINO_ARCH_ESP32)
// ESP32 (XIAO C3/C5): Signal selbst erzeugen statt über das RMT-Modul. Dessen Puffer fasst beim
// C3/C5 nur 48-96 Bits und muss während des Sendens nachgefüllt werden; Lücken dabei bringen alles
// hinter der ersten LED durcheinander. Hier: taktgenau über den CPU-Zyklenzähler, Interrupts aus
// (8 LEDs = 0,24 ms, 60 LEDs = 1,8 ms).
portMUX_TYPE wsMux = portMUX_INITIALIZER_UNLOCKED;

void IRAM_ATTR wsSend(const uint8_t* p, size_t n, uint32_t mask, uint32_t t0h, uint32_t t1h, uint32_t period) {
  portENTER_CRITICAL(&wsMux);
  uint32_t start = esp_cpu_get_cycle_count();
  for (size_t i = 0; i < n; i++) {
    uint8_t b = p[i];
    for (int bit = 0; bit < 8; bit++) {
      while (esp_cpu_get_cycle_count() - start < period) {
      }
      start = esp_cpu_get_cycle_count();
      REG_WRITE(GPIO_OUT_W1TS_REG, mask);
      uint32_t high = (b & 0x80) ? t1h : t0h;
      b <<= 1;
      while (esp_cpu_get_cycle_count() - start < high) {
      }
      REG_WRITE(GPIO_OUT_W1TC_REG, mask);
    }
  }
  portEXIT_CRITICAL(&wsMux);
}

void showStrip() {
  const uint32_t mhz = getCpuFrequencyMhz();
  // WS2812: 0 = 0,4 µs high, 1 = 0,8 µs high, Bitperiode 1,25 µs
  wsSend(strip.getPixels(), strip.numPixels() * 3, 1UL << STRIP_PIN, mhz * 400 / 1000, mhz * 800 / 1000,
         mhz * 1250 / 1000);
  delayMicroseconds(300);  // Latch/Reset
}
#else
void showStrip() { strip.show(); }
#endif

void fill(busylight::Rgb c) {
  uint32_t packed = Adafruit_NeoPixel::Color(c.r, c.g, c.b);
  for (uint16_t i = 0; i < strip.numPixels(); i++) strip.setPixelColor(i, packed);
}

void setOnboard(busylight::Rgb c) {
#if ONBOARD_LED_PIN < 0
  (void)c;
#else
  busylight::Rgb d = {static_cast<uint8_t>(c.r / ONBOARD_DIM_DIVISOR), static_cast<uint8_t>(c.g / ONBOARD_DIM_DIVISOR),
                      static_cast<uint8_t>(c.b / ONBOARD_DIM_DIVISOR)};
  onboard.setPixelColor(0, d.r, d.g, d.b);
  onboard.show();
#endif
}

}  // namespace

void begin(uint8_t count) {
  strip.begin();
  // Einmal die größtmögliche Länge löschen: LEDs hinter der eingestellten Anzahl bekommen sonst
  // nie Daten und zeigen, was beim Einschalten zufällig hängen geblieben ist.
  strip.updateLength(busylight::kMaxCount);
  strip.clear();
  showStrip();
  strip.updateLength(count);
  strip.clear();
  showStrip();
#if ONBOARD_LED_PIN >= 0
  onboard.begin();
  onboard.clear();
  onboard.show();
#endif
}

void setCount(uint8_t count) {
  if (count == strip.numPixels()) return;
  if (count < strip.numPixels()) {
    // Blank the whole old length first, otherwise the LEDs beyond the new end
    // keep their last color forever.
    strip.clear();
    showStrip();
  }
  strip.updateLength(count);  // reallocates and zeroes the buffer
  if (strip.numPixels() != count) {
    // Allocation failed (should not happen for <= 60 px); fall back to 1 LED.
    strip.updateLength(1);
  }
  showStrip();
}

void render(const busylight::LampState& state, uint32_t nowMs, bool force) {
  if (!force && nowMs - lastFrameMs < kFrameIntervalMs) return;
  lastFrameMs = nowMs;

  busylight::Rgb out = {0, 0, 0};
  if (state.mode != busylight::Mode::Off) {
    uint8_t bright = busylight::limitBrightness(state.color, state.bright, static_cast<uint8_t>(strip.numPixels()));
    busylight::Rgb c = busylight::scaleColor(state.color, bright);
    out = busylight::scaleColor(c, busylight::effectLevel(state.effect, nowMs));
  }
  bool same = sentOnce && out.r == lastOut.r && out.g == lastOut.g && out.b == lastOut.b;
  if (!force && same && nowMs - lastSentMs < kRefreshMs) return;
  lastOut = out;
  lastSentMs = nowMs;
  sentOnce = true;
  fill(out);
  showStrip();
  setOnboard(out);
}

bool renderBoot(uint8_t bright, uint32_t elapsedMs) {
  if (elapsedMs >= kBootDurationMs) {
    strip.clear();
    showStrip();
    setOnboard({0, 0, 0});
    sentOnce = false;  // nächstes render() sendet sicher
    return false;
  }
  if (bright < 32) bright = 32;  // stay visible even with BRIGHT 0
  // A rainbow running along the strip, fading out in the last third.
  uint16_t n = strip.numPixels();
  uint8_t fade = 255;
  if (elapsedMs > kBootDurationMs * 2 / 3) {
    fade = static_cast<uint8_t>(255 - (elapsedMs - kBootDurationMs * 2 / 3) * 255 / (kBootDurationMs / 3));
  }
  // White-ish worst case is 3 channels; keep the boot animation within budget.
  uint8_t level = busylight::limitBrightness({255, 255, 255}, bright, static_cast<uint8_t>(n));
  level = static_cast<uint8_t>(static_cast<uint32_t>(level) * fade / 255);
  uint16_t baseHue = static_cast<uint16_t>(elapsedMs * 65536UL / kBootDurationMs);
  for (uint16_t i = 0; i < n; i++) {
    uint16_t hue = static_cast<uint16_t>(baseHue + i * 65536UL / n);
    strip.setPixelColor(i, Adafruit_NeoPixel::ColorHSV(hue, 255, level));
  }
  showStrip();
  uint32_t c0 = Adafruit_NeoPixel::ColorHSV(baseHue, 255, level);
  setOnboard({static_cast<uint8_t>(c0 >> 16), static_cast<uint8_t>(c0 >> 8), static_cast<uint8_t>(c0)});
  return true;
}

}  // namespace leds
