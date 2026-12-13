#!/usr/bin/env bash
# Builds Waxseal for Linux x86-64 into dist/: an AppImage and a .deb.
#
#   packaging/linux/build.sh [--skip-build] [--gpu]
#
# --gpu also builds the Vulkan engines (waxseal-stt-gpu, waxseal-llm-gpu; needs the Vulkan
# SDK's headers and glslc). The app tries them first and falls back to the CPU engines.
# Needs: cargo, cmake, clang, pkg-config, libasound2-dev, libfontconfig1-dev, libwayland-dev,
# libxkbcommon-dev, dpkg-deb, curl, sha256sum.
set -euo pipefail
cd "$(dirname "$0")/../.."

SKIP_BUILD=0
GPU=0
for arg in "$@"; do
  case "$arg" in
    --skip-build) SKIP_BUILD=1 ;;
    --gpu) GPU=1 ;;
    *) echo "unknown option $arg" >&2; exit 2 ;;
  esac
done

APP_ID=io.github.nearbycoder.waxseal
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/waxseal/Cargo.toml | head -1)
[ -n "$VERSION" ] || VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
DEB_VERSION=${VERSION/-/\~}
DIST=dist
WORK=target/package-linux
mkdir -p "$DIST"
rm -rf "$WORK"; mkdir -p "$WORK"

# Pinned packaging tools, checked against their published SHA-256.
APPIMAGETOOL_URL=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

fetch() { # url sha256 out
  if [ ! -f "$3" ] || ! echo "$2  $3" | sha256sum -c --status; then
    local tmp="$3.tmp.$$"
    trap 'rm -f "$tmp"' RETURN
    curl -fsSL --retry 3 -o "$tmp" "$1"
    echo "$2  $tmp" | sha256sum -c --quiet
    mv -f "$tmp" "$3"
  fi
}

. packaging/engine-cpu.sh
if [ "$SKIP_BUILD" = 0 ]; then
  cargo build --release --locked -p waxseal
  engine_cpu_env x86_64 "" target
  cargo build --release --locked -p waxseal-stt -p waxseal-llm
  if [ "$GPU" = 1 ]; then
    engine_cpu_env x86_64 "" target/gpu
    CARGO_TARGET_DIR=target/gpu cargo build --release --locked -p waxseal-stt -p waxseal-llm \
      --features waxseal-stt/vulkan,waxseal-llm/vulkan
  fi
fi

BINS=(waxseal waxseal-stt waxseal-llm)
stage_bins() { # dest dir
  mkdir -p "$1"
  for b in "${BINS[@]}"; do install -m 0755 "target/release/$b" "$1/$b"; done
  if [ -f target/gpu/release/waxseal-stt ] && [ -f target/gpu/release/waxseal-llm ]; then
    install -m 0755 target/gpu/release/waxseal-stt "$1/waxseal-stt-gpu"
    install -m 0755 target/gpu/release/waxseal-llm "$1/waxseal-llm-gpu"
  fi
}
stage_share() { # prefix (…/usr)
  install -Dm 0644 packaging/linux/$APP_ID.desktop "$1/share/applications/$APP_ID.desktop"
  install -Dm 0644 packaging/linux/$APP_ID.metainfo.xml "$1/share/metainfo/$APP_ID.metainfo.xml"
  for s in 16 24 32 48 64 128 256 512; do
    install -Dm 0644 "packaging/icons/icon-$s.png" "$1/share/icons/hicolor/${s}x${s}/apps/$APP_ID.png"
  done
  for f in THIRD_PARTY_NOTICES.md LICENSE; do
    [ -f "$f" ] && install -Dm 0644 "$f" "$1/share/doc/waxseal/$f"
  done
  return 0
}

# --- AppImage ---------------------------------------------------------------------------
APPDIR="$WORK/Waxseal.AppDir"
stage_bins "$APPDIR/usr/bin"
stage_share "$APPDIR/usr"
cp packaging/linux/$APP_ID.desktop "$APPDIR/$APP_ID.desktop"
cp packaging/icons/icon-256.png "$APPDIR/$APP_ID.png"
cp packaging/icons/icon-256.png "$APPDIR/.DirIcon"
# The engines use OpenMP; bring its runtime along rather than rely on the system's.
mkdir -p "$APPDIR/usr/lib"
GOMP=$(gcc -print-file-name=libgomp.so.1)
[ -f "$GOMP" ] && cp -L "$GOMP" "$APPDIR/usr/lib/libgomp.so.1"
cat > "$APPDIR/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$HERE/usr/bin/waxseal" "$@"
RUN
chmod 0755 "$APPDIR/AppRun"

TOOLS=target/package-tools
mkdir -p "$TOOLS"
fetch "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256" "$TOOLS/appimagetool"
fetch "$RUNTIME_URL" "$RUNTIME_SHA256" "$TOOLS/runtime-x86_64"
chmod +x "$TOOLS/appimagetool"
APPIMAGE="$DIST/Waxseal-linux-x86_64.AppImage"
rm -f "$APPIMAGE"
# The tool is itself an AppImage; extracting it avoids needing FUSE on build machines.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$TOOLS/appimagetool" --no-appstream \
  --runtime-file "$TOOLS/runtime-x86_64" "$APPDIR" "$APPIMAGE"
chmod +x "$APPIMAGE"

# --- .deb -------------------------------------------------------------------------------
PKG="$WORK/deb"
stage_bins "$PKG/usr/lib/waxseal"
stage_share "$PKG/usr"
mkdir -p "$PKG/usr/bin"
ln -s ../lib/waxseal/waxseal "$PKG/usr/bin/waxseal"
mkdir -p "$PKG/DEBIAN"
SIZE_KB=$(du -sk "$PKG/usr" | cut -f1)
cat > "$PKG/DEBIAN/control" <<CONTROL
Package: waxseal
Version: $DEB_VERSION
Architecture: amd64
Maintainer: nearbycoder <10525357+nearbycoder@users.noreply.github.com>
Installed-Size: $SIZE_KB
Depends: libc6 (>= 2.35), libgcc-s1, libstdc++6, libgomp1, libasound2 | libasound2t64, libfontconfig1, libwayland-client0, libxkbcommon0, libxkbcommon-x11-0
Recommends: libvulkan1, xdg-utils
Section: sound
Priority: optional
Homepage: https://nearbycoder.github.io/waxseal-site/
Description: Private, on-device meeting recorder and note-taker
 Waxseal records both sides of a call, or a meeting in the room, transcribes it
 and writes structured notes, all on this computer. Nothing is uploaded and
 there is no account.
CONTROL
cat > "$PKG/DEBIAN/postinst" <<'SCRIPT'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
exit 0
SCRIPT
cp "$PKG/DEBIAN/postinst" "$PKG/DEBIAN/postrm"
chmod 0755 "$PKG/DEBIAN/postinst" "$PKG/DEBIAN/postrm"
DEB="$DIST/waxseal-linux-amd64.deb"
dpkg-deb --root-owner-group -Zxz --build "$PKG" "$DEB"

echo "built $APPIMAGE"
echo "built $DEB"
