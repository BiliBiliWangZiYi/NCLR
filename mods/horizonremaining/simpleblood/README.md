<img src="icon.png" width="96" align="right" alt="">

# Simple Blood for Horizon

**Pixel blood that sprays, lands on blocks, runs down walls, leaves footprints and clouds up under water.**

A port of the Fabric mod [Simple Blood](https://modrinth.com/mod/simple-blood) by **Lythroo** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![The same hits without and with the mod](screenshots/compare.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.4.0-h1](https://github.com/ItsTheLemon/horizon-simple-blood/releases/tag/v1.4.0-h1) | [simpleblood-1.4.0-h1.hmod](https://github.com/ItsTheLemon/horizon-simple-blood/releases/download/v1.4.0-h1/simpleblood-1.4.0-h1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.4.0-26.3](https://github.com/ItsTheLemon/horizon-simple-blood/releases/tag/v1.4.0-26.3) | [simpleblood-1.4.0-26.3.hmod](https://github.com/ItsTheLemon/horizon-simple-blood/releases/download/v1.4.0-26.3/simpleblood-1.4.0-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

You hit a cow, and nothing happens but a red flash. With Simple Blood it bleeds: pixel drops spray from the wound, land on the ground, run down walls and slowly dry.

Every mob bleeds in its own way. Slimes bleed green, endermen purple, skeletons lose bone chips and iron golems lose bits of metal. It only runs on your computer, so it works on any server.

## Features

- **Hits and deaths.** Blood sprays away from the hit, and more of it comes out on death. A sword, an axe, a mace, a spear and an arrow each leave their own mark.
- **Blood on blocks.** Drops stain floors, walls, stairs, fences and signs, run down, mix and dry. Rain washes them off.
- **Footprints.** Walk through fresh blood and you leave prints.
- **Under water.** Blood spreads into a cloud that slowly fades.
- **Every mob is different.** Around 90 mobs, each with its own color and kind: blood, bone, metal, wood, embers, sparks, powder or wind. You can change every one.
- **Low health.** Badly hurt mobs and players keep dripping.
- **Armor.** Hits on hard armor give sparks, shards and a clank, and less blood.
- **Extras that start off.** Blood on mobs' bodies, giblets, and coughing up blood at low health.
- **Settings with live previews.** Every slider shows a small scene of what it changes. There are presets, a search and backups.
- **Stains are saved.** Blood on blocks is still there when you leave the world and come back.

## Getting started

1. Install the mod and join a world.
2. Hit a mob in survival or creative.
3. Click the red **Blood** button in the pause menu to change how it looks.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Slime, creeper, enderman, skeleton and iron golem: every mob bleeds in its own way](screenshots/mobs.gif)
*Slime, creeper, enderman, skeleton and iron golem: every mob bleeds in its own way*

