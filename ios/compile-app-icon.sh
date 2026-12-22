#!/bin/bash
# Compile the Icon Composer source for iPhone and iPad, including the
# deployment-target-compatible renditions produced by actool.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$1"
OUT="$2"
ICON_DIR="$3"
ICON_SOURCE="$ROOT/ios/NCLRG.icon"
PARTIAL="$OUT/NCLRG-partial.plist"
SDK_NAME="${SDK_NAME:-iphoneos}"
IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-15.0}"

xcodebuild -version | grep -E '^Xcode 27(\.|$)'
test -f "$ICON_SOURCE/icon.json"
test -d "$ICON_SOURCE/Assets"

# Keep the independent in-app brand image; do not copy the old app-icon
# PNGs over the new renditions. The legacy source assets remain in git.
if [ -f "$ICON_DIR/BrandIcon.png" ]; then
    cp "$ICON_DIR/BrandIcon.png" "$APP/"
else
    cp "$ROOT/ios/icons/BrandIcon.png" "$APP/"
fi

cp "$ROOT/ios/icons/BrandIconDark.png" "$ROOT/ios/NCLRMint.wav" "$APP/"

if ! xcrun --sdk "$SDK_NAME" actool "$ICON_SOURCE" \
    --compile "$APP" \
    --platform "$SDK_NAME" \
    --minimum-deployment-target "$IPHONEOS_DEPLOYMENT_TARGET" \
    --target-device iphone \
    --target-device ipad \
    --app-icon NCLRG \
    --output-partial-info-plist "$PARTIAL" \
    --output-format human-readable-text --warnings --errors; then
    echo "Icon Composer export unavailable, using legacy PNG icon set" >&2
    cp "$ICON_DIR"/AppIcon*.png "$APP/"
    /usr/libexec/PlistBuddy -c 'Add :CFBundleIconFiles array' "$APP/Info.plist" 2>/dev/null || true
    for icon in AppIcon29x29@2x AppIcon29x29@3x AppIcon40x40@2x AppIcon40x40@3x AppIcon60x60@2x AppIcon60x60@3x AppIcon76x76@2x~ipad AppIcon83.5x83.5@2x~ipad; do
        /usr/libexec/PlistBuddy -c "Add :CFBundleIconFiles: string $icon" "$APP/Info.plist" 2>/dev/null || true
    done
    exit 0
fi

test -s "$APP/Assets.car"
test -s "$PARTIAL"

# Replace stale PNG icon declarations rather than merging arrays or
# dictionaries with conflicting names. Keep all non-icon app metadata.
python3 - "$APP/Info.plist" "$PARTIAL" <<'PY'
import plistlib
import sys
from pathlib import Path

info_path, partial_path = map(Path, sys.argv[1:])
info = plistlib.loads(info_path.read_bytes())
partial = plistlib.loads(partial_path.read_bytes())
primary = partial.get("CFBundleIcons", {}).get("CFBundlePrimaryIcon", {})
if primary.get("CFBundleIconName", partial.get("CFBundleIconName")) != "NCLRG":
    raise SystemExit(f"actool did not register NCLRG as the primary icon: {partial}")
for key in ("CFBundleIconFile", "CFBundleIconFiles", "CFBundleIconName",
            "CFBundleIcons", "CFBundleIcons~ipad"):
    info.pop(key, None)
info.update(partial)
info_path.write_bytes(plistlib.dumps(info, sort_keys=False))
PY
plutil -lint "$APP/Info.plist"
echo "Compiled native NCLRG icon: $APP/Assets.car"
