<img src="icon.png" width="96" align="right" alt="">

# BactroMod for Horizon

**Small visual fixes: lower fire and shield, no pumpkin blur, item size, brightness and fog switches.**

A port of the Fabric mod [BactroMod](https://modrinth.com/mod/bactromod) by **Bactrosaurus** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Shield, fire and pumpkin without and with the mod](screenshots/compare.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [4.2.0-h1](https://github.com/ItsTheLemon/horizon-bactromod/releases/tag/v4.2.0-h1) | [bactromod-4.2.0-h1.hmod](https://github.com/ItsTheLemon/horizon-bactromod/releases/download/v4.2.0-h1/bactromod-4.2.0-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [4.2.0](https://github.com/ItsTheLemon/horizon-bactromod/releases/tag/v4.2.0) | [bactromod-4.2.0.hmod](https://github.com/ItsTheLemon/horizon-bactromod/releases/download/v4.2.0/bactromod-4.2.0.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [4.2.0-26.3](https://github.com/ItsTheLemon/horizon-bactromod/releases/tag/v4.2.0-26.3) | [bactromod-4.2.0-26.3.hmod](https://github.com/ItsTheLemon/horizon-bactromod/releases/download/v4.2.0-26.3/bactromod-4.2.0-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Some parts of the game cover more of your view than they need to. Fire fills the lower half of the screen, a raised shield hides what is in front of you, and a carved pumpkin blocks nearly everything. Each one is small, but they get in the way at bad moments.

BactroMod collects fixes for these in one settings screen. Fire and shield sit lower, the pumpkin overlay is gone, and you can read a map in a moving boat. You can also shrink items in your hand, brighten the world and switch off six kinds of fog. Brightness and fog stay normal until you change them.

## Features

- **Lower fire.** The flames on your screen sit lower when you burn, so you can see where to run. Set your own height or go back to normal with 0.
- **Lower shield.** Your shield covers less of the view in first person. Its height can be set too.
- **No pumpkin overlay.** Wear a carved pumpkin and still see the whole screen. Turn the option on to get the overlay back.
- **Brightness boost.** Makes dark places brighter, in steps from 1 to 15. It starts at 1, which is the normal light.
- **Fog switches.** Turn off the fog from Blindness, Darkness, lava, powder snow, water or distance, each on its own. All fog is shown at first.
- **Map in a boat.** The game lowers your hands while you row. This keeps a map up so you can read it on the way.
- **Shield fix for riptide.** A shield in your off hand stays where it belongs while you spin with a riptide trident.
- **Item Scaling.** Make single items smaller in your hand, from 1 to 100 percent. Search for an item by name or id. Only the first person view changes.
- **Night Vision switch.** Turn off the brightening from Night Vision while the effect itself stays on. Conduit power is not changed.
- **F3+F4 without permission.** The game mode switcher opens even if you are not an operator. The server still decides if your mode really changes.

## Getting started

1. Install it and join a world. The lower fire and shield and the hidden pumpkin overlay work right away.
2. Open **Options > Mods > BactroMod > Config**.
3. Move a slider or press a switch. Each change is used and saved at once.
4. Press **Item Scaling** to make single items smaller in your hand.
5. Before you raise the brightness or hide fog on a server, check its rules.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Standing in fire without and with the mod](screenshots/compare.jpg)
*Standing in fire without and with the mod*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Settings

<details>
<summary><b>BactroMod Settings</b> (14)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Brightness Boost | 1 | Extra light, from 1 to 15. 1 is normal and 15 is fully bright. The first steps change only a little. |
| Pumpkin Overlay | OFF | Shows the overlay of a carved pumpkin. |
| Fire Height | -30 | Height of the flames on your screen, from -100 to 100. Lower numbers move them down. 0 is normal. |
| Shield Height | -20 | Height of your shield in first person, from -100 to 100. 0 is normal. |
| Blindness Fog | ON | Shows the fog of the Blindness effect. |
| Darkness Fog | ON | Shows the fog of the Darkness effect. |
| Lava Fog | ON | Shows the fog inside lava. |
| Powder Snow Fog | ON | Shows the fog inside powder snow. |
| Water Fog | ON | Shows the fog under water. |
| Atmospheric Fog | ON | Shows the fog in the distance. |
| Show Map in Boat | ON | Keeps a map in view while the boat moves. |
| Riptide Shield Position | ON | Keeps an off hand shield in place while you spin with a riptide trident. |
| Night Vision | ON | Shows the extra light of the Night Vision effect. |
| F3+F4 Without Permission | ON | Opens the game mode switcher without operator rights. |

</details>

<details>
<summary><b>Item Scaling (own screen)</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Each item | 100 | Size of that item in your hand in percent, from 1 to 100. Items can only get smaller. |

</details>

## Differences from the Fabric mod

- The original starts with brightness at 15 and all six kinds of fog off. This port starts with the normal brightness and fog, because some servers don't allow that.
- The settings open from **Options > Mods**, so you need no extra menu mod.
- The config file has the same name and options as the Fabric mod: `config/bactromod.json`.

## Multiplayer

More brightness and less fog can be against a server's rules. Check them first. Both are off until you turn them on. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Is it allowed on servers?**  
More brightness and less fog can be against a server's rules, so check them first. Both are off until you turn them on.

**Can I use my Fabric config?**  
Yes, copy `config/bactromod.json` over. If that file has brightness at 15 or fog switched off, those come along and are on right away.

**Does F3+F4 let me change to Creative on any server?**  
No. It only opens the switcher. The server refuses the change if you have no permission.

**Can I make items bigger?**  
No. 100 percent is the largest size.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-bactromod`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-bactromod/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of BactroMod belong to **Bactrosaurus**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-bactromod/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/bactromod), [source code](https://github.com/Bactrosaurus/bactromod), LGPL-3.0-or-later
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0-or-later, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
