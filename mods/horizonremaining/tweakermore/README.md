<img src="icon.png" width="96" align="right" alt="">

# TweakerMore for Horizon

**A big box of tweaks: container helpers, info overlays, render switches and small fixes, each with its own hotkey.**

A port of the Fabric mod [TweakerMore](https://modrinth.com/mod/tweakermore) by **Fallen_Breath** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Signal strength, crop growth and contents, right on the blocks](screenshots/info.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [3.34.0-h3](https://github.com/ItsTheLemon/horizon-tweakermore/releases/tag/v3.34.0-h3) | [tweakermore-3.34.0-h3.hmod](https://github.com/ItsTheLemon/horizon-tweakermore/releases/download/v3.34.0-h3/tweakermore-3.34.0-h3.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [3.34.0-h2](https://github.com/ItsTheLemon/horizon-tweakermore/releases/tag/v3.34.0-h2) | [tweakermore-3.34.0-h2.hmod](https://github.com/ItsTheLemon/horizon-tweakermore/releases/download/v3.34.0-h2/tweakermore-3.34.0-h2.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [3.34.0-26.3-h2](https://github.com/ItsTheLemon/horizon-tweakermore/releases/tag/v3.34.0-26.3-h2) | [tweakermore-3.34.0-26.3-h2.hmod](https://github.com/ItsTheLemon/horizon-tweakermore/releases/download/v3.34.0-26.3-h2/tweakermore-3.34.0-26.3-h2.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Technical players keep running into small things the normal game does not tell you or does not let you change. How long until this hopper moves again? What is in that shulker box? Why does the fog hide my build? TweakerMore collects answers to many of these in one mod.

It is a long list of switches. After you install it, nothing changes until you turn something on. Then you may see a number float over a hopper, a small icon on each shulker box, or a storage room without beacon beams. Most switches can have their own hotkey, so you can flip them while you play.

## Features

- **Info views.** Floating text over blocks. It shows hopper cooldown, comparator signal, beacon effects, command block content, structure block names, growth chances of crops and copper, and the update order of redstone dust. Each view has its own switch, and you choose if it shows for the block you point at, in a cone, or all around you.
- **Explosion warning.** *infoViewRespawnBlockExplosion* shows the damage a bed or respawn anchor would do in the wrong dimension, and the health you would have left.
- **Shulker box hints.** Shows on the icon of a shulker box which item is inside and how full it is. The tooltip can also list enchantments, potion effects and the fill level.
- **Container helpers.** When you open a container, the mod can empty it, fill it with the item you carry most of, or put back items it already has inside, and then close it. A hint on the screen tells you which helpers are on.
- **Works with Litematica.** Picks the right block before you place it, refuses blocks that do not match the schematic, and takes missing materials out of a chest you open.
- **Piston order.** With *pistorder* on, right click a piston with an empty hand. Numbers show in which order it moves blocks. P clears them.
- **Render switches.** Turn off beacon beams, fog under water, dark sky, redstone particles, the vignette, the hurt tilt, entity models and more. You can also remove the distance limit for block entities and entities.
- **Your own sky and view.** Set a fixed time of day, weather or field of view, for your screen only. *fakeNightVision* makes everything bright.
- **Signs.** Adds cancel and clear buttons to the sign screen, lets you paste several lines, and copies the text of a sign you look at. You can also ask for a held key before an old sign opens.
- **Size of the HUD.** Scale the boss bar, scoreboard, player list and F3 text. Raise the chat height and keep more chat and command history.
- **Safe AFK.** *safeAfk* leaves the server when you take damage and your health is low.
- **Small helpers.** Auto respawn, a limit on how fast you use firework rockets, creative pick block with block state, a shorter break delay in creative, copy an item as a `/give` command, and more.

## Getting started

1. Put the mod in your mods folder and start the game.
2. Join a world and press **K + C**. The settings open.
3. Search for *infoView* and turn on *infoView* and *infoViewHopper*.
4. Look at a working hopper. Its cooldown floats above it.
5. To use an option while you play, set a hotkey next to its switch.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Numbers on crops, comparator and hopper](screenshots/containers.jpg)
*Numbers on crops, comparator and hopper*

![Shulker boxes show what they hold](screenshots/inv.jpg)
*Shulker boxes show what they hold*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| openTweakerMoreConfigGui | `K + C` | Opens the settings. |
| infoViewRenderingKey | `Right Alt` | Hold it to see the info views that are set to *View hotkey held*. |
| pistorderClearDisplay | `P` | Removes the piston numbers. |
| copyItemDataToClipBoard | `F3 + I` | Copies the item under the mouse as a `/give` command. Turn on its switch first. |
| creativePickBlockWithState | `Left Alt` | Hold it with middle click in creative to keep the block's state. Turn on its switch first. |
| signEditingRequireHotkey | `Left Alt` | Hold it to edit a sign that is already placed. Turn on its switch first. |
| copySignTextToClipBoard | `not set` | Copies the text of the sign you look at. |
| refreshInventory | `not set` | Asks the server to send your inventory again. |
| windowSizeApply | `not set` | Sets the game window to your chosen size. |
| Hotkeys of the switches | `not set` | Most switches have their own hotkey field in the settings. |

## Commands

| Command | What it does |
| --- | --- |
| `/stp <target>` | Teleports you to an entity in spectator mode. Turn on *spectatorTeleportCommand* first. You can change the name. |
| `/fctp <x> <y> <z>` or `/fctp <target>` | Moves Tweakeroo's free camera. Needs Tweakeroo, and *freecamTeleportCommand* must be on. You can change the name. |

## Settings

