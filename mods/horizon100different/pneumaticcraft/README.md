# PneumaticCraft: Repressurized — Horizon port

A clean-room Rust port of **PneumaticCraft: Repressurized 8.2.24** for Minecraft 26.3 on Horizon,
built against Horizon `c666da0ce8ba97d5542e9d321d40f9df10455e29` and horizon-mixins
`4b21053b491513f3991272cca1898e39889de06c` (mod API `0.2`, launcher 0.2.114).

**Slice 1 — the FE ↔ air conversion pair:**

- **Flux Compressor** — 40 FE a tick becomes 16 mL of compressed air a tick (config default
  40 air per 100 FE), heat-limited, into a 10,000 mL tier-two handler with a 100,000 FE buffer;
- **Pneumatic Dynamo** — above 15 bar, 100 mL a tick becomes FE against the heat efficiency, and
  the FE is pushed into the block its coil faces.

**Slice 2 — the pressure-tube network:**

- **Pressure Tube** (1,000 mL, tier one: danger 5 bar, critical 7), **Reinforced Pressure Tube**
  (1,000 mL, tier 1.5: 10/12) and **Advanced Pressure Tube** (4,000 mL, tier two: 20/25). Each is
  its own air handler, as upstream's are.
- A tube joins every side that reaches another handler (a machine only on its pneumatic face) and
  shows the six connections on its block state; a tube with a single connection also shows the
  opposite side, so the end of a run looks like a run.
- Every tick a handler sends each **strictly lower-pressure** neighbour its share of the air by
  volume (never backwards), so a compressor → tube → tube → dynamo line carries air the whole way
  and the dynamo turns it back into FE.
- A **dead-end tube vents** `(int)(pressure × 40) + 20` mL a tick; a tube in a run holds its air,
  and a closed ring of tubes conserves it exactly.

