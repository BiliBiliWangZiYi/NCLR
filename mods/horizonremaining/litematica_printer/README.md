<img src="icon.png" width="96" align="right" alt="">

# Litematica Printer for Horizon

**Places the blocks of your Litematica schematic for you as you walk past. Needs Litematica.**

A port of the Fabric mod [Litematica Printer](https://github.com/aria1th/litematica-printer) by **aria1th and EatMyVenom** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![It builds the schematic from your inventory while you walk around it (sped up 2.5 times)](screenshots/print.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [7.2.3-h2](https://github.com/ItsTheLemon/horizon-litematica-printer/releases/tag/v7.2.3-h2) | [litematica_printer-7.2.3-h2.hmod](https://github.com/ItsTheLemon/horizon-litematica-printer/releases/download/v7.2.3-h2/litematica_printer-7.2.3-h2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [7.2.3-h1](https://github.com/ItsTheLemon/horizon-litematica-printer/releases/tag/v7.2.3-h1) | [litematica_printer-7.2.3-h1.hmod](https://github.com/ItsTheLemon/horizon-litematica-printer/releases/download/v7.2.3-h1/litematica_printer-7.2.3-h1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [7.2.3-26.3-h1](https://github.com/ItsTheLemon/horizon-litematica-printer/releases/tag/v7.2.3-26.3-h1) | [litematica_printer-7.2.3-26.3-h1.hmod](https://github.com/ItsTheLemon/horizon-litematica-printer/releases/download/v7.2.3-26.3-h1/litematica_printer-7.2.3-26.3-h1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Litematica shows you a build as ghost blocks, but you still place every block by hand. For a big wall or a floor of a thousand blocks, that is a lot of clicking.

This add-on places the blocks for you. You hold the use key and walk along the schematic, and the ghost blocks around you turn into real ones, taken from your inventory. It turns stairs, repeaters and observers the right way, sets repeater delays, and waits with redstone parts that would fire too early. You still bring the materials and move around. It needs Litematica.

## Features

- **Prints around you.** While easy place mode is on and you hold the use key, it places the schematic's blocks within 4 blocks of you. You set the range for each axis, the number of blocks per round, and the delay between rounds. Your normal reach still counts.
- **Right direction and state.** Blocks that depend on where you look are placed the right way round, because the printer tells the server the look it needs. It also sets repeater delays, comparator modes, note block notes, levers, and open doors, gates and trapdoors.
- **Careful with redstone.** Pistons, observers and TNT wait until the blocks around them are ready, so they do not fire while you build. These checks can be switched off one by one.
- **Small jobs.** It lights candles and campfires, stacks candles and sea pickles, charges respawn anchors, lights nether portals, and fills shelves and chiseled bookshelves as in the schematic.
- **Print without holding a key.** *printerAutoPrint* makes it print on its own while easy place mode is on. It starts off.
- **Break wrong blocks.** *printerBreakBlocks* mines blocks that do not match the schematic with your best tool. By default it leaves extra blocks alone. It starts off.
- **Clear fluids and snow.** *printerClearFluids* closes water sources with sponges and lava sources with slime blocks, or both with cobblestone. It can also put string into snow layers. It does not print while this is on.
- **Fill containers.** *printerAllowInventoryOperations* fills an open hopper, dropper or chest with the items the schematic has in it. This helps with item filters. It stops printing while it is on.
- **Verifier checks contents.** Litematica's verifier also marks containers whose contents differ from the schematic. You can switch this off.
- **Tells you what it waits for.** Switch on *ShowDebugMessages* to get a chat message when a block can't be placed, with the reason.

## Getting started

1. Install Litematica for Horizon and this mod in your mods folder.
2. Load a schematic with Litematica and carry the blocks it needs.
3. Press **M + C** and turn on *easyPlaceMode* in the *Generic* tab.
4. Stand near the schematic, look at it and hold the use key (right click). Blocks appear around you.
5. If the server drops blocks, raise *easyPlaceModeDelay* in the same tab.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Walls and floor placed by the mod](screenshots/end.jpg)
*Walls and floor placed by the mod*

![The schematic before printing](screenshots/start.jpg)
*The schematic before printing*

![The printed part from outside](screenshots/after.jpg)
*The printed part from outside*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| printerToggleKey | `not set` | Switches *printerOff*. When that is on, the printer rests and Litematica's own easy place works. |
| printerAutoPrintToggleKey | `not set` | Switches *printerAutoPrint*. |
| printerInventoryOperationsToggleKey | `not set` | Switches container filling. |
| printerBreakBlocksToggleKey | `not set` | Switches breaking of wrong blocks. |
| printerClearFluidsToggleKey | `not set` | Switches fluid clearing. |
| printerClearFluidsUseCobblestoneToggleKey | `not set` | Switches cobblestone for fluid clearing. |
| printerClearSnowLayerToggleKey | `not set` | Switches snow layer clearing. |
| printerBedrockBreakingToggleKey | `not set` | Switches bedrock breaking. |

## Settings

