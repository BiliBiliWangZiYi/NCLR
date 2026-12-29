#!/bin/bash
# Builds fixtures/wasm-smoke against a prepared Horizon checkout.
#
# The sandbox package has no game code: it exists so a release build can prove
# that a client mod links through the shipped standard library, passes the API
# layout check and initializes. Its output is test input, never an IPA resource.
#
# Inputs:
#   HORIZON_DIR  prepared Horizon checkout (see scripts/build-paths.sh)
#   TOOL         cargo-horizon-mod binary (default: fast build of that checkout)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PROJECT="$ROOT/fixtures/wasm-smoke"
source "$ROOT/scripts/build-paths.sh"
TOOL="${TOOL:-$TARGET_DIR/fast/cargo-horizon-mod}"
OUTPUT="$PROJECT/wasm_smoke.hmod"

# Keep existing local toolchains usable, and fall back to the host on a new checkout.
if [ -z "${RUSTUP_HOME:-}" ] && [ -d "$ROOT/.local/rustup/toolchains" ]; then
    export RUSTUP_HOME="$ROOT/.local/rustup"
fi
if [ -z "${CARGO_HOME:-}" ] && [ -d "$ROOT/.local/cargo-home/registry" ]; then
    export CARGO_HOME="$ROOT/.local/cargo-home"
fi
export PATH="$HOME/.cargo/bin:$PATH"

test -d "$HORIZON_DIR/crates/horizon-mod-api" || {
    echo "no Horizon checkout at $HORIZON_DIR: run scripts/prepare-horizon.sh" >&2
    exit 1
}
if [ ! -x "$TOOL" ]; then
    echo "missing $TOOL: build cargo-horizon-mod or pass TOOL" >&2
    exit 1
fi

mkdir -p "$HORIZON_DIR/target"
STAGE="$(mktemp -d "$HORIZON_DIR/target/wasm-smoke.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
rsync -a --exclude target --exclude '*.hmod' "$PROJECT/" "$STAGE/"
python3 - "$STAGE/Cargo.toml" <<'PY'
import sys
from pathlib import Path
path = Path(sys.argv[1])
path.write_text(path.read_text().replace(
    '../../.horizon/sdk/api/crates/horizon-mod-api',
    '../../crates/horizon-mod-api',
))
PY

(cd "$STAGE" && unset CARGO_TARGET_DIR && "$TOOL" horizon-mod build --wasm)
cp "$STAGE/target/horizon-mod/wasm_smoke.hmod" "$OUTPUT"

python3 - "$STAGE/horizon-mod.toml" "$PROJECT/horizon-mod.toml" <<'PY'
import sys

staged, project = sys.argv[1], sys.argv[2]
wasm = open(staged).read().split("[wasm]", 1)[1]
head = open(project).read().split("[wasm]", 1)[0].rstrip()
open(project, "w").write(head + "\n\n[wasm]" + wasm)
PY

echo "built $OUTPUT"
shasum -a 256 "$OUTPUT"
