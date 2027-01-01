<img src="icon.png" width="96" align="right" alt="">

# Smart Block Placement for Horizon

**Hold the use key to place clean lines of blocks, without stray blocks towards you.**

A port of the Fabric mod [Smart Block Placement](https://modrinth.com/mod/smartblockplacement) by **Enderium** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Hold right click and move: without the mod the row gets gaps and strays, with it every block lands in line](screenshots/compare.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [2.1.0-h1](https://github.com/ItsTheLemon/horizon-smart-block-placement/releases/tag/v2.1.0-h1) | [smartblockplacement-2.1.0-h1.hmod](https://github.com/ItsTheLemon/horizon-smart-block-placement/releases/download/v2.1.0-h1/smartblockplacement-2.1.0-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [2.1.0](https://github.com/ItsTheLemon/horizon-smart-block-placement/releases/tag/v2.1.0) | [smartblockplacement-2.1.0.hmod](https://github.com/ItsTheLemon/horizon-smart-block-placement/releases/download/v2.1.0/smartblockplacement-2.1.0.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [2.1.0-26.3](https://github.com/ItsTheLemon/horizon-smart-block-placement/releases/tag/v2.1.0-26.3) | [smartblockplacement-2.1.0-26.3.hmod](https://github.com/ItsTheLemon/horizon-smart-block-placement/releases/download/v2.1.0-26.3/smartblockplacement-2.1.0-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

If you hold the use key in the normal game, a block is placed every few ticks, no matter where you look. Move too slowly and you stack blocks towards your own face. Move too fast and you leave gaps. So most people click once for every block.

Smart Block Placement ties placing to your aim. Hold the use key, move your view along a wall or floor, and a block goes down each time the crosshair reaches a new spot. Hold still and nothing more is placed. Floors, walls and long rows become one calm movement.

## Features

- **Hold and move.** Keep the use key down and move your view. A block is placed as soon as you aim at a new block or a new side. There is no waiting time between blocks, so the line keeps up with your hand.
- **No stacking towards you.** After a block is placed, the mod does not put the next one on its near side. The row stays one block thick.
- **Holding still is safe.** Aiming at the same spot does not place again. Let go and press again to start a new line.
- **Works with either hand.** It works with a block in your main hand or your off hand.
- **Faster or slower item use.** **Usage Delay** sets how long the game waits between uses while you hold the key on doors, levers and items. It does not slow down block placing.
- **Creative only.** One switch limits the mod to Creative mode, so Survival plays as normal.
- **Toggle key.** One key turns it on and off while you play. A message above the hotbar shows the new state, and the choice is saved.
- **Same config file.** `config/smartblockplacement.properties` is the same as in the Fabric mod.

## Getting started

1. Check that the server you play on allows placement helpers.
2. Press the grave accent key in a world, or open **Options > Mods > Smart Block Placement > Config** and turn **Smart Placement** on.
3. Hold a stack of blocks and place the first one of a row.
4. Keep the use key down and move your crosshair slowly along the row.
5. Let go to end the line.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The same mouse movement without and with the mod](screenshots/compare.jpg)
*The same mouse movement without and with the mod*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Enable Smart Placement | Grave accent (`) | Turns smart placement on or off. You can also change this key in the settings screen. |

## Settings

**General**

| Setting | Default | What it does |
| --- | --- | --- |
| Smart Placement | Disabled | Turns the mod on. Nothing happens until you do this. |
| Enable Smart Placement | Grave accent (`) | The toggle key. |
| Creative Mode Only | No | The mod only works while you are in Creative mode. |
| Usage Delay | Ticks: 4 | How long to wait between uses of items, doors, levers and the like while you hold the key, from 1 to 10 ticks. 20 ticks are one second. Only counts while smart placement is on. |

## Differences from the Fabric mod

- The original starts turned on. This port starts turned off, because some servers do not allow it.
- *Usage Delay* goes back to 4 ticks at each start, as in the original.
- The Config button is in **Options > Mods**, so you need no extra menu mod.

## Multiplayer

Placement helpers can be against a server's rules or set off its anticheat. Check the rules first. It is off until you turn it on. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**I installed it and nothing changed. Why?**  
It starts off. Press the grave accent key, or turn on **Smart Placement** in the settings. If **Creative Mode Only** is on, it does nothing in Survival.

**Is it allowed on servers?**  
That is up to each server. Fast placing and a short usage delay can break the rules or set off an anticheat, so check first.

**How do I put a block on top of the last one?**  
Let go of the use key and click again. The mod only holds back blocks while the key stays down.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-smart-block-placement`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-smart-block-placement/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Smart Block Placement belong to **Enderium**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-smart-block-placement/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/smartblockplacement), [source code](https://github.com/Ender-Fake/SmartBlockPlacement), MIT
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
