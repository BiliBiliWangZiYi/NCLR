<img src="icon.png" width="96" align="right" alt="">

# Auto Bedrock Breaker for Horizon

**Breaks bedrock with pistons and redstone torches, one block at a time or a whole area.**

A port of the Fabric mod [Auto Bedrock Breaker](https://github.com/ItsTheLemon/Auto-Bedrock-Breaker) by **LXYan2333 and ItsTheLemon** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![One click on a bedrock block and the mod breaks it](screenshots/break.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.1.0-h2](https://github.com/ItsTheLemon/horizon-auto-bedrock-breaker/releases/tag/v1.1.0-h2) | [bedrock_miner-1.1.0-h2.hmod](https://github.com/ItsTheLemon/horizon-auto-bedrock-breaker/releases/download/v1.1.0-h2/bedrock_miner-1.1.0-h2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.1.0-h1](https://github.com/ItsTheLemon/horizon-auto-bedrock-breaker/releases/tag/v1.1.0-h1) | [bedrock_miner-1.1.0-h1.hmod](https://github.com/ItsTheLemon/horizon-auto-bedrock-breaker/releases/download/v1.1.0-h1/bedrock_miner-1.1.0-h1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.1.0-26.3-h1](https://github.com/ItsTheLemon/horizon-auto-bedrock-breaker/releases/tag/v1.1.0-26.3-h1) | [bedrock_miner-1.1.0-26.3-h1.hmod](https://github.com/ItsTheLemon/horizon-auto-bedrock-breaker/releases/download/v1.1.0-26.3-h1/bedrock_miner-1.1.0-26.3-h1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Bedrock can't be mined, but there is a known piston trick that removes it. By hand it needs fast and exact timing, and most tries fail. This mod does the trick for you.

You hit a bedrock block once. The mod places a torch and a piston, breaks them at the right moment, and the bedrock is gone. Then it picks up the parts it placed. For a whole floor, you mark two corners and type one command. The mod then walks around in the box, mines, collects drops and eats until the box is empty.

## Features

- **One click per block.** Turn the mod on and hit bedrock with the attack button. The mod builds the piston trick, retries if it fails, and tells you above the hotbar what happened.
- **Three ways to break.** *Vanilla Fast* is quick and works from above or below. *Vanilla All Direction* also works from the sides, but is slower. *Carpet Accurate* is for servers with Carpet Extra and accurate placement.
- **Auto Mine.** Press Left Alt + B + A, and the mod breaks everything in reach inside your box while you walk around yourself.
- **Full automation.** `/bedrockbreaker automate on` does the walking too. It finds its way, goes to the next spot, picks up drops, climbs out of pits, and stops when the box is clean.
- **Clears the rest of the box.** By default it also mines every other breakable block in the box with your pickaxe. Turn off *autoMineClearNonTargets* to take only bedrock.
- **Saves your pickaxe.** A pickaxe with 150 durability or less left is not used any more. The mod switches to the next good one, or stops and says so.
- **Auto eat.** During the automation it pauses when you are 3 bars hungry and eats from your inventory. It likes golden carrots best and leaves harmful food alone.
- **Status panel and overlay.** While the automation runs, a panel at the top left shows progress, time left, speed and pickaxe durability. The box, the route and the current blocks are drawn in the world.
- **Limits you set.** Lists of allowed and blocked blocks, and areas outside of which the mod does nothing.
- **Follows the server.** If the server has the original Bedrock Miner, its block lists count more than yours.

## Getting started

1. Put the mod in your mods folder and join a world in survival mode.
2. Carry at least 2 pistons, a redstone torch, a slime block and an Efficiency V diamond or netherite pickaxe. You also need Haste II, for example from a beacon.
3. Press **Left Alt + B + M** to turn the mod on.
4. Stand next to bedrock with free space around it and hit it once.
5. For an area, press **Left Alt + B + C** and open the *Auto Mine* tab. Stand in one corner and click *Set here* at *autoMinePos1*. Do the same in the other corner for *autoMinePos2*.
6. Type `/bedrockbreaker automate on`. Stop it with `/bedrockbreaker automate off`.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Bedrock gone](screenshots/done.jpg)
*Bedrock gone*

![Area mode after a row of three blocks](screenshots/area2.jpg)
*Area mode after a row of three blocks*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| toggleEnabled | `Left Alt + B + M` | Turns the mod on or off. |
| openConfigGui | `Left Alt + B + C` | Opens the settings. |
| autoMineEnabled | `Left Alt + B + A` | Turns Auto Mine on or off. Turning it on also turns the mod on. |

## Commands

| Command | What it does |
| --- | --- |
| `/bedrockbreaker automate on` | Starts the automation in your box. |
| `/bedrockbreaker automate off` | Stops it. |
| `/bedrockbreaker automate status` | Says what it is doing. |

