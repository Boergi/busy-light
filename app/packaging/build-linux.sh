#!/usr/bin/env bash
# Baut busylight unter Linux (Debian/Ubuntu) und packt busylight_<version>_<arch>.deb nach app/dist/.
# Läuft direkt auf einem Linux-Rechner oder über build-linux-container.sh (z. B. von macOS aus).
# Build-Abhängigkeiten:
#   sudo apt install build-essential pkg-config libgtk-3-dev libxdo-dev \
#       libayatana-appindicator3-dev libudev-dev dpkg-dev python3
source "$(dirname "$0")/common.sh"

[ "$(uname)" = "Linux" ] || { echo "Nur unter Linux ausführbar (sonst build-linux-container.sh)" >&2; exit 1; }

# Cross-Build: DEB_ARCH=amd64|arm64 setzen (braucht crossbuild-essential-<arch> und die
# -dev-Pakete als :<arch>, siehe build-linux-container.sh). Ohne DEB_ARCH: native Architektur.
NATIVE_ARCH="$(dpkg --print-architecture)"
ARCH="${DEB_ARCH:-$NATIVE_ARCH}"
TARGET_DIR="${CARGO_TARGET_DIR:-$APP_DIR/target}"

cd "$APP_DIR"
if [ "$ARCH" = "$NATIVE_ARCH" ]; then
    cargo build --release --locked
    BIN="$TARGET_DIR/release/busylight"
else
    case "$ARCH" in
        amd64) RUST_TARGET=x86_64-unknown-linux-gnu;  GNU_TYPE=x86_64-linux-gnu ;;
        arm64) RUST_TARGET=aarch64-unknown-linux-gnu; GNU_TYPE=aarch64-linux-gnu ;;
        *) echo "Cross-Build für $ARCH nicht unterstützt" >&2; exit 1 ;;
    esac
    rustup target add "$RUST_TARGET" >/dev/null
    TARGET_ENV="$(echo "$RUST_TARGET" | tr 'a-z-' 'A-Z_')"
    export "CARGO_TARGET_${TARGET_ENV}_LINKER=$GNU_TYPE-gcc"
    export "CC_${RUST_TARGET//-/_}=$GNU_TYPE-gcc"
    export PKG_CONFIG_ALLOW_CROSS=1
    export PKG_CONFIG_LIBDIR="/usr/lib/$GNU_TYPE/pkgconfig:/usr/share/pkgconfig"
    export DEB_HOST_ARCH="$ARCH"
    cargo build --release --locked --target "$RUST_TARGET"
    BIN="$TARGET_DIR/$RUST_TARGET/release/busylight"
fi

WORK="$BUILD_DIR/linux-$ARCH"
PKG="$WORK/pkg"
rm -rf "$WORK"
mkdir -p "$PKG/DEBIAN" "$PKG/usr/bin" "$PKG/usr/share/applications" "$PKG/usr/share/doc/busylight"

install -m 0755 "$BIN" "$PKG/usr/bin/busylight"

for s in 16 32 48 64 128 256 512; do
    d="$PKG/usr/share/icons/hicolor/${s}x${s}/apps"
    mkdir -p "$d"
    python3 "$PACKAGING_DIR/make_icon.py" png "$s" "$d/busylight.png"
done

cat > "$PKG/usr/share/applications/$BUNDLE_ID.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=$APP_NAME
Comment=Zeigt per USB-Lampe an, ob du gerade im Meeting bist
Exec=busylight
Icon=busylight
Terminal=false
Categories=Utility;
Keywords=busy;meeting;mikrofon;lampe;
StartupNotify=false
EOF

cat > "$PKG/usr/share/doc/busylight/README.Debian" <<'EOF'
Busy Light – Tray-App

Zugriff auf die Lampe (/dev/ttyACM*) braucht die Gruppe "dialout":
    sudo usermod -aG dialout "$USER"     # danach ab- und wieder anmelden
Unter GNOME zeigt der Tray nur mit der Extension
"AppIndicator and KStatusNotifierItem Support" etwas an.
EOF

# Bibliotheksabhängigkeiten der Binary ermitteln (libc, gtk, xdo, udev …)
mkdir -p "$WORK/debian"
echo "Source: busylight" > "$WORK/debian/control"
SHLIBS="$(cd "$WORK" && dpkg-shlibdeps -O "$PKG/usr/bin/busylight" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')"
# Der Tray lädt die AppIndicator-Bibliothek erst zur Laufzeit (dlopen), pactl ist ein externes Programm.
DEPENDS="$SHLIBS"
for dep in "libgtk-3-0" "libxdo3" "libayatana-appindicator3-1 | libappindicator3-1" "pulseaudio-utils"; do
    case ", $DEPENDS" in
        *", ${dep%% *}"[\ ,]*|*", ${dep%% *}") ;;  # schon drin (ggf. mit Versionsangabe)
        *) DEPENDS="${DEPENDS:+$DEPENDS, }$dep" ;;
    esac
done

SIZE_KB="$(du -sk "$PKG/usr" | cut -f1)"
cat > "$PKG/DEBIAN/control" <<EOF
Package: busylight
Version: $VERSION
Section: utils
Priority: optional
Architecture: $ARCH
Maintainer: Busy Light <busylight@localhost>
Installed-Size: $SIZE_KB
Depends: $DEPENDS
Recommends: systemd
Description: Tray-App für das USB Busy Light
 Erkennt, ob ein Programm gerade das Mikrofon benutzt, und schaltet das
 Busy Light (RP2040-Zero / XIAO ESP32 + WS2812) per USB-Seriell auf Rot.
 Bei gesperrtem Bildschirm zeigt die Lampe Gelb (abwesend).
EOF

DEB="$DIST_DIR/busylight_${VERSION}_${ARCH}.deb"
dpkg-deb --root-owner-group --build "$PKG" "$DEB"
dpkg-deb --info "$DEB"
dpkg-deb --contents "$DEB"

echo
echo "Fertig: $DEB"
