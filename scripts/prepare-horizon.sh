#!/bin/bash
# Extract the pinned upstream Horizon, overlay NCLR's iOS port crates and
# winit fork, then apply the NCLR engine delta for that base. The base
# engine patch also carries the complete NclRf ABI 1 layer, so
# `scripts/apply-nclrf.py` is no longer run on this branch.
#
# Inputs:
#   HORIZON_DIR  upstream checkout (default: sibling ../horizon)
set -euxo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HORIZON_DIR="${HORIZON_DIR:-$ROOT/../horizon}"
PIN="2da1c007d805b4090fc10812762944a3d1a59667"

ARCHIVE_PARTS="$ROOT/vendor/horizon-2da1c007.tar.gz"
fresh=false
if [ ! -d "$HORIZON_DIR/crates/horizon-core" ]; then
    fresh=true
    rm -rf "$HORIZON_DIR"
    mkdir -p "$HORIZON_DIR"
    cat "$ARCHIVE_PARTS".?? | tar -xzf - -C "$HORIZON_DIR" --strip-components=1
fi

# Stop Git discovery at the parent so vendor trees inside this checkout are
# patched relative to Horizon even when they do not have their own .git.
HORIZON_DIR="$(cd "$HORIZON_DIR" && pwd -P)"
apply_horizon_patch() {
    (cd "$HORIZON_DIR" && GIT_CEILING_DIRECTORIES="$(dirname "$HORIZON_DIR")" git apply "$@")
}

# The port crate plus the four crates it depends on.
rm -rf "$HORIZON_DIR/crates/horizon-ios"
cp -R "$ROOT/port/horizon-ios" "$HORIZON_DIR/crates/horizon-ios"

for crate in hzr-p2p hzr-pack hzr-fetch hzr-device hzr-download hzr-community hzr-bytecode hzr-export \
    hzr-export-behaviour hzr-export-blocks hzr-export-commands hzr-export-creative \
    hzr-export-entity hzr-export-gameplay hzr-export-items hzr-export-mob \
    hzr-export-models hzr-export-registries hzr-export-render hzr-export-shapes \
    hzr-export-structure hzr-export-world; do
    rm -rf "$HORIZON_DIR/crates/$crate"
    cp -R "$ROOT/port/$crate" "$HORIZON_DIR/crates/$crate"
done

# The patched winit carries the UIScene adoption and the late-start path that
# lets the launcher call UIApplicationMain first and start the engine on tap.
rm -rf "$HORIZON_DIR/third_party/winit"
cp -R "$ROOT/port/winit" "$HORIZON_DIR/third_party/winit"

python3 - "$HORIZON_DIR" <<'PY'
import sys
from pathlib import Path

root = Path(sys.argv[1])
members = ["horizon-ios", "hzr-p2p", "hzr-pack", "hzr-fetch", "hzr-device", "hzr-download",
           "hzr-community", "hzr-bytecode", "hzr-export", "hzr-export-behaviour", "hzr-export-blocks",
           "hzr-export-commands", "hzr-export-creative", "hzr-export-entity",
           "hzr-export-gameplay", "hzr-export-items", "hzr-export-mob",
           "hzr-export-models", "hzr-export-registries", "hzr-export-render",
           "hzr-export-shapes", "hzr-export-structure", "hzr-export-world"]

# Each crate ships with a standalone `[workspace]` so it can be tested on its
# own; inside Horizon it has to join the parent workspace instead.
for crate in members:
    manifest = root / "crates" / crate / "Cargo.toml"
    lines = manifest.read_text().splitlines()
    kept = [line for line in lines if line.strip() != "[workspace]"]
    manifest.write_text("\n".join(kept).rstrip() + "\n")

workspace = root / "Cargo.toml"
text = workspace.read_text()
for crate in members:
    marker = f'"crates/{crate}"'
    if marker not in text:
        text = text.replace("members = [", "members = [\n    " + marker + ",", 1)
