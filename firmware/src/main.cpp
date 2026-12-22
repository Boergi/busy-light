// Busy Light firmware – Waveshare RP2040-Zero or Seeed XIAO ESP32-C3, protocol: ../PROTOCOL.md
#include <Arduino.h>

#include "leds.h"
#include "protocol.h"
#include "settings.h"

using busylight::LampState;

namespace {

LampState state;

char lineBuf[busylight::kMaxLineLength + 2];  // + optional '\r' + '\0'
size_t lineLen = 0;
bool lineOverflow = false;

uint32_t lastLineMs = 0;
bool watchdogFired = false;

bool booting = true;
uint32_t bootStartMs = 0;

void processLine(const char* line, uint32_t now) {
  char reply[busylight::kReplyBufferSize];
  uint8_t changes = busylight::handleLine(line, state, reply, sizeof(reply));
  Serial.print(reply);
  Serial.print('\n');

  if (changes & busylight::kChangeCount) leds::setCount(state.count);
  if (changes & (busylight::kChangeCount | busylight::kChangeBright)) {
    settings::requestSave({state.count, state.bright});
  }
  if (changes & busylight::kChangeBootloader) {
#ifdef ARDUINO_ARCH_RP2040
    Serial.flush();
    busylight::setMode(state, busylight::Mode::Off);
    leds::render(state, now, true);
    delay(100);  // let the host read the reply before USB goes away
    rp2040.rebootToBootloader();
#endif
  }
  if (changes != busylight::kChangeNone) booting = false;  // a real command ends the boot animation
  if (!booting) leds::render(state, now, true);
}

void readSerial(uint32_t now) {
  // Bounded per loop so rendering never stalls on a flood of input.
  for (int budget = 256; budget > 0 && Serial.available() > 0; budget--) {
    int ch = Serial.read();
    if (ch < 0) break;
    if (ch == '\n') {
      lastLineMs = now;
      watchdogFired = false;
      if (lineOverflow) {
        Serial.print("ERR line_too_long\n");
      } else {
        lineBuf[lineLen] = '\0';
        processLine(lineBuf, now);
      }
      lineLen = 0;
      lineOverflow = false;
    } else if (!lineOverflow) {
      // Room for kMaxLineLength chars plus one trailing '\r'.
      if (lineLen < busylight::kMaxLineLength + 1) {
        lineBuf[lineLen++] = static_cast<char>(ch);
      } else {
        lineOverflow = true;
      }
    }
  }
}

void checkWatchdog(uint32_t now) {
  if (state.timeoutSec == 0 || watchdogFired) return;
  if (now - lastLineMs >= state.timeoutSec * 1000UL) {
    watchdogFired = true;
    if (state.mode != busylight::Mode::Off) {
      busylight::setMode(state, busylight::Mode::Off);
      if (!booting) leds::render(state, now, true);
    }
  }
}

}  // namespace

void setup() {
  Serial.begin(115200);  // USB CDC; baud rate is ignored

  settings::Values v = settings::load();
  state.count = v.count;
  state.bright = v.bright;
  busylight::setMode(state, busylight::Mode::Off);

  leds::begin(state.count);
  bootStartMs = millis();
  lastLineMs = bootStartMs;
}

void loop() {
  uint32_t now = millis();
  readSerial(now);
  checkWatchdog(now);

  if (booting) {
    booting = leds::renderBoot(state.bright, now - bootStartMs);
    if (!booting) leds::render(state, now, true);
  } else {
    leds::render(state, now, false);
  }

  settings::loop(now);
}
