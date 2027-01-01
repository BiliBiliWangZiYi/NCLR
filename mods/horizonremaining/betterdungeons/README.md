# YUNG's Better Dungeons for Horizon — small, skeleton and zombie dungeons

This is a Horizon port of **YUNG's Better Dungeons 1.21.1-NeoForge-5.1.4**
(by YUNGNICKYOUNG and Acarii, **LGPL-3.0-only**), for Minecraft Java 26.3 on the
Horizon SDK (`api = "0.2"`, Horizon `0b14f8a…`, mixins `e59da90…`).

Slice 2 carries `skeleton_dungeon` and `zombie_dungeon` as data on the engine's
`yungsapi:yung_jigsaw` route (128 templates, 27 template pools, three processor
lists whose Java-written processors were dropped in favour of the surviving
`minecraft:rule` chains, five loot tables, two structure sets and two biome
tags). One defect is fixed in the carry: `minecraft:chain` became
`minecraft:iron_chain` at 26.3, patched in the one affected NBT string.

The mod's structures are assembled by `yungsapi:yung_jigsaw`, a Java structure type
that this project does not have. The port therefore registers **its own structure
type**, `betterdungeons:small_dungeon_type`, which does the assembly the Java type
did: it draws a start element from the jar's own template pool by the jar's
weights, places it so its named anchor jigsaw sits on the start position, walks
every jigsaw connector breadth-first (trying the four rotations until the child's
own connector faces the parent's), and decorates each piece with the eleven
`betterdungeons:*` processors the jar's four processor lists name — the dungeon
banner, the mob spawner, the chest and banner caps, the candle, the ceiling props
and lamps, the ruin pass that turns air into cave air, the support legs and the
rule processor.

## What the slice implements

| | |
|---|---|
| one structure, end to end | `betterdungeons:small_dungeon`, placed by `/place structure` and by the jar's own `random_spread` structure set (salt 34239823, spacing 10, separation 6) |
| 16 templates | the six shells and ten loot piles, byte-identical to the jar, generated into `src/templates.rs` by `tools/gen_tables.py` |
| 2 template pools | the 18 weighted shell entries and the 10 loot-pile entries with their `max_count` limits, the jar's order and weights |
| 4 processor lists | the zombie/skeleton/spider shell chains and the loot-pile chain, in the jar's order |
| 1 readout command | `/betterdungeons status`: the registered type, what is carried, and a deterministic sample assembly |

## What it does not implement (recorded in `notes.md`)

`small_nether_dungeon` and `spider_dungeon` (their own Java structure types need
their own `StructureType` — the SDK handle is stamped at this pin, so they are a
later native slice); the aggregate `better_dungeons` structure tag; the two
`remove_*_feature_in` biome modifiers; the mod's config file (its defaults are
compiled in); and the `JigsawJunction` bookkeeping and non-rigid projection
branches, which nothing in this structure's data asks for.

**Status of 0.2.2:** the rule/content/package gates are green, but the in-game
leg is `blocked(in-game-green: launcher-sdk-assets)` — the launcher's cached
`runtime-x86_64-unknown-linux-gnu.tar.xz` for the Nov 18 pin is unusable and no
valid copy exists on disk. The fail-capable harness is written and its red leg
against the previous package is recorded; the green leg is unrun. This package
is held and must not be published as verified.

## Building and checking

```sh
python3 tools/gen_tables.py --check     # the Rust tables are what the jar yields
python3 tools/carry.py --check          # every small-dungeon file is the jar's own bytes
python3 tools/carry_new.py --check      # the two data-route families, patched and schema-checked
python3 tools/check_content.py --check  # all three, plus the 26.3 registry and the shape
ports/tools/build-slot.sh run --job betterdungeons --port ports/betterdungeons \
    --step build -- ports/betterdungeons/tools/check.sh
ports/tools/launcher-game.sh run betterdungeons   # the in-game leg
```

## Licence

The port is **LGPL-3.0-only**, the licence the jar declares (`license="LGPLv3"` in
`META-INF/neoforge.mods.toml`) and ships as `LICENSE_YungsBetterDungeons` (the
LGPL-3.0 text, carried as `LICENSE`). The jar has **no separate asset licence**
(unlike Twilight Forest), so the templates, loot tables, biome tag and lang file
travel under the same licence. The complete corresponding source is this crate:
`src/`, `tools/`, `horizon-mod.toml`, `Cargo.toml` and the carried content.
See `LICENSE-NOTICE.md` for where each file came from.
