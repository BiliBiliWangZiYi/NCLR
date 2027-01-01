# Licence provenance

- Mod: `evilcraft` — original: <https://github.com/CyclopsMC/EvilCraft> (EvilCraft).
- Original author(s): rubensworks (aka kroeser).
- Original jar this port was written against: `evilcraft-1.21.1-neoforge-1.2.100.jar`
  (SHA-1 `720215e3810d3733846d1083ee3c95a19f42153d`), which declares **MIT** in its
  `META-INF/neoforge.mods.toml` (built from `gradle.properties`: `license=MIT`).
- Copyright of the original: Copyright (c) rubensworks (aka kroeser).

## Which grant applies (resolved 2026-11-18, review #1168)

The exact release this port was written against declares **two** grants, and they are not the
same:

| Artefact | Where it is declared | Grant |
|---|---|---|
| code | `gradle.properties` (`license=MIT`), copied into the jar's `neoforge.mods.toml` | **MIT** |
| **code and images** | the release's own `README.md` (tag `1.21.1-1.2.100`): *"All code and images are licenced under [Creative Commons 4](http://creativecommons.org/licenses/by/4.0/)"* | **CC BY 4.0** |

The README is the narrower, more specific grant and it is the one that covers the **carried
textures** — the Blood Extractor's, the Promise's, the Blood Stain's, the Blood Chest's, the
Blood Infuser's, the Colossal Blood Chest's, the Reinforced Undead Planks', the Dark Tank's, the
**Blook's**, the **Purifier's**, the **Vengeance Pickaxe's** and the **Undead Wood set's seven**
(`assets/evilcraft/textures/{item,block}/*.png`, the block
files including the chest's `blood_chest.png`, the upstream file of `colossal_blood_chest.png`).
This port therefore distributes under **CC BY 4.0**, which requires attribution, and keeps the
MIT grant on record as the build metadata's alternative.

### Attribution (CC BY 4.0 §3(a))

- **Creator:** rubensworks (aka kroeser), for EvilCraft.
- **Source:** <https://github.com/CyclopsMC/EvilCraft>, tag `1.21.1-1.2.100`.
- **Changes:** this is an independent, clean-room **Rust** rewrite for Horizon (Minecraft Java
  26.3). No Java code is translated. These files are the upstream jar's own bytes, carried
  unchanged except where a path is named:
  - the textures listed in the grant paragraph above — every one the jar's image, unchanged;
    the chest's block texture is the jar's `colossal_blood_chest.png` under the name
    `blood_chest.png`, and the Blook's and the Purifier's three arrived with 0.2.9; the
    dark ore family's blockstates, block/item models and four textures arrived with 0.2.19
    (the two gem item models' `cyclopscore:item/flat` parent changed to
    `minecraft:item/generated`, as the Sapling's was in 0.2.14); the dark block family's
    blockstates, block/item models and seven textures arrived with 0.2.22;
  - **the twenty-five Blood Infuser recipes** the package carries, byte for byte: the ten
    `convenience/` files — `minecraft_blaze_rod.json`, `minecraft_creeper_head.json`,
    `minecraft_fermented_spider_eye.json` (0.2.16), `minecraft_grass_block.json`,
    `minecraft_nether_wart.json`, `minecraft_netherrack.json`, `minecraft_red_mushroom.json`,
    `minecraft_soul_sand.json`, `minecraft_spider_eye.json`, `minecraft_zombie_head.json` — and
    `base/blook.json` (0.2.9), plus the two undead-tree `base/` files
    `base/undead_sapling.json` and `base/reinforced_undead_planks.json` (0.2.15), the three
    waxed-coal/potash convenience files (0.2.17), `base/bloody_cobblestone.json`,
    `base/corrupted_tear.json` and `core/promise_acceptor_iron.json` (0.2.18),
    `base/dark_power_gem.json` (0.2.20), the four `core/bowl_of_promises_tier0..3.json` files
    (0.2.21), and `base/dark_power_gem_block.json` (0.2.22).
    The **only** change for the ten convenience files is the directory: upstream's
    `data/evilcraft/recipe/blood_infuser/convenience/<file>` is this package's
    `data/evilcraft/recipe/blood_infuser/<file>`; the three `base/` files keep their upstream
    path. No recipe's `type`, `input_item`, `input_fluid`, `output_item`, `duration`, `xp` or
    `tier` is edited;
  - the Blood Stain's blockstate and its three block models, the Purifier's blockstate, the
    Dark Tank's item model, and the `minecraft:replaceable` block tag (`data/minecraft/tags/
    block/replaceable.json`), all byte for byte;
  - the Vengeance Pickaxe's item model (`assets/evilcraft/models/item/vengeance_pickaxe.json`,
    101 B) and its 254 B texture, both byte for byte from the jar (0.2.11);
  - **the Undead Wood set (0.2.14)**: the jar's eleven `undead_*` blockstates and its
    block and item models (the Sapling's item model alone has its absent
    `cyclopscore:item/flat` parent changed to `minecraft:item/generated`), and the seven
    block textures (`undead_log`, `undead_log_top`, `undead_log_stripped`,
    `undead_log_top_stripped`, `undead_planks`, `undead_leaves`, `undead_sapling.png`),
    all byte for byte; the two `evilcraft:undead_logs` tags, byte for byte; and the
    eleven `undead_*` names in the jar's `minecraft:mineable/axe` tag. The **seven**
    crafting recipes whose ingredients were flattened from the jar's `{"item": …}` /
    `{"tag": …}` objects to 26.3's bare strings are the jar's own id, shape and count —
    the only change is that ingredient spelling; the self-drop loot tables are written
    by this port because the jar's conditional 1.21.1 shapes are not in the 26.3 dialect.
  - **the dark-gem block pair (0.2.22)**: the two blocks' blockstates, block and item models
    and seven textures, byte for byte; their two self-drop loot tables, byte for byte; and the
    four crafting recipes (`dark_block`, `dark_gem`, `dark_power_gem_block`, `dark_power_gem`)
    whose ingredients were flattened from the jar's `{"item": …}` objects to 26.3's bare
    strings, the jar's own shape and count.
  Every other blockstate, model, item definition, loot table, menu, tag and language file is
  written by this port.
- **Licence of this port:** CC BY 4.0 (© 2026 the Horizon port authors), with the original
  copyright above retained. The MIT grant remains available for the code under the upstream
  build metadata (`LICENSE-MIT`).

## Where the texts travel

`LICENSE` (CC BY 4.0 legal code) and `LICENSE-MIT` (the MIT text) are the repository's licence
files; `LICENSE-NOTICE.md` is this notice. All three travel **inside the package** as
unreferenced data the game ignores:

- `data/evilcraft/license/license.txt` (CC BY 4.0),
- `data/evilcraft/license/license-mit.txt` (MIT),
- `data/evilcraft/license/notice.txt` (this file),

written by `tools/stamp_license.py` before packaging. `cargo horizon-mod build` packs whatever is
there, so rerun the tool after any licence change.
