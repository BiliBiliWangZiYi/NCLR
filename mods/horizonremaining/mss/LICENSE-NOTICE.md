# Licence and provenance notice — MSS - Moog's Soaring Structures (Horizon port)

This port is **LGPL-3.0-only**, the same licence as the original. `LICENSE` here
is the full GNU Lesser General Public License v3.0 (from the upstream
repository at the jar's tag), `COPYING` is the GNU GPL v3.0 it incorporates by
reference, and this repository carries the **complete corresponding source** of
the port: the carried content (`content/`, `data/`, `assets/`), the hand patch
(`patches/`, `tools/apply_patches.py` — the `minecraft:chain` →
`minecraft:iron_chain` template rewrite) and the tools that generate and build
them (`tools/`). This file records where each piece came from.

## Licence, as read from the mod's own files

| Source | Read |
|---|---|
| `MoogsSoaringStructures-universal-1.21-2.2.0.jar` (5,022,443 B, SHA-256 `2caca5b2dab3ea4541eb3207bab9d5efcc034e3bf7d89788fd95d7b582d24ed2`, SHA-1 `1284c673b46a50b0557c2c018f677323484665f6`) | `META-INF/neoforge.mods.toml` and `META-INF/mods.toml`: `license = 'GNU Lesser General Public License v3.0'`, authors `FinnDog`, credits `Built by Phantax`, required dependency `moogs_structures >=3.0.0` |
| The same jar | `fabric.mod.json`: `"license": "GNU Lesser General Public License v3.0"`, same authors and dependency |
| Upstream repository `FinnSetchell/MoogsSoaringStructures`, tag `2.2.0-1.21`, commit `998a6e153767b3cd68125700d835fa8c28e4fe22` | root `LICENSE` is the LGPL-3.0 text; `gradle.properties` says `mod_version=2.2.0`, `minecraft_version=1.21`. Every `data/mss/**` file in the jar is byte-identical to this tag (0 differing files, measured) |

**Licence correction (this port):** the campaign ledger and
`ports/_shared/source-map/atm10-sources.csv` say `GPL-3.0-only` for `mss`.
The jar's own metadata says LGPL-3.0 in three places, so the jar wins:
**LGPL-3.0-only, licence rank 1 (copyleft, publishable under the same licence
with the complete corresponding source)**. The ledger row should be corrected
to the jar value; this port records the correction rather than editing the
ledger (orchestrator-owned).

## What travelled, and under what transform

Followed precisely the `mvs` (Moog's Voyager Structures) precedent: LGPL
assets/data may carry when the port ships the licence texts, this notice and
the complete corresponding source, and the carry tooling proves the 26.3
shapes (`tools/verify_content.py`, `tools/apply_patches.py --check`).

| Jar family | Count | Transform |
|---|---:|---|
| `structure/**/*.nbt` (5 version folders) | 131 | verbatim, except 14 templates naming `minecraft:chain` rewritten to `minecraft:iron_chain` (26.3 rename; length-prefixed NBT rewrite + deterministic re-gzip) |
| `worldgen/structure/*.json` | 35 | `horizon-port-pack` at pin `11cd443`: type `moogs_structures:…generic_jigsaw_structure` → `minecraft:jigsaw` + `horizon:start_checks`/`horizon:piece_limited`/`horizon:enhanced_terrain_adaptation` |
| `worldgen/structure_set/*.json` | 28 | placement `moogs_structures:advanced_random_spread` → `minecraft:random_spread`, spacing/separation ×1.65, salts kept |
| `worldgen/template_pool/*.json` | 94 | `moogs_structures:versioned_single_pool_element` → `minecraft:single_pool_element` at the element's 26.3 `location` |
| `worldgen/processor_list/*.json` | 22 | `spawner_randomizing_processor` ×22 → `horizon:spawner_mobs`; the arena list's trial-spawner/vault processors → `minecraft:rule` chains with `horizon:edit` block-entity modifiers |
| `loot_table/**/*.json` | 28 | 26 upgraded to the 26.3 shape by the carry (2 already current) |
| `tags/worldgen/biome/has_structure/*.json` | 15 | verbatim (all `#c:`/other-mod entries are `required: false`) |
| `trial_spawner/arena/*.json` | 2 | verbatim (26.3 reads them from `trial_spawner/`) |
| `moogs_structures/replace_vanilla.json` | 1 | verbatim, inert library metadata |
| `assets/mss/lang/en_us.json` | 1 (7 keys) | verbatim (modmenu keys, inert in Horizon) |
| `assets/mss/icon.png` | 1 | not carried |

Jar-derived asset bytes: the templates above are the upstream mod's own
LGPL-licensed data and travel under LGPL-3.0-only with this notice — the
`mvs`/`betterdeserttemples` precedent. No texture/model/lang bytes beyond the
one verbatim lang file are shipped.
