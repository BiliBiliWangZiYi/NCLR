# Theurgy — Horizon port

A native Horizon port of **Theurgy 1.78.0** (`klikli-dev/theurgy`): the **code is
MIT**, the **assets are CC-BY-SA-4.0** — the licence text shipped at the carried tag
says ShareAlike, and the port follows the text rather than the label. The port
implements the mod's alchemical apparatus and processes on Horizon's mod API 0.2:
calcination, distillation, liquefaction, fermentation, digestion, incubation,
accumulation, reformation, the caloric flux emitter, the mercurial logistics
network (wires, connection nodes, fluid and item extractors/inserters, filters,
the mercurial wand), the sal ammoniac ores, the divination rods and the jar's
nine advancements.

Published under this campaign's ownership of the registry entry (`theurgy`) as an
Update of the existing listing. The code's MIT is rank 0; the assets' share-alike is
rank 1 (publishable under the same licence with attribution). See
[`LICENSE-NOTICE.md`](LICENSE-NOTICE.md).

Provenance is in [`FINDINGS.md`](FINDINGS.md), the carried and written content
in [`CONTENT.md`](CONTENT.md), the package digest in [`RECEIPT.md`](RECEIPT.md), and
the deviations, gaps, coverage and verification in [`notes.md`](notes.md).

## One file

`theurgy.hmod` is the deliverable: one flat SDK package (`api = "0.2"`) that
carries the **code** (`horizon-mod.toml`, `Cargo.toml`, `src/`) **and the
content** (`assets/`, `data/`) in the same archive. Horizon's mod-API merge
(#16941, launcher ≥ 0.2.70) retired the old `.hnmod` container, and the launcher
compiles the package's Rust against its own pinned game build.

## What the port does

* The heat chain: `theurgy:pyromantic_brazier` burns furnace fuel (a `lit`
  state that follows the burn; one coal = 1,600 ticks), and the heat consumers
  sample it every 20 game ticks as `HeatConsumerBehaviour` does:
  `calcination_oven`, `distiller`, `liquefaction_cauldron`,
  `fermentation_vat`, `digestion_vat`, `incubator` (with its mercury, salt and
  sulfur vessels). Heat is a capability: the brazier answers
  `theurgy:heat_provider`, the four heated machines answer
  `theurgy:heat_receiver`, so a provider beside a consumer heats it and the
  caloric flux emitter pushes through the receiver.
* The jar's **1,777 recipes as data** across its ten recipe types (calcination
  86, distillation 45, liquefaction 358, fermentation 286, incubation 287,
  digestion 31, reformation 631, accumulation 4, catalysation 2, crafting 47),
  with the jar's own counts and tag ingredients resolved once into
  `tools/tag_members.json`.
* The fluid and energy side: `sal_ammoniac_accumulator` + tank, the caloric and
  sulfuric flux emitters, the mercury catalyst, the three reformation pedestals.
