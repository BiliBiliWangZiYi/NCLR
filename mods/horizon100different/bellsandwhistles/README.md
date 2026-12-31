# Bells & Whistles for Horizon — the decorative station and metro blocks

A Horizon port of **Create: Bells & Whistles 0.4.7-1.21.1** (`bellsandwhistles`, GPL-3.0)
carrying the mod's **36 decorative blocks** and their items, loot, recipes, tags and creative tab.

- **Class / tier:** content / deep (`ports/ledger.csv`). The carried decorative set is the whole
  mod at 0.4.7; versions 0.3.1–0.3.14 add four player readouts: three that read a neighbour's
  published kinetics data (the last from one of this port's own placed headlights), and one that
  reads a placed block's resolved map colour; 0.3.15 proves the live creative tab in game. 0.3.4 proves that this
  headlight reports the **down** face neighbour when two of its faces publish; 0.3.5 proves **west**
  beats east at the headlight's own y, 0.3.6 proves **east** beats north off the x axis, 0.3.12
  proves **north** beats south, and 0.3.13 closes the adjacent pairs with **south** beating up. It
  still ships no block entity of its own, entity,
  menu, renderer, config or network code.
- **Licence:** GPL-3.0 — not "or later": the pinned jar's own `META-INF/neoforge.mods.toml`
  declares `license="GPL-3.0"`, its `LICENSE` is the GPL version 3 text, and the "or any later
  version" wording appears only in that text's generic application example, not in a
  project-specific grant. Rank 1 — publishable under the same licence with the complete
  corresponding source. `LICENSE` + `LICENSE-NOTICE.md` travel inside this package.
- **Format:** one flat SDK package (mod API `0.2`) built against the SDK for Horizon
  `7ec3f5b46c2cd06bff377e8080bffef3e7edff19` and horizon-mixins
  `e59da9094f0c2fdda6c627fe9eff22dec6a906f0`, for Minecraft 26.3.

## The package

One file, `bellsandwhistles.hmod`: `horizon-mod.toml`, `Cargo.toml`, `src/lib.rs` (the one
`impl mod_api::Hooks`), `src/runtime.rs` (the pure catalogue plus the `published_speed`,
`published_status`, `published_measure`, `headlight_reading_at`, `upstream_map_colour` and
`tab_order_error` rules, 35 tests), `src/support.rs` (the command glue), the carried `assets/` +
`data/` (204 asset files and 119 data files) and the licence.

## What it does in game

36 blocks in one creative tab (`Bells & Whistles`, icon `bellsandwhistles:metal_pilot`):

| Family | Blocks | Vanilla template |
|---|---|---|
| Grab rails, bogie steps, door steps | 3 × 3 | `minecraft:ladder` |
| Headlight | 1 | `minecraft:lever` (light 15) |
| Trapdoors | 3 | `minecraft:iron_trapdoor` |
| Station platform | 1 | `minecraft:carved_pumpkin` |
| Metro casings | 2 | `minecraft:iron_block` |
| Metro panels | 2 | `minecraft:end_rod` |
| Pilots | 18 | `minecraft:carved_pumpkin` |

Every block has an item, a self-drop loot table and its place in the tab. The six metal rails are
`#minecraft:climbable`; 27 stone/metal blocks are `#minecraft:mineable/pickaxe`. 40 recipes are
carried with the Create materials mapped to vanilla ones — brass to gold, copper to copper, so the
two metal sets stay distinct (see `notes.md`) — and the nine Create-only polished-cut pilots are
creative-only because no vanilla item stands in for them. Every carried recipe is crafted in game
by `tools/recipe_check.py` (30 at a crafting table, 10 at a stonecutter), which asserts the output
id and count and that the ingredients were consumed.

The blocks copy **vanilla** templates because the original's Create classes are not here: the
headlight is a lever (so it has a `powered` state and toggles on right click; the model ignores
it), the platform and pilots face horizontally, and the panels face six ways.

### The Create cross-mod readout (0.3.1 speed, 0.3.2 status/stress/capacity, 0.3.3 headlight, 0.3.4 down, 0.3.5 west-vs-east, 0.3.6 east-vs-north)

`/bellsandwhistles speed <x> <y> <z>` and `/bellsandwhistles status <x> <y> <z>` are this port's
own parsed readouts of a neighbour block entity's saved NBT. They read the neighbour through the
SDK's `block_entity` / `BlockEntityRef::data` pair — the SDK-0.2 equivalent of the retired
`native_with_mod_block_entity` — and map the published tags with the pure `published_speed`,
`published_status` and `published_measure` functions. No Rust symbol from another port is named:
when a driven `create:shaft[axis=x]` publishes its values into its own saved NBT, `speed` reports
`BELLS_CROSSMOD x=301 y=101 z=0 speed=16` and `status` reports
`BELLS_CROSSMOD_STATUS x=301 y=101 z=0 status=Running stress=8 capacity=16384` (a motor → shaft →
press network); an unpowered shaft reads `status=Idle stress=0` and a non-BE position is refused.

`/bellsandwhistles headlight-status <x> <y> <z>` (0.3.3) makes the readout consumer-side: the
queried position must hold one of this port's own placed `headlight` blocks, and the command walks
that block's six face neighbours for the Create publication. A headlight at `301 102 0` above the
driven shaft reads `BELLS_HEADLIGHT_STATUS x=301 y=102 z=0 source=301,101,0 status=Running stress=8`;
above plain stone it reads `Idle / 0` with `source=none`. With driven shafts **both below and east**
of the headlight, the face-ranked selection reports the down neighbour
`BELLS_HEADLIGHT_STATUS x=301 y=102 z=0 source=301,101,0 status=Running stress=8` — down wins over
east regardless of scan order (0.3.4). With driven shafts **west (300 102 0) and east (302 102 0)**
at the headlight's own y and plain stone below, the readout names the west neighbour
`BELLS_HEADLIGHT_STATUS x=301 y=102 z=0 source=300,102,0 status=Running stress=8` (0.3.5). With
driven shafts **east (302 102 0) and north (301 102 -1)** and nothing west or below, the readout
names the east neighbour `BELLS_HEADLIGHT_STATUS x=301 y=102 z=0 source=302,102,0 status=Running
stress=8` (0.3.6); a run with only the north publisher reports `source=301,102,-1`, so the assertion
can fail. The last pair (0.3.12) drives shafts **north (301 102 -1) and south (301 102 1)** with
nothing west, east or below: the readout names the north neighbour
`BELLS_HEADLIGHT_STATUS x=301 y=102 z=0 source=301,102,-1 status=Running`, and a run with only the
south publisher flips it to `source=301,102,1` and fails. 0.3.13 pairs **south (301 102 1) and up
(301 103 0)** with nothing west, east, north or below: the readout names the south neighbour
`BELLS_HEADLIGHT_STATUS x=301 y=102 z=0 source=301,102,1 status=Running`, and a run with only the
up publisher flips it to `source=301,103,0` and fails. No Create Rust symbol is linked and no
block entity is added. `tools/build-game.sh` builds a game carrying both ports for the in-game
proof.

### The map-colour readout (0.3.14)

`/bellsandwhistles map-colour <x> <y> <z>` answers the game's own resolved `MapColor` for the
block at a position, the value `MapItem.update` paints a filled map's column with, and compares
it with upstream's table (`upstream_map_colour`): the reply is
`BELLS_MAP_COLOUR x=24 y=80 z=4 colour=11 expected=11 match=yes`. Every one of the 36 blocks is
placed and read in game against its declaration, the five vanilla templates are read as the
differential (each reads a different colour, so the declaration is what changed ours), and
`SELFTEST=map-colour` inverts one expected colour and must fail.

## Working on it

```sh
# the pure catalogue, without the game
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check

# the package (the SDK is fetched into .horizon/sdk/ on first use and never packed)
rm -f Cargo.lock
cargo horizon-mod build                 # -> target/horizon-mod/bellsandwhistles.hmod
cargo horizon-mod check bellsandwhistles.hmod
cargo horizon-mod fits bellsandwhistles.hmod --build nightly
```

The content is carried from the jar and must stay unchanged; `tools/gen_content.py` rebuilds it
from the inventory in `FINDINGS.md` and `src/runtime.rs`. `tools/validate_content.py` checks every
template state, model, texture, loot table and recipe statically, including that no two recipes
fill the same grid and that no grid is a vanilla 26.3 recipe's. Scope, gaps, deviations and the
verification ladder: [`notes.md`](notes.md); the upstream inventory: [`FINDINGS.md`](FINDINGS.md).
