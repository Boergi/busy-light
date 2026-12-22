// Pin-Test für die Fehlersuche: schaltet STRIP_PIN alle 2 s zwischen HIGH (3,3 V) und LOW (0 V)
// um und meldet den Zustand seriell. Nicht Teil der normalen Firmware.
#include <Arduino.h>

void setup() {
  Serial.begin(115200);
  pinMode(STRIP_PIN, OUTPUT);
}

void loop() {
  static bool high = false;
  high = !high;
  digitalWrite(STRIP_PIN, high ? HIGH : LOW);
  Serial.printf("D10/GPIO%d = %s (gelesen: %d)\n", STRIP_PIN, high ? "HIGH 3,3 V" : "LOW 0 V",
                digitalRead(STRIP_PIN));
  delay(2000);
}
