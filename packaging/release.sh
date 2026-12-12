#!/usr/bin/env bash
# Syncs a GitHub Release on nearbycoder/waxseal into the website's signed update manifest
# (`site/src/static/updates/latest.json`) and download metadata (`site/src/data/release.json`).
#
#   packaging/release.sh v1.0.0 [--run <Build run id>] [--publish]
#
# Normal releases are built and published automatically by `.github/workflows/build.yml` when
# a `v*` tag is pushed. This script handles signing the update manifest (using the local private
# key in UPDATE_SIGNING_KEY_FILE, default `.dev-keys/update-signing.seed`) and updating the
# website's file sizes, or assembling & publishing a release manually from a workflow run.
set -euo pipefail
cd "$(dirname "$0")/.."

TAG=${1:?usage: release.sh <tag> [--run <id>] [--publish]}
shift
RUN=""
PUBLISH=0
while [ $# -gt 0 ]; do
  case "$1" in
    --run) RUN=$2; shift 2 ;;
    --publish) PUBLISH=1; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
VERSION=${TAG#v}
RELEASE_REPO=nearbycoder/waxseal
KEY=${UPDATE_SIGNING_KEY_FILE:-.dev-keys/update-signing.seed}
OUT=dist/release-$VERSION
FILES=$OUT/files

rm -rf "$OUT"; mkdir -p "$FILES"
if [ -n "$RUN" ]; then
  echo "==> Downloading the artifacts of run $RUN"
  gh run download "$RUN" -R "$RELEASE_REPO" -D "$OUT/ci"
  cp "$OUT"/ci/waxseal-linux/* "$OUT"/ci/waxseal-windows/* "$OUT"/ci/waxseal-macos/* "$FILES/"
else
  echo "==> Downloading release assets for $TAG from $RELEASE_REPO"
  gh release download "$TAG" -R "$RELEASE_REPO" -D "$FILES"
fi

expected=(
  "Waxseal-macos-universal.dmg"
  "Waxseal-windows-x64-setup.exe"
  "Waxseal-windows-x64-portable.zip"
  "Waxseal-linux-x86_64.AppImage"
  "waxseal-linux-amd64.deb"
)
for f in "${expected[@]}"; do [ -f "$FILES/$f" ] || { echo "missing $f" >&2; exit 1; }; done
(cd "$FILES" && shasum -a 256 "${expected[@]}" > SHA256SUMS)
echo "==> Checksums"; cat "$FILES/SHA256SUMS"

echo "==> Update manifest"
mkdir -p site/src/static/updates
python3 - "$VERSION" "$TAG" "$FILES" "$RELEASE_REPO" <<'PY'
import hashlib, json, os, re, sys, datetime
version, tag, files, repo = sys.argv[1:5]
date = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")
names = {
    "macos-universal": "Waxseal-macos-universal.dmg",
    "windows-x64": "Waxseal-windows-x64-setup.exe",
    "windows-x64-portable": "Waxseal-windows-x64-portable.zip",
    "linux-x86_64-appimage": "Waxseal-linux-x86_64.AppImage",
    "linux-amd64-deb": "waxseal-linux-amd64.deb",
}
assets = {}
for key, name in names.items():
    path = os.path.join(files, name)
    h = hashlib.sha256()
    size = 0
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
            size += len(chunk)
    assets[key] = {
        "url": f"https://github.com/{repo}/releases/download/{tag}/{name}",
        "sha256": h.hexdigest(),
        "size": size,
    }
notes = ""
with open("CHANGELOG.md", encoding="utf-8") as f:
    log = f.read()
m = re.search(r"^## " + re.escape(version) + r"\b.*?\n(.*?)(?=^## |\Z)", log, re.S | re.M)
if m:
    notes = m.group(1).strip().split("\n\n")[0].replace("\n", " ")
manifest = {
    "version": version,
    "date": date,
    "notes": notes or f"Waxseal {version}",
    "page": f"https://github.com/{repo}/releases/tag/{tag}",
    "assets": assets,
    "prerelease": "-" in version,
}
with open("site/src/static/updates/latest.json", "w", encoding="utf-8") as f:
    json.dump(manifest, f, indent=2)
rel_path = "site/src/data/release.json"
if os.path.exists(rel_path):
    with open(rel_path, encoding="utf-8") as f:
        rel = json.load(f)
    rel["version"], rel["date"], rel["prerelease"] = version, date, "-" in version
    for platform in rel["platforms"]:
        for f in platform["files"]:
            name = f["file"].replace("{version}", version)
            p = os.path.join(files, name)
            if os.path.exists(p):
                f["size"] = os.path.getsize(p)
    with open(rel_path, "w", encoding="utf-8") as f:
        json.dump(rel, f, indent=2)
        f.write("\n")
PY
cargo xtask sign-manifest --key "$KEY" site/src/static/updates/latest.json
cargo xtask verify-manifest site/src/static/updates/latest.json --files "$FILES"

if [ "$PUBLISH" = 1 ]; then
  echo "==> Publishing on $RELEASE_REPO"
  PRE=(); [[ "$VERSION" == *-* ]] && PRE=(--prerelease)
  NOTES="$OUT/notes.md"
  python3 - "$VERSION" > "$NOTES" <<'PY'
import re, sys
version = sys.argv[1]
log = open("CHANGELOG.md", encoding="utf-8").read()
m = re.search(r"^## " + re.escape(version) + r"\b.*?\n(.*?)(?=^## |\Z)", log, re.S | re.M)
body = m.group(1).strip() if m else f"Waxseal {version}"
print(body)
print()
print("Checksums are in `SHA256SUMS`. These builds are currently unsigned; see the README and download page for first-launch instructions on macOS, Windows and Linux.")
PY
  if gh release view "$TAG" -R "$RELEASE_REPO" >/dev/null 2>&1; then
    gh release upload "$TAG" -R "$RELEASE_REPO" --clobber "$FILES"/*
    gh release edit "$TAG" -R "$RELEASE_REPO" --notes-file "$NOTES" "${PRE[@]}"
  else
    gh release create "$TAG" -R "$RELEASE_REPO" --target main --title "Waxseal $VERSION" --notes-file "$NOTES" "${PRE[@]}" "$FILES"/*
  fi
  echo "==> Released: https://github.com/$RELEASE_REPO/releases/tag/$TAG"
fi
echo "Next: publish the website so updates/latest.json and download sizes go live: site/scripts/publish.sh <checkout>"
