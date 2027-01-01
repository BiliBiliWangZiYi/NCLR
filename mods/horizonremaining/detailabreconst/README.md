<img src="icon.png" width="96" align="right" alt="">

# Detail Armor Bar Reconstructed for Horizon

**An armor bar that shows what each piece is made of, its enchantments, trims and wear.**

A port of the Fabric mod [Detail Armor Bar Reconstructed](https://modrinth.com/mod/detail-armor-bar-reconstructed) by **coredex-source** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![The armor bar shows what you really wear](screenshots/armor.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [5.3.2-horizon.5](https://github.com/ItsTheLemon/horizon-detail-armor-bar-reconstructed/releases/tag/v5.3.2-horizon.5) | [detailabreconst-5.3.2-horizon.5.hmod](https://github.com/ItsTheLemon/horizon-detail-armor-bar-reconstructed/releases/download/v5.3.2-horizon.5/detailabreconst-5.3.2-horizon.5.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [5.3.2-horizon.4](https://github.com/ItsTheLemon/horizon-detail-armor-bar-reconstructed/releases/tag/v5.3.2-horizon.4) | [detailabreconst-5.3.2-horizon.4.hmod](https://github.com/ItsTheLemon/horizon-detail-armor-bar-reconstructed/releases/download/v5.3.2-horizon.4/detailabreconst-5.3.2-horizon.4.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [5.3.2-26.3-horizon.4](https://github.com/ItsTheLemon/horizon-detail-armor-bar-reconstructed/releases/tag/v5.3.2-26.3-horizon.4) | [detailabreconst-5.3.2-26.3-horizon.4.hmod](https://github.com/ItsTheLemon/horizon-detail-armor-bar-reconstructed/releases/download/v5.3.2-26.3-horizon.4/detailabreconst-5.3.2-26.3-horizon.4.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

The normal armor bar is ten grey chestplates. It tells you how many armor points you have and nothing else. You cannot see which piece gives them, whether it is enchanted, or that your boots are about to break.

With this mod every icon on the bar is drawn as the piece it comes from. A diamond chestplate gives diamond icons, golden boots give golden ones, and an elytra gets its own icon at the end. Enchanted pieces glow in the color of their protection type, trims show as a colored accent, and you get a sound and a message when a piece is nearly worn out.

## Features

- **Icons that match your armor.** Each icon looks like the armor that gives those points: leather, copper, chainmail, iron, gold, diamond, netherite or turtle shell. Dyed leather keeps its dye color. If two pieces share one icon, each gets half.
- **Elytra on the bar.** A worn elytra gives no armor points, but it still gets its own icon after your armor icons. You can switch this off.
- **Protection colors.** Pieces with Protection, Projectile Protection, Blast Protection or Fire Protection get a colored effect on their icons. It can be a moving aura, a pulsing outline or a fixed outline. You pick the color for each type, or one color for all.
- **Thorns.** Icons from pieces with Thorns get a spiky overlay. It flashes red when you lose health while you wear Thorns.
- **Mending.** Icons from pieces with Mending have small white sparkles.
- **Armor trims.** Trimmed armor shows the color of its trim material on the bar. All eleven trim materials are covered.
- **Durability alerts.** When a worn piece drops to 25%, 10% or 5% durability you hear a sound, see a message in the corner, and its icons flash. Each step can be switched on or off, and there is a 50% step too. Alerts can come once per step or keep repeating.
- **Durability HUD.** An optional list in a corner of the screen with each worn piece and its durability in percent. The number goes from white to yellow to red. You choose the corner, the offset and the spacing.
- **More than 20 armor points.** If you have more armor than one row can show, small icons beside the bar mark the extra rows. You can stack full rows on top of each other instead.
- **Inventory overlay.** An optional colored border on enchanted armor items in your inventory, with the same colors as the bar.
- **Move and reorder.** Shift the bar by up to 200 pixels each way, or fill it from right to left.
- **Resource packs.** Resource packs made for the original mod can define their own icons for armor and items.

## Getting started

1. Put the mod in your mods folder and start the game.
2. Join a world and put on armor. The bar above your hearts changes at once.
3. Mix a few materials, or wear an enchanted piece, to see each icon change.
4. Open **Options > Mods > Detail Armor Bar Reconstructed > Config** to change the look.
5. Turn on *Durability HUD* in the *Features* tab if you want exact percentages on screen.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Diamond, gold and leather in one bar](screenshots/mixed.jpg)
*Diamond, gold and leather in one bar*

![Netherite, elytra, iron and copper](screenshots/mixed2.jpg)
*Netherite, elytra, iron and copper*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| key.detailab.open_config | `not set` | Opens the settings screen. The original has no readable name for this key, so the key list shows it like this. |

## Settings

