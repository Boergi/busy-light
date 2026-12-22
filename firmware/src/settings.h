// Persistent settings (COUNT, BRIGHT) in flash via the core's EEPROM emulation.
#pragma once

#include <stdint.h>

namespace settings {

struct Values {
  uint8_t count;
  uint8_t bright;
};

// Loads values; falls back to defaults if magic/version/checksum don't match.
Values load();

// Remembers new values; they are written to flash by loop() once they have
// been stable for a short time (coalesces fast slider changes, saves flash).
void requestSave(const Values& v);

// Call from the main loop; commits pending changes when due.
void loop(uint32_t nowMs);

}  // namespace settings
