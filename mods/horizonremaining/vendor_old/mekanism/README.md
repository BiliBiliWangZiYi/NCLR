# Mekanism for Horizon — slices 1–14

One flat **SDK package** (`horizon-mod.toml`, `api = "0.2"`) for Mekanism
10.7.19.85 (MIT), the exact ATM10 jar. The carried blocks, items, models,
textures, blockstates, recipes, loot, tag and lang are the `assets/` and `data/`
here; the behaviour is `src/lib.rs` (one `impl mod_api::Hooks`) and
`src/support.rs` (the Parts and the command bodies), with the rules in
`src/runtime.rs`, which also builds and tests standalone.

- `mekanism:energized_smelter` — 50 FE/t, 200 ticks per operation (10,000 FE),
  20,000 FE buffer, three slots and the vanilla furnace menu;
- `mekanism:enrichment_chamber` — 50 FE/t, 200 ticks per operation (10,000 FE),
  20,000 FE buffer, the same three-slot menu; ore → two dust over the jar's
  `mekanism:enriching` recipes (raw ore 3 → 4, raw block 1 → 12), and
  `mekanism:dust_{iron,gold,copper}` for the smelter's dust → ingot recipes;
- `mekanism:crusher` — 50 FE/t, 200 ticks per operation (10,000 FE), 20,000 FE
  buffer and the same three-slot menu; the jar's 156 `mekanism:crushing` rows
  this port can finish (cobblestone → gravel, gravel → sand, wool → string,
  ingots → dusts, the stone/deepslate/tuff/copper conversions and more);
- `mekanism:chemical_injection_chamber` — 400 FE/t, 200 ticks per operation
  (80,000 FE), a 160,000 FE buffer and a **210-unit gas tank of its own** that
  it tops up from a neighbouring tank **through `mekanism:chemical`**; the jar's
  79 `mekanism:injecting` rows this port can finish (ore and raw ore → shards,
  **every crystal the crystallizer makes → its material's shard**, copper
  oxidising, concrete solidifying, coral reviving, dirt → mud, terracotta →
  clay), with the seven `mekanism:shard_{iron,gold,copper,lead,osmium,tin,uranium}`
  items;
- `mekanism:chemical_washer` — **the port's first fluid machine**: 200 FE/t,
  200 ticks per operation (40,000 FE), an 80,000 FE buffer, a 10,000 mB **water
  tank** declared through the game's own `horizon:fluids` capability (its
  contents in the block entity's `fluids` list) and two 10,000-unit slurry tanks
  through `mekanism:chemical` — dirty in, clean out — over the jar's seven
  `mekanism:washing` rows (5 mB of water + 1 unit of a dirty slurry → 1 unit of
  its clean slurry, for copper, gold, iron, lead, osmium, tin and uranium);
- `mekanism:chemical_crystallizer` — **the washer's consumer**: 400 FE/t, 200
  ticks per operation (80,000 FE), a 160,000 FE buffer (exactly two operations)
  and a 10,000-unit tank that takes a clean slurry with a row and nothing else
  (upstream's `containsRecipe` predicate), over **all seven** `mekanism:crystallizing`
  slurries the washer can make — **200 units of a clean slurry make one**
  `mekanism:crystal_{copper,gold,iron,lead,osmium,tin,uranium}`, and a hopper
  pulls the crystals out;
- **the five basic factories** — `mekanism:basic_{smelting,enriching,crushing,injecting,purifying}_factory`
  — each running three processes of its recipe side by side over one buffer and,
  for the two gas factories, one shared tank (half the base machine's storage per
  process);
- **the four metals' storage blocks and nuggets** — `mekanism:block_{lead,osmium,tin,uranium}`
  (the jar's own art, upstream's hardness/resistance per metal — osmium 7.5/12,
  the others 5/9 or 5/6 — self-drop loot, `mineable/pickaxe` and
  `beacon_base_blocks`) and `mekanism:nugget_{lead,osmium,tin,uranium}`, with all
  sixteen of the jar's recipes between them: a 3x3 block from nine ingots and a
  3x3 ingot from nine nuggets over the `c:ingots`/`c:nuggets` tags the port
  declares, plus the shapeless nine-ingots-from-a-block and
  nine-nuggets-from-an-ingot rows;
- `mekanism:basic_energy_cube` — 4,000,000 FE at 4,000 FE/t;
- `mekanism:basic_universal_cable` — moves 8,000 FE/t between the block
  entities beside it, on its own tick;
- **the chemical capability** (`mekanism:chemical`, the block side, and
  `mekanism:item_chemical`, the item side), the surface this pack's own
  integrations ask for and no Horizon build publishes:
  - `mekanism:basic_chemical_tank` — one tank of 64,000 units of one chemical,
    kept as `chemical` + `amount` in the block entity's saved data and answered
    by a capability provider;
  - `mekanism:gauge_dropper` — carries 16,000 units of one chemical in its
    `mekanism:chemical` component (`{id, amount}`), moving 250 a call, through
    the item side of the same capability.

  The port's `src/chemical.rs` publishes the key, the item key and the
  `Chemical` type; the id table is Mekanism's own (`runtime::CHEMICALS`, 32
  named chemicals), and an id outside it is refused by name.