<details>
<summary><b>Main switches (Litematica settings, Generic tab)</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| easyPlaceMode | off | Litematica's own option. The printer does nothing until it is on. |
| printerOff | off | Turns the printer off, so easy place works as in plain Litematica. |
| printerAutoPrint | off | Prints without holding the use key while easy place mode is on. |
| easyPlaceMode++ | off | Turns the printer off, but keeps right directions for the single block you look at. |

</details>

<details>
<summary><b>Range and speed</b> (8)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| easyPlaceModePrinterRangeX | 4 | How far it prints along the X axis, in blocks. |
| easyPlaceModePrinterRangeY | 4 | How far it prints up and down. |
| easyPlaceModePrinterRangeZ | 4 | How far it prints along the Z axis. |
| easyPlaceModePrinterMaxBlocks | 6 | The most clicks in one round. |
| easyPlaceModePrinterMaxItemChanges | 0 | The most different items in one round. 0 sets no limit. |
| easyPlaceModeDelay | 0.2 | Seconds between rounds, from 0 to 1. Use a value above your ping. |
| easyPlaceCacheMs | 1000 | Milliseconds before it tries the same spot again. |
| printerSleepStackEmptied | 200 | Milliseconds it waits after a stack runs out. |

</details>

<details>
<summary><b>Items</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| easyPlaceModeHotbarOnly | off | Uses only items in your hotbar. |
| printerUseInventoryCache | on | Keeps its own count of your items, which avoids mistakes with a high ping. |
| printerRenderOnlyHoldingItems | off | Shows only ghost blocks you have the item for. |
| printerSwingHand | off | Swings your hand when it places or breaks a block. |

</details>

<details>
<summary><b>How blocks are placed</b> (11)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| printerFakeRotation | on | Tells the server the look a block needs, so it faces the right way. |
| printerFakeRotationTicks | 1 | Ticks between two such blocks. |
| printerAccurateBlockPlacement | off | Uses the accurate placement of servers with Carpet Extra. Turn it on only there. |
| printerSmartRedstoneAvoid | on | Waits with redstone parts that would fire too early. |
| printerObserverAvoidAll | on | Waits with observers until the blocks they watch are done. In some builds two parts can wait for each other forever. |
| printerSuppressPushLimitPistons | on | Does not place powered pistons that only stay in because they have too much to push. |
| printerAvoidBlockingBeacons | off | Does not place blocks that cover a beacon. |
| printerPrintDirtVariant | off | Makes paths and farmland out of dirt with a shovel or hoe. |
| printerUseIceForWater | off | Places ice where the schematic has water. |
| printerPlaceMinecart | on | Puts a minecart on detector rails that need power. |
| printerUsePumpkinpieForComposter | off | Uses pumpkin pie to fill composters to the right level. |

</details>

<details>
<summary><b>Extra jobs</b> (10)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| printerBreakBlocks | off | Mines blocks that do not match the schematic. |
| printerBreakIgnoresExtra | on | Leaves blocks alone where the schematic has air. |
| printerClearFluids | off | Closes water and lava sources near you. |
| printerClearFluidsUseCobblestone | off | Uses cobblestone for that. |
| printerClearSnowLayer | off | Also puts string into snow layers while fluid clearing is on. |
| printerAllowInventoryOperations | off | Fills the open container as in the schematic. |
| inventoryCloseScreenAfterDone | off | Closes the container when it is filled. |
| verifierFindInventoryContents | on | The verifier marks containers with wrong contents. |
| printerFlippincactus | off | With a cactus in your hand, turns wrong blocks round and places nothing. |
| printerBedrockBreaking | off | Breaks bedrock that does not belong, with pistons and redstone torches. It places no new blocks while this is on. |

</details>

<details>
<summary><b>More options are in the same list in the game (M + C, Generic tab)</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| ShowDebugMessages | off | Writes in the chat why a block can't be placed. |

</details>

## Differences from the Fabric mod

- Bedrock breaking does not work in singleplayer.
- *printerAutoPrint*, which prints without holding a key, is an addition of this port. It starts off.
- It works with Litematica for Horizon only. Its options are part of Litematica's settings, as in the original.

## Multiplayer

It places blocks for you. Many servers forbid that. It does nothing until you turn on easy place mode. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Nothing happens when I hold the key. Why?**  
Check that *easyPlaceMode* is on and *printerOff* is off. Look at the schematic or stand in it, and carry the blocks. Turn on *ShowDebugMessages* to see the reason.

**Is it allowed on servers?**  
Often not. It places blocks for you, and many servers forbid that. Ask first. Servers with anti-cheat may also refuse blocks that you do not look at.

**Does it get items from chests?**  
No. It only uses what you carry.

**Can it print faster?**  
Yes. Lower *easyPlaceModeDelay* or raise *easyPlaceModePrinterMaxBlocks*. If blocks vanish again, the server can't keep up, so go back.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-litematica-printer`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-litematica-printer/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Litematica Printer belong to **aria1th and EatMyVenom**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-litematica-printer/issues) and not to them.

- Original mod: [source code](https://github.com/aria1th/litematica-printer), CC0-1.0
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

CC0-1.0, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
