#!/bin/bash
# Builds "vchudaev Dashboard.app" in ./build from a release binary.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"

APP="build/vchudaev Dashboard.app"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

cargo build --release
# The resume generator is a tool of its own; the app carries a copy.
(cd Tools/resume-gen && cargo build --release)

# Assemble next to the old bundle, then swap, so a failed build keeps the old app.
NEW="build/.new.app"
/bin/rm -rf "build/.new.app"
mkdir -p "$NEW/Contents/MacOS" "$NEW/Contents/Resources"
cp target/release/dashboard "$NEW/Contents/MacOS/dashboard"
cp Tools/resume-gen/target/release/resume-gen "$NEW/Contents/MacOS/resume-gen"
cp assets/AppIcon.icns "$NEW/Contents/Resources/AppIcon.icns"
cat > "$NEW/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>vchudaev Dashboard</string>
  <key>CFBundleDisplayName</key><string>vchudaev Dashboard</string>
  <key>CFBundleIdentifier</key><string>dev.vchudaev.dashboard</string>
  <key>CFBundleExecutable</key><string>dashboard</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$NEW" >/dev/null 2>&1 || true
if [ -d "$APP" ]; then /bin/rm -rf "build/.old.app"; mv "$APP" "build/.old.app"; fi
mv "$NEW" "$APP"
/bin/rm -rf "build/.old.app"
echo "Built $APP"