# NclRf's engine API crate sits at the repository root, not under `crates/`.
for relative in ("nclrf/engine-api",):
    marker = f'"{relative}"'
    if marker not in text:
        text = text.replace("members = [", "members = [\n    " + marker + ",", 1)
if "[patch.crates-io]" not in text:
    text = text.rstrip() + '\n\n[patch.crates-io]\nwinit = { path = "third_party/winit" }\n'
elif 'winit = { path = "third_party/winit" }' not in text:
    text = text.replace(
        "[patch.crates-io]",
        '[patch.crates-io]\nwinit = { path = "third_party/winit" }',
        1,
    )
workspace.write_text(text)
PY

# Apply the NCLR engine delta for this pinned upstream. The port crates,
# winit and their assets were overlaid above; the delta excludes those
# paths and the generated workspace manifest.
ENGINE_PATCH="$ROOT/patches/nclr-engine-2da1c007.patch"
PROTOCOL_PATCH="$ROOT/patches/java-multiversion.patch"
LAUNCH_PATCH="$ROOT/patches/nclr-ios-launch-diagnostics.patch"
NAV_PATCH="$ROOT/patches/nclr-mob-navigation-mode.patch"
TERRAIN_PATCH="$ROOT/patches/nclr-ios-terrain-memory.patch"
CONTROLS_PATCH="$ROOT/patches/nclr-custom-mob-controls.patch"
PLACEMENT_PATCH="$ROOT/patches/nclr-placement-input.patch"
TAG_PATCH="$ROOT/patches/nclr-block-tags.patch"
RECOVERY_PATCH="$ROOT/patches/nclr-startup-recovery.patch"
placement_applied=false
controls_applied=false
terrain_applied=false
COMPAT_PATCH="$ROOT/patches/nclr-legacy-waterlogging.patch"
compat_applied=false
POINTER_PATCH="$ROOT/patches/nclr-menu-pointer.patch"
CHAT_PATCH="$ROOT/patches/nclr-chat-keyboard.patch"
STACK_PATCH="$ROOT/patches/nclr-mobile-guest-stack.patch"
SWITCHER_PATCH="$ROOT/patches/nclr-switcher-cycle.patch"
BUDGET_PATCH="$ROOT/patches/nclr-wasm-call-budget.patch"
MAIN_STACK_PATCH="$ROOT/patches/nclr-ios-main-stack.patch"
main_stack_applied=false
budget_applied=false
switcher_applied=false
stack_applied=false
chat_applied=false
pointer_applied=false
if [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH" "$TAG_PATCH" "$RECOVERY_PATCH" "$COMPAT_PATCH" "$POINTER_PATCH" "$CHAT_PATCH" "$STACK_PATCH" "$SWITCHER_PATCH" "$BUDGET_PATCH" "$MAIN_STACK_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    compat_applied=true
    pointer_applied=true
    chat_applied=true
    stack_applied=true
    switcher_applied=true
    budget_applied=true
    main_stack_applied=true
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH" "$TAG_PATCH" "$RECOVERY_PATCH" "$COMPAT_PATCH" "$POINTER_PATCH" "$CHAT_PATCH" "$STACK_PATCH" "$SWITCHER_PATCH" "$BUDGET_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    compat_applied=true
    pointer_applied=true
    chat_applied=true
    stack_applied=true
    switcher_applied=true
    budget_applied=true
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH" "$TAG_PATCH" "$RECOVERY_PATCH" "$COMPAT_PATCH" "$POINTER_PATCH" "$CHAT_PATCH" "$STACK_PATCH" "$SWITCHER_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    compat_applied=true
    pointer_applied=true
    chat_applied=true
    stack_applied=true
    switcher_applied=true
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH" "$TAG_PATCH" "$RECOVERY_PATCH" "$COMPAT_PATCH" "$POINTER_PATCH" "$CHAT_PATCH" "$STACK_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    compat_applied=true
    pointer_applied=true
    chat_applied=true
    stack_applied=true
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH" "$TAG_PATCH" "$RECOVERY_PATCH" "$COMPAT_PATCH" "$POINTER_PATCH" "$CHAT_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    compat_applied=true
    pointer_applied=true
    chat_applied=true
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH" "$TAG_PATCH" "$RECOVERY_PATCH" "$COMPAT_PATCH" "$POINTER_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    compat_applied=true
    pointer_applied=true
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH" "$TAG_PATCH" "$RECOVERY_PATCH" "$COMPAT_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    compat_applied=true
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH" "$TAG_PATCH" "$RECOVERY_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    echo "All NCLR patches including startup recovery already applied"
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH" "$TAG_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    echo "NCLR block tags already applied"
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH" "$PLACEMENT_PATCH"; then
    terrain_applied=true
    controls_applied=true
    placement_applied=true
    echo "All NCLR patches including placement input already applied"
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH" "$CONTROLS_PATCH"; then
    terrain_applied=true
    controls_applied=true
    echo "All NCLR patches including custom mob controls already applied"
elif [ "$fresh" = false ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH" "$TERRAIN_PATCH"; then
    terrain_applied=true
elif [ "$fresh" = true ] || apply_horizon_patch --check "$ENGINE_PATCH" 2>/dev/null; then
    apply_horizon_patch "$ENGINE_PATCH"
    apply_horizon_patch "$PROTOCOL_PATCH"
    apply_horizon_patch "$LAUNCH_PATCH"
    apply_horizon_patch "$NAV_PATCH"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" "$NAV_PATCH"; then
    echo "NCLR engine, multiplayer, launch-diagnostics and navigation-mode patches already applied"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$LAUNCH_PATCH" &&
    apply_horizon_patch --check "$NAV_PATCH" 2>/dev/null; then
    apply_horizon_patch "$NAV_PATCH"
    echo "NCLR engine, multiplayer and launch-diagnostics patches already applied; added mob navigation mode"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" &&
    apply_horizon_patch --check "$LAUNCH_PATCH" 2>/dev/null; then
    apply_horizon_patch "$LAUNCH_PATCH"
    apply_horizon_patch "$NAV_PATCH"
    echo "NCLR engine and multiplayer patches already applied; added launch diagnostics and mob navigation mode"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH"; then
    apply_horizon_patch "$PROTOCOL_PATCH"
    apply_horizon_patch "$LAUNCH_PATCH"
    apply_horizon_patch "$NAV_PATCH"
else
    echo "Engine patch set differs from $PIN. Prepare in a new HORIZON_DIR." >&2
    exit 1
fi

# Apply the Fabric item overlay after the common NCLR engine patches.
FABRIC_PATCH="$ROOT/patches/fabric-items.patch"
if [ "$fresh" = true ]; then
    apply_horizon_patch "$FABRIC_PATCH"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH"; then
    echo "NCLR engine, multiplayer and Fabric item patches already applied"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH"; then
    apply_horizon_patch "$FABRIC_PATCH"
else
    echo "Fabric item patch set differs from $PIN. Prepare in a new HORIZON_DIR." >&2
    exit 1
fi

POLYMER_PATCH="$ROOT/patches/polymer-tabs.patch"
if [ "$fresh" = true ]; then
    apply_horizon_patch "$POLYMER_PATCH"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH"; then
    echo "NCLR engine, multiplayer, Fabric item and Polymer patches already applied"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH"; then
    apply_horizon_patch "$POLYMER_PATCH"
else
    echo "Polymer patch set differs from $PIN. Prepare in a new HORIZON_DIR." >&2
    exit 1
fi

REGISTRY_PATCH="$ROOT/patches/fabric-registry.patch"
if [ "$fresh" = true ]; then
    apply_horizon_patch "$REGISTRY_PATCH"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH" "$REGISTRY_PATCH"; then
    echo "Fabric registry patch already applied"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH"; then
    apply_horizon_patch "$REGISTRY_PATCH"
else
    echo "Fabric registry patch set differs from $PIN. Prepare in a new HORIZON_DIR." >&2
    exit 1
fi

JAVA_STORAGE_PATCH="$ROOT/patches/java-mod-storage.patch"
if [ "$fresh" = true ]; then
    apply_horizon_patch "$JAVA_STORAGE_PATCH"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH" "$REGISTRY_PATCH" "$JAVA_STORAGE_PATCH"; then
    echo "Java mod storage patch already applied"
elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH" "$REGISTRY_PATCH"; then
    apply_horizon_patch "$JAVA_STORAGE_PATCH"
else
    echo "Java mod storage patch set differs from $PIN. Prepare in a new HORIZON_DIR." >&2
    exit 1
fi

BLOCK_STATES_PATCH="$ROOT/patches/fabric-block-states.patch"
SCREENS_PATCH="$ROOT/patches/fabric-screens.patch"
for patch in "$BLOCK_STATES_PATCH" "$SCREENS_PATCH"; do
    if [ "$fresh" = true ]; then
        apply_horizon_patch "$patch"
    elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH" "$REGISTRY_PATCH" "$JAVA_STORAGE_PATCH" "$patch"; then
        echo "$(basename "$patch") already applied"
    elif [ "$patch" = "$BLOCK_STATES_PATCH" ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH" "$REGISTRY_PATCH" "$JAVA_STORAGE_PATCH"; then
        apply_horizon_patch "$patch"
    elif [ "$patch" = "$SCREENS_PATCH" ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH" "$REGISTRY_PATCH" "$JAVA_STORAGE_PATCH" "$BLOCK_STATES_PATCH"; then
        apply_horizon_patch "$patch"
    else
        echo "Fabric screen patch set differs from $PIN. Prepare in a new HORIZON_DIR." >&2
        exit 1
    fi
done

MOD_PROTOCOL_PATCH="$ROOT/patches/fabric-mod-protocol.patch"
FABRIC_RUNTIME_CONTENT_PATCH="$ROOT/patches/fabric-runtime-content.patch"
for patch in "$MOD_PROTOCOL_PATCH" "$FABRIC_RUNTIME_CONTENT_PATCH"; do
    if [ "$fresh" = true ]; then
        apply_horizon_patch "$patch"
    elif python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH" "$REGISTRY_PATCH" "$JAVA_STORAGE_PATCH" "$BLOCK_STATES_PATCH" "$SCREENS_PATCH" "$patch"; then
        echo "$(basename "$patch") already applied"
    elif [ "$patch" = "$MOD_PROTOCOL_PATCH" ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH" "$REGISTRY_PATCH" "$JAVA_STORAGE_PATCH" "$BLOCK_STATES_PATCH" "$SCREENS_PATCH"; then
        apply_horizon_patch "$patch"
    elif [ "$patch" = "$FABRIC_RUNTIME_CONTENT_PATCH" ] && python3 "$ROOT/scripts/check-applied-overlays.py" "$HORIZON_DIR" "$ENGINE_PATCH" "$PROTOCOL_PATCH" "$FABRIC_PATCH" "$POLYMER_PATCH" "$REGISTRY_PATCH" "$JAVA_STORAGE_PATCH" "$BLOCK_STATES_PATCH" "$SCREENS_PATCH" "$MOD_PROTOCOL_PATCH"; then
        apply_horizon_patch "$patch"
    else
        echo "Fabric runtime patch set differs from $PIN. Prepare in a new HORIZON_DIR." >&2
        exit 1
    fi
done

if [ "$terrain_applied" = false ]; then
    apply_horizon_patch "$TERRAIN_PATCH"
fi
if [ "$controls_applied" = false ]; then
    apply_horizon_patch "$CONTROLS_PATCH"
fi

if [ "$placement_applied" = false ]; then
    apply_horizon_patch "$PLACEMENT_PATCH"
fi

if [ "$compat_applied" = false ]; then
    for overlay in "$TAG_PATCH" "$RECOVERY_PATCH" "$COMPAT_PATCH"; do
        if ! apply_horizon_patch --reverse --check "$overlay" 2>/dev/null; then
            apply_horizon_patch "$overlay"
        fi
    done
fi

if [ "$pointer_applied" = false ]; then
    apply_horizon_patch "$POINTER_PATCH"
fi

if [ "$chat_applied" = false ]; then
    apply_horizon_patch "$CHAT_PATCH"
fi

if [ "$stack_applied" = false ]; then
    apply_horizon_patch "$STACK_PATCH"
fi

if [ "$switcher_applied" = false ]; then
    apply_horizon_patch "$SWITCHER_PATCH"
fi

if [ "$budget_applied" = false ]; then
    apply_horizon_patch "$BUDGET_PATCH"
fi

if [ "$main_stack_applied" = false ]; then
    apply_horizon_patch "$MAIN_STACK_PATCH"
fi

# The two standalone source directories belong to the new protocol layer.
for module in protocol:protocol/src/adapter/pre_config client:client/src/multiversion; do
    destination="$HORIZON_DIR/crates/horizon-${module#*:}"
    rm -rf "$destination"
    cp -R "$ROOT/port/hzr-legacy/${module%:*}" "$destination"
done
cp "$ROOT/tools/multiversion/acceptance.rs" \
    "$HORIZON_DIR/crates/horizon-protocol/examples/nclr_acceptance.rs"
cp "$ROOT/tools/multiversion/game.rs" \
    "$HORIZON_DIR/crates/horizon-client/src/game/network/remote/nclr_live_tests.rs"

cp "$ROOT/port/hzr-fabric/mod.rs" "$HORIZON_DIR/crates/horizon-client/src/fabric_items.rs"
mkdir -p "$HORIZON_DIR/crates/horizon-client/src/fabric_items"
cp "$ROOT/port/hzr-fabric/registry.rs" "$ROOT/port/hzr-fabric/assets.rs" \
    "$ROOT/port/hzr-fabric/states.rs" "$ROOT/port/hzr-fabric/screens.rs" \
    "$HORIZON_DIR/crates/horizon-client/src/fabric_items/"
cp "$ROOT/port/hzr-fabric/mod_protocol.rs" "$ROOT/port/hzr-fabric/mod_protocol_tests.rs" \
    "$HORIZON_DIR/crates/horizon-client/src/fabric_items/"
cp "$ROOT/port/hzr-fabric/runtime.rs" "$HORIZON_DIR/crates/horizon-client/src/fabric_items/"
rm -rf "$HORIZON_DIR/crates/horizon-client/src/fabric_items/runtime"
cp -R "$ROOT/port/hzr-fabric/runtime" "$HORIZON_DIR/crates/horizon-client/src/fabric_items/runtime"
cp "$ROOT/port/hzr-fabric/polymer.rs" "$HORIZON_DIR/crates/horizon-client/src/polymer.rs"
cp "$ROOT/port/hzr-fabric/game_runtime.rs" \
    "$HORIZON_DIR/crates/horizon-client/src/game/network/remote/fabric_runtime.rs"
cp "$ROOT/tools/fabric/game.rs" \
    "$HORIZON_DIR/crates/horizon-client/src/game/network/remote/fabric_item_tests.rs"
# The engine patch carries the frozen NclRf ABI 1 contract and the media/food/
# nearby host calls appended after it. Reject a stale or mismatched contract
# before cargo gets a chance to build it.
( cd "$HORIZON_DIR" && python3 "$ROOT/scripts/check-media-abi.py" . )

# The experimental touch sprites are embedded by the renderer at build time.
mkdir -p "$HORIZON_DIR/crates/horizon-client-render/src/touch/assets"
cp -R "$ROOT/assets/bedrock-touch/." "$HORIZON_DIR/crates/horizon-client-render/src/touch/assets/"

# Controller glyphs and UI textures are compiled into the built-in HUD atlas.
CONTROLIFY_ASSETS="$HORIZON_DIR/crates/horizon-client-render/src/controlify_assets"
rm -rf "$CONTROLIFY_ASSETS"
mkdir -p "$CONTROLIFY_ASSETS"
cp -R "$ROOT/assets/controlify/controller" "$ROOT/assets/controlify/ui" "$CONTROLIFY_ASSETS/"

echo "prepared $HORIZON_DIR at $PIN"
