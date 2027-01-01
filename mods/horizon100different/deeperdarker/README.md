# deeperdarker — Deeper and Darker for Horizon

A Horizon port of Deeper and Darker 1.4.1 (NeoForge 1.21.1, KyaniteMods/DeeperAndDarker),
GPL-3.0 (see `LICENSE`/`LICENSE-NOTICE.md`).

- **Package:** `deeperdarker.hmod` 0.1.31, `api = "0.2"`, game 26.3.
- **Pin:** Horizon `c666da0ce8ba97d5542e9d321d40f9df10455e29` + horizon-mixins
  `4b21053b491513f3991272cca1898e39889de06c` (`horizon-mod.toml` `[native]`).
- **Shape:** content (`deep` tier) plus native rules: using the Heart of the Deep on a
  reinforced-deepslate frame fills it with `otherside_portal`, an axe strips the
  carried wood stems to their stripped forms, and the sonorous staff's `release_using`
  fires its sonic boom (charge-scaled ray damage with drop-off, knockback, 20-tick
  cooldown; its `volume`/`reverberation` levels are read off the stack). Everything
  else is carried content:
  149/149 jar blockstates, the temple structure data route, the temple chest loot tables,
  the warden/resonarium gear family (24 items with their smithing and crafting recipes,
  equipment assets and tags), the jar's carried recipes/tags/loot.
- **Slice 24 rules:** the warden helmet clears blindness and darkness while worn on the head,
  and resonarium armor carries no enchantable component; the `#deeperdarker:resonarium_excludes`
  enchantments read level 0 on it through `get_enchantment_level`, and since slice 36 the
  `/enchant` command is refused for them by the `supports_enchantment` item veto.
- **Slice 25 rule:** the soul elytra's boost key (B) gives the firework boost while gliding with
  the soul elytra worn and starts the 600-tick cooldown; the client half asks the server over the
  mod's own payload channel. The pin's `player_elytra_boost` is listen-only, so the boost is
  applied as a velocity write with the pin's rocket formula (no rocket entity).
- **Slice 26 rule:** resonarium armor takes no durability damage (`armor_hurt` zeroes each
  resonarium piece's `new_damage`, upstream `DeeperDarkerEvents.armorHurtEvent`); a worn
  resonarium chestplate keeps its damage value through a survival hit while a diamond
  chestplate control's rises.
- **Slice 27 rule:** for a hit that does not bypass armor, each worn resonarium piece takes a
  quarter of the hit's post-armor damage (`living_damage_pre`, upstream
  `DeeperDarkerEvents.livingDamageEvent`); the worn count is handed over by the same hit's
  `armor_hurt` entries. The manual armor wear (half the original damage per piece) is blocked
  at that hook's level host and recorded in `notes.md`.
- **Slice 28 rule:** the crystallized amber's block entity runs upstream's `generateFossil`
  once (gated on the carried `fossilized` state): the first float of a
  `XoroshiroRandomSource(pos.asLong())` below 0.2 marks it fossilized (a leech, no loot),
  else the `deeperdarker:chests/crystallized_amber` table is rolled once and its first stack
  is saved as `item`; `leech`/`item` are saved and sent to clients. A fossilized amber drops
  its stored item instead of the block.
- **Slice 31 rule (signs):** the eight carried sign forms (echo/bloom standing, wall,
  hanging, wall hanging) ride the vanilla sign templates, so the pin's own sign block entity
  is the behaviour: the editor writes front and back text, dye and glow ink apply to the
  faced side, and a waxed sign refuses the editor. Each declaration names the jar's wood
  type (`deeperdarker:echo`/`deeperdarker:bloom`), which selects the generated editor
  background (`gui/signs/<wood>.png`, `gui/hanging_signs/<wood>.png`).
