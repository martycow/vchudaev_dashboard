#!/bin/bash
# Installs "vchudaev Dashboard.app" so that it runs from the Applications folder.
#
#   scripts/install.sh              build, then install to /Applications
#                                   (or to ~/Applications when /Applications is read-only)
#   scripts/install.sh --dest DIR   install to DIR
#   scripts/install.sh --dmg        also make a disk image in ./build
#   scripts/install.sh --no-build   install the bundle that is already in ./build
#   scripts/install.sh --no-open    do not start the app at the end
set -euo pipefail
cd "$(dirname "$0")/.."

NAME="vchudaev Dashboard"
DEST=""
DMG=0
BUILD=1
OPEN=1
while [ $# -gt 0 ]; do
  case "$1" in
    --dest) DEST="$2"; shift ;;
    --dmg) DMG=1 ;;
    --no-build) BUILD=0 ;;
    --no-open) OPEN=0 ;;
    -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

if [ "$BUILD" = 1 ]; then
  bash scripts/build_app.sh
fi
SRC="build/$NAME.app"
if [ ! -d "$SRC" ]; then
  echo "There is no $SRC. Run scripts/build_app.sh first." >&2
  exit 1
fi

if [ -z "$DEST" ]; then
  if [ -w /Applications ]; then DEST=/Applications; else DEST="$HOME/Applications"; fi
fi
mkdir -p "$DEST"
if [ ! -w "$DEST" ]; then
  echo "$DEST is read-only. Use --dest with a folder that you can write to." >&2
  exit 1
fi

# Copy next to the old bundle, then swap. A failed copy keeps the old app,
# and a running app keeps its files until it restarts.
NEW="$DEST/.$NAME.new.app"
OLD="$DEST/.$NAME.old.app"
/bin/rm -rf "$NEW" "$OLD"
/usr/bin/ditto "$SRC" "$NEW"
if [ -d "$DEST/$NAME.app" ]; then mv "$DEST/$NAME.app" "$OLD"; fi
mv "$NEW" "$DEST/$NAME.app"
/bin/rm -rf "$OLD"
echo "Installed $DEST/$NAME.app"

if [ "$DMG" = 1 ]; then
  VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
  IMAGE="build/vchudaev-Dashboard-$VERSION.dmg"
  STAGE="build/.dmg"
  /bin/rm -rf "$STAGE" "$IMAGE"
  mkdir -p "$STAGE"
  /usr/bin/ditto "$SRC" "$STAGE/$NAME.app"
  ln -s /Applications "$STAGE/Applications"
  /usr/bin/hdiutil create -quiet -volname "$NAME" -srcfolder "$STAGE" -format UDZO "$IMAGE"
  /bin/rm -rf "$STAGE"
  echo "Made $IMAGE"
fi

if [ "$OPEN" = 1 ]; then
  /usr/bin/open "$DEST/$NAME.app"
fi
