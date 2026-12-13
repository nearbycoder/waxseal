#!/usr/bin/env bash
# Builds dist/Waxseal.app (and optionally dist/Waxseal-macos-universal.dmg).
#
#   packaging/macos/build-app.sh [--universal] [--dmg] [--skip-build]
#
# Signing: set MACOS_SIGN_IDENTITY="Developer ID Application: … (TEAMID)" to sign with the
# hardened runtime; otherwise the bundle is signed ad hoc (fine for local runs and unsigned
# releases). Notarization is a separate step (packaging/macos/notarize.sh) and needs
# APPLE_ID / APPLE_TEAM_ID / APPLE_APP_PASSWORD (or an App Store Connect API key).
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
UNIVERSAL=0; DMG=0; SKIP_BUILD=0
for a in "$@"; do
  case "$a" in
    --universal) UNIVERSAL=1 ;;
    --dmg) DMG=1 ;;
    --skip-build) SKIP_BUILD=1 ;;
    *) echo "unknown option $a" >&2; exit 2 ;;
  esac
done
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
SHORT=${VERSION%%-*}
BUILD=${GITHUB_RUN_NUMBER:-$(git rev-list --count HEAD 2>/dev/null || echo 1)}
BINS="waxseal waxseal-stt waxseal-llm"
FEATURES="waxseal-stt/metal,waxseal-llm/metal${EXTRA_FEATURES:+,$EXTRA_FEATURES}"
HOST_ARCH=$(uname -m)
if [ "$HOST_ARCH" = "arm64" ]; then
  HOST_TARGET="aarch64-apple-darwin"
else
  HOST_TARGET="x86_64-apple-darwin"
fi

. packaging/engine-cpu.sh
build_target() {
  local target=$1
  engine_cpu_env "${target%%-*}" "$target" target
  MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release --locked --target "$target" -p waxseal -p waxseal-stt -p waxseal-llm --features "$FEATURES"
}

if [ "$SKIP_BUILD" = 0 ]; then
  if [ "$UNIVERSAL" = 1 ]; then
    build_target aarch64-apple-darwin
    build_target x86_64-apple-darwin
  else
    build_target "$HOST_TARGET"
  fi
fi

APP=dist/Waxseal.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
for b in $BINS; do
  if [ "$UNIVERSAL" = 1 ]; then
    lipo -create -output "$APP/Contents/MacOS/$b" "target/aarch64-apple-darwin/release/$b" "target/x86_64-apple-darwin/release/$b"
  else
    cp "target/$HOST_TARGET/release/$b" "$APP/Contents/MacOS/$b"
  fi
done
sed -e "s/@SHORT_VERSION@/$SHORT/" -e "s/@BUILD@/$BUILD/" packaging/macos/Info.plist.in > "$APP/Contents/Info.plist"
cp packaging/icons/waxseal.icns "$APP/Contents/Resources/waxseal.icns"
for f in THIRD_PARTY_NOTICES.md LICENSE; do
  if [ -f "$f" ]; then cp "$f" "$APP/Contents/Resources/"; fi
done
printf 'APPL????' > "$APP/Contents/PkgInfo"

IDENTITY=${MACOS_SIGN_IDENTITY:--}
if [ "$IDENTITY" = "-" ]; then
  echo "signing ad hoc (set MACOS_SIGN_IDENTITY for Developer ID)"
  for b in waxseal-stt waxseal-llm; do codesign --force --sign - "$APP/Contents/MacOS/$b"; done
  codesign --force --sign - "$APP"
else
  for b in waxseal-stt waxseal-llm; do
    codesign --force --options runtime --timestamp --sign "$IDENTITY" "$APP/Contents/MacOS/$b"
  done
  codesign --force --options runtime --timestamp --entitlements packaging/macos/entitlements.plist --sign "$IDENTITY" "$APP"
fi
codesign --verify --deep --strict "$APP"
echo "built $APP ($VERSION)"

if [ "$DMG" = 1 ]; then
  NAME="Waxseal-macos-universal.dmg"
  [ "$UNIVERSAL" = 1 ] || NAME="Waxseal-macos-arm64.dmg"
  STAGE=$(mktemp -d)
  trap 'rm -rf "${STAGE:-}"' EXIT
  cp -R "$APP" "$STAGE/"
  ln -s /Applications "$STAGE/Applications"
  rm -f "dist/$NAME"
  hdiutil create -volname "Waxseal" -srcfolder "$STAGE" -ov -format UDZO -fs HFS+ "dist/$NAME" >/dev/null
  rm -rf "$STAGE"
  STAGE=""
  if [ "$IDENTITY" != "-" ]; then codesign --force --sign "$IDENTITY" --timestamp "dist/$NAME"; fi
  echo "built dist/$NAME"
fi
