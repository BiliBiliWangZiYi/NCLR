# YUNG's Extras for Horizon

The swamp and desert decoration of YUNG's Extras (upstream
`yungnickyoung/YUNGs-Extras`, LGPL-3.0-only, version 1.21.1-NeoForge-5.1.1),
carried to Minecraft **26.3** on Horizon's mod API **0.2**.

> **NCLR WASM adaptation.** NCLR's WASM ABI does not let a guest call
> `register_feature_type`, because custom world generation runs in the engine's
> worker pool. The `.hmod` therefore does not register the eleven custom feature
> types and does not ship automatic biome placement for them. It keeps all 62
> structure templates, the three loot tables, the embedded template tables and
> the pure placement rules. The custom feature, placed-feature and biome-modifier
> JSON files are retained under `src/native-worldgen/` as native/source
> reference. Native builds and unit tests still register and exercise all eleven
> feature types and their placers.

The mod is eleven Java *feature types* that place one structure template at a
feature's origin, plus one Java placement-modifier type that reseeds the
placement random. Native builds register all eleven feature types and replay
their upstream placement in Rust. The placement modifier is not registered and
is dropped from the reference chains.

## Families and templates

All eleven families and their 62 templates are present in the package:

- **swamp** — arches (11 templates), double arches (22), pillars (3), cubbies
  (8), the church (1) and the ogre (1);
- **desert** — wells (9), obelisks (4), and the ruins, giant torch and
  chillzone (1 each).

On native targets each placer replays the upstream rules: the surface search,
the family's corner or terrain refusals (the arches check both feet 4 blocks
down, the double arch its two feet, the church its +12/+4 square, the wells
their 7-deep sand-surface test), the template centred as upstream centres it,
and the marker processing (weighted stone bricks and stairs, random candles,
the wells' suspicious sand).

## NCLR WASM behaviour and limits

- **Automatic world generation**: unavailable in WASM because the ABI rejects
  `register_feature_type`. The 62 configured features, 62 placed features and 9
  biome modifiers are preserved under `src/native-worldgen/`, outside the
  active `data/` pack. They remain available to native builds and tests.
- **`yungsextras:rng_initializer`**: the mod reseeds the placement random per
  position; there is no placement-modifier registration, so the reference chains
  omit it and native placement uses the game's per-feature random.
- **Chest and suspicious-sand loot**: the 3 desert loot tables ship
  byte-identically, but assigning them needs a block-entity surface the port
  does not back, so placed chests remain empty and brushed suspicious sand
  yields nothing.

All 62 structure templates stay in the active package, so every piece can be
placed by hand in WASM:

```
/place template yungsextras:desert/wells/well_lg
/place template yungsextras:swamp/misc/swamp_church
```

## Licence

LGPL-3.0-only. `LICENSE` is the GNU Lesser General Public License version 3 as
the upstream jar ships it; `LICENSE-NOTICE.md` names the upstream authors, the
jar and where each file came from. The complete corresponding source of this
port is this package's own `Cargo.toml`, `src/` and `tools/`.
