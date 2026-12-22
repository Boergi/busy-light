#!/usr/bin/env bash
# Baut alle Firmware-Varianten und legt sie in app/firmware/ ab. Die App bettet sie beim
# nächsten `cargo build` ein (build.rs) und spielt sie selbst auf.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
fw="$here/../firmware"
out="$here/firmware"

cd "$fw"
pio run -e rp2040zero -e xiao_esp32c3 -e xiao_esp32c5
mkdir -p "$out"
cp .pio/build/rp2040zero/firmware.uf2 "$out/rp2040zero.uf2"

# ESP32: Die App schreibt die Images an feste Adressen (src/flash.rs). Abbrechen, falls
# PlatformIO etwas anderes vorsieht. Der Bootloader liegt beim C3 bei 0x0, beim C5 bei 0x2000.
bundle_esp() {
    local env="$1" boot_offset="$2"
    local meta boot_app0
    meta="$(pio project metadata -e "$env" --json-output)"
    boot_app0="$(python3 - "$meta" "$env" "$boot_offset" <<'PY'
import json, sys
meta, env, boot = json.loads(sys.argv[1]), sys.argv[2], int(sys.argv[3], 16)
extra = meta[env]["extra"]
offsets = {img["path"].rsplit("/", 1)[-1]: int(img["offset"], 16) for img in extra["flash_images"]}
expected = {"bootloader.bin": boot, "partitions.bin": 0x8000, "boot_app0.bin": 0xE000}
# Adresse der ersten App-Partition aus der Partitionstabelle (Einträge à 32 Byte, Magic AA 50)
table = open(next(i["path"] for i in extra["flash_images"] if i["path"].endswith("partitions.bin")), "rb").read()
app = None
for i in range(0, len(table), 32):
    e = table[i:i + 32]
    if e[:2] != b"\xaa\x50":
        break
    if e[2] == 0x00:  # type app
        app = int.from_bytes(e[4:8], "little")
        break
if offsets != expected or app != 0x10000:
    sys.exit(f"{env}: unerwartete Flash-Adressen {offsets}, App {app}")
print(next(i["path"] for i in extra["flash_images"] if i["path"].endswith("boot_app0.bin")))
PY
)"
    cp ".pio/build/$env/bootloader.bin" "$out/${env}_bootloader.bin"
    cp ".pio/build/$env/partitions.bin" "$out/${env}_partitions.bin"
    cp "$boot_app0" "$out/${env}_boot_app0.bin"
    cp ".pio/build/$env/firmware.bin" "$out/${env}_app.bin"
}
bundle_esp xiao_esp32c3 0x0
bundle_esp xiao_esp32c5 0x2000

sed -n 's/^#define BUSYLIGHT_FW_VERSION "\(.*\)"/\1/p' src/protocol.h > "$out/VERSION"
echo "Firmware $(cat "$out/VERSION") gebündelt in $out"
