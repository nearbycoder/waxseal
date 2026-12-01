#!/usr/bin/env bash
# Notarizes and staples a Developer ID-signed Waxseal disk image.
#
#   packaging/macos/notarize.sh dist/Waxseal-<version>-macos-universal.dmg
#
# Credentials, one of:
#   APPLE_API_KEY_PATH (an App Store Connect .p8 key), APPLE_API_KEY_ID, APPLE_API_ISSUER
#   APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD (an app-specific password)
# Without them it says so and exits 0: the image stays signed but not notarized, and Gatekeeper
# warns on first open (see the download page's notes).
set -euo pipefail
FILE=${1:?usage: notarize.sh <file.dmg>}
if [ -n "${APPLE_API_KEY_PATH:-}" ]; then
  AUTH=(--key "$APPLE_API_KEY_PATH" --key-id "${APPLE_API_KEY_ID:?}" --issuer "${APPLE_API_ISSUER:?}")
elif [ -n "${APPLE_ID:-}" ]; then
  AUTH=(--apple-id "$APPLE_ID" --team-id "${APPLE_TEAM_ID:?}" --password "${APPLE_APP_PASSWORD:?}")
else
  echo "notarize: no credentials set; skipping (signed, not notarized)" >&2
  exit 0
fi
codesign --verify --strict "$FILE"
xcrun notarytool submit "$FILE" "${AUTH[@]}" --wait --timeout 45m
xcrun stapler staple "$FILE"
xcrun stapler validate "$FILE"
spctl --assess --type open --context context:primary-signature -v "$FILE"
echo "notarized $FILE"
