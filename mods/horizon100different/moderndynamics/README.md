# Modern Dynamics for Horizon

A native Horizon port of **Modern Dynamics 0.9.6** (`Technici4n/Modern-Dynamics`,
**LGPL-3.0-only**): the **item pipe** and the **fluid pipe** with their
**extractor**, **attractor**, **filter**, **inhibitor** and **wrench** tools, the five
**energy cables** (LV/MV/HV/EV/superconductor) and the **machine extender**. An
extractor pulls the resource out of the container on its side; an attractor
pulls it out of the network into the container on its side; a filter on a side
gates what enters that side's inventory by its saved list (whitelist or
blacklist), matching whole stacks by default and item ids only in the
ignore-NBT mode the advanced behaviour upgrade unlocks (the same upgrade's
ignore-damage mode drops the damage value from the comparison, its
include-all-of-mod mode matches every item of the mods the listed items
belong to, and its include-similar mode matches every stack of the listed
items), an inhibitor demotes
the paths through its side, and the wrench
toggles a side's connection or takes an attachment off (a wrench in the off
hand changes a placement), and the debug tool prints a pipe's network (its pipe
positions and the inventory endpoints it reaches, or no node on a lone pipe). An empty-hand right-click on an attached side opens
the attachment screen: each side's row is its filter slots (three, grown by its
upgrade slots) and its four upgrade slots, and the filter slots are the saved
lists.
An attachment also has a saved redstone mode (ignored, high or low): it operates
only while the pipe's redstone signal agrees with it, and a destination
attachment that is disabled refuses what the network would insert through it;
and a saved max-items setting caps what one operation of that side moves (the
default and unupgraded maximum is 4), and a saved max-in-inventory setting caps
the total items the inventory on that side may hold (0 is the screen's
"Infinite" option). A saved routing mode per side orders the destinations an
operation tries: nearest first (the default), farthest first, shuffled, or
round-robin by a saved cursor; a saved oversending setting lets an operation take
its whole batch and keep what the destinations refuse in the stuffed buffer. A
batch the network refuses whole waits in the pipe's stuffed buffer on that side
and is retried into the first freed slot. The routing modes, oversending and
the ignore-NBT, ignore-damage, include-all-of-mod and include-similar filter
modes are answered only while a side's
upgrades allow the
advanced behaviour (a comparator).
An attachment also holds four upgrade slots per side, filled from the pack's
`attachment_upgrades` data: a repeater halves the operation delay, a hopper adds
five items per operation, a bucket or cauldron raises the fluid rate, and the
other upgrade items add filter slots, item speed or the advanced behaviour. The item pipe
moves up to 4 items per operation, every 40 ticks; the fluid pipe moves up to 20 mB
per tick, banking an unused allowance so a cauldron's whole level can be taken;
an energy cable keeps a buffer per cable and its network feeds the machines
beside it; the machine extender answers the capability of the block under its
column on its own sides.

**LOCAL-ONLY** until the maintainer approves publishing (ARCHITECTURE.md §8);
a published port travels under LGPL-3.0 with its complete corresponding source
(this repository).

- Format: one flat **SDK package** (`horizon-mod.toml` + `Cargo.toml` + `src/` +
  `assets/` + `data/`), mod API **0.2**, built by `cargo horizon-mod`.
- Pin: SDK nightly `c666da0ce8ba97d5542e9d321d40f9df10455e29`, mixins
  `4b21053b491513f3991272cca1898e39889de06c`, game 26.3.
- Class/tier: `content` / `machines`; approach per `horizon/docs/modpacks.md`
  (block entity + its own tick + resource transfer, not a data-only carry).
- Behaviour, gaps and verification: [notes.md](notes.md); upstream analysis:
  [FINDINGS.md](FINDINGS.md); **art provenance: [PROVENANCE.md](PROVENANCE.md)**
  (the upstream art is CC-BY-NC-SA-4.0 and is *not* carried: the textures are
  drawn, the data files are rewritten, and the checker asserts 0 jar matches).

## Layout

```text
horizon-mod.toml                   The only manifest and the only identity
Cargo.toml                         One crate; horizon-mod-api from .horizon/sdk/
src/lib.rs                         The one impl Hooks: each pipe's/cable's parts and the extender's
src/runtime.rs                     Pure pipe and energy logic and its tests (no game access)
assets/moderndynamics/             The port's own art (drawn) and its blockstates, models, lang, items
data/moderndynamics/               The port's own data: blocks, creative tab, recipes, loot tables,
                                   attachment_upgrades
tools/gen_textures.py              Draws every texture (deterministic, `--check`)
tools/assemble_content.py          Writes the models, the loot tables and the recipes (own bytes)
tools/check_provenance.py          Proves 0 packaged files match a jar entry; writes PROVENANCE.md
tools/recipe_check.py              Crafts every carried recipe in game, with a wrong-grid control
tools/e2e.sh                       Fail-capable in-game pipe scenario (needs a launcher-built game)
moderndynamics.hmod                The delivered package (port root, never target/)
LICENSE, LICENSE-NOTICE.md         Inside the package
```

## Build and verify

The slice pipeline is GitHub-hosted (Tier G primary): the workflow on
`test/github-actions-moderndynamics` runs fmt, tests, clippy, the package build
twice (byte-identical), `cargo horizon-mod check`/`fits` and the in-game e2e,
and `ports/tools/gh-slice.sh mirror` deploys the verified package. The host runs
no cargo (a hosted-only rule); see `ports/_shared/github-actions-pipeline.md`.
