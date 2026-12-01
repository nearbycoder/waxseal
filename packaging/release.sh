#!/usr/bin/env bash
# Assembles a Waxseal release from the CI build of a tag plus the locally built macOS disk image,
# and (with --publish) posts it on the public nearbycoder/waxseal-site repository.
#
#   packaging/release.sh v1.0.0-beta.1 [--run <Build run id>] [--publish]
#
# 1. Downloads the tag's Build artifacts (Linux, Windows) from the source repository.
# 2. Adds dist/Waxseal-<version>-macos-universal.dmg from
#    `packaging/macos/build-app.sh --universal --dmg` (signed and notarized when set up).
# 3. Writes SHA256SUMS and the signed update manifest, site/src/static/updates/latest.json,
#    with the update key in UPDATE_SIGNING_KEY_FILE (default .dev-keys/update-signing.seed).
#    It also fills in the sizes and date in site/src/data/release.json.
# 4. --publish: creates or updates the GitHub release (a pre-release while the version has a
#    pre-release suffix) and uploads every file. Then publish the website
#    (site/scripts/publish.sh) so the download links and the update manifest go live.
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
PUBLIC_REPO=nearbycoder/waxseal-site
KEY=${UPDATE_SIGNING_KEY_FILE:-.dev-keys/update-signing.seed}
OUT=dist/release-$VERSION
FILES=$OUT/files

if [ -z "$RUN" ]; then
  RUN=$(gh run list --workflow build.yml --branch "$TAG" --status success --limit 1 --json databaseId --jq '.[0].databaseId')
fi
[ -n "$RUN" ] && [ "$RUN" != "null" ] || { echo "no successful Build run for $TAG; pass --run <id>" >&2; exit 1; }

rm -rf "$OUT"; mkdir -p "$FILES"
echo "==> Downloading the artifacts of run $RUN"
gh run download "$RUN" -D "$OUT/ci"
cp "$OUT"/ci/waxseal-linux/* "$OUT"/ci/waxseal-windows/* "$FILES/"
DMG="dist/Waxseal-$VERSION-macos-universal.dmg"
[ -f "$DMG" ] || { echo "missing $DMG: run packaging/macos/build-app.sh --universal --dmg" >&2; exit 1; }
cp "$DMG" "$FILES/"

expected=(
  "Waxseal-$VERSION-macos-universal.dmg"
  "Waxseal-$VERSION-windows-x64-setup.exe"
  "Waxseal-$VERSION-windows-x64-portable.zip"
  "Waxseal-$VERSION-linux-x86_64.AppImage"
  "waxseal_${VERSION}_amd64.deb"
)
for f in "${expected[@]}"; do [ -f "$FILES/$f" ] || { echo "missing $f" >&2; exit 1; }; done
(cd "$FILES" && shasum -a 256 "${expected[@]}" > SHA256SUMS)
echo "==> Checksums"; cat "$FILES/SHA256SUMS"

echo "==> Update manifest"
mkdir -p site/src/static/updates
python3 - "$VERSION" "$TAG" "$FILES" "$PUBLIC_REPO" <<'PY'
import hashlib, json, os, re, sys, datetime
version, tag, files, repo = sys.argv[1:5]
date = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")
names = {
    "macos-universal": f"Waxseal-{version}-macos-universal.dmg",
    "windows-x64": f"Waxseal-{version}-windows-x64-setup.exe",
    "windows-x64-portable": f"Waxseal-{version}-windows-x64-portable.zip",
    "linux-x86_64-appimage": f"Waxseal-{version}-linux-x86_64.AppImage",
    "linux-amd64-deb": f"waxseal_{version}_amd64.deb",
}
assets = {}
for key, name in names.items():
    path = os.path.join(files, name)
    data = open(path, "rb").read()
    assets[key] = {"url": f"https://github.com/{repo}/releases/download/{tag}/{name}", "sha256": hashlib.sha256(data).hexdigest(), "size": len(data)}
# Release notes: this version's section of CHANGELOG.md, first paragraph.
notes = ""
log = open("CHANGELOG.md", encoding="utf-8").read()
m = re.search(r"^## " + re.escape(version) + r"\b.*?\n(.*?)(?=^## |\Z)", log, re.S | re.M)
if m:
    notes = m.group(1).strip().split("\n\n")[0].replace("\n", " ")
manifest = {
    "version": version,
    "date": date,
    "notes": notes or f"Waxseal {version}",
    "page": "https://nearbycoder.github.io/waxseal-site/#download",
    "assets": assets,
    "prerelease": "-" in version,
}
json.dump(manifest, open("site/src/static/updates/latest.json", "w"), indent=2)
# The website's download section shows sizes and the date.
rel_path = "site/src/data/release.json"
rel = json.load(open(rel_path))
rel["version"], rel["date"], rel["prerelease"] = version, date, "-" in version
for platform in rel["platforms"]:
    for f in platform["files"]:
        name = f["file"].replace("{version}", version)
        p = os.path.join(files, name)
        if os.path.exists(p):
            f["size"] = os.path.getsize(p)
json.dump(rel, open(rel_path, "w"), indent=2)
open(rel_path, "a").write("\n")
PY
cargo xtask sign-manifest --key "$KEY" site/src/static/updates/latest.json

if [ "$PUBLISH" = 1 ]; then
  echo "==> Publishing on $PUBLIC_REPO"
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
print("Checksums are in `SHA256SUMS`. These builds are not code-signed yet; the website's download section explains how to open them on each system.")
PY
  if gh release view "$TAG" -R "$PUBLIC_REPO" >/dev/null 2>&1; then
    gh release upload "$TAG" -R "$PUBLIC_REPO" --clobber "$FILES"/*
    gh release edit "$TAG" -R "$PUBLIC_REPO" --notes-file "$NOTES" "${PRE[@]}"
  else
    gh release create "$TAG" -R "$PUBLIC_REPO" --target main --title "Waxseal $VERSION" --notes-file "$NOTES" "${PRE[@]}" "$FILES"/*
  fi
  echo "==> Released: https://github.com/$PUBLIC_REPO/releases/tag/$TAG"
  echo "    Now publish the website so the manifest and sizes go live: site/scripts/publish.sh <checkout>"
fi
