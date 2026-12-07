#!/bin/sh
# Builds "vchudaev Dashboard Glass.app" into ./build.nosync (iCloud Drive skips folders named *.nosync, so it makes no "Glass 2.app" copies).
# The build cache is shared with the main app (../../target), so Bevy is compiled once.
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$(cd ../.. && pwd)/target}"
cargo build --release
APP="build.nosync/vchudaev Dashboard Glass.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$CARGO_TARGET_DIR/release/dashboard-glass" "$APP/Contents/MacOS/dashboard-glass"
cp ../../assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
# The resume builder sits beside the binary, where the core looks for it first.
GEN=../../Tools/resume-gen/target/release/resume-gen
if [ -x "$GEN" ]; then cp "$GEN" "$APP/Contents/MacOS/resume-gen"; fi
cat > "$APP/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>vchudaev Dashboard Glass</string>
    <key>CFBundleDisplayName</key><string>vchudaev Dashboard Glass</string>
    <key>CFBundleIdentifier</key><string>dev.vchudaev.dashboard.glass</string>
    <key>CFBundleExecutable</key><string>dashboard-glass</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>0.1.0</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>LSMinimumSystemVersion</key><string>13.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
</dict>
</plist>
P
codesign --force --sign - "$APP" >/dev/null 2>&1 || true
echo "Built $APP"
