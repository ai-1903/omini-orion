#!/bin/bash
# Build a branded macOS DMG for Omini ORION using hdiutil + Finder AppleScript.
#
# Flow:
#   1. Stage a read-write disk image containing the .app and an Applications symlink.
#   2. Mount it and style the Finder window (background, icon sizes, positions).
#   3. Unmount and verify the styled .DS_Store was written.
#   4. Convert the read-write image into a compressed (UDZO) distribution DMG.
#
# Usage: scripts/make-dmg.sh [path/to/App.app] [output.dmg]

set -euo pipefail

# ---------------------------------------------------------------------------
# Defaults
# ---------------------------------------------------------------------------
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
NAME="Omini ORION"
VOLNAME="Omini ORION"
WINDOW_SIZE="800x500"
CHROME_HEIGHT="28"
ICON_SIZE="128"
ICON_XY="560,250"   # Applications symlink position
APP_XY="240,250"    # App bundle position
BG="$SCRIPT_DIR/../src-tauri/assets/dmg-bg.png"
BG2X="$SCRIPT_DIR/../src-tauri/assets/dmg-bg@2x.png"

APP_PATH="${1:-$SCRIPT_DIR/../src-tauri/target/release/bundle/macos/$NAME.app}"
OUT_PATH="${2:-$SCRIPT_DIR/../$NAME.dmg}"

if [ ! -d "$APP_PATH" ]; then
  echo "error: app bundle not found: $APP_PATH" >&2
  exit 1
fi

# ---------------------------------------------------------------------------
# Cleanup trap: always detach the volume and delete the staging image
# ---------------------------------------------------------------------------
STAGE=""
MOUNT=""
cleanup() {
  set +e
  if [ -n "$MOUNT" ] && [ -d "$MOUNT" ]; then
    hdiutil detach "$MOUNT" -quiet
  fi
  if [ -n "$STAGE" ] && [ -f "$STAGE" ]; then
    rm -f "$STAGE"
  fi
}
trap cleanup EXIT

# ---------------------------------------------------------------------------
# Step 1: create the staging image and populate it
# ---------------------------------------------------------------------------
STAGE="$(mktemp -t "$NAME").dmg"
MOUNT_DIR="$(mktemp -d -t "$NAME")"

# Size the image from the app bundle plus headroom for the background and symlink.
APP_SIZE="$(du -sm "$APP_PATH" | cut -f1)"
STAGE_SIZE=$((APP_SIZE + 20))

hdiutil create -volname "$VOLNAME" -srcfolder "$MOUNT_DIR" -fs HFS+ \
  -fsargs "-c c=64,a=16,e=16" -format UDRW -size "${STAGE_SIZE}m" -quiet "$STAGE"

MOUNT="$(hdiutil attach -readwrite -noverify -noautoopen "$STAGE" | \
  grep -E '^/dev/' | sed 's/.*\(\/dev\/.*\)/\1/' | head -1 | tr -d '[:space:]')"
VOLPATH="/Volumes/$VOLNAME"

# Wait for Finder to finish mounting the volume before styling it.
for i in $(seq 1 30); do
  if [ -d "$VOLPATH" ]; then
    break
  fi
  sleep 0.5
done
if [ ! -d "$VOLPATH" ]; then
  echo "error: volume $VOLPATH did not appear after mounting" >&2
  exit 1
fi

# Copy the app and create the Applications symlink.
cp -R "$APP_PATH" "$VOLPATH/"
ln -s /Applications "$VOLPATH/Applications"

# ---------------------------------------------------------------------------
# Step 2: prepare the Retina background (if assets exist) and style Finder
# ---------------------------------------------------------------------------
mkdir -p "$VOLPATH/.background"
if [ -f "$BG" ] && [ -f "$BG2X" ]; then
  # Combine the 1x and 2x PNGs into a single Retina HiDPI TIFF.
  tiffutil -cathidpicheck "$BG" "$BG2X" -out "$VOLPATH/.background/dmg-bg.tiff"
  BG_NAME="dmg-bg.tiff"
else
  cp "$BG" "$VOLPATH/.background/dmg-bg.png"
  BG_NAME="dmg-bg.png"
fi

# Give Finder time to register the new volume contents.
sleep 2

osascript <<EOF
tell application "Finder"
  tell disk "$VOLNAME"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set the bounds of container window to {400, 120, 400 + ${WINDOW_SIZE%x*}, 120 + ${WINDOW_SIZE#*x} + $CHROME_HEIGHT}
    set viewOptions to the icon view options of container window
    set arrangement of viewOptions to not arranged
    set icon size of viewOptions to $ICON_SIZE
    set background picture of viewOptions to file ".background:$BG_NAME"
    set position of item "$NAME.app" of container window to {$APP_XY}
    set position of item "Applications" of container window to {$ICON_XY}
    close
    open
    update without registering applications
    delay 1
    close
  end tell
end tell
EOF

# ---------------------------------------------------------------------------
# Step 3: verify the .DS_Store styling was persisted, then unmount
# ---------------------------------------------------------------------------
sync

if [ ! -f "$VOLPATH/.DS_Store" ]; then
  echo "error: Finder did not write .DS_Store for volume $VOLNAME" >&2
  exit 1
fi

hdiutil detach "$MOUNT" -quiet
MOUNT=""

# ---------------------------------------------------------------------------
# Step 4: convert to a compressed read-only distribution image
# ---------------------------------------------------------------------------
mkdir -p "$(dirname "$OUT_PATH")"
rm -f "$OUT_PATH"

hdiutil convert "$STAGE" -format UDZO -imagekey zlib-level=9 -o "$OUT_PATH"
rm -f "$STAGE"
STAGE=""

echo "Created $OUT_PATH"
