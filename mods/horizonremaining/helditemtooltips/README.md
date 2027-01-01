<img src="icon.png" width="96" align="right" alt="">

# Held Item Tooltips for Horizon

**Shows enchantments, potion effects and other tooltip lines above the hotbar when you switch items.**

A port of the Fabric mod [Held Item Tooltips](https://modrinth.com/mod/held-item-tooltips) by **Fuzss** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Switching items shows what they are and their enchantments](screenshots/tooltips.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [26.3.0-horizon.2](https://github.com/ItsTheLemon/horizon-held-item-tooltips/releases/tag/v26.3.0-horizon.2) | [helditemtooltips-26.3.0-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-held-item-tooltips/releases/download/v26.3.0-horizon.2/helditemtooltips-26.3.0-horizon.2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [26.3.0-horizon.1](https://github.com/ItsTheLemon/horizon-held-item-tooltips/releases/tag/v26.3.0-horizon.1) | [helditemtooltips-26.3.0-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-held-item-tooltips/releases/download/v26.3.0-horizon.1/helditemtooltips-26.3.0-horizon.1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [26.3.0-26.3-horizon.1](https://github.com/ItsTheLemon/horizon-held-item-tooltips/releases/tag/v26.3.0-26.3-horizon.1) | [helditemtooltips-26.3.0-26.3-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-held-item-tooltips/releases/download/v26.3.0-26.3-horizon.1/helditemtooltips-26.3.0-26.3-horizon.1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

When you switch to another item, Minecraft shows its name above the hotbar for a moment. That is all. If you carry two diamond pickaxes, one with Silk Touch and one with Fortune, you have to open the inventory to know which one is in your hand.

This mod adds the rest of the tooltip under the name. Scroll to a sword and you read its enchantments. Scroll to a potion and you see the effect and how long it lasts. Scroll to a shulker box and you see what is inside. After about two seconds the text fades out again, so your screen stays clear.

## Features

- **Item details above the hotbar.** Enchantments, potion effects, shulker box contents, music disc titles, armor trims, banner patterns, firework details, book authors, lore and more show under the item's name when you switch to it.
- **Durability.** Tools, weapons and armor that have been used show how much durability is left. The number stays up to date while the text is visible.
- **Short by default.** At most 4 lines show. If there is more, the last line says how many lines are hidden. You can allow 1 to 12 lines.
- **You choose the kinds of lines.** There are eight kinds, each with its own switch. Attack damage and other attributes, the item id and the number of components start off.
- **You choose what matters most.** Each kind has a priority. When there is not enough room, the kind with the lowest priority is cut first. A second number sets the order from top to bottom.
- **Same items are added up.** Several stacks of the same item in a shulker box show as one line with the total.
- **Time, size and place.** Set how long the text stays, or keep it on screen all the time. Make it bigger or smaller and move it.
- **Background.** Choose one dark box behind all lines, a box that follows each line's width, or none. How dark it is follows the game's text background setting.
- **Text style for each kind.** Give any kind of line its own color, or make it bold, italic, underlined or struck through.
- **Leave out items.** Items on a blacklist show only their name. You can use tags and `*` to cover many items at once.
- **Makes room for messages.** While the game shows a message above the hotbar, the text shrinks to 1 line, or 2 in Creative.

## Getting started

1. Install the mod and join a world.
2. Put an enchanted tool or a potion in your hotbar.
3. Switch to it. The details show above the hotbar under the name.
4. Open **Options > Mods > Held Item Tooltips > Config** to change it. To keep the text on screen, set *Display Time* to 0.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![An enchanted netherite sword](screenshots/tooltip.jpg)
*An enchanted netherite sword*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Settings

<details>
<summary><b>Main page</b> (11)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Item Blacklist | empty | Items that show only their name, for example `minecraft:*_shulker_box`. Start an entry with `!` to leave an item out of the blacklist. |
| Display Scale | 6 | Text size, from 1 to 24. 6 is the normal size, 3 is half. |
| Max Lines | 4 | How many lines can show, from 1 to 12 |
| Respect Tooltip Display | On | Hides what the item itself is set to hide |
| Last Line | On | Says how many lines didn't fit |
| Background | RECTANGLE | RECTANGLE is one box, ADAPTIVE follows each line, NONE is no box |
| Offset X | 0 | Moves the text left (negative) or right |
| Additional Tooltip Lines | Off | Lets other mods add or change lines |
| Display Time | 40 | How long the text stays, in ticks. 20 ticks are one second. 0 keeps it on all the time. |
| Offset Y | 59 | How far above the bottom of the screen the text sits |
| Update Interval | 20 | How often the text is made again, in ticks. Durability is always up to date. |

</details>

<details>
<summary><b>Tooltip Lines: the *Include* switch of each kind</b> (8)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Item Name | On | The name of the item |
| Additional | On | Extra details of some items, such as paintings and smithing templates |
| Components | On | Enchantments, potion effects, contents, lore and most other details |
| Attribute Modifiers | Off | Attack damage, attack speed, armor and similar values |
| Durability | On | Durability left, only for items that have been used |
| Identifier | Off | The id of the item, such as `minecraft:stone` |
| Component Count | Off | How many components the item has |
| Disabled | On | A warning when the item belongs to an experiment that is off |

</details>

<details>
<summary><b>Tooltip Lines: the *Priority* of each kind (lowest is cut first)</b> (8)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Item Name | 100 | Kept the longest |
| Durability | 90 | Cut after everything but the name |
| Additional | 80 | Cut after the components |
| Components | 70 | Cut before additional details and durability |
| Attribute Modifiers | 50 | Cut before the components |
| Identifier | 30 | Cut early |
| Component Count | 20 | Cut early |
| Disabled | 10 | Cut first |

</details>

<details>
<summary><b>Tooltip Lines > Components</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Combine Container Contents | On | Adds up stacks of the same item in shulker boxes |

</details>

<details>
<summary><b>Tooltip Lines > any kind (each kind also has *Ordering*, *Advanced*, *Text Color*, *Strikethrough* and *Obfuscated*)</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Formatting > Use Text Color | Off | Uses the color set in *Text Color* for this kind |
| Formatting > Bold | Off | Makes this kind bold |
| Formatting > Italic | Off | Makes this kind italic |
| Formatting > Underline | Off | Underlines this kind |

</details>

## Differences from the Fabric mod

- When an item has several kinds of details, such as enchantments and lore, their order can differ from the Fabric mod. This port uses the order of the item's normal tooltip.
- With *Attribute Modifiers* on, an item that was made to hide or reword single attribute lines still shows them in the normal way.
- *Additional Tooltip Lines* works with Horizon mods that add tooltip lines.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**How do I see attack damage?**  
Open **Tooltip Lines > Attribute Modifiers** in the settings and turn on *Include*. You may want to raise *Max Lines* too.

**Can the text stay on screen?**  
Yes. Set *Display Time* to 0.

**Why does an item show only its name?**  
It has no other details, or it is on the blacklist, or the game is showing a message above the hotbar at that moment.

**Can I bring my settings from Fabric?**  
Yes. The file is `helditemtooltips-client.toml` in the `config` folder, with the same options.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-held-item-tooltips`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-held-item-tooltips/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Held Item Tooltips belong to **Fuzss**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-held-item-tooltips/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/held-item-tooltips), [source code](https://github.com/Fuzss/held-item-tooltips), MPL-2.0
- Puzzles Lib and Forge Config API Port: by Fuzss, [MPL-2.0](https://github.com/Fuzss/puzzleslib), ported along with it
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MPL-2.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth), [LICENSE-configscreen](LICENSE-configscreen), [LICENSE-forge](LICENSE-forge), [LICENSE-night-config](LICENSE-night-config). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
