#include "settings.h"

#include <Arduino.h>
#include <EEPROM.h>

#include "protocol.h"

namespace settings {

namespace {

constexpr uint8_t kMagic = 0xB1;
constexpr uint8_t kVersion = 1;
constexpr size_t kEepromSize = 256;
constexpr uint32_t kSaveDelayMs = 2000;

struct Record {
  uint8_t magic;
  uint8_t version;
  uint8_t count;
  uint8_t bright;
  uint8_t checksum;
};

uint8_t checksum(const Record& r) {
  return static_cast<uint8_t>(~(r.magic ^ r.version ^ r.count ^ r.bright));
}

Values stored = {busylight::kDefaultCount, busylight::kDefaultBright};  // what is in flash
Values pending = stored;
bool dirty = false;
uint32_t changedAt = 0;

}  // namespace

Values load() {
  EEPROM.begin(kEepromSize);
  Record r{};
  EEPROM.get(0, r);
  bool valid = r.magic == kMagic && r.version == kVersion && r.checksum == checksum(r) &&
               r.count >= busylight::kMinCount && r.count <= busylight::kMaxCount;
  if (valid) {
    stored = {r.count, r.bright};
  } else {
    stored = {busylight::kDefaultCount, busylight::kDefaultBright};
  }
  pending = stored;
  dirty = false;
  return stored;
}

void requestSave(const Values& v) {
  pending = v;
  dirty = pending.count != stored.count || pending.bright != stored.bright;
  changedAt = millis();
}

void loop(uint32_t nowMs) {
  if (!dirty || nowMs - changedAt < kSaveDelayMs) return;
  Record r = {kMagic, kVersion, pending.count, pending.bright, 0};
  r.checksum = checksum(r);
  EEPROM.put(0, r);
  EEPROM.commit();
  stored = pending;
  dirty = false;
}

}  // namespace settings
