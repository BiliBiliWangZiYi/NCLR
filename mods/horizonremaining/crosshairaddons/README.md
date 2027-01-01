<img src="icon.png" width="96" align="right" alt="">

# Crosshair Addons for Horizon

**Small icons at your crosshair for elytra flight, rocket boost, hits, shields and aimed-at players.**

A port of the Fabric mod [Crosshair Addons](https://modrinth.com/mod/crosshair-addons-public) by **Walksy** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![The attack cooldown, shield and flight icons at the crosshair](screenshots/crosshair.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [2.2.3-horizon.3](https://github.com/ItsTheLemon/horizon-crosshair-addons/releases/tag/v2.2.3-horizon.3) | [crosshairaddons-2.2.3-horizon.3.hmod](https://github.com/ItsTheLemon/horizon-crosshair-addons/releases/download/v2.2.3-horizon.3/crosshairaddons-2.2.3-horizon.3.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [2.2.3-horizon.2](https://github.com/ItsTheLemon/horizon-crosshair-addons/releases/tag/v2.2.3-horizon.2) | [crosshairaddons-2.2.3-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-crosshair-addons/releases/download/v2.2.3-horizon.2/crosshairaddons-2.2.3-horizon.2.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [2.2.3-26.3-horizon.2](https://github.com/ItsTheLemon/horizon-crosshair-addons/releases/tag/v2.2.3-26.3-horizon.2) | [crosshairaddons-2.2.3-26.3-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-crosshair-addons/releases/download/v2.2.3-26.3-horizon.2/crosshairaddons-2.2.3-26.3-horizon.2.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

In a fight or in the air you look at the crosshair, but the things you need to know are elsewhere. Did the arrow hit? Is the elytra on? How long will this rocket still push?

This mod answers those questions with small pixel icons right at the crosshair. An elytra icon sits below it while you wear one. A little rocket shrinks as the boost runs out. A cross flashes when your arrow hits, and brackets close around the crosshair when you aim at a player. The icons invert the colors behind them as the crosshair does, so they stay readable. You can redraw, move, resize or switch off every one.

## Features

- **Elytra icon.** Shows below the crosshair for as long as you wear an elytra. It is an easy way to see that you swapped your chestplate.
- **Rocket boost timer.** When a firework rocket pushes you in flight, a rocket icon appears and gets shorter until the boost ends. The game adds a random bit to each rocket's life, so the end is a close estimate.
- **Hit marker.** A cross flashes on the crosshair when an arrow of yours hits a player. Switch on *Play On Attack* to see it for other hits on players too.
- **Entity indicator.** Four corner brackets appear when your crosshair is on an entity from your list. The list has only players at first. Add any entity you like, or turn on *Show All Entities*.
- **Shield indicator.** Shows a shield when the player you aim at is blocking. It starts off.
- **Shield break.** Plays a short breaking shield animation when your axe disables another player's shield. It starts off.
- **Draw your own icons.** *Edit Animation* opens a pixel editor for each icon. Paint cell by cell, pick colors, change the grid size and the pixel size, and add frames to make an animation.
- **Place them on the screen.** *Edit HUD* shows all icons on the game screen. Drag them, resize them, hide them or reset their position.
- **True screen center.** The game can draw the crosshair a pixel or two off the middle. *Center Crosshair* fixes that and moves the icons with it.
- **Room for the attack indicator.** If an icon would cover the game's attack indicator below the crosshair, the indicator moves down. You set the gap.

## Getting started

1. Put the mod in your mods folder and start the game.
2. Join a world and put on an elytra. The wing icon appears below the crosshair.
3. Glide and use a firework rocket to see the boost timer.
4. Open **Options > Mods > Crosshair Addons > Config** to switch icons on or off.
5. Press *Edit HUD* there to move the icons, or *Edit Animation* on an icon to redraw it.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Attack cooldown and shield at the crosshair](screenshots/shield.jpg)
*Attack cooldown and shield at the crosshair*