**Later slices** add the pneumatic wrench (toggle a side closed, rotate a machine, sneak-dismantle),
the overpressure explosion, and the tube modules carried so far: the **safety valve** (caps and
vents above its threshold), the **pressure gauge** (emits redstone, 2.0 per bar), the
**regulator** (an inline module that throttles a side to its redstone-configured threshold) and
the **flow detector** (an inline module that counts the air sent through its side and emits
`flow / 5` as redstone). Slice 10 adds the **tube junction**: one block entity with two independent
air handlers, so two lines crossing in one block do not mix. Slice 11 adds the **manometer**: the
handheld gauge that prints a block's name and, when it is an air handler, its pressure. Slice 12
adds the **charging station** and the **air canister**; slice 13 gives the wrench and the canister
their own air: a wrench action needs more than 0.1 bar and spends 50 mL outside creative, the
canister's charging mode (cycled by a right-click in air) hands its air to the held, armor or
inventory stacks it names, and the charging station charges both. Slice 14 gives the charging
station its four upgrade slots: a speed upgrade clicked in multiplies its charge rate by 1.5
(upstream's `getSpeedMultiplierFromUpgrades`), and an empty-hand click takes it back out.
Slice 15 adds the dispenser upgrade: the station's block state then shows the charge pad, and
everything on the block above it — a player's single inventory stacks, a dropped item entity —
is charged from the station's air, as upstream's `ChargingStationBlockEntity.findChargeable`
does. Slice 16 begins the heat network: the **heat pipe** exchanges temperature with every
adjacent heat handler (insulated from the air) and the **heat sink** attaches to the one block
it faces and vents to the 300 K ambient through its air exchanger, so a running dynamo with a
pipe and a sink beside it settles cooler and more efficient than the same dynamo alone.
Slice 17 adds the **vortex tube**: its air handler connects on four sides and splits the air
it spends into a hot side (the back) and a cold side (the front), the two hull exchangers
weakly coupled through a third connecting one. Slice 18 adds the **thermal compressor**:
four capacity-2 hull exchangers (one per horizontal side) and two resistance-200 connectors
turn a pair's temperature difference into air (0.05 mL per kelvin above 10 K) while
equalising the pair by a fifth of it; its 5,000 mL tier-one-half handler connects only on
the Y axis. Slice 19 begins the processing family with the **refinery**: a controller with
one 16,000 mB input tank and up to four stacked **refinery output** blocks, each with its
own 16,000 mB tank, splitting 10 mB of crude oil into the carried recipes (diesel 4 + lpg 2
with two outputs, plus kerosene with three and gasoline with four) at 373 K or hotter, a
batch every 20 ticks of progress, as upstream's `RefineryControllerBlockEntity` does.
Slice 20 adds the **thermopneumatic processing plant**: one block entity with a
16,000 mB input tank, a 16,000 mB output tank, an input and an output item slot, a heat
exchanger (thermal resistance 10) and a 3,000 mL tier-one-half air handler, running the
jar's 24 `thermo_plant` recipes (fluid and/or item in, fluid and/or item out) inside each
recipe's temperature range and above its required pressure, 60 ticks of progress per
batch at speed 1, as upstream's `ThermoPlantBlockEntity` does.

See [`FINDINGS.md`](FINDINGS.md) for the upstream behaviour, [`CONTENT.md`](CONTENT.md) for what is
carried from the jar, and [`notes.md`](notes.md) for the slice boundary, the deviations, the
in-game evidence and the gap list.

## Layout — one flat SDK package

```
horizon-mod.toml   the only manifest and identity: id, version 0.2.19, api 0.2, side, capabilities,
                   and [native] game/horizon/mixins
Cargo.toml         one crate; its only dependency is horizon-mod-api from .horizon/sdk/ (fetched,
                   never shipped)
src/lib.rs         the one #[mod_api::horizon_mod] impl Hooks (register, the two commands, and the
                   level_tick_post that delivers queued handler writes)
src/support.rs     the glue: the block entity types, the machines' 100,000 FE buffers, the
                   machine, tube, junction, heat and vortex ticks, the neighbouring air handler, the
                   queued writes, the /pneumaticcraft readout
src/runtime.rs     slice 1's pure pressure/FE/heat arithmetic — byte-identical to the retired
                   .hnmod port's file, with its 16 tests
src/tubes.rs       slice 2's pure rules: volumes and tiers, the network's dispersion, the leak
                   predicate, the displayed connections — with its 10 tests
src/wrench.rs      slice 4: upstream's rotate rule
src/overpressure.rs slice 5: the danger-band draw and the critical explosion
src/safety_valve.rs slice 6: the safety valve's threshold, hysteresis and cap
src/gauge.rs       slice 7: the pressure gauge's redstone level
src/regulator.rs   slice 8: the regulator's threshold, dispersion cap and inline rule
src/flow.rs        slice 9: the flow detector's flow-to-redstone level and signal faces
src/junction.rs    slice 10: the junction's axis, its two crossing channels and the wrench rotation
src/heat.rs        slice 16: the heat exchanger's pairwise exchange and the sink's vent
src/vortex.rs      slice 17: the vortex tube's connection rule, air use and three-exchanger tick
src/thermal.rs     slice 18: the thermal compressor's four hulls, two connectors, air and equalisation
src/refinery.rs    slice 19: the carried refining recipes, the work timer and the output tanks
src/thermopneumatic.rs slice 20: the carried thermo-plant recipes, the crafting progress and the cycle
src/fluid_mixer.rs slice 21: the mixer's two-fluid recipes, fill routing and progress
src/assembly.rs    slice 22: the assembly programs, the robot arm angles and the drill/laser cycles
assets/pneumaticcraft/   carried blockstates, models, textures, lang (upstream's own GPLv3 assets)
data/                    the block declarations, the creative tab, the loot tables and the tags
LICENSE, COPYING.LESSER  GPLv3 and upstream's API licence, inside the package
tools/             assemble_content.py (the jar carry), e2e.sh (the in-game scenario),
                   parse_info.py (the readout parser)
pneumaticcraft.hmod      the delivered package
```

The retired `.hnmod` container, its mixin plan, the seven per-hook helpers and the embedded
content copy are kept as evidence under
`../_shared/evidence/pneumaticcraft/retired-hnmod-0.1.0/`.

## Build and check

```sh
rm -f Cargo.lock                       # a packed lock changes the artifact
cargo horizon-mod build                # -> target/horizon-mod/pneumaticcraft.hmod
cargo horizon-mod check pneumaticcraft.hmod
cargo horizon-mod fits pneumaticcraft.hmod --build c666da0
```

`cargo test` and
`cargo clippy --all-targets -- -D warnings` are the compile gate; `cargo horizon-mod build` packs,
it does not compile. The in-game leg runs hosted on the author repo's
`test/github-actions-pneumaticcraft` branch:

```sh
ports/tools/gh-slice.sh prepare pneumaticcraft
ports/tools/gh-slice.sh dispatch pneumaticcraft --kind full
```

## Licence

**GPL-3.0-only** (the jar's `neoforge.mods.toml`; the source map's LGPL is wrong). This directory
is the complete corresponding source; `LICENSE` is GPLv3 and `COPYING.LESSER` is upstream's API
licence. Local-only until the maintainer approves publishing (ARCHITECTURE.md §8); any published
build is under the same licence with this source.
