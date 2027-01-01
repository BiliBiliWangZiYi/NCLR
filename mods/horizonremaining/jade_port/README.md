<img src="icon.png" width="96" align="right" alt="">

# Jade for Horizon

**Shows what you are looking at, with details such as health, crop growth and container contents.**

A port of the Fabric mod [Jade](https://modrinth.com/mod/jade) by **Snownee** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Look at something and the box on top tells you about it](screenshots/look.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [26.3.5-h2](https://github.com/ItsTheLemon/horizon-jade/releases/tag/v26.3.5-h2) | [jade_port-26.3.5-h2.hmod](https://github.com/ItsTheLemon/horizon-jade/releases/download/v26.3.5-h2/jade_port-26.3.5-h2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [26.3.5-h1](https://github.com/ItsTheLemon/horizon-jade/releases/tag/v26.3.5-h1) | [jade_port-26.3.5-h1.hmod](https://github.com/ItsTheLemon/horizon-jade/releases/download/v26.3.5-h1/jade_port-26.3.5-h1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [26.3.5-26.3-h1](https://github.com/ItsTheLemon/horizon-jade/releases/tag/v26.3.5-26.3-h1) | [jade_port-26.3.5-26.3-h1.hmod](https://github.com/ItsTheLemon/horizon-jade/releases/download/v26.3.5-26.3-h1/jade_port-26.3.5-26.3-h1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

You look at a block or a mob and want to know what it is, which tool breaks it or how far a crop has grown. Jade shows that in a small box at the top of the screen.

It names the block or mob and the mod it comes from, and adds details such as health, growth and contents.

## Features

- **What you look at.** Name, icon and mod of blocks, entities and fluids.
- **Tool and breaking.** Shows which tool you need and how far the breaking is.
- **Mobs.** Health, armor, effects, horse stats, owners, growing and breeding times.
- **Blocks.** Crop growth, furnace and brewing progress, redstone power, beehives, container contents and more.
- **Your own look.** Themes, position, size, opacity and icon placement.
- **Plugin settings.** Turn single lines on or off.
- **Profiles.** Keep up to four setups and switch between them.
- **Mod name on items.** Item tooltips show which mod an item is from.

## Getting started

1. Install the mod and join a world.
2. Look at any block or mob.
3. Press **Numpad 0** to open the settings.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![What a chest holds](screenshots/chest.jpg)
*What a chest holds*

![A furnace and what is in it](screenshots/furnace.jpg)
*A furnace and what is in it*

![A horse with its health, jump and speed](screenshots/horse.jpg)
*A horse with its health, jump and speed*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Open Config | `Numpad 0` | Opens the settings. |
| Show Overlay | `Numpad 1` | Shows or hides the box. |
| Toggle Fluid | `Numpad 2` | Turns fluid info on or off. |
| Narrate Target | `Numpad 5` | Reads the target aloud. |
| Show Details | `Left Shift` | Hold it to see more. |
| Use Profile #0 to #3 | `not set` | Switches profiles, if profiles are on. |

## Commands

| Command | What it does |
| --- | --- |
| `/jadec config` | Opens the settings. |
| `/jadec pin` | Pins the current box so you can read it. |
| `/jadec use_profile <0-3>` | Switches profile. |
| `/jadec handlers` | Writes the list of info providers to a file. |
| `/jadec generate_server_overrides` | Writes an override file for servers. |
| `/jade show <players>` / `/jade hide <players>` | Shows or hides the box for players. Needs Jade on the server. |

## Settings

<details>
<summary><b>General</b> (10)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Display Tooltip | on | Shows the box. |
| Display Blocks | on | Info about blocks. |
| Display Entities | on | Info about entities. |
| Display Bosses | on | Info about bosses. |
| Display Mode | Toggle | Toggle, Hold or Lite. |
| Display Fluids | Any | Any, None or Fallback. |
| Mod Name on Item Tooltip | on | Adds the mod name to item tooltips. |
| Boss Bar Overlap | Push Down Tooltip | What to do when a boss bar is in the way. |
| Hide from Player List | on | Hides the box while the player list is open. |
| Hide from GUIs | on | Hides the box while a screen is open. |

</details>

<details>
<summary><b>Appearance</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Theme | Dark | The style of the box. |
| Display Scale | 1.0 | From 0.2 to 2.0. |
| Background Opacity | 0.7 | From 0 to 1. |
| Icon Position | Top | Top, Centered, In-line or Hide. |
| Overlay Animation | on | Animates the box. |

</details>

<details>
<summary><b>More options are in the game (Numpad 0), including accessibility and plugin settings</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Perspective Mode | From Camera | Look from the camera or from your eyes. |
| Extended Reach | 0 | Extra distance, up to 20. |

</details>

## Differences from the Fabric mod

- On servers without Jade, information that only the server knows, such as container contents, is missing.
- A Fabric server with Jade does not send this information to this port.
- *Show Recipes* and *Show Uses* do nothing, because there is no recipe viewer it can open.
- Add-ons made for Jade on Fabric do not work.
- Fluids are drawn as a flat color, not with their texture.
- The file name printed after making server overrides cannot be clicked.
- Narration, copying text and looking up player names online have not been tried.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**I have no number pad. How do I open the settings?**  
Use **Options > Mods > Jade > Config** or type `/jadec config`.

**Why can I not see what is in a chest on a server?**  
The server has to send that, and it needs Jade on Horizon for it.

**Can I move the box?**  
Yes. Use *Overlay Position* and then *Adjust* in the settings.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-jade`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-jade/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Jade belong to **Snownee**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-jade/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/jade), [source code](https://github.com/Snownee/Jade), CC-BY-NC-SA-4.0
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

The original's licence, CC BY-NC-SA 4.0, does not allow commercial use, so neither does this port.

## Licence

CC-BY-NC-SA-4.0, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
