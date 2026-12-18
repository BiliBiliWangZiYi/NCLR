#!/bin/bash
# Builds legacy_pvp.hmod against the prepared Horizon checkout.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PROJECT="$ROOT/mods/legacy-pvp"
HORIZON_DIR="${HORIZON_DIR:-$ROOT/.local/horizon}"
STAGE="$HORIZON_DIR/target/mod-build/legacy-pvp"
TOOL="${TOOL:-$HORIZON_DIR/target/fast/cargo-horizon-mod}"

export RUSTUP_HOME="${RUSTUP_HOME:-$ROOT/.local/rustup}"
export CARGO_HOME="${CARGO_HOME:-$ROOT/.local/cargo-home}"

test -d "$HORIZON_DIR/crates/horizon-mod-api" || {
    echo "no Horizon checkout at $HORIZON_DIR: run scripts/prepare-horizon.sh" >&2
    exit 1
}
if [ ! -x "$TOOL" ]; then
    (cd "$HORIZON_DIR" && cargo build -p cargo-horizon-mod)
fi

mkdir -p "$STAGE"
rsync -a --delete --exclude target --exclude .horizon --exclude '*.hmod' \
    --exclude Cargo.lock "$PROJECT/" "$STAGE/"
python3 - "$STAGE/Cargo.toml" <<'PY'
import sys
from pathlib import Path
path = Path(sys.argv[1])
path.write_text(path.read_text().replace(
    '.horizon/sdk/api/crates/horizon-mod-api',
    '../../../crates/horizon-mod-api',
))
PY

(cd "$STAGE" && "$TOOL" horizon-mod build --wasm)
cp "$STAGE/target/horizon-mod/legacy_pvp.hmod" "$PROJECT/legacy_pvp.hmod"

python3 - "$STAGE/horizon-mod.toml" "$PROJECT/horizon-mod.toml" <<'PY'
import sys

staged, project = sys.argv[1], sys.argv[2]
wasm = open(staged).read().split("[wasm]", 1)[1]
head = open(project).read().split("[wasm]", 1)[0].rstrip()
open(project, "w").write(head + "\n\n[wasm]" + wasm)
PY

echo "built $PROJECT/legacy_pvp.hmod"
