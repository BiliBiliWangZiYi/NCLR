# Silk Spawner

Pure-trait native Horizon mod (**API 0.2**, **0 mixins**, update-proof) that lets you mine mob spawners with **Silk Touch** and see a **3D miniature mob inside the cage** right in your inventory, hotbar, and hand.

## Features

- **Silk Touch Harvesting**: Mine any `minecraft:spawner` with a pickaxe enchanted with Silk Touch (`>= 1`) to drop it with its full `minecraft:block_entity_data` preserved (`SpawnData`, `SpawnPotentials`, delays, counts, ranges).
- **Survival Placement Fix**: Restores the full spawner NBT via `ItemPart::on_block_placed_by` so placed spawners keep their mob in Survival (instead of being stripped to an empty cage).
- **3D Miniature Mob Item Models**: Uses standard `minecraft:item_model` JSON models referencing `minecraft:block/spawner` directly for the cage and original procedural 16×16 textures for 23 popular mobs (Zombie, Skeleton, Creeper, Spider, Cave Spider, Blaze, Enderman, Slime, Magma Cube, Pig, Cow, Sheep, Husk, Drowned, Stray, Bogged, Wither Skeleton, Piglin, Zombified Piglin, Vindicator, Pillager, Witch, Breeze) plus a generic glowing orb model for any other/modded mob.
- **No XP Exploit**: Mining a spawner with Silk Touch drops `0` XP. Without Silk Touch, behavior is 100% vanilla.
- **Safe & Clean**: Zero mixins, zero `unsafe`, zero filesystem/network/process calls, zero redistributed Mojang textures. Trial spawners are untouched. Spawners with different mobs do not stack.

## Requirements

- **Horizon**: `26.4.1` (`nightly-2026-12-28-0ee5716` or newer compatible API `0.2` build)

## Installation

1. Download `silkspawner-0.1.0.hmod` from the [Releases](https://github.com/glitchsnake/silkspawner/releases) page.
2. Place it in your Horizon instance's `horizon-native-mods/` folder (or install it from the Horizon Mod Browser once published).
3. Rebuild native mods in the Horizon launcher (`native-build`).

## License

MIT — see [LICENSE](LICENSE).
