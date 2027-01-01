<img src="icon.png" width="96" align="right" alt="">

# Mob Numerical Indicator for Horizon

**Health and armor of mobs as clear numbers above their heads.**

A port of the Fabric mod [Mob Numerical Indicator](https://modrinth.com/mod/mob-numerical-indicator) by **Armaninyow** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Mobs show their health and armor as numbers](screenshots/health.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [2.2.0-h1](https://github.com/ItsTheLemon/horizon-mob-numerical-indicator/releases/tag/v2.2.0-h1) | [mobnumericalindicator-2.2.0-h1.hmod](https://github.com/ItsTheLemon/horizon-mob-numerical-indicator/releases/download/v2.2.0-h1/mobnumericalindicator-2.2.0-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [2.2.0](https://github.com/ItsTheLemon/horizon-mob-numerical-indicator/releases/tag/v2.2.0) | [mobnumericalindicator-2.2.0.hmod](https://github.com/ItsTheLemon/horizon-mob-numerical-indicator/releases/download/v2.2.0/mobnumericalindicator-2.2.0.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [2.2.0-26.3](https://github.com/ItsTheLemon/horizon-mob-numerical-indicator/releases/tag/v2.2.0-26.3) | [mobnumericalindicator-2.2.0-26.3.hmod](https://github.com/ItsTheLemon/horizon-mob-numerical-indicator/releases/download/v2.2.0-26.3/mobnumericalindicator-2.2.0-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Minecraft shows your own hearts, but not those of the mob in front of you. You can't tell if a zombie needs one more hit or five, or how much its armor helps it. Rows of small hearts over every head would be hard to read.

This mod uses short numbers instead: a heart with the health next to it, and an armor icon with the armor points. By default you see them when you look at a mob or when it is hurt, so a peaceful field of cows stays clean. Hit something and a small red number shows how much health it lost.

## Features

- **Health as a number.** A heart icon and the health left, rounded up, float over the mob. The heart changes its look when the mob is poisoned, withered, frozen or has absorption, and in hardcore worlds.
- **Armor points.** Mobs that wear armor get an armor icon with their points. You can also show a 0 for mobs that could wear armor but don't.
- **Air under water.** When a mob is losing air, a bubble icon shows about how many seconds of air it has left.
- **Effects with time left.** Status effects show as icons in a row above the health, each with its seconds left. This works in your own worlds. See the differences below for servers.
- **Lost and healed health.** A red number such as -7 or a green one such as +2 slides past the heart for one second when the health changes.
- **Choose when it shows.** Show the numbers when a mob is hurt, when you look at it, or always. If you turn off all of the conditions, *Show Always* turns itself on.
- **Invisible mobs stay hidden.** A mob with invisibility shows nothing, even with *Show Always* on. You can change that.
- **Size and place.** Set the size from 25% to 200%, move the numbers up or down, and set how far away they show, from 4 to 64 blocks. They get smaller with distance.
- **No looking through walls.** The numbers show only with a clear line to the mob. Glass, bars and barriers don't block it.

## Getting started

1. Install the mod and join a world.
2. Look at any mob within 16 blocks. A heart with a number shows over it.
3. Hit the mob. The number goes down and a red number shows the loss.
4. Open **Options > Mods > Mob Numerical Indicator > Config** to change when and how the numbers show, then save.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Health, armor and the last damage above a mob](screenshots/numbers.jpg)
*Health, armor and the last damage above a mob*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Settings

**Display**

| Setting | Default | What it does |
| --- | --- | --- |
| Show Always | Off | Shows the numbers on all mobs all the time. The conditions below it are then greyed out. |
| Show When Damaged | On | Shows them on mobs that are not at full health |
| Show When Looked At | On | Shows them when your crosshair is on the mob |
| Show When Invisible | Off | Also shows them on invisible mobs, if one of the options above applies |
| Show Armor At Zero | Off | Shows the armor icon with a 0 on mobs that can wear armor but don't |

**Appearance**

| Setting | Default | What it does |
| --- | --- | --- |
| Show Text Shadow | On | Draws a shadow behind the numbers |
| Y Offset | 0 | Moves the numbers up or down, from -10 to 10 |
| Scale | 100% | Size of icons and numbers, from 25% to 200% |
| Max Distance | 16 blocks | How far away the numbers show, from 4 to 64 blocks |

## Differences from the Fabric mod

- *Show When Aggressive* is in the settings but does nothing, because the game never tells your side which target a mob has. If it is the only condition left on, you see no numbers at all. The Fabric mod has the same problem.
- Effects, and the poisoned, withered and absorption hearts, need the world's host to run the mod. In your own worlds that is you. On most servers they don't show. Health, armor, air and the frozen heart still do.
- When you join someone else's LAN world, effects of other players are not shown.
- Effects that never run out are not shown.
- The armor of another player shows when they have armor points, whatever they wear.
- Other players are treated as having 20 health at most.

## Multiplayer

It shows the health of other creatures, which some servers don't allow. Check the rules of a server before you use it there. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Why do some mobs show no numbers?**  
By default only mobs that are hurt or that you look at show them, and only within 16 blocks. Turn on *Show Always* and raise *Max Distance* to see more.

**Does it work on players?**  
Yes, other players and armor stands show numbers too. Your own player and the animal you ride don't.

**Can I bring my settings from Fabric?**  
Yes. The file `mobnumericalindicator.json` in the `config` folder has the same options.

**Is it allowed on servers?**  
It shows the health of other creatures, and some servers don't allow that. Check the rules before you use it there.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-mob-numerical-indicator`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-mob-numerical-indicator/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Mob Numerical Indicator belong to **Armaninyow**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-mob-numerical-indicator/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/mob-numerical-indicator), [source code](https://github.com/armaninyow/Mob-Numerical-Indicator), CC0-1.0
- YetAnotherConfigLib: by isXander, [LGPL-3.0](https://github.com/isXander/YetAnotherConfigLib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

CC0-1.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-yacl](LICENSE-yacl). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
