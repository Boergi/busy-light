#!/usr/bin/env bash
# Baut busylight.exe (x86_64-pc-windows-gnu, Cross-Compile mit mingw-w64) und den
# NSIS-Installer BusyLight-<version>-setup.exe nach app/dist/.
# Läuft unter macOS und Linux. Voraussetzungen:
#   macOS:  brew install mingw-w64 makensis
#   Debian: sudo apt install gcc-mingw-w64-x86-64 nsis
source "$(dirname "$0")/common.sh"

TARGET=x86_64-pc-windows-gnu
WINDRES="${WINDRES:-x86_64-w64-mingw32-windres}"
command -v "$WINDRES" >/dev/null || { echo "$WINDRES fehlt (mingw-w64 installieren)" >&2; exit 1; }
command -v makensis >/dev/null || { echo "makensis fehlt (NSIS installieren)" >&2; exit 1; }

WORK="$BUILD_DIR/windows"
rm -rf "$WORK"
mkdir -p "$WORK"

# Ressourcen für die .exe: Icon, Manifest, Versionsinfo
python3 "$PACKAGING_DIR/make_icon.py" ico "$WORK/busylight.ico"
IFS=. read -r V1 V2 V3 <<<"${VERSION%%-*}"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@VERSION_COMMA@/${V1:-0},${V2:-0},${V3:-0},0/g" \
    "$PACKAGING_DIR/windows/busylight.rc" > "$WORK/busylight.rc"
cp "$PACKAGING_DIR/windows/busylight.manifest" "$WORK/"
(cd "$WORK" && "$WINDRES" -O coff -i busylight.rc -o busylight-res.o)
# Prüfsumme im Dateinamen: Cargo verfolgt nur die Flags, nicht das Objekt selbst.
# So wird bei geänderten Ressourcen (Icon, Version) neu gelinkt.
RES="$WORK/busylight-res-$(shasum -a 256 "$WORK/busylight-res.o" | cut -c1-12).o"
mv "$WORK/busylight-res.o" "$RES"

# Ressourcen-Objekt mit dazulinken. CARGO_ENCODED_RUSTFLAGS (Trenner 0x1f),
# weil der Pfad Leerzeichen enthalten darf; gilt dank --target nur für die App, nicht für build.rs.
export CARGO_ENCODED_RUSTFLAGS="-C"$'\x1f'"link-arg=$RES"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-x86_64-w64-mingw32-gcc}"

cd "$APP_DIR"
rustup target add "$TARGET" >/dev/null
cargo build --release --locked --target "$TARGET"
EXE="$APP_DIR/target/$TARGET/release/busylight.exe"
cp "$EXE" "$DIST_DIR/busylight.exe"

SETUP="$DIST_DIR/BusyLight-$VERSION-setup.exe"
# makensis braucht eine UTF-8-Locale, sonst „Bad text encoding“
NSIS_LOCALE=en_US.UTF-8; [ "$(uname)" = Linux ] && NSIS_LOCALE=C.UTF-8
LC_ALL="$NSIS_LOCALE" makensis -V2 -INPUTCHARSET UTF8 \
    "-DVERSION=${VERSION%%-*}" \
    "-DEXE=$EXE" \
    "-DICON=$WORK/busylight.ico" \
    "-DOUTFILE=$SETUP" \
    "$PACKAGING_DIR/windows/installer.nsi"

echo
echo "Fertig:"
echo "  $DIST_DIR/busylight.exe"
echo "  $SETUP"
