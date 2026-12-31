# QuarryPlus — Horizon port (the Quarry, the Chunk Destroyer, their areas and modules)

A native Horizon port of **QuarryPlus 21.1.165** (`Kotori316/QuarryPlus`,
**LGPL-3.0-only**): an FE-powered Quarry block that mines a bounded area
downward and collects the drops into its internal inventory. Package
version **0.2.41** (markers/frames, the flexible and chunk markers, the placement default area, the DigMinY
floor, enchantments, the pump, bedrock, repeat-tick, filter and experience
modules, the item-entity and chest-minecart sweeps, the quarry's own
`working` block state, its placement facing, save-to-item, its own menu and
screen, hopper automation on every face, the per-tick push of its storage
and its tank into neighbouring containers, the pump's bucket pickup of
waterlogged blocks in the chain and its one charge per drained cell, the
advanced pump's water-family placeholder replacement (a flowing cell included)
and its bucket pickup of a waterlogged source, and the
quarry's own chunk ticket: a frame
edge the chain drains is never charged or dammed again; the advanced quarry
(upstream's Chunk Destroyer) breaks a whole (x, z) column per target for
search energy plus its column's cost, sweeping item entities, falling blocks,
experience orbs (with the exp module) and chest minecarts from its column box at every target, and damping the frame-edge fluids beside each block it breaks; the advanced pump drains a layer of
fluid per target into its tank; see `notes.md` for
the gaps).

**LOCAL-ONLY** until the maintainer approves publishing (ARCHITECTURE.md §8).
LGPL is licence rank 1: a port may be published under the same licence with
its complete corresponding source, but approval is still required.

Provenance, hashes and the upstream commit are in
`ports/_shared/carry-work/quarryplus/SOURCE.md`; the behaviour reading is in
`FINDINGS.md`; the ladder and gaps are in `notes.md`.

## Layout (flat SDK package, mod API 0.2)

```
horizon-mod.toml                   the only manifest and the only identity
Cargo.toml                         one crate; horizon-mod-api from .horizon/sdk/
src/lib.rs                         the one impl mod_api::Hooks + the Quarry Part
src/runtime.rs                     pure area/order/cost/tick/drop/filter logic + tests
assets/quarryplus/                 carried models, blockstates, textures, item, lang
data/quarryplus/                   carried block, recipe, loot, creative tab
data/minecraft/tags/block/mineable/pickaxe.json
quarryplus.hmod                    the delivered package (code + content, one file)
tools/e2e.sh                       the in-game scenario (needs a launcher-built game)
```

## Build and verify

Builds and tests run **hosted only**: the workflow on the author repo's
`test/github-actions-quarryplus` branch runs fmt/clippy/tests, builds the package
twice (byte-identical), runs `cargo horizon-mod check` and `fits` against the
manifest pin, runs the full e2e with the inverted SELFTEST leg, and uploads the
delivered `.hmod` as `hmod-package-<runid>`; `ports/tools/gh-slice.sh mirror`
verifies and deploys it here. No local cargo/build/test/e2e on the dev host.

`SELFTEST=1 tools/e2e.sh` flips the newest phase's assertion and must fail.

## In game

Place `quarryplus:quarry`, feed FE (or `/quarryplus energy <amount> <pos>` op 2),
and it mines the default 3 × 3 × 8 shaft below it. A quarry placed from the
item faces the player (upstream's `getStateForPlacement`), and that facing is
what marker adoption and the placement-default area read; `/setblock` names
the state itself. The flexible marker (`quarryplus:flexible_marker`) keeps its
own oriented box in its block entity: placed by a player it takes that
player's direction (not the quarry's opposite) and starts five left, five
right and ten forward of the marker; `/quarryplus flexible
<up|left|forward|right|down> <amount> <pos>` (op 2) moves a bound along the
stored direction, and a quarry beside it adopts the box at first tick
(consuming the marker and refunding one). Its menu is not ported: the pin's
menu type needs a machine slot and upstream's marker menu has none.
The chunk marker (`quarryplus:chunk_marker`) is the chunk-sized variant: its
block entity keeps its own X/Z rectangle (one chunk each way by default,
oriented by the placer's head direction) and a Y range; `/quarryplus chunk
<size> <miny> <maxy> <pos>` (op 2) moves them, and a quarry beside it adopts
the box at first tick the same way. A working quarry holds its own chunk
through the mod's ticket controller (upstream's `QuarryChunkLoader`) and
releases it when the area finishes; `/quarryplus chunks <pos>` (op 2) reads
that ticket set.
`/quarryplus info <pos>`
prints the FE, the mined count and the inventory; /quarryplus area <pos>
<radius> <depth>` (op 2) sets the bounded shaft. The pump, bedrock and
repeat-tick modules are installed with `/quarryplus pump|bedrock|repeat`
(op 2), `/quarryplus filter <item-id> <pos>` toggles one item in the filter
module's list (listed drops are voided after a break, as upstream's drop
converter does), and `/quarryplus exp <enabled> <pos>` installs the experience
module, which sweeps the XP orbs a broken block leaves at x/z multiples of 3
into the quarry's stored points (`info` prints `exp N`). At those same x/z
multiples of 3 (and while the quarry has FE) dropped item entities within five
blocks are collected into the inventory and removed, through the filter
module's converter when it is installed, and chest minecarts are emptied into
the inventory and removed (upstream's `removeMinecartWithChest`, on by
default and switched with `/quarryplus minecart <enabled> <pos>`, op 2).
Right-clicking the quarry opens its own menu and screen (the nine slots on
upstream's module-screen geometry, with the player inventory where
`ModuleContainer` puts it). Every face of the block reaches all nine slots
for automation, as upstream's side-agnostic item handler does: a hopper above
fills the slots and one below drains them. Each tick the quarry also pushes
its stored stacks into every neighbouring container in upstream's order
(south, west, north, east, down, up), at most four successful transfers a
tick, so a chest beside it receives what the quarry holds. The pump's tank is
pushed the same way: a neighbouring fluid handler (a cauldron, or another
mod's tank) takes the stored fluid, a water cauldron filling in its thirds up
to a bucket, so the tank drops by exactly what it took. A waterlogged block in
a pumped chain is picked up with a bucket as upstream's `removeFluidAt` does:
the block stays, un-waterlogged, and the tank gains the bucket. A frame edge
that is itself a chain cell is charged once, not twice: the chain drains
first, and only an edge still carrying fluid outside it is dammed.

The advanced quarry (`quarryplus:adv_quarry`, upstream's Chunk Destroyer)
repeats the machine shapes with a bigger buffer (50,000 FE) and a different
unit of work: one target is a whole (x, z) column from the block's Y-1 down
to the DigMinY floor. Each target first pays the search energy (1.25 FE per
block of its Y), then the column's blocks are charged all-or-nothing at the
30 FE base (45 FE for stone) with 125 FE per fluid cell and destroyed with
the quarry's tool and drop path. A fluid cell that is a waterlogged block is
picked up with a bucket instead: the block stays, un-waterlogged, and its
bucket goes into the machine's tank. The tank (16 buckets, pushed to
neighbouring fluid handlers like the plain quarry's) is where every drained
source ends up - the column's, the frame edges' and the broken blocks' edge
cells' - and `/quarryplus info` reports it as `tank N mB <fluid>` or
`tank empty`. The frame-edge columns of each target are
swept too (upstream's `removeEdgeFluid`): a fluid cell found there between the
block's Y-1 and strictly above the floor costs the same 125 FE and is dammed
with `quarryplus:frame[damming=true]`; the floor layer itself is not swept.
The column box is swept at every target while the machine has FE, as
upstream's `breakBlocks` does: item entities, falling blocks (the carried
`BlockState` read from the entity's saved NBT and resolved to its block item),
experience orbs when the exp module is installed, and chest minecarts with
the minecart switch.
Its three screen switches (start
immediately, place the area frame, work chunk by chunk) are saved and read by
the tick; `/quarryplus area` is the Start button and `/quarryplus floor <y>
<pos>` (op 2) sets the DigMinY floor. When the target iterator is exhausted it
enters the clean-up pass (upstream's `CLEAN_UP`): the area is re-walked and the
soft block, stone, cobblestone and any non-source fluid left in a column from
the block's Y-1 down to the floor are replaced with air, 32 successful columns
per tick and for no FE; a source fluid is left alone. Only then does it read
`done`, and `/quarryplus info` reports the pass's removed-cell count
(`cleaned N`). Its screen is not ported: upstream's
container holds no machine slots and the pin's menu type needs at least one
(the chunk marker's ruling).

The advanced pump (`quarryplus:adv_pump`) is the standalone fluid machine:
one Y layer at a time below it, flood-filled through fluid and through the
placeholder it leaves where it drained (`quarryplus:soft_block`), sorted
top-outside-in, 100 FE per drained source (the `Default.ADV_PUMP` numbers:
1024 FE buffer, 512-bucket tank, range 32). A drained layer is cleaned up and
the pump descends; the leftover placeholder chain is removed in bounded steps
(4,096 cells per tick) with the unpaid frontier saved in the block entity, so
a chain of any size is removed whole (upstream reschedules its delayed
`SoftBlock.ChainBreakTask` the same way), and a placeholder a player breaks
takes its whole 26-connected chain with it in the same bounded steps
(upstream's `SoftBlock.onRemove` schedules the chain task on any removal;
this port hears the player's removal - a level-side removal has no writable
post-removal surface at the pin, see `notes.md`); `/quarryplus info` prints
`Adv Pump: <FE>/1024 FE, tank <mB>/512000 mB <fluid>` and
`/quarryplus advpump <frame> <delete> <downward> <pos>` (op 2) sets its three
screen switches (the screen itself is not ported).

A quarry broken by a player drops its item carrying the block entity as
vanilla `minecraft:block_entity_data`: placing that item back restores the FE,
the inventory, the area and the mining state, clamped to this build's capacity.
