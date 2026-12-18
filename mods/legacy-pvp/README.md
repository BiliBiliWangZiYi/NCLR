# Legacy PvP (1.8) for NCLR

A client-side Horizon `.hmod` that restores the two combat details needed for
1.8 sword PvP on Hypixel Bed Wars while playing on 26.3:

1. **Right-clicking a sword blocks.** An `ItemPart` attached to the
   `minecraft:swords` item tag answers the `shield_block` item ability for
   every sword. Right click therefore enters the engine's blocking state with
   its use duration and BLOCK animation, instead of requiring the server's
   `blocks_attacks` item patch. Hypixel's 1.8 combat handling then recognizes
   the use as blocking, including the 1.8 50% explosion reduction.
2. **The attack-cooldown indicator is hidden.** The normal hotbar hook answers
   fully charged, and while a world is open the mod temporarily sets the
   vanilla Attack Indicator option to `Off` (so crosshair mode is hidden too).
   The previous value is restored when leaving the world or switching the mod
   off. Hypixel already resolves modern clients without the 1.9 attack
   cooldown; this removes the remaining client-side presentation of it.

## Not a version spoof

The mod sends no version, handshake or custom packet and changes no reach,
damage, knockback, hit timing or movement rule. Hypixel still sees a 26.3
client and its own 1.8-based rules remain authoritative. Do not use the mod to
bypass a server's rules: it is a cosmetic/client-feel helper for 1.8-compatible
servers, primarily Hypixel.

For the complete 1.8 first-person item look (including the exact 1.8
first-person block pose, swing and hidden hand dip), also enable the engine's
built-in **Options → Horizon Settings… → PvP & HUD → Combat feel → Legacy
(1.8.9)**. That setting is independent of this mod; the mod does not need an
engine change because the existing item-ability API exposes `shield_block`.

## Install

Copy `legacy_pvp.hmod` into the game's `Documents/horizon-mods/` directory,
then enable **Legacy PvP (1.8)** on NCLR's Mods page.

On Hypixel Bed Wars:

- hold right click with any sword to block;
- left click attacks normally, without an attack-cooldown indicator.

The mod changes the vanilla **Attack Indicator** option only while a world is
open and restores its previous value when the world closes or the mod is turned
off. If the game is force-closed while a world is open, the saved option may
remain `Off`; set it back under Options → Controls/Mouse if desired.

## Build and verify

```sh
HORIZON_DIR="$PWD/.local/horizon" bash scripts/prepare-horizon.sh
bash mods/legacy-pvp/build.sh
# -> mods/legacy-pvp/legacy_pvp.hmod

HORIZON_DIR="$PWD/.local/horizon" \
  "$HORIZON_DIR/target/debug/nclr-wasm-verify" ios/wasm-std mods/legacy-pvp/legacy_pvp.hmod
# package linking, API and initialization passed for 1 packages

cargo-horizon-mod check mods/legacy-pvp/legacy_pvp.hmod --json
# {"ok":true,...}
```

The project's `horizon-mod-api` dependency is redirected by `build.sh` to the
prepared engine tree; the checked-in `Cargo.toml` keeps the portable
`.horizon/sdk/api/...` path used by `cargo horizon-mod`.