<details>
<summary><b>Features</b> (12)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Protection Effects | on | Shows the protection enchantments on the bar. |
| Thorns Armor Bar | on | Shows the Thorns overlay. |
| Mending Effect | on | Shows sparkles on icons from pieces with Mending. |
| Armor Type Bar | on | Draws each icon in the look of its armor. Off uses the iron look for all armor. |
| Item Type Bar | on | Shows special items such as the elytra on the bar. |
| Empty Armor Bar | on | Draws the unused icon slots. |
| Stack Armor Bars | off | Shows extra full rows when you have more than 20 armor points, in place of the small markers. |
| Align Enchantments | on | Puts each effect on the icons of the piece that has it. Off fills the effects from the left by total enchantment level. |
| Uniform Enchantment Color | off | Uses one color for all protection types. On the bar this needs *Align Enchantments*. |
| Armor Trim Display | on | Shows trim colors on the bar. |
| Durability HUD | off | Shows worn pieces with their durability in percent in a corner. |
| Inventory Overlay | off | Draws the protection color around armor items in the inventory. |

</details>

<details>
<summary><b>Animations</b> (8)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Protection Effect | Aura | The style of the protection effect: None, Aura, Outline or Static. |
| Effect Speed | Normal | How fast the effects and the low durability flash run, from Very Slow to Very Fast. |
| Thorns Animation | Animation | Static turns off the red flash when you are hurt. |
| Uniform Color Type | light aqua | The color for *Uniform Enchantment Color*. |
| Protection Color | light aqua | The color for Protection. |
| Projectile Protection Color | purple | The color for Projectile Protection. |
| Blast Protection Color | yellow | The color for Blast Protection. |
| Fire Protection Color | orange red | The color for Fire Protection. |

</details>

<details>
<summary><b>Positioning</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| X Offset | 0 px | Moves the bar left or right, from -200 to 200. |
| Y Offset | 0 px | Moves the bar up or down, from -200 to 200. |

</details>

<details>
<summary><b>Durability</b> (13)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Durability Alerts | on | The main switch for all alerts. |
| Repeat Alerts | off | Repeats an alert about every 5 seconds while the piece stays low. |
| Sound Alerts | on | Plays a sound, a different one for each step. |
| Toast Alerts | on | Shows a message in the corner with the item's name and percentage. |
| Visual Effect | on | Flashes the icons of the worn piece. The protection effect pauses during the flash. |
| 50% Warning | off | Alerts at 50% durability. |
| 25% Warning | on | Alerts at 25% durability. |
| 10% Warning | on | Alerts at 10% durability. |
| 5% Critical | on | Alerts at 5% durability. |
| HUD Position | Bottom Left | The corner for the Durability HUD. |
| HUD X Offset | 0 px | Moves the Durability HUD left or right. |
| HUD Y Offset | 0 px | Moves the Durability HUD up or down. |
| HUD Scale | 1.0x | Changes the space between the pieces, from 0.5x to 2.0x. Icons and text keep their size. |

</details>

<details>
<summary><b>etc..</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Vanilla Style Texture | on | Uses icons in the style of the normal game. Off uses the mod's other icon set. |
| Compatibility Mode | off | Keeps the bar at one height when you have several rows of hearts. |
| Reverse Slot Order | off | Fills the bar from right to left. |
| Reverse Overflow Icon | off | Puts the markers for extra rows on the right side. |
| Hide Bar Without Armor | on | Hides the whole bar when you wear no armor, as in the normal game. |

</details>

## Differences from the Fabric mod

- Support for the OverflowingBars mod isn't included, as it doesn't exist on Horizon.
- The *Low Durability Warning* switch in the *Features* tab does nothing. It does nothing in the original version 5.3.2 either. Use the *Durability* tab for warnings.
- Trim colors come from ready-made images. A resource pack that replaces `armor_trim.png` does not change them.
- The inventory overlay is drawn on armor items only. The original checks every item.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Can I keep my settings from Fabric?**  
Yes. Copy `config/detailarmorbar.json` to the same place. The option names are the same.

**Does the server need the mod?**  
No. It only changes what you see.

**Why does my bar show small icons at the side?**  
You have more than 20 armor points. Each small icon stands for one more full row. Turn on *Stack Armor Bars* to see the rows.

**How do I turn off the durability sound?**  
Turn off *Sound Alerts* in the *Durability* tab. The message and the flash have their own switches.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-detail-armor-bar-reconstructed`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-detail-armor-bar-reconstructed/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Detail Armor Bar Reconstructed belong to **coredex-source**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-detail-armor-bar-reconstructed/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/detail-armor-bar-reconstructed), [source code](https://github.com/coredex-source/DetailArmorBarReconstructed), MIT
- EclipseUI: by coredex-source, [MIT](https://github.com/coredex-source), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

It continues [Detail Armor Bar](https://github.com/RedLime/DetailArmorBar) by RedLime.

## Licence

MIT, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-eclipseui](LICENSE-eclipseui). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
