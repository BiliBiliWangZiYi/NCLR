# Seamless Ores for Horizon

NCLR WASM 版不注册自定义世界生成 feature type（`seamlessores:restyle`、`seamlessores:share`），自定义矿石重着色/共享矿脉的地形生成 feature 暂不可用（模组本身正常加载，其它矿石注册与机制不受影响）。


Ores that match the stone they form in: iron in granite looks like granite. This is the edition for
[Horizon](https://gitlab.com/horizon-rust/horizon), written in Rust as a native mod. The Java edition
is on the `main` branch.

| | |
|---|---|
| Horizon | Made for the 29 December 2026 nightly (`fbf1ec3`), which plays Minecraft 26.4.1 |
| Environment | Client and server |
| Dependencies | None |
| Licence | All Rights Reserved, with a written permission for Horizon, see [GRANT.md](GRANT.md) |

## The ores

47 ores, each in the look of its stone:

| Stone | Ores |
|---|---|
| Granite, diorite, andesite, tuff, dripstone | Coal, iron, copper, gold, lapis, diamond, emerald, redstone |
| Cinnabar | Iron, gold, redstone |
| Basalt, blackstone | Nether gold, nether quartz |

- **In the first five stones no ore is added or moved.** An ore that the game places in one of these
  stones takes the look of that stone. It drops the same items and experience.
- **Cinnabar, basalt and blackstone get veins of their own**, because the game has no ore there. Two
  sliders decide how much, down to none.
- **Lush Caves and Sulfur Caves are tidied up:** ore left bare in clay or moss becomes clay or moss, and
  ore that touches sulfur or cinnabar becomes sulfur or cinnabar.
- **Apart from its icon, the mod holds no pictures of ores.** Its models show parts of the ore textures the game is using, so
  they follow your resource pack.

## Settings

Ten settings in **Options > Mods > Seamless Ores > Config**: a switch for each of the first five
stones, the two sliders, Lush Caves, Sulfur Caves, and geology. Geology is off at first. It keeps ore
out of rock it could never form in, such as coal in granite. Settings apply to new chunks. In
multiplayer the server's own values count.

## Not in this edition

The Java edition's ores and stones of other mods, its thinner copper, and its smaller Nether veins.

## What was tested

On Windows, in single player, on Minecraft 26.4.1:

- Every ore: its look from all six sides, and its drops and experience with a pickaxe, with Silk Touch
  and with the wrong tool.
- Every redstone ore: lighting up when stepped on, clicked and hit, and going out again.
- Worlds of one seed with and without the mod, in an area each of Ice Caves, dripstone caves, Lush Caves,
  Sulfur Caves, basalt deltas and around a bastion. With every setting off, no ore or stone differed.
- The settings page, with everything off and with everything at its highest.
- In one game with Ore Detector Reborn, which found all 47 ores.

Known: in Lush Caves, the moss, clay and plants can end up in other places than without the mod. Now and
then a vein reaches into the basalt or blackstone of a bastion.

Multiplayer servers, Linux and macOS have not been tested.

## Building

`py -3 tools/build.py` writes the shared files from the Java edition, checked out beside this folder as
`seamlessores-monolith`, and runs Horizon's mod tool. `tools/test_game.py` checks the ores in a running
game, and `tools/compare_worlds.py` compares two worlds of one seed.