<img src="icon.png" width="96" align="right" alt="">

# Tweakeroo for Horizon

**Many small switches for placing and breaking blocks, seeing better, previews and a free camera.**

A port of the Fabric mod [Tweakeroo](https://modrinth.com/mod/tweakeroo) by **masa and sakura-ryoko** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![The free camera: look around while your character stays](screenshots/freecam.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [0.30.2-h3](https://github.com/ItsTheLemon/horizon-tweakeroo/releases/tag/v0.30.2-h3) | [tweakeroo_port-0.30.2-h3.hmod](https://github.com/ItsTheLemon/horizon-tweakeroo/releases/download/v0.30.2-h3/tweakeroo_port-0.30.2-h3.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [0.30.2-h2](https://github.com/ItsTheLemon/horizon-tweakeroo/releases/tag/v0.30.2-h2) | [tweakeroo_port-0.30.2-h2.hmod](https://github.com/ItsTheLemon/horizon-tweakeroo/releases/download/v0.30.2-h2/tweakeroo_port-0.30.2-h2.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [0.30.2-26.3-h2](https://github.com/ItsTheLemon/horizon-tweakeroo/releases/tag/v0.30.2-26.3-h2) | [tweakeroo_port-0.30.2-26.3-h2.hmod](https://github.com/ItsTheLemon/horizon-tweakeroo/releases/download/v0.30.2-26.3-h2/tweakeroo_port-0.30.2-26.3-h2.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Some things in Minecraft are slow or awkward: placing long rows of blocks, turning a stair the right way, seeing in the dark, or checking what is in a chest. Tweakeroo is a large box of small switches that fix these.

Every tweak starts off. You press X + C, turn on the ones you want, and give them hotkeys if you like. Some tweaks act for you or give you an advantage, so check the rules before you use them on a server.

## Features

- **Better placing.** Fast placement, flexible placement to offset or rotate a block, placement in lines, planes and grids, scaffold placement and more.
- **Breaking limits.** Break only in a plane, line, column, layer or grid, or only certain block types.
- **Free camera.** Fly the camera around while your player stays put. Save camera spots as presets.
- **See better.** Gamma override, clearer water and lava, less darkness, zoom, and invisible entities drawn.
- **Previews.** Look into containers in the world, and preview shulker boxes, bundles and maps in your inventory.
- **Hands and hotbar.** Restock an empty stack, switch tools and weapons, swap tools that are almost broken, swap hotbar rows.
- **Automatic clicks.** Hold or repeat attack and use, or click fast while you hold the button.
- **Disables.** Turn off things such as fog, rain, particles, the boss bar, the scoreboard or block break cooldown. The menu calls this tab *Yeets*.
- **The original's settings file.** Your Tweakeroo config from Fabric works here.

## Getting started

1. Install the mod and join a world.
2. Press **X + C** to open the menu.
3. On the *Tweaks* tab, turn a tweak on.
4. To switch it while you play, give it a key in the same row.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The same place at midnight without and with the gamma tweak](screenshots/gamma.jpg)
*The same place at midnight without and with the gamma tweak*

![The village seen from the free camera](screenshots/camera.jpg)
*The village seen from the free camera*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| openConfigGui | `X + C` | Opens the menu. |
| openCameraPresetEditorGui | `X + P` | Opens the camera presets. |
| flexibleBlockPlacementOffset | `Left Ctrl` | Hold to place beside or behind the block, with flexible placement on. |
| flexibleBlockPlacementRotation | `Left Alt` | Hold to choose the direction, with flexible placement on. |
| inventoryPreview | `Left Alt` | Hold to look into a container, with inventory preview on. |
| areaSelectionOffset | `Left Shift` | Used with the area selector. |
| placementRestrictionModePlane to Layer | `Z + 1` to `Z + 6` | Plane, face, column, line, diagonal, layer. |
| Tweak toggles and zoom | `not set` | Set your own keys in the menu. |

## Commands

