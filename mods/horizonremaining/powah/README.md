# Powah for Horizon — slices 1–21

A clean-room Rust rewrite of **Powah! (Rearchitected) 6.2.10** (`Technici4n/Powah`,
**LGPL-3.0-only**) for Horizon 26.3, as one flat SDK package (`api = "0.2"`): the
carried content (`assets/`, `data/`) and the behaviour (`src/`) ship in the same
`.hmod`. Slice 1 is the starter tier of the energy chain:

| Block | What it does |
|---|---|
| `powah:furnator_starter` | burns furnace fuel into a carbon buffer and makes 20 FE/t into a 20,000 FE buffer (48,000 FE per coal) |
| `powah:energy_cell_starter` | a 1,000,000 FE capacitor, 1,000 FE/t per side |
| `powah:energy_cable_starter` | moves FE between the block entities beside it, 500 FE/t, storing nothing |

Slice 2 is the **dielectric/capacitor crafting family** — `powah:dielectric_paste`,
`dielectric_rod`, `dielectric_rod_horizontal`, `dielectric_casing`, `capacitor_basic`
and `capacitor_basic_tiny`, with their eight recipes — which is what the three
machine recipes above need, so all three now craft.

Slice 3 is the **cable network**: every cable connected to a cable through cables is
one relay (upstream's `CableNet`), so a charge crosses a run of three cables into a
cell at the far end (0.2.2 moved nothing across more than one hop). The network
carries 500 FE/t — one cable's rate for the whole run — and creates or loses no FE
across it.

Slice 4 is the **energy cell ladder**: the basic, hardened, blazing, niotic, spirited
and nitro cells, each with its own capacity (4M/10M/40M/100M/400M/2G FE) and per-side
transfer (4,000 up to 2,000,000 FE/t), so `/powah set` clamps at the tier's own number.

Slice 5 is the **Energizing Orb**, its **seven rods** and the **materials** they make:
an orb's seven slots (0 result, 1–6 inputs) match one of six energizing recipes — iron
and gold into energized steel at 10,000 FE, four blaze powder (or one blaze rod) into a
blazing crystal at 120,000, a diamond at 300,000, an emerald at 1,000,000 and the
nether-star recipe at 20,000,000 into sixteen nitro crystals — and a rod within four
blocks fills the orb's buffer at up to its tier's transfer (100 up to 200,000 FE/t),
losing exactly what the orb took. That is what makes the five higher cell tiers, the
large capacitor and the higher capacitor and rod tiers craftable.

Slice 6 completes the two **furnator and cable ladders**: the basic, hardened, blazing,
niotic, spirited and nitro furnators (80/200/800/2,000/8,000/40,000 FE/t into their own
80k/200k/800k/2M/8M/40M FE buffers, each giving at its own 320…160,000 FE/t a side) and the
six matching cables (2,000 up to 1,000,000 FE/t). A cable network joins only its own
tier's cables, which is upstream's `CableNet` rule.

Slice 7 is the **item-energy family**: a machine's own item carries its buffer when the
machine is broken (upstream's `keepEnergy`, true for every furnator, cell and rod), as
`minecraft:block_entity_data` `{id, energy}` — the engine spills a container's stacks
itself, so the payload never carries `Items` — and placing the item restores the FE
clamped to the tier (an item doctored to 2,000,000,000 FE places a full 20,000 FE
furnator). A furnator's charge slot (upstream's slot 0; the fuel moved to slot 1) and a
cell's two slots take `min(transfer, stored, room)` out of the machine's own buffer each
tick, and a machine's item answers `Capabilities.Energy.ITEM` from that same payload.

Slice 8 is the **Energy Discharger**, the cell's mirror: seven tiers (1,000,000 FE /
1,000 FE a side up to 2,000,000,000 / 2,000,000) whose buffer takes nothing through any
face (`Transfer.EXTRACT`) and fills from the energy items in its seven slots — each step
`min(the item's charge, the tier's transfer, the buffer's room)`, read through the item's
own `Capabilities.Energy.ITEM` handler, so a cell item placed there gives up its charge
and a stone gives nothing. It keeps its buffer on its item like the other machines.

