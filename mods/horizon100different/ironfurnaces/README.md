# Iron Furnaces → Horizon

Iron Furnaces **4.3.2** (`ironfurnaces-neoforge-1.21.1-4.3.2.jar`, Apache-2.0)
ported to Horizon as **one native SDK package** (`.hmod`, mod API `0.2`), version **0.2.30**.
Pins: Horizon `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`, horizon-mixins
`e59da9094f0c2fdda6c627fe9eff22dec6a906f0`, game 26.3.

The thirteen fuel furnaces smelt with fuel at their upstream speed, open a furnace panel with the same
three smelting slots (input / fuel / output) plus the jar's red/green/blue augment slots, the
generator's fuel slot, the factory's six inputs and six outputs and the
settings GUI, show the lit state, store the experience
each smelt leaves (awarded on take, dropped on break), and upgrade in place
with the tier-upgrade items. Hoppers reach them as the jar's placement defaults do: the top face
feeds the input and fuel, the bottom face gives the output and the sides feed fuel - augment and
factory slots are never automated. A blasting or smoking augment in the red slot makes the furnace
match that cooking family's recipes instead of plain smelting (its `type` block state follows it:
0 with none, 1 smoking, 2 blasting, so the jar's smoke/blast models show); the spooky and xmas items
right-clicked on it set its `jovial` holiday state (1 and 2, a sneaking empty hand resets it), drawn
by the jar's spooky/xmas models and saved on the furnace; in the green slot the speed augment
halves the cook time (and quarters the burn) while the fuel augment raises it by a quarter and
doubles the burn. A generator augment in the blue slot turns the furnace into a fuel generator: the
fuel in its own slot becomes FE in the block's energy buffer (the energy capability) at the tier's
RF per tick, stopping at capacity; with the smoking augment in the red slot it burns food by its
nutrition instead of the fuel's burn time (the blasting augment burns the jar's own
generator_blasting recipe's energy instead). A factory augment in the blue slot runs the furnace's parallel
factory slots from that buffer: the energy tier's two, four or six slots each cook their own input
on their own recipe and total, at `cookingTime * 20` FE per item, charged from a generator furnace
beside it through the energy capability; a generator furnace also offers its buffer to the furnace
below it (the jar's default energy-out face). The factory's auto-split button spreads one factory
input over the active inputs (the jar's `split`, default off), and the panel draws it beside the
redstone controls. The comparator reads the furnace's three slots, or the
factory's active inputs and outputs while the factory augment is in the blue slot. The rainbow furnace is the jar's million furnace (its animated rainbow front is carried): it smelts on its own 20-tick tier total, and its three rainbow items and their recipes are carried. In generator mode it also scans its owner's saved furnace list: one generating furnace of each of the nine checked tiers (and at most one generator-mode million) sets its `rainbow` state and hands 50,000 FE per tick to its output neighbours, and one tier without fuel clears it. The settings GUI is this port's declared **client** extra
half on a `machines` ledger row. `notes.md` has the behaviour table, the hooks, the
deviations and the verification (`## Migration to the SDK format` is the 0.2.0
recipe and its traps); `FINDINGS.md` has the upstream analysis;
`ports/_shared/carry-work/ironfurnaces/SOURCE.md` has the jar provenance.

## Layout

- `horizon-mod.toml` — the only manifest and identity: `id`, `version = "0.2.30"`,
  `api = "0.2"`, `side = "both"`, `capabilities = ["registries"]`, `[native]` pins.
- `Cargo.toml` — one crate; its only dependency is `horizon-mod-api` from the fetched
  `.horizon/sdk/` (never packed).
- `src/lib.rs` — the one `#[mod_api::horizon_mod] impl Hooks` and the `Furnace` Part.
- `src/support.rs` — the game glue: the block entity type, the nineteen-slot container (three
  smelting slots + red/green/blue augment slots + the generator's fuel slot + the factory's six
  inputs and six outputs) with the jar's per-face automation access
  (top feeds input and fuel, bottom gives the output, sides feed fuel; augments and factory
  slots never automated), the menu's augment/factory slot rules, the energy push from generators
  and pull into factories between furnaces, the tick, the upgrade click and `/ironfurnaces info`.
- `src/runtime.rs` — the pure smelting/fuel/upgrade rules, the red augment's recipe family,
  the generator's RF/burn rules and the factory's active range, FE cost and per-slot tick.
- `src/screen.rs` — the pure settings-GUI layout (176x216: the furnace panel plus the factory
  grid), button hit test and mode/subtract write rules.
- `assets/`, `data/` — the carried content (the jar's assets, the 26.3 data, the block/item
  declarations, the `c:` tags the recipes need).
- `tools/e2e.sh` — the fail-capable in-game scenario (The End arena), for a launcher-built game.
- `ironfurnaces.hmod` — the delivered package.

The retired `.hnmod` layout (`mixins/`, `content/`, `compatibility.json`, `tools/horizon.py`,
`tools/package.py`, the audit crate, the old `.hnmod`) is kept as evidence under
`../_shared/evidence/ironfurnaces/retired-hnmod-0.1.0/`; it is not part of this package.

## Commands

The slice pipeline is hosted (Tier G primary), from the campaign root:

```sh
bash ports/tools/gh-slice.sh prepare ironfurnaces   # test/github-actions-ironfurnaces
bash ports/tools/gh-slice.sh dispatch ironfurnaces  # prints RUN_ID
bash ports/tools/gh-slice.sh watch-bg ironfurnaces <run-id>
bash ports/tools/gh-slice.sh await ironfurnaces <run-id>
bash ports/tools/gh-slice.sh mirror ironfurnaces <run-id>
```

Local commands for development only (never as the acceptance leg):
`CARGO_INCREMENTAL=0 cargo test --offline`, `rm -f Cargo.lock && cargo horizon-mod build`,
`cargo horizon-mod check ironfurnaces.hmod`, `cargo horizon-mod fits ironfurnaces.hmod --build <40-hex pin>`.
The former `build-slot.sh`/`remote-slot.sh` registry is an exit-77 stub (scripts-ghonly, 2026-12-15).

The harness readouts are `/ironfurnaces info <x> <y> <z>` and
`/ironfurnaces upgrade <x> <y> <z> <steps>` (send them with
`ctl chat "/ironfurnaces …"`). A player's command is gated by game mode: spectators and
adventure players are refused, survival/creative and console may upgrade.
`/ironfurnaces redstone <x> <y> <z> <mode> [subtract]` sets the jar's redstone mode (0 ignored,
1 low, 2 high, 3 comparator, 4 comparator minus subtract); it remains as a harness/diagnostic
readout for the same settings the GUI writes. The five mode buttons and the `+`/`-` subtract pair
are drawn on the furnace panel and send menu button ids to the server, exactly as upstream's
`PacketFurnaceSettings(pos, 8/9, value)` does. All five mode buttons and the `+`/`-` pair are
clicked in the game leg and read back as parsed redstone-wire powers (0/0/0/5/5 and 2/3), with a
vanilla furnace at 5 as the differential. A separate leg closes and reopens the panel after mode 4
and one `+` (subtract 3): with no further click the wire still reads 2 from the saved keys, while a
freshly opened default-mode furnace on the same fill reads 0.

## Licence

Apache-2.0. The port is **local-only** until the maintainer approves publishing
(ARCHITECTURE.md §8).
