// WS2812 output: external strip + onboard status LED.
#pragma once

#include <stdint.h>

#include "protocol.h"

// Pins. Defaults: Waveshare RP2040-Zero. Other boards override them in
// platformio.ini (XIAO ESP32-C3: STRIP_PIN=10, ONBOARD_LED_PIN=-1).
#ifndef STRIP_PIN
#define STRIP_PIN 0  // GPIO0 -> strip DIN (via ~330 Ohm)
#endif
#ifndef ONBOARD_LED_PIN
#define ONBOARD_LED_PIN 16  // onboard WS2812; -1 = board has none
#endif

// Color order. Most strips are GRB. The RP2040-Zero's onboard LED is reported
// to be RGB on many boards (red/green swapped with NEO_GRB) - flip if needed.
#ifndef STRIP_COLOR_ORDER
#define STRIP_COLOR_ORDER NEO_GRB
#endif
#ifndef ONBOARD_COLOR_ORDER
#define ONBOARD_COLOR_ORDER NEO_RGB
#endif

// Onboard LED brightness = strip brightness / divisor (it is very bright and
// sits right next to the strip).
#ifndef ONBOARD_DIM_DIVISOR
#define ONBOARD_DIM_DIVISOR 4
#endif

namespace leds {

void begin(uint8_t count);

// Changes the strip length; clears pixels that are no longer used.
void setCount(uint8_t count);

// Renders the lamp state. Rate-limited internally; `force` renders now.
void render(const busylight::LampState& state, uint32_t nowMs, bool force);

// Boot animation; returns false once it is finished.
bool renderBoot(uint8_t bright, uint32_t elapsedMs);

}  // namespace leds
