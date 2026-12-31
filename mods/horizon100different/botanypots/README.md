# Botany Pots → Horizon

A Horizon port of **Botany Pots 21.1.44** (`Darkhax-Minecraft/BotanyPots`,
LGPL-2.1-only): the **botany pot** and the **hopper botany pot**, as one flat SDK
package (mod API 0.2).

- `botanypots:terracotta_botany_pot` — soil slot, seed slot, a growth tick that
  runs while the crop's soil ingredient accepts the pot's soil, bone meal, and a
  harvest by right-click that rolls the crop's harvest table (the mature crop's
  own loot table, or the jar's explicit `drops` override); two-slot
  menu and a growth readout.
- `botanypots:terracotta_hopper_botany_pot` — fifteen slots (soil, seed, an inert
  tool slot, twelve storage), a 15-slot menu, and the hopper behaviour: a crop
  that harvests **itself** the tick it ripens into the twelve storage slots, and
  those slots pushed into the container below.
- `botanypots:terracotta_waxed_botany_pot` — the basic pot that never grows: its
  tick does nothing and its click opens the menu (no harvest, no bone meal).
- The comparator output on every pot: a vanilla comparator beside it reads the
  pot's strength (`has_analog_output`/`analog_output`) — 15 at ready, else
  `ceil(14 * growth / required)`, 0 with no crop — from the value its tick
  mirrors, waking the comparator whenever it changes.
- The jar's six pot-interaction recipes on every non-waxed pot: a hoe turns dirt
  into farmland (required 1200 → 1090), coarse dirt and rooted dirt into dirt
  (rooted dirt also drops hanging roots); a shovel turns the dirt family into a
  dirt path; a water bucket in hand turns a water-bucket soil into stone, a lava
  bucket turns a lava-bucket soil into obsidian. The held tool takes one
  durability per interaction (`hurtAndBreak(1)`), as upstream.
- the sixteen coloured terracotta basic pots
  (`botanypots:<colour>_terracotta_botany_pot`, one per dye colour), the
  sixteen glazed terracotta basic pots
  (`botanypots:<colour>_glazed_terracotta_botany_pot`), the sixteen
  concrete basic pots (`botanypots:<colour>_concrete_botany_pot`), the
  sixteen glazed terracotta hopper pots
  (`botanypots:<colour>_glazed_terracotta_hopper_botany_pot`), the sixteen
  concrete hopper pots (`botanypots:<colour>_concrete_hopper_botany_pot`),
  the sixteen concrete waxed pots
  (`botanypots:<colour>_concrete_waxed_botany_pot`), the sixteen coloured
  terracotta hopper pots (`botanypots:<colour>_terracotta_hopper_botany_pot`)
  and the sixteen coloured terracotta waxed pots
  (`botanypots:<colour>_terracotta_waxed_botany_pot`) and the sixteen glazed
  terracotta waxed pots
  (`botanypots:<colour>_glazed_terracotta_waxed_botany_pot`) and the twelve
  brick basic pots (`botanypots:<material>_botany_pot` for the twelve brick
  materials) and the twelve brick hopper pots
  (`botanypots:<material>_hopper_botany_pot`) and the twelve brick waxed pots
  (`botanypots:<material>_waxed_botany_pot`)
  — the basic pot's
  behaviour on the same block entity type (the hopper families keep the
  hopper's fifteen slots, self-harvest and export; the waxed family never
  grows), each carried with its own blockstate, models, texture, loot table
  and recipe.
- Content: all pots' models/textures/blockstates, block declarations, menus, loot
  tables, recipes, tags, lang and item models — `assets/` and `data/` in this
  package, carried from the exact ATM10 jar
  (`../_shared/carry-work/botanypots/SOURCE.md`).
- Code: `src/runtime.rs` is the pure engine (the compiled seventy-three-crop
  table, the six pot interactions, the growth rule, bone meal, yield rolls, the
  hopper insert rule and the comparator strength; 53 unit tests);
  `src/lib.rs` is the one `impl mod_api::Hooks` (the operator-only
  `/botanypots info` registration and its source re-check; 1 test); `src/pot.rs`
  is the glue (block entity Part, click Part, comparator Part, both containers and
  menus, the tick with the auto-harvest and export, the harvest and the readout;
  24 more tests).
- Scope, deviations, the coverage table, the defects fixed and the verification
  evidence: [`notes.md`](notes.md) and [`VALIDATION.md`](VALIDATION.md).

Local-only until publishing is approved; the licence allows redistribution
under LGPL-2.1 with this complete source. `LICENSE` and `LICENSE-NOTICE.md`
travel inside the package, and the same two texts ride in `data/`.

## Build, check and play

The pinned SDK (`c666da0`) is fetched into `.horizon/sdk/` by the hosted
workflow; it is never packed. The whole pipeline is GitHub-hosted: the
workflow on `test/github-actions-botanypots` runs fmt/clippy/unit tests, the
package build twice (byte-identical), `cargo horizon-mod check` and `fits`,
then full e2e with the inverted SELFTEST leg.

```sh
ports/tools/gh-slice.sh prepare botanypots    # test branch + adapted workflow
ports/tools/gh-slice.sh dispatch botanypots   # hosted ladder + e2e
ports/tools/gh-slice.sh mirror botanypots <run-id>  # logs + delivered .hmod
```

The in-game leg runs `tools/e2e.sh` on the GitHub-hosted pipeline
(`test/github-actions-botanypots`); the workflow runs the default leg and the
inverted SELFTEST leg (default leg: PASS + EXIT:0 with the control leg first;
SELFTEST=1 leg: must FAIL + EXIT:1).

`tools/craft_check.py` is the recipe half of the leg: it crafts every carried
recipe in a real crafting table and asserts the output and that the ingredients
were consumed.
