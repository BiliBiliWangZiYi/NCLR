# Dawn of Time: Japanese Blocks (Horizon)

A pure content mod (`api = "0.2"`, 0 Rust, 0 mixins) porting **34 traditional Japanese building blocks** from [Dawn of Time](https://modrinth.com/mod/dawn-of-time) (`1.11.0`, MIT License) to [Horizon](https://github.com/horizon-rust/horizon).

## Included Blocks
- **Charred Spruce** (`charred_spruce_*`): planks, stairs, slabs, walls, fences, and decorative timber.
- **Gray Roof Tiles** (`gray_roof_tiles*`): traditional kawara-style roofing tiles, slabs, and stairs.
- **Red Painted Pillars & Timber**: traditional shrine/temple structural accents.
- **Tatami & Bamboo**: tatami mats/blocks and bamboo building blocks.
- **Lighting & Decor**: paper lanterns, stone lanterns, and sake set.

All 34 blocks include blockstates, models, textures, crafting recipes, loot tables, and full `en_us` / `ru_ru` localizations.

## Attribution & License
Ported from **Dawn of Time** (`dawnoftimebuilder` `1.11.0`) by **Poulpinou** and **TheGoldenWorld** under the [MIT License](LICENSE).
Horizon port by **glitchsnake**.

## Releasing
Releases are built and published automatically by GitHub Actions (`.github/workflows/release.yml`) when a version tag matching `horizon-mod.toml` is pushed:

```bash
git tag v0.1.0
git push origin v0.1.0
```
