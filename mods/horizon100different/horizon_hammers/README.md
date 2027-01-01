# Just Hammers (Horizon)

Hammers that mine a whole area at once, for [Horizon](https://playhorizon.dev). An unofficial port of
[Just Hammers](https://modrinth.com/mod/just-hammers) by ErrorMikey, with the original textures by
[Rid](https://github.com/Ridanisaurus/). The original authors did not make this port and do not support it.

Stone, iron, gold, diamond and netherite hammers, each in five sizes:

| Hammer | Area (width x height x depth) |
| --- | --- |
| Hammer | 3 x 3 x 1 |
| Impact Hammer | 3 x 3 x 3 |
| Reinforced Hammer | 5 x 5 x 1 |
| Reinforced Impact Hammer | 5 x 5 x 3 |
| Destructor Hammer | 5 x 5 x 5 |

- An outline shows the blocks that will be mined. Sneak to mine a single block.
- Hammers stop at 1 durability instead of breaking. To let them break, put `allow_hammer_breaking=true` in
  `config/horizon_hammers.conf` and reopen the world.
- Repair a hammer in the crafting grid with its material. One netherite ingot repairs a netherite hammer fully; other
  materials restore a third per item.
- In multiplayer, the server and every player need the same version.

## Differences from the original

- The area is mined in survival mode only, not in creative.
- The extra blocks are limited to those a pickaxe mines. Blocks with their own data, such as furnaces and chests, are skipped.
- The crafting grid uses one repair item at a time, and the repair amounts can't be configured.
- The tooltip shows the size, but not the durability line.
- The `hammer_no_smashy` block tag isn't supported.
- English and Polish only. Items have their own ids, so worlds from the Java mod don't carry their hammers over.

## Licence

GPL-3.0-only, like the original. See `LICENSE` and `NOTICE`.