| Command | What it does |
| --- | --- |
| `#fc` | Turns the free camera on or off. Typed in chat and not sent to the server. |
| `#fc add <name>` | Saves the camera spot as a preset. |
| `#fc list` / `#fc recall <id>` | Lists presets and goes to one. |
| `#fc help` | Lists the other preset commands. |

## Settings

<details>
<summary><b>Common tweaks. All are off at first. The rest are in the menu (X + C)</b> (21)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| tweakGammaOverride | off | Bright view. *gammaOverrideValue* is 16. |
| tweakFreeCamera | off | Moves the camera without your player. |
| tweakZoom | off | Zooms while you hold its key. *zoomFov* is 30. |
| tweakFlexibleBlockPlacement | off | Offset and rotate blocks while holding the keys. |
| tweakAccurateBlockPlacement | off | A simpler way to choose which way a block faces. |
| tweakFastBlockPlacement | off | Places blocks as you move the crosshair over new ones. |
| tweakPlacementRestriction | off | Keeps placement to a line, plane and so on. |
| tweakFakeSneakPlacement | off | Places against blocks like chests without opening them. |
| tweakFakeSneaking | off | Keeps you from falling off edges at full speed. |
| tweakAfterClicker | off | Right clicks each placed block, for example to set repeaters. |
| tweakHandRestock | off | Refills your hand from your inventory. |
| tweakToolSwitch | off | Picks a good tool for the block you break. |
| tweakSwapAlmostBrokenTools | off | Swaps out a tool before it breaks. |
| tweakAutoSwitchElytra | off | Puts on an elytra when you fall. |
| tweakFastLeftClick | off | Clicks fast while you hold attack. |
| tweakFastRightClick | off | Clicks fast while you hold use. |
| tweakHoldAttack | off | Holds the attack button for you. |
| tweakInventoryPreview | off | Shows what is in the container you look at. |
| tweakShulkerBoxDisplay | off | Shows shulker box contents when you hold Shift over it. |
| tweakPermanentSneak | off | Sneaks all the time. |
| tweakFlySpeed | off | Faster creative and spectator flight, with four presets. |

</details>

## Differences from the Fabric mod

- A used totem of undying is only replaced in singleplayer, not on servers. Horizon's mod registry requires this.
- *tweakSelectiveBlocksRendering* and the *selectiveBlocks* options do nothing.
- *tweakRenderEdgeChunks*, *tweakPlayerListAlwaysVisible* and *tweakSpectatorTeleport* do nothing.
- In the Yeets tab, *disableObserver*, *disableSlimeBlockSlowdown* and *disableVillagerTradeLocking* do nothing.
- *tweakChatBackgroundColor* colors the chat's text box, not the lines behind the messages.
- *tweakBlockReachOverride* and *tweakEntityReachOverride* only add reach in singleplayer. On a server the server's reach stays the limit.
- In the Fixes tab, *macHorizontalScroll* and *ravagerClientBlockBreakFix* do nothing.
- With *clientPlacementValidation* on, a block that cannot stay that way is refused. Other facing directions are not tried.
- If the game saves its options while your inventory is open, the scale from *tweakCustomInventoryScreenScale* may stay.
- Free camera cannot show your hands in third person view.
- Server data through Servux has not been tried with a real Servux server.
- Not every tweak has been tried in a game yet. MaLiLib is built in, so you do not install it.

## Multiplayer

Some tweaks act for you or give you an advantage, and many servers don't allow those. Every tweak starts off. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**How do I open the menu?**  
Press **X + C**.

**Why does nothing change after I install it?**  
All tweaks start off. Turn on what you want in the menu.

**Is it allowed on servers?**  
That is up to the server. Free camera, reach, automatic clicking and placement helpers are often banned.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-tweakeroo`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-tweakeroo/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Tweakeroo belong to **masa and sakura-ryoko**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-tweakeroo/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/tweakeroo), [source code](https://github.com/sakura-ryoko/tweakeroo), LGPL-3.0
- MaLiLib: by masa and sakura-ryoko, [LGPL-3.0](https://github.com/sakura-ryoko/malilib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-malilib](LICENSE-malilib). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
