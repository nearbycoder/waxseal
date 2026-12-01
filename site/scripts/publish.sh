#!/usr/bin/env bash
# Publish the built site into a checkout of the public waxseal-site repository.
#
#   site/scripts/publish.sh <path-to-waxseal-site-checkout>
#
# Rebuilds and checks the site, replaces everything in the checkout except .git with
# dist/ plus the files in site/public-repo/, then stops and shows `git status`.
# It never commits or pushes: review the changes, then commit and push yourself.
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: $0 <path-to-public-repo-checkout>" >&2
  exit 2
fi

SITE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="$(cd "$1" 2>/dev/null && pwd)" || { echo "error: $1 is not a directory" >&2; exit 1; }

# Safety: only ever wipe the root of a separate git checkout of waxseal-site.
if [ ! -d "$TARGET/.git" ]; then
  echo "error: $TARGET is not the root of a git checkout (no .git directory)" >&2
  exit 1
fi
case "$TARGET" in
  / | "$HOME" | "$SITE_DIR" | "$SITE_DIR"/*)
    echo "error: refusing to publish into $TARGET" >&2
    exit 1
    ;;
esac
SOURCE_ROOT="$(git -C "$SITE_DIR" rev-parse --show-toplevel 2>/dev/null || true)"
if [ -n "$SOURCE_ROOT" ] && [ "$(git -C "$TARGET" rev-parse --show-toplevel)" = "$SOURCE_ROOT" ]; then
  echo "error: $TARGET is inside the source repository" >&2
  exit 1
fi
REMOTE="$(git -C "$TARGET" remote get-url origin 2>/dev/null || true)"
if [[ "$REMOTE" != *waxseal-site* ]] && [ "${WAXSEAL_PUBLISH_ANY:-}" != "1" ]; then
  echo "error: the origin remote of $TARGET is '${REMOTE:-not set}', not the waxseal-site repository." >&2
  echo "       Set WAXSEAL_PUBLISH_ANY=1 to publish into it anyway." >&2
  exit 1
fi

echo "==> Building the site"
(cd "$SITE_DIR" && node build.mjs)

echo "==> Checking the build"
(cd "$SITE_DIR" && node scripts/check.mjs)

echo "==> Replacing the site files in $TARGET (keeping .git)"
find "$TARGET" -mindepth 1 -maxdepth 1 ! -name .git -exec rm -rf {} +
cp -R "$SITE_DIR/dist/." "$TARGET/"
cp -R "$SITE_DIR/public-repo/." "$TARGET/"

echo
git -C "$TARGET" status --short
echo
echo "Nothing has been committed. Review the changes above, then commit and push:"
echo "  git -C \"$TARGET\" add -A"
echo "  git -C \"$TARGET\" commit -m \"Publish website\""
echo "  git -C \"$TARGET\" push"