* The mercurial logistics network: copper wire, the connection node and the
  fluid/item extractors and inserters, each node carrying a `facing` state (set
  from the clicked face at placement, flipped onto another node), a target that
  is the block **behind** its facing, and upstream's survival rule — a node with
  nothing behind its facing is refused, and a node whose target is removed drops
  to air (`canSurvive` / `updateShape`). A broken node returns its copper wires
  and its applied filter, and the surviving nodes drop the edge to it
  (upstream's `onRemove` + `Wires.removeWiresFor`, on the player-break path).
  The four connector blocks also carry upstream's `has_filter` state: true
  while a filter is applied, false once it is taken back.
  Filters gate transfers; an attribute filter tests item tags (InTag), the
  standard traits the pin can read (damaged, badly damaged, enchanted, renamed,
  not stackable, equipable, furnace fuel, smeltable, smokable, blastable,
  compostable, placeable, consumable),
  named enchantments, the effective item name and the creator mod (addedby);
  a right click on an attribute filter opens its menu (a reference ghost
  slot whose item derives its attributes, a row per attribute, Add /
  Add-inverted / Clear and the accept-or / accept-and / deny-list mode
  buttons), while the command forms configure it in hand;
  a right click on a list filter opens its 18-slot ghost menu (shift-click
  fills a slot, accept/deny and respect/ignore buttons), writing the same
  configuration the command forms do;
  the mercurial wand configures frequency, enabled and direction.
* The sal ammoniac ores (stone pickaxe drops a crystal + XP, hand nothing, silk
  touch the block) and the four divination rods with their attunements.
* The jar's **nine advancements** as data: `book_root` on the first tick and the
  eight item-discovery ones (t1–t4 rods, amethyst, basic rods through any one
  of its three OR criteria, rare, precious, liquefaction cauldron), all on
  vanilla `inventory_changed`/`tick` triggers with no display, so they grant
  silently and are read back from the player's saved progress.
* The mercury pair's crafting: four `theurgy:mercury_shard` compress into one
  `theurgy:mercury_crystal` in the crafting table, and one crystal splits back
  into four shards (the jar's two shapeless recipes).
* The remaining crafting-table conversions: a crystallized solute plus a bucket
  becomes the vanilla bucket (`theurgy:crystallized_lava` -> `minecraft:lava_bucket`,
  the water pair likewise), and the logistics item extractor and inserter convert
  between each other — the jar's other carried shapeless recipes (its `the_hermetica`
  book recipe is not carried: the book item is not registered while Modonomicon is
  unported).
* Clicks: an item goes into a machine's input (upstream's slot behaviours), an
  empty hand takes the output and then the input, the brazier takes fuel and
  gives it back.
* `/theurgy info <pos>`, `/theurgy recipe <item>`, `/theurgy recipes`, the filter
  and wand commands, for the harness and for players who want the jar's numbers
  in text.

## Layout

```
horizon-mod.toml            the only manifest: id, version 0.2.35, api 0.2, [native] pins
Cargo.toml                  one crate; the only dependency is horizon-mod-api from .horizon/sdk/
src/lib.rs                  the one `impl Hooks` and the block/block-entity Parts
src/runtime.rs              the pure engine: recipes and process rules (17 tests; byte-identical, never edited)
src/logistics.rs            pure logistics rules: facing, targets, wires, filters, survival (+ tests)
src/support.rs              game glue: block entities, heat, clicks, commands, the hook adapters
src/<process>.rs            the per-process pure modules (calcination, distillation, ...)
assets/theurgy/             carried models/textures + 26.3 blockstates, item definitions, lang
data/theurgy/               block/item declarations, recipes, loot, tags, creative tab
theurgy.hmod                the deliverable
tools/
  gen_tag_members.py        tag membership, resolved once into JSON
  gen_recipes.py            the jar's recipes -> the process modules (`--check` guards drift)
  assemble_content.py       the jar's assets + this port's declarations -> assets/ + data/
  e2e.sh                    the in-game scenario (default / SELFTEST / CONTROL_GAME)
  parse_info.py             `/theurgy info` -> shell fields
notes.md FINDINGS.md CONTENT.md RECEIPT.md
```

## Build and test

The default pipeline is GitHub-hosted on the author repo's
`test/github-actions-theurgy` branch (`ports/tools/gh-slice.sh prepare|dispatch|watch-bg|await|mirror`
from the campaign root); the workflow runs the whole ladder and the in-game e2e
and keeps text logs as artifacts. No local cargo/build/test/e2e runs: the hosted
workflow runs fmt/clippy/tests, builds the package twice (byte-identical), runs
`cargo horizon-mod check`/`fits` and the e2e with its inverted SELFTEST leg, and
`mirror` deploys the delivered `theurgy.hmod`.

The in-game scenario runs on a game the launcher built with this package:
`GAME=<horizon-client> tools/e2e.sh` (default), `SELFTEST=1` for the inverted
leg, `CONTROL_GAME=<unmodded> tools/e2e.sh` for the control.
