#!/bin/bash
# Use the production linker and API checks on the iOS interpreter backend.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
source "$ROOT/scripts/build-paths.sh"
export PATH="$HOME/.cargo/bin:$PATH"
CHECK_LAUNCHER=false
if [ "${1:-}" = --check-launcher ]; then
    CHECK_LAUNCHER=true
    shift
fi
VERIFIER="$TARGET_DIR/fast/nclr-wasm-verify"
if [ "${NCLR_USE_PREBUILT_WASM_VERIFIER:-0}" = 1 ]; then
    # Used with an existing engine build whose matching host verifier is already in TARGET_DIR.
    if [ ! -x "$VERIFIER" ]; then
        printf 'missing executable WASM verifier: %s\n' "$VERIFIER" >&2
        exit 1
    fi
    digest="$(shasum -a 256 "$VERIFIER" | awk '{print $1}')"
    if [ -n "${NCLR_EXPECTED_VERIFIER:-}" ] && [ "$digest" != "$NCLR_EXPECTED_VERIFIER" ]; then
        echo "WASM verifier changed during build" >&2
        exit 1
    fi
    printf 'Using prebuilt WASM verifier (%s)\n' "$digest" >&2
else
    cargo +1.99.1 build --manifest-path "$HORIZON_DIR/Cargo.toml" \
        --target-dir "$TARGET_DIR" --profile fast -p horizon-mod-wasm --features release-verifier --bin nclr-wasm-verify
fi
if "$CHECK_LAUNCHER"; then
    PACKAGE="$ROOT/fixtures/wasm-smoke/wasm_smoke.hmod"
    if [ ! -f "$PACKAGE" ]; then
        HORIZON_DIR="$HORIZON_DIR" TOOL="$TARGET_DIR/fast/cargo-horizon-mod" \
            bash "$ROOT/scripts/build-wasm-smoke.sh"
    fi
    set -- "$@" "$PACKAGE"
fi
"$VERIFIER" "$@"
