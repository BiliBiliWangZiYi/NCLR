<img src="icon.png" width="96" align="right" alt="">

# Zoomify for Horizon

**A smooth, adjustable zoom on the C key, with scroll to zoom further.**

A port of the Fabric mod [Zoomify](https://modrinth.com/mod/zoomify) by **isXander** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Hold C to zoom, scroll to zoom further](screenshots/zoom.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [2.17.2-horizon.2](https://github.com/ItsTheLemon/horizon-zoomify/releases/tag/v2.17.2-horizon.2) | [zoomify_port-2.17.2-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-zoomify/releases/download/v2.17.2-horizon.2/zoomify_port-2.17.2-horizon.2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [2.17.2-horizon.1](https://github.com/ItsTheLemon/horizon-zoomify/releases/tag/v2.17.2-horizon.1) | [zoomify_port-2.17.2-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-zoomify/releases/download/v2.17.2-horizon.1/zoomify_port-2.17.2-horizon.1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [2.17.2-26.3-horizon.1](https://github.com/ItsTheLemon/horizon-zoomify/releases/tag/v2.17.2-26.3-horizon.1) | [zoomify_port-2.17.2-26.3-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-zoomify/releases/download/v2.17.2-26.3-horizon.1/zoomify_port-2.17.2-26.3-horizon.1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Vanilla has no zoom without a spyglass. To read a far sign or check a distant build, you have to walk there.

Zoomify gives you a zoom key. Hold C and the view moves in smoothly. Scroll to go further in or back out. Let go and you are back. You can change the speed, the curve, the feel of the mouse and how it works with the spyglass.

## Features

- **Hold to zoom.** Hold C to zoom 4 times. It can also be a toggle.
- **Scroll zoom.** Turn the mouse wheel while zoomed to zoom more or less, in 10 steps each way.
- **Smooth transitions.** Choose from 14 curves and set the time for zooming in and out.
- **Easy aiming.** Mouse sensitivity and view bobbing are reduced while zoomed. A cinematic camera glide is optional.
- **Second zoom.** F6 switches on a separate, slow zoom that hides the HUD. Useful for screenshots and videos.
- **Spyglass rules.** Combine the zoom with the spyglass, replace it, or only zoom while you hold or carry one. Set when the overlay shows and the sound plays.
- **Presets.** Make it feel like the default, OptiFine or OK Zoomer.
- **The original's settings file.** `config/zoomify.json` from Fabric works.

## Getting started

1. Install the mod and join a world.
2. Hold **C** to zoom.
3. Scroll while you hold it.
4. Type `/zoomify` to change the settings.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Zoomed in on the village](screenshots/zoomed.jpg)
*Zoomed in on the village*

![The same view without zoom](screenshots/before.jpg)
*The same view without zoom*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Zoom (Hold) | `C` | Zooms while held. Becomes a toggle if you set Zoom Key Behavior to Toggle. |
| Secondary Zoom | `F6` | Turns the second zoom on or off. |

## Commands

| Command | What it does |
| --- | --- |
| `/zoomify` | Opens the settings. |

## Settings

<details>
<summary><b>Behavior</b> (14)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Initial Zoom | 4 | Zoom level when you press the key. |
| Zoom In Time | 1 second | How long zooming in takes. |
| Zoom Out Time | 0.5 seconds | How long zooming out takes. |
| Zoom In Transition | Ease Out Exponential | Curve for zooming in. |
| Zoom Out Transition | Ease Out Exponential | Curve for zooming out. |
| Affect Hand FOV | Yes | Your hand zooms along with the view. |
| Enable Scroll Zoom | Yes | Zoom with the wheel. |
| Scroll Step Count | 10 | Steps in each direction. |
| Zoom Per Step | 150% | How much each step changes. |
| Scroll Zoom Smoothness | 70% | How soft scrolling feels. |
| Remember Zoom Steps | No | Keeps the scroll level for next time. |
| Zoom Behavior | Combine | How it works with the spyglass. |
| Overlay Visibility | Holding | When the spyglass overlay shows. |
| Sound Behavior | Match Overlay | When spyglass sounds play. |

</details>

<details>
<summary><b>Controls</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Zoom Key Behavior | Hold | Hold or Toggle. |
| Relative Sensitivity | 100% | Slows the mouse to match the zoom. |
| Relative View Bobbing | Yes | Less shaking while zoomed. |
| Cinematic Camera | 0% | How much the camera glides. |

</details>

<details>
<summary><b>Secondary Zoom</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Zoom Amount | 4 | How far the second zoom goes. |
| Zoom In Time | 10 seconds | Slow zoom in. |
| Zoom Out Time | 1 second | Zoom out. |
| Hide HUD On Zoom | Yes | Like pressing F1. |

</details>

## Differences from the Fabric mod

- *Keybind Scrolling* is in the settings but does nothing. Scroll zoom uses the mouse wheel. The Java mod does not register these keys either.
- There is no Controlify support.
- The spyglass rules are not applied while you spectate another player.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**The zoom key does nothing. Why?**  
Another action may use C. Open `/zoomify`, go to Misc and press **Unbind** next to Unbind Conflicting Keybind.

**Do I need a spyglass?**  
No. Only if you choose a spyglass rule that asks for one.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-zoomify`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-zoomify/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Zoomify belong to **isXander**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-zoomify/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/zoomify), [source code](https://github.com/isXander/Zoomify), LGPL-3.0-or-later
- YetAnotherConfigLib: by isXander, [LGPL-3.0](https://github.com/isXander/YetAnotherConfigLib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0-or-later, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-yacl](LICENSE-yacl). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
