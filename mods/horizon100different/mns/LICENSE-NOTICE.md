# Licence notice — mns (Moog's Nether Structures for Horizon)

This port is a clean-room data carry of **MoogsNetherStructures 3.1.1**
(jar `MoogsNetherStructures-universal-1.21-3.1.1.jar`, authors FinnDog,
credits "Built by Phantax") for Minecraft 26.3 on Horizon.

**Licence: GNU Lesser General Public License v3.0 only (LGPL-3.0-only)** —
rank 1 (copyleft, publishable under the same licence with the complete
corresponding source). Evidence, read from the artefacts:

- the jar's `META-INF/neoforge.mods.toml` declares
  `license = 'GNU Lesser General Public License v3.0'` (the jar ships no
  separate licence file);
- the upstream repository
  `https://github.com/FinnSetchell/MoogsNetherStructures2` carries a single
  root `LICENSE` (the LGPL-3.0 text, shipped here as `LICENSE`) and no
  separate asset licence, so the templates, loot tables, biome tags and lang
  file travel under the same licence.

The carried data is transformed by `horizon-port-pack` at the pin (types
mapped to vanilla/Horizon worldgen, loot upgraded to 26.3 shapes, block
states rewritten) plus one hand patch (`tools/apply_patches.py`:
`minecraft:chain` → `minecraft:iron_chain` in 147 templates). The result is
proved dialect-clean against the prepared 26.3 tables by
`tools/verify_content.py`. Local-only until the maintainer approves
publishing (ARCHITECTURE.md §8).
