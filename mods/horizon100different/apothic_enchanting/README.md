# Apothic Enchanting — Horizon port (the enchanting table + the Hellshelf, SDK-v2)

A Horizon native mod for **Apothic Enchanting 1.6.4** (Minecraft Java 1.21.1,
NeoForge; jar `ApothicEnchanting-1.21.1-1.6.4.jar`, 5,422,885 B, SHA-256
`aff9837f…c8bbb`). One flat `.hmod` carries both halves: `assets/` + `data/`
(the table block, models, textures, lang, recipe, loot table, tags) and `src/`
(the Rust code). See `notes.md` for the full record and `FINDINGS.md` for the
upstream read.

## What this slice implements

- `apothic_enchanting:apothic_enchanting_table` with its block entity, a
  2-slot menu (item + lapis) and a screen showing the three offers.
- The Eterna/Quanta/Arcana sweep over vanilla's 32 bookcase positions, with the
  jar's per-block stat files for the vanilla blocks it covers and the
  step-ladder caps; vanilla bookshelves give 2 Eterna each, so fifteen reach
  exactly 30.
- Offers: `round(eterna)` for the top slot, 60–80 % / 20–40 % below it, and
  vanilla's 1/2/3 with no shelves.
- The press: the lapis spend, the level check, an enchantment roll at the
  Apothic power of the offer, and the exact experience charge of the offer
  clicked (queued to the next server tick, the only surface that takes points).
- `/apothic_enchanting stats <x> <y> <z>` prints the table's stats, offers,
  costs and slots.
- `apothic_enchanting:hellshelf`, the first carried Apothic shelf: the jar's
  stat file (max Eterna 45, 3 Eterna, 3 Quanta) feeds both the table's sweep and
  the pin's `enchant_power_bonus` hook (`1.5`, its Eterna in bookshelf units).

## What it does not implement (see `notes.md`)

The other 23 shelves, the Raven table, the library and filters, infusion,
reforging/salvaging, the mod's own enchantments and the tomes; the vanilla
enchanting table is not replaced; no GUI texture/model/sound/particles. The
Apothic-specific roll weighting cannot be expressed at this pin (no
server-side enchantment weight or pool-tag read) — the glue uses the pin's
`ItemResource::enchant_randomly` at the Apothic power; the difference is
recorded in `notes.md`.

## Build and test

```sh
cargo test --locked --offline          # the runtime engine + the glue's pure tests
cargo fmt --check
cargo clippy --all-targets --locked --offline -- -D warnings
cargo horizon-mod check               # validates against the pin's SDK (7ec3f5b)
cargo horizon-mod fits --build 7ec3f5b
cargo horizon-mod build               # writes target/horizon-mod/apothic_enchanting.hmod
```

The in-game leg (`tools/e2e.sh`) is adapted to the one-package world but **could
not run**: there is no author repository for a hosted pipeline, and the local
pipeline was removed on 2026-12-15.

## Licence

Code MIT; **assets All Rights Reserved** upstream (`LICENSE_ASSETS`), so this
port is local-only forever and is never published. See `LICENSE-NOTICE.md`.
