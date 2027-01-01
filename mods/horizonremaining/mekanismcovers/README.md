# Mekanism Covers for Horizon

A port of **Mekanism Covers** 1.3-BETA+1.21 (MPL-2.0) to Horizon 26.3, as one flat SDK package
(`api = "0.2"`, `mekanismcovers.hmod`, version **0.2.7**): content and code in the same file. It
**requires Mekanism** (`[dependencies] mekanism = ">=0.2.2"` in `horizon-mod.toml`), because the
cover is worn by a Mekanism transmitter and its state lives in that transmitter's own saved data.

Craft four empty covers from an iron nugget frame, oak planks and glass; fill one with any full
block through the mod's own `crafting_special_cover` recipe (a block whose item carries state a
block id cannot keep — a shulker box, a named or enchanted stack — is refused, nothing consumed; a
filled cover that carries components of its own, such as one renamed in an anvil, is refused on the
transmitter for the same reason, nothing consumed); right-click a Mekanism transmitter
(cable, pipe or tube) with it and the transmitter carries that block. A second cover replaces the
first and drops it, sneak + right-click with an empty cover strips one, and breaking the
transmitter drops the cover beside its own loot.

## Shape

```text
horizon-mod.toml   the only manifest: id, version 0.2.7, api 0.2, [dependencies] mekanism, [native] pins
Cargo.toml         the crate, depending on the pinned SDK (fetched into .horizon/sdk)
src/lib.rs         the one impl mod_api::Hooks + the two item Parts
src/runtime.rs     the rules (which blocks a cover may sit on, attach/replace, the special recipe)
src/support.rs     glue: registry cache for the host-free recipe, the component, block entity I/O
data/              two item declarations, the two recipes, the c tags they name, a creative tab
assets/            item models, two textures (the mod's own), lang
tools/e2e.sh       the in-game leg (phases A–N, control and selftest legs)
tools/build-game.sh  builds mekanism + mekanismcovers into one game for the leg
LICENSE, LICENSE-NOTICE.md   MPL-2.0 and the notice
notes.md, FINDINGS.md, VALIDATION.md
```

## What is not here (and why)

The **appearance** half — the cover drawn over the transmitter, the full-block collision shape, the
cover's light and `getAppearance` for other mods — is `blocked(block_appearance)`: the pinned API
has no per-position appearance, shape or light override for a block another package declares.
Re-measured on 2026-12-23 at pin `c666da0` (938 hooks; the SDK's `surface.json` has no
`get_appearance`, `block_appearance`, `visual_state`, `block_model` or `model_override`; the nearest
render hooks are state-global or draw only the mod's own objects). `notes.md` lists each missing symbol and the
parent-surface check that found it, and
`ports/_shared/evidence/mekanismcovers/recheck-2026-12-23-c666da0/surface-measure.log` keeps the transcript.

## Commands

The whole slice pipeline runs GitHub-hosted (Tier G primary) from the campaign root; the released
`build-slot.sh`/`remote-slot.sh` are exit-77 refusal stubs since the 2026-12-15 removal:

```sh
ports/tools/gh-slice.sh prepare mekanismcovers       # test branch + adapted workflow, pushed
ports/tools/gh-slice.sh dispatch mekanismcovers      # prints RUN_ID
ports/tools/gh-slice.sh watch-bg mekanismcovers <run-id>   # one detached watcher
ports/tools/gh-slice.sh await mekanismcovers <run-id>      # blocks on the local status file
ports/tools/gh-slice.sh mirror mekanismcovers <run-id>     # text logs into the evidence tree

# the package (the delivered file in the port root)
cd ports/mekanismcovers && rm -f Cargo.lock && cargo horizon-mod build
cargo horizon-mod check mekanismcovers.hmod
cargo horizon-mod fits mekanismcovers.hmod --build c666da0

# the in-game leg needs one game carrying this package AND its parent (the cable's block entity is
# the parent's code, and --dev-mod loads content only): tools/build-game.sh stages and builds the
# pair for a licensed local fallback leg; hosted, the workflow builds the pair itself.
```

## Licence

MPL-2.0, the same as the original mod. The carried textures and the icon are the author's, under
that licence; all behaviour is a clean-room Rust rewrite. See `LICENSE-NOTICE.md`.
