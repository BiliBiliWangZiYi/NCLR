<img src="icon.png" width="96" align="right" alt="">

# Armor Poser for Horizon

**Pose armor stands from a screen: arms, legs, rotation, size, presets and more.**

A port of the Fabric mod [Armor Poser](https://modrinth.com/mod/armor-poser) by **Mrbysco** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Pose an armor stand with numbers, or pick a ready pose](screenshots/pose.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [16.0.2-horizon.2](https://github.com/ItsTheLemon/horizon-armor-poser/releases/tag/v16.0.2-horizon.2) | [armorposer-16.0.2-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-armor-poser/releases/download/v16.0.2-horizon.2/armorposer-16.0.2-horizon.2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [16.0.2-horizon.1](https://github.com/ItsTheLemon/horizon-armor-poser/releases/tag/v16.0.2-horizon.1) | [armorposer-16.0.2-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-armor-poser/releases/download/v16.0.2-horizon.1/armorposer-16.0.2-horizon.1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [16.0.2-26.3-horizon.1](https://github.com/ItsTheLemon/horizon-armor-poser/releases/tag/v16.0.2-26.3-horizon.1) | [armorposer-16.0.2-26.3-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-armor-poser/releases/download/v16.0.2-26.3-horizon.1/armorposer-16.0.2-26.3-horizon.1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Armor stands in Java Edition only stand straight, with no arms. To pose one you need long commands and a lot of trial and error. So most stands in most builds look the same.

Armor Poser gives every armor stand its own screen. Sneak, right-click a stand, and set the angle of each arm and leg while you watch it move. Pick one of 24 ready poses or save your own. You can turn, resize and move the stand, hide it, and line up the item it holds so that it lies flat on a table.

## Features

- **Pose every part.** Head, body, arms and legs each have X, Y and Z angles. Type a number, or click a field and scroll. Hold Shift to scroll in steps of 10.
- **Switches.** Turn **Invisible**, **Base Plate**, **Gravity**, **Show Arms**, **Small** and **Name Visible** on or off for each stand.
- **Turn, resize and move.** Change the rotation and scale, and move the stand by small amounts. Moving it up or down needs gravity off.
- **24 ready poses.** Walking, Sitting, Salute, Facepalm and more, plus Random. Search and sort them, then press **Apply**.
- **Your own poses.** **Save** keeps a pose under a name you choose. You can include the position offset and the switches. Saved poses work in all your worlds.
- **Copy, paste and mirror.** Copy a pose from one stand and paste it on another. Mirror the whole pose, only the arms or only the legs.
- **Swap and align items.** Swap what the main hand holds with the off hand or the head. Align buttons place a held block, item or tool so that it looks like it stands or lies on the surface.
- **Rename and lock.** Type a name at the top of the screen for 1 level, or for free in Creative. **Lock Interaction** protects the stand from damage, and its items can't be taken until you unlock it.
- **Find stands nearby.** **List in range** shows visible and invisible stands within 1 to 30 blocks. **Locate** turns you to a stand and outlines it for a few seconds. **Modify** opens its screen. The game's F3 debug options also get an entry, `armorposer:show_armor_stands`, that outlines every stand.
- **Groups.** Put stands into one of eight colored groups or into groups you name. Then change the pose of all members nearby at once.
- **Limits for servers.** Server owners can keep single features for operators, allow named players, and set the smallest and largest scale.
- **Names that do things.** An option for servers and worlds. Place an armor stand item named `arms`, `baseless`, `small`, `levitation` or `locked`, and the stand starts that way. It starts off.

## Getting started

1. Place an armor stand.
2. Sneak and right-click the stand. The screen opens.
3. Turn on **Show Arms**, then press **Poses**, choose one and press **Apply**.
4. Click an angle field and scroll to change it. The stand moves as you do.
5. Press **Done** to keep the pose, or **Cancel** to put the stand back as it was.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Every angle has its own field](screenshots/menu.jpg)
*Every angle has its own field*

![The list of ready poses](screenshots/poses.jpg)
*The list of ready poses*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Open the screen | `Sneak + right-click` on an armor stand | Not a key you can change. |
| Change a number | `Scroll` on a clicked field | Changes the angle by 1, or by 10 with Shift. Scale changes by 0.1 and position by 0.01. |
| Next angle field | `Tab` | Goes to the next angle field. Shift + Tab goes back. |
| Remove a saved pose | `Delete` | In the pose list, with one of your own poses selected. The game asks first. |

## Settings

<details>
<summary><b>General</b> (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Enable GUI | ON | Lets the armor stand screen open. |
| Enable Name Tags | ON | A named name tag used on a stand names it and shows the name. |
| Allow Scrolling | ON | Lets you change numbers with the mouse wheel. |
| Name Based Features | OFF | Lets the name of an armor stand item set how it is placed. |
| Minimum Scale | 0.0625 | The smallest scale a stand can have. |
| Maximum Scale | 10.0 | The largest scale a stand can have. It can go up to 16. |

</details>

<details>
<summary><b>Restrictions</b> (11)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Restrict Invisible To OP | OFF | Only operators can change Invisible. |
| Restrict Base Plate To OP | OFF | Only operators can change Base Plate. |
| Restrict Gravity To OP | OFF | Only operators can change Gravity. |
| Restrict Show Arms To OP | OFF | Only operators can change Show Arms. |
| Restrict Small To OP | OFF | Only operators can change Small. |
| Restrict Name Visible To OP | OFF | Only operators can change Name Visible. |
| Restrict Rotation To OP | OFF | Only operators can turn stands. |
| Restrict Align To OP | OFF | Only operators can use the align buttons. |
| Restrict Position To OP | OFF | Only operators can move stands. |
| Restrict Resize To OP | OFF | Only operators can change the scale. |
| Restrict Whitelist | empty | Players who may use restricted features. Write a name for all of them, or a name and a feature, such as `Steve,resize`. |

</details>

<details>
<summary><b>Client</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Direct Nametag Only | OFF | Shows a stand's name only when you look right at it. |
| Nametag Render Distance | 0 | How far away names of stands are visible, up to 64 blocks. 0 keeps the game's own distance. |

</details>

## Differences from the Fabric mod

- In multiplayer the server decides if stands can be edited. It needs the mod as well.
- The pose list can't be moved through with the arrow keys.
- The config files have the same names and options as the Fabric mod: `config/armorposer-common.toml` and `config/armorposer-client.toml`.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Does it work on any server?**  
No. The server needs the mod too. In single player it works right away.

**Why can't I change the Y position?**  
The stand has gravity. Turn **Gravity** off first.

**How do I get back to a stand I made invisible?**  
Open any armor stand and press the light bulb at the top left (**List in range**). Invisible stands have their own list. Press **Locate** or **Modify**.

**Where are my saved poses?**  
In `config/armorposer/User_poses.json`. Copy that file to take them with you.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-armor-poser`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-armor-poser/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Armor Poser belong to **Mrbysco**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-armor-poser/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/armor-poser), [source code](https://github.com/Mrbysco/Armor-Poser), MIT
- Puzzles Lib and Forge Config API Port: by Fuzss, [MPL-2.0](https://github.com/Fuzss/puzzleslib), ported along with it
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth), [LICENSE-configscreen](LICENSE-configscreen), [LICENSE-forge.md](LICENSE-forge.md), [LICENSE-night-config.md](LICENSE-night-config.md). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
