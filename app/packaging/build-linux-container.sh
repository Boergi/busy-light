#!/usr/bin/env bash
# Baut das Linux-.deb in einem Debian-12-Container (podman oder docker), z. B. von macOS aus.
#   ./build-linux-container.sh            # amd64 (Standard)
#   ./build-linux-container.sh arm64      # arm64
# Der Container läuft in der nativen Architektur des Rechners. Weicht die gewünschte ab
# (z. B. amd64 auf Apple Silicon), wird im Container cross-kompiliert (Debian-Multiarch).
# Emulation per QEMU ist bewusst nicht im Spiel: rustc stürzt darunter ab.
source "$(dirname "$0")/common.sh"

ARCH="${1:-amd64}"
case "$ARCH" in
    amd64|arm64) ;;
    *) echo "Unbekannte Architektur: $ARCH (amd64 oder arm64)" >&2; exit 1 ;;
esac

RUNTIME="${CONTAINER_RUNTIME:-$(command -v podman || command -v docker || true)}"
[ -n "$RUNTIME" ] || { echo "Weder podman noch docker gefunden" >&2; exit 1; }

# Debian 12 (glibc 2.36): läuft auf Debian 12+, Ubuntu 22.04+ und Ableitungen
IMAGE="docker.io/library/rust:1-bookworm"

case "$(uname -m)" in
    arm64|aarch64) HOST_PLATFORM=linux/arm64 ;;
    *) HOST_PLATFORM=linux/amd64 ;;
esac

"$RUNTIME" run --rm --platform "$HOST_PLATFORM" \
    -v "$APP_DIR:/src" \
    -v "busylight-cargo-registry:/usr/local/cargo/registry" \
    -e DEB_ARCH="$ARCH" \
    -w /src \
    "$IMAGE" \
    bash -euc '
        NATIVE="$(dpkg --print-architecture)"
        export CARGO_TARGET_DIR="/src/target/container-linux-$NATIVE"
        DEPS="libgtk-3-dev libxdo-dev libayatana-appindicator3-dev libudev-dev"
        if [ "$DEB_ARCH" = "$NATIVE" ]; then
            PKGS="pkg-config $DEPS"
        else
            dpkg --add-architecture "$DEB_ARCH"
            PKGS="pkg-config crossbuild-essential-$DEB_ARCH"
            for d in $DEPS; do PKGS="$PKGS $d:$DEB_ARCH"; done
        fi
        apt-get update -qq
        DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
            $PKGS dpkg-dev python3 >/dev/null
        ./packaging/build-linux.sh
    '
