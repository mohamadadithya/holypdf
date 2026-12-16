#!/bin/sh
# Downloads prebuilt PDFium from https://github.com/bblanchon/pdfium-binaries.
#   android: libpdfium.so for each app ABI, into android/app/src/main/jniLibs/
#   host:    libpdfium for this machine, into core/pdfium/lib/ (used by cargo test)
# The version must match the pdfium_<version> feature of pdfium-render in core/holypdf-core/Cargo.toml.
set -eu

VERSION=8179
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BASE_URL="https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$VERSION"

# Stamps live outside jniLibs, where any extra file would be packaged into the APK.
STAMPS="$ROOT/core/pdfium/stamps"
LICENSES="$ROOT/core/pdfium/licenses"

fetch() { # <archive name> <file inside archive> <destination file>
    stamp="$STAMPS/$1.$VERSION"
    [ -f "$stamp" ] && [ -f "$3" ] && [ -f "$LICENSES/LICENSE" ] && return 0
    mkdir -p "$(dirname "$3")"
    work=$(mktemp -d)
    curl -fsSL "$BASE_URL/$1.tgz" | tar -xz -C "$work"
    mv "$work/$2" "$3"
    # The licenses of PDFium and the libraries built into it; the app shows them.
    rm -rf "$LICENSES"
    mkdir -p "$LICENSES"
    mv "$work/LICENSE" "$work/licenses" "$LICENSES/"
    rm -rf "$work"
    mkdir -p "$STAMPS"
    rm -f "$STAMPS/$1".*
    touch "$stamp"
}

case "${1:-}" in
android)
    jni="$ROOT/android/app/src/main/jniLibs"
    fetch pdfium-android-arm64 lib/libpdfium.so "$jni/arm64-v8a/libpdfium.so"
    fetch pdfium-android-arm lib/libpdfium.so "$jni/armeabi-v7a/libpdfium.so"
    fetch pdfium-android-x64 lib/libpdfium.so "$jni/x86_64/libpdfium.so"
    ;;
host)
    case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) fetch pdfium-mac-arm64 lib/libpdfium.dylib "$ROOT/core/pdfium/lib/libpdfium.dylib" ;;
    Linux-x86_64) fetch pdfium-linux-x64 lib/libpdfium.so "$ROOT/core/pdfium/lib/libpdfium.so" ;;
    *) echo "No PDFium host build configured for $(uname -s)-$(uname -m)" >&2; exit 1 ;;
    esac
    ;;
*)
    echo "usage: $0 android|host" >&2
    exit 2
    ;;
esac