Slice 9 is the **Energy Hopper**, the discharger's charging mirror: seven tiers
(1,000,000 FE / 500 FE a tick charging up to 2,000,000,000 / 1,000,000) with **no slots
of its own** — its tick reads the container on the face its `facing` names and spends
`min(the tier's charging rate, the buffer's balance, the item's own room)` on each
stack through that item's `Capabilities.Energy.ITEM` handler, then debits its own
buffer by exactly what went out. It never pushes through a face (`postTick` has no
`extractFromSides`), it takes and gives its tier's transfer on every face, a stone
takes nothing, and it keeps its buffer on its item like the other machines.

Slice 10 is the **Solar Panel**: seven tiers (20 FE a tick into a 20,000 FE buffer up
to 2,000 into 40,000,000) whose only fuel is the sky. Each tick the panel reads
`can_see_sky` at the block above it (upstream's `Misc.canBlockSeeSky(world,
pos.above())`), its dimension's sky light and `get_sky_darken()`, and makes
`min(generation, room)` only when it sees the sky and it is day — so a stone overhead
or midnight stops it, exactly as upstream. It charges one item in its slot, gives FE on
its bottom face only (`isEnergyPresent` is `Direction.DOWN`), takes no fill through any
face, and keeps its buffer on its item. The **photoelectric pane** the starter panel is
built from comes with it, so all eight recipes craft.

Slice 11 is the **Ender Cell** and the **Ender Gate**, seven tiers each: two block
families whose buffer is not their own. Upstream's `EnderNetwork` holds one shared
channel per owner, and a block's `ENERGY` capability is that channel — so two cells on
one channel hold, give and show the same FE from anywhere in the level, and the charge
outlives breaking either block and relaunching the world (the item carries nothing:
`keepEnergy()` is false). A **cell** answers all six faces and takes an **energy cell
item or a battery** into its extender slot, which adds that item's capacity and its own charge to the
channel; a **gate** answers and pushes only on the face its `facing` names, moves at the
cable's rate (`cableTransfer`) and cannot extend the network. The starter tier offers one
channel, the nitro twelve (`TieredChannelValues`), and `/powah channel` is the GUI
packet's replacement.

Slice 12 is the **Player Transmitter**, seven tiers (a 1,000,000 FE buffer up to
2,000,000,000, giving and taking 1,000…2,000,000 FE a side), and the **Binding Card** it
takes: the card names the player it is bound to (`powah:bound_player`, bound by using it),
and the transmitter spends its tier's **charging rate** (500…1,000,000 FE a tick) on that
player's inventory — every slot through its own energy handler, so an energy cell the
player carries takes the charge. `keepEnergy()` is true, so the buffer rides the block
item. The card is crafted from a blank card, and the starter transmitter's `p` is the
**player aerial pearl** an aerial pearl makes of a zombie, so the whole chain is
obtainable in survival.

Slice 13 is the **redstone mode** upstream's GUI button cycles: `IGNORE` (the default, always
running), `ON` (only while a neighbour powers the block) and `OFF` (only while none does), saved as
`redstone_mode` in the block entity's own data and asked once per tick through the level's own
neighbour-signal read. A machine whose gate is shut stops its own work — a furnator's burn, a solar
panel's generation, a discharger's drain, a hopper's charge, a transmitter's charge — and a cell or
an ender block also stops answering energy on its faces, as upstream's `canExtractEnergy` and
`canReceiveEnergy` do. `/powah redstone <ignore|on|off> <pos>` is the GUI button's replacement.

Slice 14 is the **comparator reading**: a vanilla comparator beside a buffered machine now reads the
fraction of its buffer (upstream's `Energy.toComparatorPower()`, the number `/powah info` prints), not
container fullness, and the reading follows the buffer without the block's state changing — a changed
strength tells the comparators beside the machine to read it again. It is declared for the machines
whose readout prints a comparator (every furnator, cell, discharger, hopper, solar panel, ender cell,
ender gate and player transmitter) only: a cable stores nothing, and the orb and the rods print no
comparator, so they answer none rather than a wrong number.

Slice 15 finishes that family: the orb answers the **number of its non-empty stacks** (capped at
15) and a rod the fraction of its own buffer (a half-full starter rod reads 7, a full one 15),
while a cable with a full container behind it still reads 0.

Slice 16 is the **side config**: every machine with a `SideConfig` saves six per-face transfer
types — `all`, `extract` (give only), `receive` (take only) and `none` — and the port's own
per-face movers honour them. The defaults are upstream's own: a storage is `all` on six faces,
while a furnator, a solar panel and a discharger default to `extract`. The pin's `ModEnergyBuffer`
can only declare face booleans, so the four-type config is carried as six saved ordinals under
`side_transfer_type`. `/powah side <pos>` reads all six faces (with a fresh `t=` clock, so no
existing `/powah info` line changed) and `/powah side <face> <type> <pos>` replaces the wrench
button: a face set to `none` takes nothing, and opening it again starts the transfer.

Slice 17 adds the **creative energy cell** (`powah:energy_cell_creative`). Upstream's
`EnergyCellTile.isCreative()` makes it a source: its first tick fills it, its transfer type is
`EXTRACT` (give only), and its `extractEnergy` is simulated so giving FE never drops the buffer.
Upstream's `Energy.MAX` (9,000,000,000,000,000,000) is clamped into the SDK's `i32` energy buffer,
so the source holds and offers 2,147,483,647 FE. It has the cell's two charge slots, an idle tick
that keeps it full, and a `/powah info` line that keeps the existing cell formatting byte-for-byte
with a trailing `creative` field; a cable carries 500 FE/t out of it into an empty cell while the
source's own readout never drops. A stone in its place transfers nothing.

Slice 18 adds the seven **energy battery items** (`powah:battery_starter` … `powah:battery_nitro`).
`BatteryItem extends EnergyItem` over `devices.batteries = EnergyConfig(batteryCapacity(),
batteryTransfer())` — the cell's 1M/1,000 starter row up to 2G/2,000,000 at nitro. Each battery is
a `Capabilities.Energy.ITEM` buffer (capacity and both insert/extract at its tier's transfer), so a
discharger drains one in a slot and a cell charges one; upstream's `ENERGY_STORED` component and the
port's single `minecraft:block_entity_data` store are one value, and every tier fits the SDK's i32
(nitro's 2,000,000,000 is below i32::MAX, so no clamp is needed). The seven jar recipes craft.
`/powah item <pos>` is an opt-in readout of the item's charge, capacity and transfer with the level's
own clock — no existing `/powah info` line changed. Both it and `/powah item <amount> <pos>` act on
the machine's **first charge slot**: slot 0 for every machine except an ender cell or gate, whose
slot 0 is the extender and whose charge slots are 1 and 2 (`chargeItems(1, 3)`).

Slice 19 adds the **wrench** (`powah:wrench`) as a plain item. A right click with it held on a
machine's face advances that face's transfer type by the jar's own cycle — `all → extract →
receive → none → all` for a cell — the in-world equivalent of slice 16's GUI-button replacement
(`NextEnergyConfigPacket`). The pin's global `use_item_on_block` hook carries the clicked face
(`click.hit.face`) and the held stack (`click.stack`), so no new hook, block, renderer or GUI is
needed; the wrench registers no Part, buffer or block key. Stone keeps its item and its "no side
config" reply, and no earlier `/powah info` line changes. The `c:tools/wrench` compatibility tag
is not ported (no game effect in this port); the link mode is slice 21.

Slice 20 adds the wrench's **ROTATE mode**. Upstream cycles wrench modes with shift-right-click,
which the pin's `use_item_on_block` hook cannot see, so the operator-only
`/powah wrench mode <config|link|rotate>` command is the GUI-button replacement. In ROTATE mode a
right click steps the machine's own `facing` block state to the next `Direction.values()` entry —
`down → up → north → south → west → east → down` — skipping values the block cannot hold and
giving up cleanly after a full turn; a hopper's `facing=north` becomes `south`, a CONFIG-mode
wrench leaves `facing` unchanged, a machine with no `facing` (a cell) refuses, and stone keeps its
item. The mode is process-wide harness state rather than a per-stack component, and the pin has no
`canSurvive` *query* (only a replacement hook) — but every machine the artefact rotates survives
in all six facings, so the property's own acceptance check is the operative half. No earlier
`/powah info` line changes.

Slice 21 adds the wrench's **LINK mode**: the two-click rod↔orb link of upstream's
`EnergizingRodBlock.onWrench` / `EnergizingOrbBlock.onWrench`. In LINK mode the first click on
either block stores its position (upstream's `LINK_ROD_POS` / `LINK_ORB_POS` stack components),
and a second click on the other kind checks that the stored block is still that kind and within
`general.energizing_range` (default 4) before writing the clicked orb's position onto the rod's
saved `orb` key — the same key `rod_tick`'s placement search already writes. The range is the
artefact's `(int) V3d.distance` (Euclidean, truncated), not the placement search's Chebyshev box.
An out-of-range click sends the fail message and consumes the stored position; an unmatched click
only starts a new pair. The pin cannot write a stack component, so the mode and both positions are
operator-command/process-global harness state, and the opt-in `/powah wrench` readout shows them
only in LINK mode. CONFIG and ROTATE are unchanged, and no `/powah info` line changed.

Slice 22 adds the **magmator** ladder: seven lava-tank generators on the furnators' generator
row. Each carries a 4,000 mB tank a lava bucket fills and an empty bucket drains (upstream's
`FluidUtil.interactWithFluidHandler` on the block's use hook), and a pipe fills through any face.
When its lava buffer is empty it drains 100 mB of lava into the buffer — 10,000 FE at the jar's
fuel-map rate, so a bucket is 100,000 FE — then produces its tier's generation a tick while the
buffer lasts (starter 20 FE/t into 20,000 FE, up to nitro 40,000 FE/t into 40,000,000 FE),
charging its one item slot and giving FE on every face. A water bucket is refused: only magmatic
fuels burn. A broken magmator's item carries its buffer and its tank.

Slice 23 adds the **thermo generator** ladder: seven coolant-tank generators on the solar
panels' passive row (starter 20 FE/t into 20,000 FE, up to nitro 2,000 FE/t into
40,000,000 FE). Each carries a 4,000 mB coolant tank a water bucket fills and an empty
bucket drains. It generates `(heat/1000) × max(1, -coolant/2) × generation` FE a tick
from the heat of the block below it — water (0°C) over lava (1000) is exactly its tier's
generation — draining 1 mB of coolant every 40 ticks, charging its one item slot and
giving FE on every face; over stone it reads `generating 0` and makes nothing. A lava
bucket is refused: only water is a coolant. A broken thermo's item carries its buffer
and its tank.

Slice 24 carries the **uraninite ores** as worldgen data: three grades (poor, regular,
dense) in stone and deepslate hosts — six ore blocks with the jar's loot (silk touch
keeps the block, otherwise 1/2/4 raw uraninite), its three `minecraft:ore` configured
features, placed features and overworld biome modifiers, so uraninite generates in
fresh terrain instead of having no survival source. Raw uraninite smelts (or blasts)
into uraninite, and the Energizing Orb now also takes an ore block of any grade or a
raw uraninite. The uraninite storage block is not carried yet.

Slice 25 adds the **reactor ladder**: seven tiers of the 3×4×3 multiblock reactor
(starter 250,000 FE at 1,000 FE/t a side up to nitro 500,000,000 FE at 2,000,000 FE/t a
side). Placing a reactor builds its volume around the core over the next seconds;
the core burns `powah:uraninite` from its fuel slot (100 fuel-ticks at 700° per item,
from the jar's fuel map) and makes FE at the jar's temperature-driven rate — the
hotter it runs, the more it makes and the faster it spends — with carbon, redstone
and solid-coolant slots and a one-bucket water tank shaping that rate, and FE leaving
through the extractor faces two blocks out (a cable there is seeded as a network
source). Breaking a part demolishes the reactor and refunds its blocks; a broken
reactor's item carries neither its FE nor its coolant.

Every machine declares a real `Capabilities.Energy.BLOCK` buffer (the amount is the int
`energy` in the block entity's saved compound), so other machines can fill and drain a
furnator, a cell, a discharger, a hopper, a solar panel or a transmitter; an ender cell or
gate answers that capability with its owner's channel, and a cable is a pure relay that
moves FE from the fuller store to the emptier one (a network never takes back what it gave).

- Scope, behaviour table, the hook table, deviations and the gap list:
  [`notes.md`](notes.md); upstream analysis: [`FINDINGS.md`](FINDINGS.md);
  content carry and the patches: [`CONTENT.md`](CONTENT.md).
- Verification: [`VALIDATION.md`](VALIDATION.md).
- Licence: **LGPL-3.0-only** (rank 1, copyleft — publishable under the same
  licence with its complete source; local-only until the maintainer approves
  publishing, ARCHITECTURE.md §8).

## Layout

```text
powah.hmod            the delivered package (horizon-mod.toml + Cargo.toml + src/ + assets/ + data/)
horizon-mod.toml      the only manifest and identity: id, version 0.2.60, api 0.2, [native] pins
Cargo.toml            one crate; its only dependency is horizon-mod-api from .horizon/sdk/
src/lib.rs            the one `#[mod_api::horizon_mod] impl Hooks`
src/powah.rs          the glue: the block entity Parts, the queue, the tier tables, the buffers, the cable network, the command
src/runtime.rs        the pure machine rules and their tests (no mod_api types)
assets/powah/         the carried blockstates, models, items, textures and lang
data/powah/           the carried blocks, items, loot, recipes, tags, the creative tab
tools/craft_check.py  the recipe leg: every material, machine, discharger, hopper, solar, ender and transmitter recipe in a real table
tools/e2e.sh          the in-game scenario (needs a launcher-built game, see below)
tools/e2e-wrench.sh   the bounded CONFIG-mode wrench leg (slice 19)
tools/e2e-rotate.sh   the bounded ROTATE-mode leg (slice 20)
```

## Build and check

The SDK is fetched into `.horizon/sdk/` (gitignored) by the first
`cargo horizon-mod` command; a port that is offline can copy it from another
migrated port at the same pin.

```sh
cd ports/powah
CARGO_INCREMENTAL=0 cargo test                        # the pure rules and the glue's declarations
CARGO_INCREMENTAL=0 cargo clippy --all-targets -- -D warnings
cargo fmt --check
rm -f Cargo.lock                                      # a packed lock changes the artifact
CARGO_INCREMENTAL=0 cargo horizon-mod build           # -> target/horizon-mod/powah.hmod
cargo horizon-mod check powah.hmod                    # the registry's own check
cargo horizon-mod fits powah.hmod --build nightly     # does it still fit that build
```

## In-game observability

Slice 1 has no GUI, so the port adds these commands (recorded as harness additions,
not upstream gameplay). `/powah channel` is the command form of the ender block's
GUI channel buttons (`SetChannelPacket`), which the ender cell screen now also answers
(slice 60):

```
/powah info <x> <y> <z>            # FE, carbon, burn state, capacity, comparator, an ender block's channel
/powah set <amount> <x> <y> <z>    # set a furnator's or a cell's stored FE (an ender block's channel)
/powah item <amount> <x> <y> <z>   # set the charge of the item in a machine's first charge slot
/powah channel <n> <x> <y> <z>     # move an ender cell or gate to channel n (clamped to its tier)
/powah redstone <ignore|on|off> <x> <y> <z>  # the GUI redstone button (slice 13)
/powah side <x> <y> <z>            # the six face types, with their own t= clock (slice 16)
/powah side <face> <type> <x> <y> <z>  # set one face to all|extract|receive|none (the wrench button)
/powah wrench                          # read the wrench mode (slice 20)
/powah wrench mode <config|link|rotate> # select the wrench mode (the shift-click replacement)
```

Slice 19's wrench is real gameplay, not a command: hold `powah:wrench` and right-click a
machine's face (e.g. `horizon-ctl interact 6 100 60 north`) to advance that face. `/powah side
<x> <y> <z>` is the opt-in readout that proves the change.

## Running the in-game check

A native package is compiled **into** the client by the launcher, so the check
needs a game built with this package:

```sh
horizon-launcher native-build ports/powah --instance <instance> --trust-native-code
GAME=<that instance's horizon-client> tools/e2e.sh
GAME=<that game> CONTROL_GAME=<an unmodified build> tools/e2e.sh   # the negative leg
SELFTEST=1 GAME=<that game> tools/e2e.sh                           # the fail-capable leg
SELFTEST=craft GAME=<that game> tools/e2e.sh                       # the recipe leg's fail-capable run
SELFTEST=network GAME=<that game> tools/e2e.sh                     # the cable network's fail-capable run
SELFTEST=orb GAME=<that game> tools/e2e.sh                         # the rod's exact fall
SELFTEST=furnator GAME=<that game> tools/e2e.sh                    # the furnator tier clamp
SELFTEST=furnator-rate GAME=<that game> tools/e2e.sh               # the nitro furnator's exact tick
SELFTEST=drain GAME=<that game> tools/e2e.sh                       # the discharger's drain
SELFTEST=hopper GAME=<that game> tools/e2e.sh                      # the hopper's charge rate
SELFTEST=solar GAME=<that game> tools/e2e.sh                       # the panel's sky reads
SELFTEST=ender GAME=<that game> tools/e2e.sh                       # the shared channel (a peer left behind)
SELFTEST=redstone GAME=<that game> tools/e2e.sh                    # the shut gate charged nothing
SELFTEST=comparator GAME=<that game> tools/e2e.sh                  # the comparator's reading
SELFTEST=orb-comparator GAME=<that game> tools/e2e.sh              # the orb's stack count
SELFTEST=side GAME=<that game> tools/e2e.sh                        # the none face stayed at 0 FE
SELFTEST=furnatorbuttons GAME=<that game> tools/e2e.sh             # the furnator's redstone press left ignore
SELFTEST=buttons GAME=<that game> tools/e2e.sh                     # the cell's redstone press left ignore
SELFTEST=dischargerbuttons GAME=<that game> tools/e2e.sh           # the discharger's redstone press left ignore
SELFTEST=creativegui GAME=<that game> tools/e2e.sh                 # the creative cell's use opened nothing
SELFTEST=creativebuttons GAME=<that game> tools/e2e.sh             # the creative cell's redstone press left ignore
SELFTEST=hoppergui GAME=<that game> tools/e2e.sh                   # the hopper's use opened nothing
SELFTEST=hopperbuttons GAME=<that game> tools/e2e.sh               # the hopper's redstone press left ignore
SELFTEST=solargui GAME=<that game> tools/e2e.sh                    # the solar's use opened nothing
SELFTEST=solarbuttons GAME=<that game> tools/e2e.sh                # the solar's redstone press left ignore
SELFTEST=thermogui GAME=<that game> tools/e2e.sh                   # the thermo's use opened nothing
SELFTEST=thermobuttons GAME=<that game> tools/e2e.sh               # the thermo's redstone press left ignore
SELFTEST=magmatorgui GAME=<that game> tools/e2e.sh                 # the magmator's use opened nothing
SELFTEST=magmatorbuttons GAME=<that game> tools/e2e.sh             # the magmator's redstone press left ignore
SELFTEST=transmittergui GAME=<that game> tools/e2e.sh              # the transmitter's use opened nothing
SELFTEST=transmitterbuttons GAME=<that game> tools/e2e.sh          # the transmitter's redstone press left ignore
SELFTEST=endercellgui GAME=<that game> tools/e2e.sh                # the ender cell's use opened nothing
SELFTEST=endercellbuttons GAME=<that game> tools/e2e.sh            # the ender cell's redstone press left ignore
SELFTEST=endercellchannel GAME=<that game> tools/e2e.sh            # the ender cell's channel press left channel 0
SELFTEST=batteryextender GAME=<that game> tools/e2e.sh             # the battery left the channel's capacity alone
SELFTEST=batteryenergy GAME=<that game> tools/e2e.sh               # the extender's charge stayed out of the channel
SELFTEST=cellgauge GAME=<that game> tools/e2e.sh                   # the gauge drew 70 columns, not the artefact's 69
SELFTEST=furnatorgauge GAME=<that game> tools/e2e.sh              # the FE gauge drew 10 rows, not the artefact's 9
SELFTEST=dischargergauge GAME=<that game> tools/e2e.sh             # the gauge drew 83 columns, not the artefact's 82
SELFTEST=hoppergauge GAME=<that game> tools/e2e.sh                 # the hopper's gauge drew 83 columns, not the artefact's 82
SELFTEST=solargauge GAME=<that game> tools/e2e.sh                  # the solar panel's gauge drew 83 columns, not the artefact's 82
SELFTEST=thermogauge GAME=<that game> tools/e2e.sh                 # the thermo's FE gauge drew 20 rows, not the artefact's 19
SELFTEST=magmatorgauge GAME=<that game> tools/e2e.sh               # the magmator's FE gauge drew 10 rows, not the artefact's 9
SELFTEST=transmittergauge GAME=<that game> tools/e2e.sh           # the transmitter's FE gauge drew 70 columns, not the artefact's 69
SELFTEST=endercellgauge GAME=<that game> tools/e2e.sh            # the ender cell's FE gauge drew 70 columns, not the artefact's 69
SELFTEST=reactorgauge GAME=<that game> tools/e2e.sh              # the reactor's FE gauge drew 20 rows, not the artefact's 19
SELFTEST=reactortank GAME=<that game> tools/e2e.sh               # the reactor's coolant tank drew 66 rows, not the artefact's 65
SELFTEST=reactorgui GAME=<that game> tools/e2e.sh                  # the reactor's use opened nothing
SELFTEST=reactorbuttons GAME=<that game> tools/e2e.sh              # the reactor's redstone press left ignore
SELFTEST=reactorgenmode GAME=<that game> tools/e2e.sh              # the reactor's gen-mode press left it off
SELFTEST=reactorgenmodeicon GAME=<that game> tools/e2e.sh          # the reactor's on icon drew 25 red texels, not the artefact's 24
SELFTEST=reactortankclick GAME=<that game> tools/e2e.sh             # the reactor's tank click read 1001 mB, not the artefact's 1000
SELFTEST=magmatortankclick GAME=<that game> tools/e2e.sh            # the magmator's tank click read 1001 mB, not the artefact's 1000
SELFTEST=endergategui GAME=<that game> tools/e2e.sh                # the ender gate's use opened nothing
GAME=<that game> E2E_TMP=<scratch> tools/e2e-wrench.sh              # slice 19's bounded wrench leg
GAME=<that game> E2E_TMP=<scratch> tools/e2e-rotate.sh              # slice 20's bounded rotate leg
SELFTEST=rotate GAME=<that game> E2E_TMP=<scratch> tools/e2e-rotate.sh  # facing did NOT advance
```

Give the port **its own launcher instance** (e.g. `--instance powah-e2e`, and the
same in `HORIZON_E2E_INSTANCE`): an instance that already holds an older install
of the port answers *"was made by an older tool and doesn't say what it uses"* and
leaves the mod out of the build (measured 2026-11-21, `notes.md` §Pin findings 2).