- **Slice 29 rule:** the gloomslate pot is a native block entity with a one-slot container
  (`Items`, every face reaching slot 0 with insert and take, no menu). A use inserts one item
  while the pot is empty or holds the same stack below max (positive wobble block event,
  insert sound, `used` stat); an empty-hand click only wobbles and never takes the item out
  (upstream `useWithoutItem`); breaking the pot spills its contents.
- **Slice 32 rule (staff enchantments):** the staff's two enchantments
  (`deeperdarker:volume`, `deeperdarker:reverberation`) and the
  `#deeperdarker:sonic_weapon` tag they name are carried content; the boom reads
  their levels off the held staff at release (the pin's
  `enchantment_level_for` host helper), so volume scales the damage
  (`level/4 + 1`) and reverberation the range (`2*level/3 + 1`).
- **Slice 33 rule (amber silk touch):** a silk-touch break of a fossilized
  crystallized amber drops the amber item carrying `minecraft:block_entity_data`
  with the saved `item`/`leech` (upstream `BlockItem.setBlockEntityData`), so a
  placed-back amber restores its stored item; a break without silk touch still
  pops the stored item.
- **Slice 34 rule (amber placement state):** the amber item's
  `on_block_placed_by` Part reads the placed stack's
  `minecraft:block_entity_data` and sets the carried `fossilized` property
  (upstream `CrystallizedAmberBlock.getStateForPlacement`, which the pin's
  `PlacementContext` cannot express), so a placed-back silk-touch drop reads
  `fossilized=true` and a second silk-touch break still drops the amber with
  the same stored `item`/`leech`; a plain amber stays `fossilized=false`.
- **Slice 35 rule (ancient vase):** the jar's vase has no block entity; it is
  a waterlogged falling block whose loot table is its identity (silk touch
  keeps the vase, otherwise two weighted loot pools) and which drops 0-3
  experience. The port carries the exact table, the three-box shape,
  DEEPSLATE hardness/tool gate and the experience drop (`exp_drop` Part,
  position-seeded because the pin lends no random there); the falling class
  and the fake-vase mob spawn are recorded blocked in `notes.md`.
- **Slice 36 rule (enchantment veto):** the four resonarium armor pieces carry
  an `ItemPart` answering the pin's `supports_enchantment` hook: every
  enchantment in the carried `#deeperdarker:resonarium_excludes` tag is
  refused (`Some(false)`) and every other pair falls through to vanilla's
  supported-items list (`None`). `/enchant` of an excluded enchantment is
  refused with the stack unchanged; a non-excluded one still applies.

## Layout

```text
horizon-mod.toml        the manifest (id/name/version/api/capabilities + [native] pin)
Cargo.toml              runtime crate; depends on horizon-mod-api from .horizon/sdk/
src/runtime.rs          the port's pure logic (portal geometry, strip mapping, censuses)
src/lib.rs              the one #[mod_api::horizon_mod] impl Hooks
assets/ data/           carried content in the 26.3 pack formats
tools/                  carry_*.py (jar -> 26.3 transforms), verify_*.py (independent
                        re-derivations), gen_assets.py (generated art), e2e.sh (in-game
                        harness), check.sh (local ladder entry)
notes.md                the slice ledger: coverage table, blocked symbols, evidence
```

`.horizon/sdk/` is fetched per clone and gitignored; it is never shipped.

## Testing

`tools/e2e.sh` is the in-game harness (main leg, `CONTROL=1` unmodded differential,
`SELFTEST=<family>` inverted counterfactuals). The hosted pipeline
(`ports/tools/gh-slice.sh` on `test/github-actions-deeperdarker`) runs the ladder, the
package duty and the full e2e; `notes.md` records each slice's evidence.

## Gate status

The Otherside dimension is **not shipped**: cross-level Passage travel is refused
`PassageCrossRefusal::FarLevel` at this pin (re-measured in slice 19). Feature-type
registration is present at c666da0, but the jar's custom feature semantics are
derivation-absent. See `notes.md`'s coverage table and slice sections.
