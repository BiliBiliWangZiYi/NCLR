<img src="icon.png" width="96" align="right" alt="">

# Accurate Block Placement for Horizon

**Places one block on every new spot you aim at while you hold the use button.**

A port of the Fabric mod [Accurate Block Placement](https://modrinth.com/mod/accurate-block-placement-reborn) by **Clayborn, Flourick, KadTheHunter and contributors** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Moving the mouse quickly with right click held, without and with the mod](screenshots/compare.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.4.9-h1](https://github.com/ItsTheLemon/horizon-accurate-block-placement/releases/tag/v1.4.9-h1) | [accurateblockplacement-1.4.9-h1.hmod](https://github.com/ItsTheLemon/horizon-accurate-block-placement/releases/download/v1.4.9-h1/accurateblockplacement-1.4.9-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.4.9](https://github.com/ItsTheLemon/horizon-accurate-block-placement/releases/tag/v1.4.9) | [accurateblockplacement-1.4.9.hmod](https://github.com/ItsTheLemon/horizon-accurate-block-placement/releases/download/v1.4.9/accurateblockplacement-1.4.9.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.4.9-26.3](https://github.com/ItsTheLemon/horizon-accurate-block-placement/releases/tag/v1.4.9-26.3) | [accurateblockplacement-1.4.9-26.3.hmod](https://github.com/ItsTheLemon/horizon-accurate-block-placement/releases/download/v1.4.9-26.3/accurateblockplacement-1.4.9-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

When you bridge or build a long row by holding the use button, the game waits a moment between blocks. If you move or turn fast, you skip spots. So you end up clicking over and over.

With this mod you hold the button and each new spot your crosshair reaches gets one block. You do not get extra blocks on the same spot. Bridging, floors and walls go down as fast as you can aim. It can also remove the pause between blocks you break in creative.

## Features

- **One block per new spot.** While you hold the use button, a block is placed as soon as your crosshair points at a new spot. It starts off, so turn it on first.
- **Catches up after the first pause.** If you aim at more spots during the first short delay, they are filled once it ends.
- **Chests still open.** A fresh click on a chest or a bed works as usual. While you keep holding to place blocks, the mod does not open them by accident.
- **Other items too.** Tools, buckets, armor stands, item frames and spawn eggs are also used once per spot. Each group has its own switch.
- **Faster breaking in creative.** An optional mode removes the 5 tick pause between broken blocks. It starts off.
- **Toggle keys.** You can bind one key for placement and one for breaking. A message tells you the new state, on the HUD or in chat.
- **The original's settings.** Settings are kept in `accurateblockplacement.properties`, with the same names as in the Fabric mod.

## Getting started

1. Install the mod and join a world.
2. Turn it on: **Options > Mods > Accurate Block Placement > Config**, switch on accurate placement. It starts off, because some servers don't allow it.
3. Hold blocks, look at the floor and hold the use button.
4. Walk or turn. Each new spot you aim at gets a block.
5. To switch it in game, bind the keys under **Options > Controls**, in the Accurate Block Placement category.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The same movement without and with the mod](screenshots/compare.jpg)
*The same movement without and with the mod*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Toggle Placement Mode | `not set` | Switches between accurate placement and normal placement. |
| Toggle Breaking Mode | `not set` | Turns fast block breaking on or off. |

## Settings

**Accurate Block Placement**

| Setting | Default | What it does |
| --- | --- | --- |
| Accurate Block Placement enabled | Off | Turns accurate placement on or off. |
| Fast Block Breaking enabled | No | Removes the pause between broken blocks. It makes a difference in creative. |
| Confirmation on Toggle | Yes | Shows a message when a key changes a mode. |
| Confirmation Type | HUD | Where the message shows: HUD or Chat. |

**Toggle placing or using other items accurately**

| Setting | Default | What it does |
| --- | --- | --- |
| Tools | Yes | Also use tools once per new spot. |
| Buckets | Yes | Also for buckets. |
| Armor Stands | Yes | Also for armor stands. |
| Item Frames | Yes | Also for item frames. |
| Spawn Eggs | Yes | Also for spawn eggs. |

## Differences from the Fabric mod

- Accurate placement starts off. In the Fabric mod it starts on.
- The settings screen is part of the mod. Open it from **Options > Mods**, so you need no Mod Menu.
- Blocks added by other mods are not treated as ones you can use bone meal on.

## Multiplayer

It places blocks for you while you hold the button. Some servers don't allow that. It starts off. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Does it place blocks by itself?**  
No. It only acts while you press or hold the use button, and places where you aim.

**Can I use it on servers?**  
It works from your side only, but it places blocks faster than normal. Some servers do not allow that. Check their rules, or turn it off there.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-accurate-block-placement`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-accurate-block-placement/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Accurate Block Placement belong to **Clayborn, Flourick, KadTheHunter and contributors**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-accurate-block-placement/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/accurate-block-placement-reborn), [source code](https://github.com/KadTheHunter/AccurateBlockPlacement-Reborn), MIT
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
