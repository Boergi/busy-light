# shellcheck shell=bash disable=SC2034
# Gemeinsame Variablen für die Packaging-Skripte (wird per `source` eingebunden).
set -euo pipefail

PACKAGING_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_DIR="$(cd "$PACKAGING_DIR/.." && pwd)"
DIST_DIR="$APP_DIR/dist"
BUILD_DIR="$APP_DIR/target/packaging"

# Version aus Cargo.toml ([package] version = "x.y.z")
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$APP_DIR/Cargo.toml" | head -n1)"
[ -n "$VERSION" ] || { echo "Version in Cargo.toml nicht gefunden" >&2; exit 1; }

APP_NAME="Busy Light"
BUNDLE_ID="de.busylight.BusyLight"

if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
fi

# Quellpfade in der Binary neutralisieren, sonst steht der Benutzername in Panic-Meldungen.
# Trenner 0x1f, weil Pfade Leerzeichen enthalten dürfen. Bei mehreren Treffern gilt der letzte.
SEP=$'\x1f'
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/home${SEP}--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo${SEP}--remap-path-prefix=$APP_DIR=/busylight"

mkdir -p "$DIST_DIR" "$BUILD_DIR"
