# Use the same source tree and persistent target for every standalone entry.
# Preserve the conventional target/ layout for an explicitly supplied checkout.
if [ -z "${HORIZON_DIR:-}" ]; then
    HORIZON_DIR="$(bash "$ROOT/scripts/prepare-horizon.sh" --path)"
    TARGET_DIR="${CARGO_TARGET_DIR:-${NCLR_CACHE_DIR:-$ROOT/.local/nclr-build}/cargo-target}"
else
    TARGET_DIR="${CARGO_TARGET_DIR:-$HORIZON_DIR/target}"
fi