![Stains in each mob's own color, with bone chips and metal bits](screenshots/mobs.jpg)
*Stains in each mob's own color, with bone chips and metal bits*

![Blood runs down a wall](screenshots/wall.jpg)
*Blood runs down a wall*

![Under water it spreads into a cloud](screenshots/water.jpg)
*Under water it spreads into a cloud*

![The settings screen with its live preview](screenshots/config.jpg)
*The settings screen with its live preview*

![A cow after a few hits, without and with the mod](screenshots/compare.jpg)
*A cow after a few hits, without and with the mod*

## Commands

| Command | What it does |
| --- | --- |
| `/simpleblood` | Opens the settings. |
| `/simpleblood clear` | Removes all blood on blocks. |
| `/simpleblood clear look` | Removes the blood you look at. |
| `/simpleblood clear <radius>` | Removes the blood around you, from 1 to 64 blocks. |
| `/simpleblood reset` | Only answers in chat. In the original it restarts parts that stopped after an error, which this port doesn't need. |

## Settings

<details>
<summary><b>Bleeding</b> (10)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Blood | on | The big switch. |
| How much | 100% | Scales all blood at once. |
| Hit burst | on | Blood sprays when something is hurt. |
| Death burst | on | A big spray on death. |
| Pool under the body | on | A pool spreads where the body falls. |
| Dripping wounds | on | Hurt mobs keep dripping for a while. |
| Dripping starts below | 50% | Health left when the dripping starts. |
| Players bleed | on | Players bleed too, except in creative. |
| Coughing | off | Players low on health cough up blood. |
| Giblets | off | Meat chunks fly off on hard hits and deaths. |

</details>

<details>
<summary><b>Blood on blocks</b> (8)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Puddles | on | Blood lands on blocks and stays. |
| Pixels per block | 16 | How fine the stains are. |
| Lasts | 60 seconds | Up to 10 minutes, or forever. |
| Walls and ceilings | on | Stains there too. |
| Rain washes blood away | on |  |
| Heat dries blood | on |  |
| Footprints | on | Prints after you step in blood. |
| Steps | 6 | How many prints you leave. |

</details>

<details>
<summary><b>Bodies and combat</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Blood on mobs | off | Blood sticks to bodies, runs and drips. |
| Direction | on | Blood flies away from the hit. |
| A mark for each weapon | on | Sword, axe, mace, spear and arrow. |
| Armor sparks, shards and clank | on | Hits on hard armor. |
| Blood through armor | 50% | How much still comes out. |

</details>

<details>
<summary><b>Effects and sound</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Clouds under water | on |  |
| Sounds | on | Splats, drips and squelches, each with its own volume. |
| Your color | dark red | What you bleed. |
| Colors from skins | on | Shows the color other players saved in their skin. |
| Blood button in the menu | on | On the title screen and the pause menu. |

</details>

Everything else, such as the color of every mob, is in the settings screen

## Differences from the Fabric mod

- This port is at version 1.4.0. The original's later fixes, up to 1.4.2, are not in it yet.
- The parts made for other Java mods are missing: Physics Mod and other ragdolls, Create, and the shine for Iris shaders. The settings for them are there but do nothing.
- Only your own game mode is known, so another player in creative mode may bleed.
- In singleplayer the game doesn't say who hit you, so blood on you may fly in a different direction.
- An exploded creeper gets no blood on its own body.
- The error message in chat that offers *Copy error* is missing. Errors go to the game's log.
- Sounds, putting your color in your skin, and clouds with a shader pack have not been tried.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Does the server need it?**  
No. Only you see the blood, and it works on any server.

**Can other players see my blood color?**  
Only if they have the mod too, and only after you press *Upload* in the settings. That puts the color in a hidden corner of your Minecraft skin.

**Does it go online?**  
Only for skins. It reads your own skin from Minecraft's servers to look for your saved color. *Upload* and *Remove* change your account's skin through Mojang's own service. They only run when you press them, and the game asks first.

**How do I get rid of the blood?**  
Type `/simpleblood clear`, or wait. It dries up after a minute.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-simple-blood`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-simple-blood/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Simple Blood belong to **Lythroo**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-simple-blood/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/simple-blood), [source code](https://github.com/Lythroo/Simple-Blood), LicenseRef-Simple-Blood
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

Simple Blood is all rights reserved. Lythroo [gave permission](https://github.com/Lythroo/Simple-Blood/issues/39#issuecomment-8064329275) to release this port for free, with credit and a link. **Network:** it reads your own skin from Mojang to look for a saved blood color. The *Upload* and *Remove* buttons change your skin through Mojang's own service, only when you press them and confirm.

## Licence

All rights reserved by Lythroo, like the original: [LICENSE](LICENSE). This port is public with Lythroo's permission: [LICENSE-PERMISSION.md](LICENSE-PERMISSION.md). You can download it, play with it and read the source. To copy or change it, ask Lythroo first. The sounds are CC0, with their authors named in [credits.txt](assets/simpleblood/sounds/credits.txt). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