Slice 55 (0.2.54) adds the Digital Miner's remaining routing semantics beyond
the whitelist mining core: replacement placement (`/mekanism miner replace
<block:id> <pos>` places the configured block where the miner mines, spending
one matching stack from its main slots; with no stack the miner refuses to mine,
as upstream's `requiresReplacement` does) and the eject route (`/mekanism miner
eject on|off <pos>` pushes its output stacks into the inventory on its back -
the side opposite its facing - every ten ticks, outside the redstone gate as
upstream runs it).

Slice 56 (0.2.55) completes the Digital Miner's filter list: a saved entry may
now be an exact block id or a `#tag` entry (`/mekanism miner whitelist tag
<tag> <pos>`, `/mekanism miner whitelist untag <tag> <pos>`), matched against
the block's merged tags through the pin's tag service with upstream's wildcard
(`MinerTagFilter.canFilter`), and `/mekanism miner inverse on|off <pos>` flips
the acceptance to upstream's `inverse == (matchingFilter == null)`, so the
miner mines everything the filters do not match (inverse mode with an empty
list mines everything but air).

Slice 57 (0.2.56) adds the shared machine core's ejector route (upstream's
`IEjector`): `/mekanism eject on|off <pos>` makes the smelter, the enrichment
chamber or the crusher push its output slot into the inventory on its eject
face every ten ticks (`TICKS_PER_HALF_SECOND`), outside the redstone gate as
upstream's ejector ticks, and `/mekanism eject side <face> <pos>` chooses that
face (default: the machine's back). The info line reports `, eject [<face>]`
only when it is on.

Slice 58 (0.2.57) puts the same ejector route on the item factories (the
Smelting, Enriching and Crushing factories at every tier): one eject attempt
offers **every process output slot** to the inventory on the eject face, as
upstream's ejector drains every exposed output slot of a factory's inventory,
with the same saved switch, face and ten-tick delay. The gas factories and
the other machines' ejectors remain the recorded next gaps.

Slice 59 (0.2.58) puts that route on the gas factories too (the Injecting and
Purifying factories at every tier): their process output slots are offered to
the eject face on the same ten-tick cadence, outside the redstone gate, with
the same saved switch and face. The other Parts' ejectors remain the
recorded gap.

Slice 60 (0.2.59) extends the same saved switch, face and ten-tick delay to
the remaining Parts that expose an item output or an output tank the eject can
push: the Chemical Crystallizer (its crystal output slot), the Chemical
Injection and Purification Chambers (their output slot), the Metallurgic
Infuser (its alloy output), and the Chemical Washer, whose output slurry tank
is offered through `mekanism:chemical` on the eject face (upstream's CHEMICAL
transmission on the same ejector). The machines whose only item slots are
inputs and whose chemical output their own tick already pushes keep the
recorded gap.

Slice 61 (0.2.60) replaces the one saved eject face with a saved **per-side
map**: `/mekanism eject side <face> <input|output|none> <pos>` sets one side,
`/mekanism eject side <face> <pos>` still sets it to output, and an eject
attempt offers its output slots (and output tank) to **every side saved
output**, in upstream's side order - the DataType side map `getSidesForData`
reads, one shared map across the item and chemical transmissions (upstream
keeps one per transmission: the recorded subset). A machine with no saved map
keeps the old single face (its back face), so the slice 57-60 behaviour is
unchanged; a pre-slice-61 saved face reads as that one output side.

Slice 62 (0.2.61) is the **Configurator**: right-clicking a machine face with
the item cycles that side between output and none in the saved map, and
sneak-right-clicking flips the machine's eject switch - the plain click on the
block's `use_item_on`, the sneak click on the item's `use_on` (vanilla's
sneak gate leaves the block out). `/mekanism info` names the resulting eject
sides, and the configured side carries the machine's output into the handler
on it. Upstream's eight-mode Configurator (fluids, chemicals, energy, heat,
empty, rotate, wrench) and the ejector GUI remain the recorded gap.

Slice 63 (0.2.62) adds the Configurator's **ROTATE mode**: the mode is saved
on the stack (`mekanism:configurator_mode`, set by
`/mekanism configurator mode rotate|items` - the command fallback for
upstream's radial menu), and a rotate click points the machine at the clicked
face, or at its opposite while sneaking (upstream's
`setFacing(side.getOpposite() when sneaking, else side)`), writing the facing
block property the way `Level.setBlockAndUpdate` does. The same item still
cycles the eject side in its items mode.

Slice 64 (0.2.63) adds the Configurator's **EMPTY mode**
(`/mekanism configurator mode empty`): clicking a machine drops every
non-empty slot of its inventory as item entities at the clicked side and
clears the slots (upstream's EMPTY branch, which walks the whole inventory,
not one side, and pops each stack from the clicked face). The creative-bin
branch has no target here (no creative bin is ported) and the security check
has no surface at this pin, both recorded in [notes.md](notes.md).

Slice 65 (0.2.64) adds the Configurator's **configurating modes for fluids,
chemicals and energy** (`/mekanism configurator mode fluids|chemicals|energy`):
a click toggles the clicked face in that transmission's saved side map (the
fluids map gates the washer's water inserts, the chemicals map is the
crystallizer's tank map, and the energy map gates the upgradeable machines'
energy buffer), each mode writing only its own map. The heat mode has no
target at this pin (no heat capability) and is recorded `blocked(no-heat-capability)`.

Slice 66 (0.2.65) adds the Configurator's **WRENCH mode**
(`/mekanism configurator mode wrench`): a click dismantles the clicked machine
into its own drops - the machine's loot-table drops are rolled with the held
Configurator as the tool, the block is removed without a second drop pass, and
every rolled stack pops at the clicked side where a hopper can take it. A sneak
click runs the same dismantle through the item route vanilla hands to the item
when sneaking. The port's machine subset is the ejector machine set (the blocks
carrying the Configurator click Part), the security check has no surface here,
and the machine's inventory contents are not carried into the drops - all
recorded in [notes.md](notes.md).

Slice 68 (0.2.66) puts the **Chemical Infuser's centre output tank** on the
shared eject route: `/mekanism eject side <face> output <pos>` and
`/mekanism eject on|off <pos>` now reach the infuser (it is in the ejector
block set the command, the Configurator click and the saved side map use), and
its tick offers the centre tank to the eject face through `mekanism:chemical`
outside the redstone gate, as the washer's output slurry already was. The info
line appends `, eject [<face>]` when the switch is on.

Read [notes.md](notes.md) for the slice boundary, the deviations, the gap list
and the migration to the SDK format, and [FINDINGS.md](FINDINGS.md) for the
upstream analysis (the numbers and the files read from tag
`v1.21.1-10.7.19.85`).

The recipe tables are generated into `src/runtime.rs` by
`tools/gen_smelting.py` (only the jar's seven authored dust -> ingot rows
ship; vanilla `minecraft:smelting` recipes are read from the live game
registry at runtime since slice 27, and `--rows` is the sweep's oracle,
not shipped data),
`tools/gen_enriching.py`, `tools/gen_crushing.py`, `tools/gen_injecting.py`,
`tools/gen_purifying.py`, `tools/gen_washing.py` and `tools/gen_crystallizing.py`
(the jar's `mekanism:*` recipes over the items and chemicals the port registers);
all seven have `--check`, and `--rows` feeds the in-game sweeps
(`tools/crush_sweep.py`, `tools/inject_sweep.py`, `tools/gas_sweep.py`,
`tools/wash_sweep.py`, `tools/crystal_sweep.py`) so the scenario and the table
cannot drift apart. `tools/carry_crystallizer.py --check`,
`tools/carry_shards.py --check`, `tools/carry_ore_chain.py --check` and
`tools/carry_storage.py --check` re-derive the carried art from the jar — the
last one also the storage-block and nugget family's models, blockstates,
textures, `c:` tags and its sixteen recipes (translated to 26.3's ingredient
dialect only), and `--rows` feeds `tools/craft_family.py`.

```sh
# the pure rules and the glue's declarations, on the host target
cargo test --offline
cargo clippy --all-targets --offline -- -D warnings
cargo fmt --check                 # NOT `--all`: that would check the fetched SDK

# the chemical capability is also exercised in game: `/mekanism chemical list|read|insert|drain|dropper`

# the package: `cargo horizon-mod` fetches .horizon/sdk/ (gitignored) on first use
rm -f Cargo.lock                  # a packed lock changes the artifact's sha256
cargo horizon-mod build           # -> target/horizon-mod/mekanism.hmod
cp target/horizon-mod/mekanism.hmod ./mekanism.hmod
cargo horizon-mod check mekanism.hmod
cargo horizon-mod fits mekanism.hmod --build 0a875da   # the pin: `made for`
cargo horizon-mod fits mekanism.hmod --build 0b14f8a   # a different build: `fits`
```

`cargo horizon-mod build` **packs**; it does not compile the game crate. The
native compile is a launcher step (`horizon-launcher native-build .`), so the
in-game check needs a launcher-built game:

```sh
ports/tools/launcher-game.sh run mekanism      # builds the game and runs the leg
```

Run every build and every game leg through the campaign's slot registry
(`../tools/build-slot.sh`), never a bare `cargo` in a port. Requirements: Linux,
a Rust toolchain (the pinned SDK is rust 1.99.1; this crate also builds on
1.97.0), Python 3.12+, and `jq` for the e2e.