<details>
<summary><b>Features: info views</b> (10)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| infoView | off | The main switch. No info view works without it. |
| infoViewHopper | off | Shows the cooldown of hoppers. |
| infoViewComparator | off | Shows the signal strength of comparators. |
| infoViewBeacon | off | Shows the effects of beacons. |
| infoViewCommandBlock | off | Shows the command and output of command blocks while you hold the view key. |
| infoViewGrowthSpeed | off | Shows growth chances of crops and how fast copper ages. |
| infoViewRedstoneDustUpdateOrder | off | Shows in which order redstone dust updates blocks, while you hold the view key. |
| infoViewRespawnBlockExplosion | off | Shows the damage of beds and respawn anchors that would explode. |
| infoViewTargetDistance | 8.0 | How far the info views reach, from 4 to 32 blocks. |
| infoViewBeamAngle | 40.0 | How wide the cone of the *Beam* setting is, in degrees. |

</details>

<details>
<summary><b>Features: shulker boxes, containers and helpers</b> (11)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| shulkerBoxItemContentHint | off | Shows the content on the icon of a shulker box. |
| shulkerBoxTooltipFillLevelHint | off | Shows how full a shulker box is in its tooltip. |
| shulkerBoxTooltipEnchantmentHint | off | Lists the enchantments of the items inside. |
| autoCleanContainer | off | Drops everything out of a container you open, then closes it. |
| autoFillContainer | off | Fills a container you open with the item you carry most of, then closes it. |
| autoPutBackExistedItem | off | Puts items back that the container already has inside. |
| containerProcessorHint | off | Shows on the screen which container helpers are on. |
| pistorder | off | Shows the order in which a piston moves blocks. |
| autoRespawn | off | Respawns for you when you die. |
| safeAfk | off | Leaves the server when you are hurt and low on health. |
| safeAfkHealthThreshold | 10.0 | The health below which *safeAfk* leaves. 2 points are one heart. |

</details>

<details>
<summary><b>Features: with Litematica</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| schematicProPlace | off | Turns on both options below at once. |
| autoPickSchematicBlock | off | Takes the schematic's block into your hand before you place it. |
| schematicBlockPlacementRestriction | off | Refuses blocks that do not match the schematic. |
| autoCollectMaterialListItem | off | Takes missing items of the material list out of a container you open. |

</details>

<details>
<summary><b>MC Tweaks</b> (11)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| disableBeaconBeamRendering | off | Hides beacon beams. |
| disableCameraSubmersionFog | off | Removes the fog in water, lava and powder snow. |
| disableRedstoneParticle | off | Hides redstone particles. |
| disableTiltViewWhenHurt | off | Stops the screen from tilting when you are hurt. |
| fakeNightVision | off | Always renders as if you had night vision. |
| fovOverrideEnabled | off | Uses the field of view from *fovOverrideValue* (70). |
| daytimeOverride | off | Shows the time of day from *daytimeOverrideValue* (0). |
| weatherOverride | off | Shows the weather from *weatherOverrideValue* (Clear sky). |
| signEditScreenCancelButton | off | Adds a cancel button to the sign screen. |
| chatMessageLimit | 100 | How many chat messages are kept, up to 10000. |
| scoreboardSideBarScale | 1.0 | The size of the scoreboard. |

</details>

<details>
<summary><b>More options are in the game (K + C), in the tabs Features, MC Tweaks, Mods Tweaks, Porting and Setting</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| hideDisabledOptions | off | Hides options that need a mod you don't have. |

</details>

## Differences from the Fabric mod

- Seven options are marked *Not available on Horizon yet* and do nothing: *disableDarknessEffect*, *disableHoneyBlockEffect*, *disableSignTextLengthLimit*, *preciseItemEntityModel*, *preciseItemEntityModelYawSnap*, *prioritizedCommandSuggestions* and *rememberServerListScrollPositionOnRefresh*.
- These options are in the list without that mark, but do nothing either: *autoVillagerTradeFavorites*, *connectionSimulatedDelay*, *disableCreativeFlyClimbingCheck*, *disableResourcePackListResetOnFailure*, *fixHoverTextScale*, *infoViewScanningPerSecond*, *keepMessageHistoryOnReconfiguration*, *multiplayerForcedEnabled*, *playerSkinBlockingLoading*, *yeetServerIpReversedDnsLookup* and *applyTweakerMoreOptionLabelGlobally*.
- Options for mods that do not exist on Horizon, such as OptiFine and ReplayMod, do nothing.
- *particleLimit* can lower the limit of particles, not raise it.
- The container helpers work without Item Scroller. The original needs it for them.
- MaLiLib is built in. You do not install it on its own.

## Multiplayer

Some tweaks act for you or show more than the normal game does. All of them start off. Check a server's rules before you turn one on there. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**I installed it and nothing happens. Why?**  
All tweaks start off. Press **K + C** and turn on what you want. For the info views, turn on *infoView* as well.

**Can I keep my Fabric settings?**  
Yes. Copy your `tweakermore.json` into the `config` folder.

**Do I need Litematica or Tweakeroo?**  
No. Only the options that belong to them need them.

**Is it allowed on servers?**  
That depends on the server. Some tweaks act for you or show more than the normal game does. Check the rules before you turn one on there.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-tweakermore`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-tweakermore/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of TweakerMore belong to **Fallen_Breath**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-tweakermore/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/tweakermore), [source code](https://github.com/Fallen-Breath/tweakermore), LGPL-3.0
- MaLiLib: by masa and sakura-ryoko, [LGPL-3.0](https://github.com/sakura-ryoko/malilib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-malilib](LICENSE-malilib). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