![The elytra icon in flight](screenshots/rocket.jpg)
*The elytra icon in flight*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Settings

<details>
<summary><b>General</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Mod Enabled | on | The main switch for everything. |
| Center Crosshair | off | Draws the crosshair at the true center of the screen. |
| Attack Indicator Gap | -2 | Space between an icon and the attack indicator below it, from -5 to 10. |
| Environment Blend | on | Inverts the icons against the background, as the crosshair does. |
| Show In Third Person | off | Keeps the icons in third person view. |

</details>

<details>
<summary><b>Entity Indicator</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Entity Indicator | on | Shows brackets when you aim at a chosen entity. |
| Show All Entities | off | Shows them for every entity. |
| Entities | player | The list of entities that count. |
| Icon | four corner brackets | The picture, with its editors. |

</details>

<details>
<summary><b>Elytra</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Elytra | on | Shows the icon while you wear an elytra. |
| Icon | small elytra | The picture, with its editors. |

</details>

<details>
<summary><b>Rocket Duration</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Rocket Duration | on | Shows how much boost is left. |
| Hide Without Elytra | on | Hides the timer as soon as you take the elytra off. |
| Icon | small rocket | The picture, with its editors. |

</details>

<details>
<summary><b>Hitmarker</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Hitmarker | on | Shows when your arrows hit. |
| Play On Attack | off | Also shows when you hit a player with something other than an arrow. |
| Stop When Animation Ends | on | Hides the marker after one play. Off uses *Duration*. |
| Duration | 15 | Ticks it stays on screen, from 0 to 50. 20 ticks are one second. Only used when *Stop When Animation Ends* is off. |
| Icon | diagonal cross | The picture, with its editors. |

</details>

<details>
<summary><b>Shield Indicator</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Shield Indicator | off | Shows when the player you aim at is blocking. |
| Icon | small shield | The picture, with its editors. |

</details>

<details>
<summary><b>Shield Break</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Shield Break | off | Shows when you disable someone's shield. |
| Stop When Animation Ends | on | Hides it after one play. Off uses *Duration*. |
| Duration | 15 | Ticks it stays on screen, from 0 to 50. Only used when *Stop When Animation Ends* is off. |
| Icon | breaking shield, 5 frames | The picture, with its editors. |

</details>

## Differences from the Fabric mod

- The settings screen has this mod's options only. WalksyLib's own pages for its look, its keys and other mods are not there.
- The glass and blur look of the settings screen is close to the original, not the same. It has no Tab key focus and no narration, and singleplayer does not pause while it is open.
- With the HUD hidden (F1) in first person, the icons are drawn in their plain color without the inverting effect.
- With *Center Crosshair* on, the icons in the HUD editor can sit a tiny bit off from where they are in play.
- The shield indicator only knows about players that the game is drawing. A player who is not drawn counts as not blocking.

## Multiplayer

The entity indicator tells you when you aim at a player, which some servers may not allow. Turn it off there. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Can I use this on servers?**  
The server does not need the mod. The entity indicator tells you when you aim at a player, and some servers may not allow that. Turn off *Entity Indicator* there.

**Why do I see no shield icons?**  
*Shield Indicator* and *Shield Break* start off. Turn them on in the settings.

**Can I keep my settings from Fabric?**  
Yes. Copy `config/crosshairaddons.json` to the same place. The format is the same.

**The hit marker does not show when I use a sword. Why?**  
It starts with arrow hits only. Turn on *Play On Attack* for other hits on players.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-crosshair-addons`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-crosshair-addons/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Crosshair Addons belong to **Walksy**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-crosshair-addons/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/crosshair-addons-public), [source code](https://github.com/Walksy/Crosshair-Addons), MIT
- WalksyLib: by Walksy, [MIT](https://github.com/Walksy/WalksyLib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
