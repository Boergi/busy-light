#include <string.h>
#include <unity.h>

#include "effects.h"
#include "protocol.h"

using namespace busylight;

static LampState st;
static char reply[kReplyBufferSize];

static uint8_t run(const char* line) { return handleLine(line, st, reply, sizeof(reply)); }

void setUp() { st = LampState(); }
void tearDown() {}

static void test_ping() {
  run("PING");
  TEST_ASSERT_EQUAL_STRING("PONG busylight " BUSYLIGHT_FW_VERSION, reply);
  run("ping\r");
  TEST_ASSERT_EQUAL_STRING("PONG busylight " BUSYLIGHT_FW_VERSION, reply);
  run("ping extra");
  TEST_ASSERT_EQUAL_STRING("ERR too_many_arguments", reply);
}

static void test_bootloader() {
  TEST_ASSERT_EQUAL(kChangeBootloader, run("BOOTLOADER"));
  TEST_ASSERT_EQUAL_STRING("OK", reply);
  TEST_ASSERT_EQUAL(kChangeNone, run("BOOTLOADER now"));
  TEST_ASSERT_EQUAL_STRING("ERR too_many_arguments", reply);
}

static void test_state() {
  TEST_ASSERT_EQUAL(kChangeLight, run("STATE busy"));
  TEST_ASSERT_EQUAL_STRING("OK", reply);
  TEST_ASSERT_EQUAL(Mode::Busy, st.mode);
  TEST_ASSERT_EQUAL_UINT8(255, st.color.r);
  TEST_ASSERT_EQUAL_UINT8(0, st.color.g);

  run("state AWAY");
  TEST_ASSERT_EQUAL(Mode::Away, st.mode);
  TEST_ASSERT_EQUAL_UINT8(160, st.color.g);

  run("State Free");
  TEST_ASSERT_EQUAL(Mode::Free, st.mode);
  run("STATE off");
  TEST_ASSERT_EQUAL(Mode::Off, st.mode);

  TEST_ASSERT_EQUAL(kChangeNone, run("STATE party"));
  TEST_ASSERT_EQUAL_STRING("ERR invalid_state", reply);
  run("STATE");
  TEST_ASSERT_EQUAL_STRING("ERR missing_argument", reply);
}

static void test_color() {
  TEST_ASSERT_EQUAL(kChangeLight, run("COLOR 1 2 3"));
  TEST_ASSERT_EQUAL_STRING("OK", reply);
  TEST_ASSERT_EQUAL(Mode::Custom, st.mode);
  TEST_ASSERT_EQUAL_UINT8(1, st.color.r);
  TEST_ASSERT_EQUAL_UINT8(2, st.color.g);
  TEST_ASSERT_EQUAL_UINT8(3, st.color.b);

  run("color   255\t0  255  ");
  TEST_ASSERT_EQUAL_STRING("OK", reply);
  TEST_ASSERT_EQUAL_UINT8(255, st.color.b);

  run("COLOR 256 0 0");
  TEST_ASSERT_EQUAL_STRING("ERR out_of_range", reply);
  run("COLOR -1 0 0");
  TEST_ASSERT_EQUAL_STRING("ERR invalid_number", reply);
  run("COLOR 1x 0 0");
  TEST_ASSERT_EQUAL_STRING("ERR invalid_number", reply);
  run("COLOR 0 0");
  TEST_ASSERT_EQUAL_STRING("ERR missing_argument", reply);
  run("COLOR 0 0 0 0");
  TEST_ASSERT_EQUAL_STRING("ERR too_many_arguments", reply);
  run("COLOR 99999999999999999999 0 0");
  TEST_ASSERT_EQUAL_STRING("ERR out_of_range", reply);
  // failed commands leave the state untouched
  TEST_ASSERT_EQUAL_UINT8(255, st.color.r);
}

static void test_effect() {
  run("EFFECT pulse");
  TEST_ASSERT_EQUAL_STRING("OK", reply);
  TEST_ASSERT_EQUAL(Effect::Pulse, st.effect);
  run("effect BLINK");
  TEST_ASSERT_EQUAL(Effect::Blink, st.effect);
  run("effect solid");
  TEST_ASSERT_EQUAL(Effect::Solid, st.effect);
  run("effect rainbow");
  TEST_ASSERT_EQUAL_STRING("ERR invalid_effect", reply);
}

static void test_bright_count_timeout() {
  TEST_ASSERT_EQUAL(kChangeBright, run("BRIGHT 0"));
  TEST_ASSERT_EQUAL_UINT8(0, st.bright);
  run("BRIGHT 255");
  TEST_ASSERT_EQUAL_UINT8(255, st.bright);
  run("BRIGHT 256");
  TEST_ASSERT_EQUAL_STRING("ERR out_of_range", reply);

  TEST_ASSERT_EQUAL(kChangeCount, run("COUNT 60"));
  TEST_ASSERT_EQUAL_UINT8(60, st.count);
  run("COUNT 1");
  TEST_ASSERT_EQUAL_UINT8(1, st.count);
  run("COUNT 0");
  TEST_ASSERT_EQUAL_STRING("ERR out_of_range", reply);
  run("COUNT 61");
  TEST_ASSERT_EQUAL_STRING("ERR out_of_range", reply);
  TEST_ASSERT_EQUAL_UINT8(1, st.count);

  TEST_ASSERT_EQUAL(kChangeTimeout, run("TIMEOUT 0"));
  TEST_ASSERT_EQUAL_UINT32(0, st.timeoutSec);
  run("TIMEOUT 86400");
  TEST_ASSERT_EQUAL_UINT32(86400, st.timeoutSec);
  run("TIMEOUT 86401");
  TEST_ASSERT_EQUAL_STRING("ERR out_of_range", reply);
}

