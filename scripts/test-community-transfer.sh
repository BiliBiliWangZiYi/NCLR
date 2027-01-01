#!/bin/bash
# Exercise the production Registry/package transfer class on macOS.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$(mktemp -d "${TMPDIR:-/tmp}/nclr-community-transfer-test.XXXXXX")"
trap 'rm -rf "$OUT"' EXIT
xcrun --sdk macosx clang -fobjc-arc -Wall -Wextra -Wno-deprecated-declarations \
    -framework Foundation -I "$ROOT/ios" "$ROOT/ios/NCLRCommunityTransfer.m" \
    "$ROOT/fixtures/community-transfer/test.m" -o "$OUT/test"
python3 - "$OUT" <<'PY'
import subprocess, sys
out = sys.argv[1]
subprocess.run([out + "/test", out], check=True, timeout=30)
PY
