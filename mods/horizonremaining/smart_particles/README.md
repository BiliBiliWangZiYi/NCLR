<img src="icon.png" width="96" align="right" alt="">

# Smart Particles for Horizon

**Limits how many particles there are and drops the least important ones first.**

A port of the Fabric mod [Smart Particles](https://modrinth.com/mod/smart-particles) by **Andrew Chedid** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![The same burst of particles without the mod and with a limit of 150 (the limit starts at 5000)](screenshots/compare.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.16.0-horizon.3](https://github.com/ItsTheLemon/horizon-smart-particles/releases/tag/v1.16.0-horizon.3) | [smart_particles-1.16.0-horizon.3.hmod](https://github.com/ItsTheLemon/horizon-smart-particles/releases/download/v1.16.0-horizon.3/smart_particles-1.16.0-horizon.3.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.16.0-horizon.2](https://github.com/ItsTheLemon/horizon-smart-particles/releases/tag/v1.16.0-horizon.2) | [smart_particles-1.16.0-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-smart-particles/releases/download/v1.16.0-horizon.2/smart_particles-1.16.0-horizon.2.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.16.0-26.3-horizon.2](https://github.com/ItsTheLemon/horizon-smart-particles/releases/tag/v1.16.0-26.3-horizon.2) | [smart_particles-1.16.0-26.3-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-smart-particles/releases/download/v1.16.0-26.3-horizon.2/smart_particles-1.16.0-26.3-horizon.2.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Big farms, TNT, rain and rows of campfires can fill the game with thousands of particles. Every one of them has to be moved and drawn, also the ones behind you. That costs frames right when a lot is going on.

Smart Particles sets a limit on how many can exist at once. When there are too many, it throws out the ones that matter least and keeps the ones near you. The smoke and sparks you look at stay, and the ones far away or behind your back go first.

## Features

- **A limit you choose.** At most 5000 particles stay alive by default. You can set anything from 0 to 1,000,000. The count is checked every game tick.
- **Farthest go first.** When there are too many, the ones closest to you are kept and the ones farthest away are removed.
- **Smart Camera Culling.** Particles outside your view are removed even when you are below the limit. The view is a cone a bit wider than your field of view, so the edges of the screen stay filled.
- **Safe space around you.** Particles within 5 blocks of you count as visible, even behind you. In rain or thunder this grows to about 22 blocks, so the splashes around you stay.
- **Works without culling too.** With Smart Camera Culling off, nothing is removed until the limit is reached. Then the ones off screen go first, and after them the farthest.
- **Turn particles off.** Set the limit to 0 and all particles are removed.
- **A small settings screen.** One switch, one number, **Reset Defaults** and **Save & Close**. It opens with a key you choose. The buttons at the bottom lead to the original author's pages.
- **Same config file.** `config/smart_particles/config.json` is the same as in the Fabric mod, so you can copy yours over.

## Getting started

1. Install the mod. It works right away with a limit of 5000.
2. To change it, open **Options > Mods > Smart Particles** and bind **Open Smart Particles Settings** to a key.
3. Join a world and press that key.
4. Type a number in **Particle Limit** and click **Save & Close**.
5. Go to a busy place, such as a row of campfires, and see the smoke stay within the limit.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Without the mod, and with the limit set to 150](screenshots/compare.jpg)
*Without the mod, and with the limit set to 150*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Open Smart Particles Settings | `not set` | Opens the settings screen while you are in a world. |

## Settings

**Smart Particles**

| Setting | Default | What it does |
| --- | --- | --- |
| Smart Camera Culling | ON | Removes particles outside your view, unless they are close to you. |
| Particle Limit | 5000 | The most particles that can exist at once, from 0 to 1,000,000. If you leave the box empty or type something that is not a number, 5000 is used. |

## Differences from the Fabric mod

- The Fabric mod opens its settings from Mod Menu. Here they open with a key, which is not set at first.
- Changes are only kept when you click **Save & Close**. Leaving the screen another way drops them.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**What limit should I use?**  
Keep 5000 if the game runs well. If farms or explosions still slow it down, try a lower number.

**Why are some particles missing right after I turn around?**  
With Smart Camera Culling on, particles behind you are removed. New ones appear as they are made. Turn it off if this bothers you.

**Does it limit particles added by other mods?**  
Yes, if they use the game's own particle system. Mods that draw their own are not counted.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-smart-particles`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-smart-particles/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Smart Particles belong to **Andrew Chedid**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-smart-particles/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/smart-particles), [source code](https://github.com/chedidandrew/Smart_Particles), MIT
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
