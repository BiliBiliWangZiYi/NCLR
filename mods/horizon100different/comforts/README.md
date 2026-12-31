# Comforts — Horizon port (0.2.14, SDK format)

A native Horizon port of **Comforts 9.0.5+1.21.1** (`illusivesoulworks/comforts`,
**LGPL-3.0-or-later**): sleeping bags and hammocks that sleep through the night or the day
**without setting your respawn point**, with upstream's server config (time windows, wake
offsets, `restrictSleeping`, phantom rest, break chance).

**LOCAL-ONLY** until the maintainer approves publishing (ARCHITECTURE.md §8).
LGPL-3.0-or-later is licence rank 1 (copyleft): publishable under the same licence with the
complete corresponding source, which still needs the maintainer's approval.

This is the **flat SDK package** (mod API 0.2): Horizon's mod-API merge retired the `.hnmod`
container, so one `comforts.hmod` carries the code *and* the content. The retired 0.1.0 bundle
is kept as evidence at
`../_shared/evidence/comforts/retired-hnmod-0.1.0/`; the migration record is in
[`notes.md`](notes.md) §"Migration to the SDK format".

## Layout

```
horizon-mod.toml        the only manifest and identity (api 0.2, [native] pins, side both)
Cargo.toml              one crate; its only dependency is horizon-mod-api from .horizon/sdk/
src/lib.rs              the one #[mod_api::horizon_mod] impl Hooks + the glue and its tests
src/runtime.rs          the pure sleep rules and their tests (no game types)
assets/comforts/        models, blockstates, item icons, lang
data/comforts/          block declarations, loot tables, recipes, tags, creative tab
tools/e2e.sh            the in-game scenario (needs a launcher-built game; see the header)
comforts.hmod           the delivered package (built by the hosted pipeline)
FINDINGS.md             upstream analysis + the jar evidence
notes.md                the record: file map, hook table, ladder, deviations, gaps, skills
VALIDATION.md           the retired 0.1.0 verification table (historical)
```

`.horizon/sdk/` (the pinned SDK, fetched by any `cargo horizon-mod` command) and `target/` are
gitignored and never packed.

## What it does

- **16 sleeping bags** `<colour>_sleeping_bed` on the vanilla `<colour>_bed` templates:
  `facing`/`part`/`occupied`, three pixels high, head-only self-drop, 3 matching wool → 1 and a
  dye-over-another-bag recipe each.
- **16 hammocks** `<colour>_hammock_bed`, hung between a partnered pair of
  `rope_and_nail` blocks, with the same shaped/dye recipes; the rope is upstream's
  wall-mounted, waterlogged block and carries upstream's own `supporting` state,
  drawn with upstream's own `rope_and_nail` (plain) and `rope_and_nail_s`
  (supporting) models and the jar blockstate's own rotations. A hang with
  no partner rope or no space between them is refused with upstream's message and keeps the
  stack, on both sides.
- Right-click a bed to sleep. The engine's bed path does the rest (reach, obstruction, the
  monster check, the sleep list, the stat), so the night is skipped exactly as vanilla's is;
  a hammock sleeps by day under `hammockUse = "DAY"`.
- **It never sets the respawn point.** `player_set_spawn` cancels the point when the block there
  is one of the port's beds; a vanilla bed in the same world still sets one, which is the
  in-game differential.
- `config/comforts-server.toml` (a world's `serverconfig/` copy wins), written from upstream's
  defaults by the game and re-read on change: `sleepingBagUse`, `hammockUse`,
  `daySleepingPercentage` (accepted, inert), `dayWakeTimeOffset`, `nightWakeTimeOffset`,
  `restrictSleeping`, `restMultiplier`, `sleepingBagsStopPhantoms`, `hammocksStopPhantoms`,
  `sleepingBagBreakChance`, `sleepingBagBreakChanceLuckMultiplier` and `sleepingBagEffects`
  (a list of `effect;duration(secs);power` applied on waking from a bag).

## Not carried

The auto-use sleeping-bag item (place-then-sleep has no hook), the block-entity cloth model
(no block-entity renderer part) and a waterlogged bag/hammock (no bed template declares the
property and no part answers a block's fluid state). See `notes.md`
§"Deviations and gaps" for the recorded refusals.

## Verify

The pipeline is hosted (Tier G): `ports/tools/gh-slice.sh` prepares
`test/github-actions-comforts` on the author repo and dispatches the workflow, which runs
fmt/clippy/unit tests, the package build twice (byte-identical), `cargo horizon-mod check`,
`fits` against the campaign pin and the full e2e with the inverted `SELFTEST` leg. The in-game
leg needs a game the workflow builds with the package; `tools/e2e.sh` takes `GAME=` (and an
optional `CONTROL_GAME=` without the mod) and keeps its `SELFTEST` fail-capable runs.
