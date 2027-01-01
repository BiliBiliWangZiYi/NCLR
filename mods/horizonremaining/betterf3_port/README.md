<img src="icon.png" width="96" align="right" alt="">

# BetterF3 for Horizon

**Turns the F3 screen into tidy, color coded modules that you can arrange yourself.**

A port of the Fabric mod [BetterF3](https://modrinth.com/mod/betterf3) by **cominixo and TreyRuffy** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Pressing F3 without and with the mod](screenshots/compare.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [20.0.0-horizon.3](https://github.com/ItsTheLemon/horizon-betterf3/releases/tag/v20.0.0-horizon.3) | [betterf3_port-20.0.0-horizon.3.hmod](https://github.com/ItsTheLemon/horizon-betterf3/releases/download/v20.0.0-horizon.3/betterf3_port-20.0.0-horizon.3.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [20.0.0-horizon.2](https://github.com/ItsTheLemon/horizon-betterf3/releases/tag/v20.0.0-horizon.2) | [betterf3_port-20.0.0-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-betterf3/releases/download/v20.0.0-horizon.2/betterf3_port-20.0.0-horizon.2.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [20.0.0-26.3-horizon.2](https://github.com/ItsTheLemon/horizon-betterf3/releases/tag/v20.0.0-26.3-horizon.2) | [betterf3_port-20.0.0-26.3-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-betterf3/releases/download/v20.0.0-26.3-horizon.2/betterf3_port-20.0.0-26.3-horizon.2.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

The F3 screen is a wall of white text. The line you want is somewhere in it, and the crosshair, boss bar and scoreboard get in the way.

BetterF3 sorts it into blocks such as Coordinates, Location, Entities and System, with colored names and values and a soft background behind each line. It slides in when you press F3. You decide which blocks show, in which order and in which colors.

## Features

- **Color coded modules.** Two columns of modules: Minecraft, FPS, Graphics, Server, Coordinates, Chunks, Location, Entities, Sounds, Help, Targeted, System and more. Each line has a background.
- **Your own layout.** Press F3 + M to move modules up or down, delete them, add new ones or add a separator.
- **Your own colors.** Change the name and value color of each module. Coordinates, FPS, chunks and help have extra colors. Single lines can be turned off.
- **Slide animation.** The text slides in and out. You can change the speed or turn it off.
- **Clear view.** The boss bar and the sidebar are hidden while F3 is open. You can also hide the debug crosshair.
- **Render distance keys.** F3 + F changes your render distance, F3 + Ctrl + F the simulation distance. Hold Shift to go down.
- **Start with F3 open.** You can have the screen open when you join a world, with the TPS or ping chart if you like.
- **The original's settings file.** `config/betterf3.json` from Fabric is read and written.

## Getting started

1. Install the mod and join a world.
2. Press **F3**.
3. Press **F3 + M** to open the menus. Choose Left Modules, Right Modules or General Settings.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![F3 with BetterF3: colored and sorted](screenshots/f3.jpg)
*F3 with BetterF3: colored and sorted*

![Choose what the left column shows](screenshots/modules.jpg)
*Choose what the left column shows*

![The menu on F3 + M](screenshots/menu.jpg)
*The menu on F3 + M*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| BetterF3 Options | `F3 + M` | Opens the menus. |
| Cycle render distance | `F3 + F` | One step up. Hold Shift to go down. |
| Cycle simulation distance | `F3 + Ctrl + F` | One step up. Hold Shift to go down. |

## Settings

<details>
<summary><b>General</b> (13)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Disable Mod | No | Brings back the normal F3 screen. |
| Auto Start | No | Opens F3 when you join a world. |
| Space Modules | No | Adds an empty line after each module. |
| Shadow Text | Yes | Draws text with a shadow. |
| Enable Animations | Yes | Slides the screen in and out. |
| Animation Speed | 1.0 | From 1.0 to 3.0. |
| Font Scale | 1.0 | From 0.1 to 2.0. |
| Background Color | #6F505050 | Color behind each line, with transparency. |
| Hide the Debug Crosshair | No | Hides the colored crosshair while F3 is open. |
| Hide Sidebar | Yes | Hides the scoreboard while F3 is open. |
| Hide Bossbar | Yes | Hides boss bars while F3 is open. |
| Always Enable the TPS Graph | No | Shows the TPS chart with F3. Not together with the ping graph. |
| Always Enable the Ping Graph | No | Shows the ping chart with F3. |

</details>

<details>
<summary><b>Edit Module</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Enable Module | Yes | Shows or hides the whole module. |
| Name Color | per module | Color of the line names. |
| Value Color | per module | Color of the values. |
| Time Format | HH:mm:ss | For the clock in the System module. |
| Memory Color Toggle | Yes | Colors the memory value by how full it is. |

</details>

## Differences from the Fabric mod

- There is no Java Version line, because Horizon does not run on Java.
- *Always Enable the Profiler* is in the settings but does nothing, because Horizon has no profiler pie chart.
- *Performance Optimizations* is saved but changes nothing here.
- Memory numbers are measured for the whole game process, so they do not match Java's numbers. *Available Buffers* always shows 0.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**How do I get the normal F3 screen back?**  
Turn on **Disable Mod** under F3 + M > General Settings.

**Can I change the settings without F3?**  
Yes. Open **Options > Mods > BetterF3 > Config**.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-betterf3`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-betterf3/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of BetterF3 belong to **cominixo and TreyRuffy**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-betterf3/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/betterf3), [source code](https://github.com/TreyRuffy/BetterF3), MIT
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
