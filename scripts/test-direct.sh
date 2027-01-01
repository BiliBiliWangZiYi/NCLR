#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SERVER="${NCLR_MULTIPLAYER:-$ROOT/../NCLR-Multiplayer}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target/direct}"
cmp "$SERVER/src/wire.rs" "$ROOT/port/hzr-p2p/src/wire.rs"
cargo test --locked --manifest-path "$SERVER/Cargo.toml"
cargo test --locked --manifest-path "$ROOT/port/hzr-p2p/Cargo.toml"
cargo build --locked --manifest-path "$SERVER/Cargo.toml"
# Separate service lifetimes keep the two suites within the per-IP limit.
run_local_suite() (
    STUN_BIND=127.0.0.1:3478 "$CARGO_TARGET_DIR/debug/nclr-multiplayer" &
    pid=$!
    trap 'kill "$pid" 2>/dev/null || true; wait "$pid" || true' EXIT
    curl --retry 5 --retry-connrefused -fsS http://127.0.0.1:18674/direct/healthz
    kill -0 "$pid"
    cargo test --locked --manifest-path "$ROOT/port/hzr-p2p/Cargo.toml" "$1" -- --ignored --exact --nocapture
)
run_local_suite tests::hmod_admission
run_local_suite tests::lobby_tunnel
run_local_suite tests::tunnel
