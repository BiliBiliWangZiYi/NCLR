# Utility Vest for Horizon

A port of Satherov's [Utility Vest](https://github.com/Satherov/Utility-Vest) (LGPL-3.0-only)
for Horizon (Minecraft Java 26.3, mod API 0.2). Five wearable vest tiers carry a storage
container plus custom-data filter templates, with hotbar save/load, quick-select swap and restock.

This is version `0.1.18` (the carried content is unchanged; `0.1.1` added the `swap` quick-select,
`0.1.2` closed the item-duplication defect reported on #1880, `0.1.3` restores upstream's
two-handler data shape, `0.1.4` adds the bank-5 offset assertion and its in-game proof,
`0.1.16`/`0.1.17` map the higher banks and resolve the vest icon's item model, and `0.1.18`
makes `wear` choose its source in upstream's order: main hand, off hand, worn vest). See
`notes.md` for coverage, evidence and the recorded gaps.

**Multiplayer warning:** the vest carries its contents on the item stack and every `/utilityvest`
action is executable by any player at permission level 0 with no server-side permission check;
treat it as personal convenience, not secure shared storage, and restrict those commands at the
proxy if your server needs to.

## What is in the package

- `utilityvest:{leather,iron,gold,diamond,netherite}_utility_vest` — items, models, textures,
  five shaped recipes, five advancements, three lang files and the `utility_vest` tag.
- Five item containers with 9/18/27/36/45 **storage** slots, registered from the pure tier
  rules in `src/runtime.rs`; filter templates (the same count of id/count pairs) live in the
  vest stack's `minecraft:custom_data`, never in the container, so destroying a vest spills
  only real stored items. The netherite vest's bank 5 is storage slots 36..45 and template
  indices 36..45 in their own store; both windows are asserted by a unit test and proven in
  game (`tools/e2e-tier.sh`: `take 44` returns a parsed count, `take 45` is refused with
  `slot 45 out of range (0..45)`).
- `/utilityvest wear|remove|store <slot>|take <slot>|save <bank>|load <bank>|restock|swap <slot>`
  — the server-side actions. `swap` exchanges the held tool with a storage slot (`-1` picks the
  first empty one), reading a worn vest from the body equipment slot first. `save` writes
  match-only templates (item ids/counts in custom data) and leaves the hotbar intact;
  `restock` matches against those templates and `take`/`store`/`swap` only touch storage, so
  no copy can be minted.
  Upstream's keybinds are client-side listen hooks at this pin, so the dispatcher is the testable
  route.

## Licence and source

LGPL-3.0-only. The complete corresponding source of the native mod (the three `src/*.rs` files)
travels inside the package; `LICENSE` carries the full LGPL v3 / GPL v3 text. The content
generator lives in this port's tree (`tools/gen_content.py`) and is not part of the shipped
package. Original work © Satherov; port © AdLf0208.

## Build

`cargo horizon-mod build` from the package root produces `utilityvest.hmod`. `tools/gen_content.py`
regenerates the content tree from the cached jar (`--check` verifies it). Builds go through the
campaign's `ports/tools/build-slot.sh`.