## Settings

<details>
<summary><b>Generic</b> (10)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| toggleEnabled | off | The main switch. |
| approachMode | Vanilla Fast | How bedrock is broken: Vanilla Fast, Carpet Accurate or Vanilla All Direction. |
| maxRetries | 2 | How many times it tries a block. |
| waitTicks | 20 | The longest wait for a piston to move, in ticks. |
| supportBlock | minecraft:slime_block | The block it puts under the torch if there is no solid ground. |
| toolBreakProtection | on | Does not use a pickaxe that is nearly broken. |
| toolProtectMinDurability | 150 | At this durability or less a pickaxe counts as nearly broken. |
| autoEat | on | Eats during the automation when you are hungry. |
| removeGhostBlocks | on | Draws the area again after a break, so no false blocks stay on your screen. |
| skipInstantMineCheck | off | Skips the check that you can break a piston at once. Without a fast enough pickaxe, tries will fail. |

</details>

<details>
<summary><b>Mining Area Restriction</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| areaRestrictionEnabled | off | The mod works only inside the areas in the list below. |
| restrictMiningArea | empty | The areas, written as `x1,y1,z1;x2,y2,z2`. |
| areaBoxColor | #FF40FF78 (green) | The color of the area lines. |

</details>

<details>
<summary><b>Auto Mine</b> (13)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| autoMineEnabled | off | Breaks blocks in reach inside the box without clicks. |
| autoMinePos1 | empty | The first corner. *Set here* takes your position. |
| autoMinePos2 | empty | The second corner. |
| autoMineTargetBlocks | minecraft:bedrock | The blocks it looks for. |
| autoMineClearNonTargets | on | Also mines every other breakable block in the box. |
| autoMineSkipBlocksTouchingPlayer | on | Leaves the blocks you stand on or in alone. |
| autoMineMaxRange | 3.5 | How far from your eyes it picks blocks, up to 4.5. |
| autoMineScanIntervalTicks | 10 | Ticks between two searches for blocks. |
| autoMineMaxConcurrent | 1 | How many blocks it breaks at the same time, up to 20. More needs more pistons and torches. |
| autoMineLaunchDelayTicks | 2 | Ticks between the starts of two blocks. |
| autoMineFailCooldownTicks | 100 | Ticks before it tries a failed block again. |
| autoMineShowBox | on | Shows the box in the world. |
| overlayBeamWidth | 3.0 | How thick the lines of the overlay are. |

</details>

<details>
<summary><b>Client</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| allowList | Bedrock | Blocks the mod always may break. |
| blockList | empty | Blocks the mod may not break. |
| blockListMode | Blocked | What happens with blocks in neither list. |

</details>

<details>
<summary><b>Colors and line widths are in the game (Left Alt + B + C). The tab Server shows what the server sent</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| waitServerTickPlayerEntityTicks | 2 | Ticks to wait for the server to see your new look. Raise it if *Vanilla All Direction* fails often. |

</details>

## Differences from the Fabric mod

- This is a port of the Auto Bedrock Breaker version, so it has the area automation that Fabric Bedrock Miner does not have.
- It is a client mod only. It follows the lists of a server with the original mod, but can't be put on a server itself.
- MaLiLib is built in. You do not install it or the Kotlin mod.
- The mod needs free space next to the block for the piston and the torch.

## Multiplayer

It places and breaks blocks for you with a game trick. Many servers forbid that. It starts off. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**It says I can't instantly mine a piston. Why?**  
The trick needs a pickaxe that breaks a piston at once. Use Efficiency V on diamond or netherite together with Haste II.

**Does it work in creative mode?**  
No. It works in survival mode only.

**Why does it dig up other blocks too?**  
*autoMineClearNonTargets* is on at first, so everything breakable in the box goes. Turn it off to take only bedrock.

**Is it allowed on servers?**  
Often not. It places and breaks blocks for you with a game trick, and many servers forbid that. It starts off. Ask first.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-auto-bedrock-breaker`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-auto-bedrock-breaker/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Auto Bedrock Breaker belong to **LXYan2333 and ItsTheLemon**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-auto-bedrock-breaker/issues) and not to them.

- Original mod: [source code](https://github.com/ItsTheLemon/Auto-Bedrock-Breaker), GPL-3.0
- MaLiLib: by masa and sakura-ryoko, [LGPL-3.0](https://github.com/sakura-ryoko/malilib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

The original mod is Fabric-Bedrock-Miner by LXYan2333, itself a rework of earlier bedrock miner mods. Auto Bedrock Breaker is ItsTheLemon's own Fabric version of it, and this is the port of that version.

## Licence

GPL-3.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-malilib](LICENSE-malilib). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