static void test_get() {
  run("GET");
  TEST_ASSERT_EQUAL_STRING("OK state=off color=0,0,0 effect=solid bright=128 count=8 timeout=30 fw=" BUSYLIGHT_FW_VERSION,
                           reply);
  run("state away");
  run("effect blink");
  run("get");
  TEST_ASSERT_EQUAL_STRING(
      "OK state=away color=255,160,0 effect=blink bright=128 count=8 timeout=30 fw=" BUSYLIGHT_FW_VERSION, reply);
  run("COLOR 10 20 30");
  run("get");
  TEST_ASSERT_EQUAL_STRING(
      "OK state=custom color=10,20,30 effect=blink bright=128 count=8 timeout=30 fw=" BUSYLIGHT_FW_VERSION, reply);
}

static void test_errors() {
  run("");
  TEST_ASSERT_EQUAL_STRING("ERR empty_line", reply);
  run("   \r");
  TEST_ASSERT_EQUAL_STRING("ERR empty_line", reply);
  run("FOO");
  TEST_ASSERT_EQUAL_STRING("ERR unknown_command", reply);

  char longLine[kMaxLineLength + 2];
  memset(longLine, 'a', kMaxLineLength + 1);
  longLine[kMaxLineLength + 1] = '\0';
  run(longLine);
  TEST_ASSERT_EQUAL_STRING("ERR line_too_long", reply);

  // exactly max length is fine (and \r doesn't count)
  char maxLine[kMaxLineLength + 2];
  memset(maxLine, ' ', kMaxLineLength);
  memcpy(maxLine, "PING", 4);
  maxLine[kMaxLineLength] = '\r';
  maxLine[kMaxLineLength + 1] = '\0';
  run(maxLine);
  TEST_ASSERT_EQUAL_STRING("PONG busylight " BUSYLIGHT_FW_VERSION, reply);

  // tiny reply buffer is truncated but terminated
  char small[4];
  handleLine("PING", st, small, sizeof(small));
  TEST_ASSERT_EQUAL_STRING("PON", small);
}

static void test_effect_levels() {
  TEST_ASSERT_EQUAL_UINT8(255, effectLevel(Effect::Solid, 12345));
  TEST_ASSERT_EQUAL_UINT8(255, effectLevel(Effect::Blink, 0));
  TEST_ASSERT_EQUAL_UINT8(255, effectLevel(Effect::Blink, 499));
  TEST_ASSERT_EQUAL_UINT8(0, effectLevel(Effect::Blink, 500));
  TEST_ASSERT_EQUAL_UINT8(255, effectLevel(Effect::Blink, 1000));
  TEST_ASSERT_EQUAL_UINT8(kPulseMinLevel, effectLevel(Effect::Pulse, 0));
  TEST_ASSERT_EQUAL_UINT8(255, effectLevel(Effect::Pulse, 1000));
  TEST_ASSERT_EQUAL_UINT8(kPulseMinLevel, effectLevel(Effect::Pulse, 2000));
}

static void test_current_limit() {
  // 8 LEDs red at full: 8 * 20 mA = 160 mA -> no limit
  TEST_ASSERT_EQUAL_UINT8(255, limitBrightness({255, 0, 0}, 255, 8));
  // 60 LEDs white at full = 3600 mA -> heavily limited
  uint8_t b = limitBrightness({255, 255, 255}, 255, 60);
  TEST_ASSERT_TRUE(b < 255);
  TEST_ASSERT_TRUE(estimateCurrentMa({255, 255, 255}, b, 60) <= kMaxCurrentMa);
  TEST_ASSERT_TRUE(estimateCurrentMa({255, 255, 255}, b + 1, 60) > kMaxCurrentMa);
  // 60 x yellow at 128
  b = limitBrightness({255, 160, 0}, 128, 60);
  TEST_ASSERT_TRUE(estimateCurrentMa({255, 160, 0}, b, 60) <= kMaxCurrentMa);
  // black never limited
  TEST_ASSERT_EQUAL_UINT8(200, limitBrightness({0, 0, 0}, 200, 60));

  Rgb s = scaleColor({255, 128, 0}, 128);
  TEST_ASSERT_EQUAL_UINT8(128, s.r);
  TEST_ASSERT_EQUAL_UINT8(64, s.g);
  TEST_ASSERT_EQUAL_UINT8(0, s.b);
}

int main(int, char**) {
  UNITY_BEGIN();
  RUN_TEST(test_ping);
  RUN_TEST(test_bootloader);
  RUN_TEST(test_state);
  RUN_TEST(test_color);
  RUN_TEST(test_effect);
  RUN_TEST(test_bright_count_timeout);
  RUN_TEST(test_get);
  RUN_TEST(test_errors);
  RUN_TEST(test_effect_levels);
  RUN_TEST(test_current_limit);
  return UNITY_END();
}
