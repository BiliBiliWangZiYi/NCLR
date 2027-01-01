<img src="icon.png" width="96" align="right" alt="">

# Reacharound for Horizon

**Place blocks past the edge you stand on, like in Bedrock Edition.**

A port of the Fabric mod [Reacharound](https://modrinth.com/mod/reacharound) by **spAnser** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Bridging forward without looking back at the edge](screenshots/bridge.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.4.2-h1](https://github.com/ItsTheLemon/horizon-reacharound/releases/tag/v1.4.2-h1) | [reacharound-1.4.2-h1.hmod](https://github.com/ItsTheLemon/horizon-reacharound/releases/download/v1.4.2-h1/reacharound-1.4.2-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.4.2](https://github.com/ItsTheLemon/horizon-reacharound/releases/tag/v1.4.2) | [reacharound-1.4.2.hmod](https://github.com/ItsTheLemon/horizon-reacharound/releases/download/v1.4.2/reacharound-1.4.2.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.4.2-26.3](https://github.com/ItsTheLemon/horizon-reacharound/releases/tag/v1.4.2-26.3) | [reacharound-1.4.2-26.3.hmod](https://github.com/ItsTheLemon/horizon-reacharound/releases/download/v1.4.2-26.3/reacharound-1.4.2-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

In Java Edition you cannot place a block in front of the one you stand on unless you can see its side. So to build a bridge you sneak, lean over the edge and aim at a thin strip of block. Bedrock Edition lets you stand at the edge and just place the next one.

Reacharound brings that to Java. Walk to the edge, look at the empty space just past it, and an outline shows where the next block will go. Click, step forward and click again. It also works straight down, under the block you stand on, and straight up, on top of a ceiling above you.

## Features

- **Place past the edge.** When your crosshair just misses the edge of a block, the next block goes in front of it. Stand still, look down past the edge and click.
- **Place below and above.** Look down past the edge to put a block under the one you stand on. Look up past a ceiling's edge to put a block on top of it. **Axis** can limit the mod to sideways only or up and down only.
- **Outline in the world.** A see-through box shows the exact spot before you click. You can keep the lines, the filled sides or both, and change colors and line thickness.
- **Marker at the crosshair.** A small text marker around the crosshair can show the same thing, with one shape for sideways and one for up and down. It starts off. Pick one of two styles or type your own.
- **Red when something is in the way.** If a mob or player stands where the block would go, the outline and marker turn red. All four of the red and normal outline colors can be changed.
- **Either hand.** The block in your main hand is used first. If there is none, the off hand is used. You can switch the off hand out.
- **Knows slabs.** Next to a top slab, a new slab goes in the top half as well. Under a top slab, the empty half below it is filled first.
- **Stays out of the way.** It only steps in when you aim at nothing. If your crosshair is on a block, placing works as always.
- **Toggle key.** Bind a key to switch it on and off in the middle of a build. A line in chat says which it is now.

## Getting started

1. Check that the server you play on allows placement helpers.
2. Open **Options > Mods > Reacharound > Config**, turn **Enabled** on and save.
3. Hold a block and walk to the edge of a platform.
4. Look down until your crosshair just passes the edge. A dark outline appears in the gap.
5. Use the item as if you were placing the block. It fills the outline.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The outline shows where the next block goes](screenshots/outline.jpg)
*The outline shows where the next block goes*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Toggle Reacharound | `not set` | Switches the mod on or off and says so in chat. The change is only kept for the next start once you press Save in the settings screen. |

## Settings

<details>
<summary><b>Options</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Enabled | No | Turns the mod on. Nothing happens until you do this. |
| Allow placing with Offhand | Yes | Lets blocks in your off hand be placed this way too. |
| Render 2D | No | Shows the text marker at the crosshair. |
| Render 3D | Yes | Shows the box in the world. |
| Axis | Both | Both, Horizontal (only in front of you) or Vertical (only below and above). With Both, up and down is tried first. |

</details>

<details>
<summary><b>Indicator 2D</b> (7)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Style | Default | The marker's shape: Default uses dashes, Quark uses brackets, Custom uses the two texts below. |
| Custom Vertical Indicator | `\|   \|` | Text for up and down when Style is Custom. |
| Custom Horizontal Indicator | `{   }` | Text for sideways when Style is Custom. |
| Color 2D | `#FFFFFFFF` (white) | The marker's color. The first two digits are how solid it is. |
| Color 2D (Obstructed) | `#FFFF5555` (red) | The marker's color when something is in the way. |
| Offset X | 0.0 | Moves the marker left or right. |
| Offset Y | 0.0 | Moves the marker up or down. |

</details>

<details>
<summary><b>Indicator 3D</b> (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Color 3D Outline | `#AA000000` (black) | Color of the box's lines. |
| Color 3D Solid | `#44000000` (faint black) | Color of the box's sides. |
| Color 3D Outline (Obstructed) | `#AAFF5555` (red) | Line color when something is in the way. |
| Color 3D Solid (Obstructed) | `#44FF5555` (faint red) | Side color when something is in the way. |
| Style | Both | Both, Outline or Solid. |
| Outline Thickness | 4.0 | How thick the lines are, from 0 to 8. At 0 there are no lines. |

</details>

<details>
<summary><b>Animation (for the 2D marker)</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Duration | 5 | How many ticks the marker takes to appear. 20 ticks are one second. |
| Move Interpolation | Quadratic | How the marker widens as it appears: None, Linear, Quadratic or Cubic. |
| Fade Interpolation | Quadratic | How the marker fades in, with the same four choices. |

</details>

## Differences from the Fabric mod

- The original starts turned on. This port starts turned off, because some servers do not allow placement helpers.
- The Config button is in **Options > Mods**, so you need no extra menu mod.
- If the config file cannot be read, the port uses the defaults. The original crashes.
- Whether a click worked is judged by the game's own guess before the server answers. If the server says no, the block goes away again.

## Multiplayer

Placement helpers can be against a server's rules or set off its anticheat. Check the rules first. It is off until you turn it on. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**I installed it and nothing happens. Why?**  
It starts off. Turn on **Enabled** in **Options > Mods > Reacharound > Config**, or bind the toggle key.

**Is it allowed on servers?**  
That is up to each server. Placement helpers can break the rules or set off an anticheat, so check first.

**Can I use my old Fabric config?**  
Yes. Copy `config/reacharound.json` over. If it has `enabled` set to `true`, the mod is on right away.

**Why does the toggle key's change not last?**  
The key only changes the current session. Open the settings screen and press Save to keep it.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-reacharound`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-reacharound/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Reacharound belong to **spAnser**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-reacharound/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/reacharound), [source code](https://github.com/spAnser/reacharound), CC-BY-NC-SA-3.0
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

The core of Reacharound comes from [Quark](https://github.com/VazkiiMods/Quark) by Vazkii. The licence allows no commercial use.

## Licence

CC-BY-NC-SA-3.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
