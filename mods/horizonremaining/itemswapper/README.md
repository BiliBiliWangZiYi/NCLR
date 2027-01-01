<img src="icon.png" width="96" align="right" alt="">

# ItemSwapper for Horizon

**Hold R to swap the held block for a related one, from your inventory or shulker boxes.**

A port of the Fabric mod [ItemSwapper](https://modrinth.com/mod/itemswapper) by **tr7zw** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Hold R, move to the block you want, let go](screenshots/wheel.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.0.0-horizon.2](https://github.com/ItsTheLemon/horizon-item-swapper/releases/tag/v1.0.0-horizon.2) | [itemswapper-1.0.0-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-item-swapper/releases/download/v1.0.0-horizon.2/itemswapper-1.0.0-horizon.2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.0.0-horizon.1](https://github.com/ItsTheLemon/horizon-item-swapper/releases/tag/v1.0.0-horizon.1) | [itemswapper-1.0.0-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-item-swapper/releases/download/v1.0.0-horizon.1/itemswapper-1.0.0-horizon.1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.0.0-26.3-horizon.1](https://github.com/ItsTheLemon/horizon-item-swapper/releases/tag/v1.0.0-26.3-horizon.1) | [itemswapper-1.0.0-26.3-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-item-swapper/releases/download/v1.0.0-26.3-horizon.1/itemswapper-1.0.0-26.3-horizon.1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

When you build, you change blocks all the time: planks, stairs, slabs, a trapdoor, back to planks. The hotbar has nine slots, so you keep opening the inventory to move things around. With shulker boxes it is worse. You have to place one, open it, take the block and break the box again.

With ItemSwapper you hold R. A palette opens around what is in your hand. With oak planks you see logs, stairs, slabs, doors, fences and everything else made of oak. Move the mouse to the one you want, let go of R, and it is in your hand. The old item goes to where the new one was. You can keep walking while the palette is open.

## Features

- **Palettes for blocks.** Hold R with a block in your hand to see its whole family. Normal icons are items you carry. Red ones are items you don't have.
- **Jump to related palettes.** Icons at the side lead to related palettes, for example from oak to spruce, and *Overview* opens a directory of everything. Right-click an item to see another palette it belongs to. For example, oak stairs lead to the stairs of all woods.
- **Lists for tools and food.** Tools, weapons, armor, food, potions, arrows, buckets and records open as a list of what you carry. Move the mouse or use the wheel, then let go. A right-click goes from tools to weapons and back.
- **Your inventory without opening it.** With an empty hand, or an item that has no palette, R shows your inventory. Pick a stack and it goes to your hand.
- **Items out of shulker boxes.** The mod takes items out of shulker boxes you carry, without placing them. It leaves one item behind when it takes the last stack of a kind, so the box stays sorted. This works in your own worlds and where the server has the mod.
- **Look into a shulker box.** Open the inventory view and right-click a shulker box to see what is in it. Pick a stack to trade it with the one in your hand.
- **Put away and refill.** *Clear Slot* puts the stack in your hand into a shulker box you carry, next to similar items if it can. *Restock All* fills up your stacks from your boxes. Both also have a key you can set.
- **Last Item.** One icon brings back the last item you swapped to. Right-click it to open the palette it came from.
- **Pick block from boxes.** Pick block (middle mouse button) also finds the block in a shulker box you carry. While you hold a tool or weapon it works as in the normal game, unless you change that.
- **Every item in Creative.** In Creative you can take any item from any palette, also if you don't have it. You can turn this off.
- **Palettes by color.** An experimental option adds a brush icon that finds blocks with a color close to the one in your hand, and four matching shades. It starts off.
- **Asks before it works on a server.** On a server without the mod it first asks if you want to use it there. It remembers your answer in a whitelist or a blacklist, and you can remove entries in the settings.

## Getting started

1. Install the mod and join a world.
2. Put oak planks and oak stairs in your inventory, and hold the planks in your hand.
3. Hold **R**. The oak palette opens.
4. Move the mouse to the stairs and let go of **R**. The stairs are now in your hand.
5. On a server, answer the question that comes up the first time. Say yes only if the server allows the mod.
6. Open **Options > Mods > ItemSwapper > Config** for the settings.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Every shape of the block in your hand](screenshots/palette.jpg)
*Every shape of the block in your hand*

![Oak wood in all its shapes](screenshots/wheel2.jpg)
*Oak wood in all its shapes*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Switch Item | R | Hold it to open the palette or list for your item. Let go to take what you picked. |
| Open Inventory | `not set` | Hold it to open the inventory view, whatever is in your hand |
| Restock | `not set` | Fills up your stacks from the shulker boxes you carry |
| Store Away | `not set` | Puts the stack in your hand into a shulker box you carry. In the inventory screen it takes the stack under the mouse. |

## Settings

<details>
<summary><b>Settings: Visuals</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Show Cursor | On | Shows a cursor in the palette |
| Show Tooltips | On | Explains the buttons at the side when you point at them |

</details>

<details>
<summary><b>Settings: Controls</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Toggle Mode | Off | The palette stays open after you let go of the key. Left-click or press the key again to pick. |
| Unlock Mouse For Lists | Off | You can look around while a list is open. Only the wheel moves the list then. |
| Mouse Speed | 1 | How fast the cursor moves in the palette, from 0.1 to 3 |

</details>

<details>
<summary><b>Settings: Behavior</b> (14)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Creative Cheat Mode | On | Gives you any item from the palettes in Creative |
| Lists Ignore Hotbar | On | Lists don't show items that are already in your hotbar |
| Disable Shulker Boxes | Off | Takes nothing out of shulker boxes and doesn't open them |
| Show Open Inventory Button | On | Shows the inventory icon at the side |
| Fallback To Inventory | On | Opens the inventory view for items without a palette. When off, nothing opens. |
| Pick Block On Tools/Weapons | Vanilla behavior | What pick block does while you hold a tool or weapon. *Enable* also looks in shulker boxes, *Disable* turns pick block off then. |
| Allow Walking With UI | On | You can walk while the palette is open |
| Start On Item | Off | The cursor starts on the item in your hand |
| Always Open Inventory | Off | R always opens the inventory view and never a palette |
| Show Hotbar | Off | Adds the hotbar to the inventory view |
| Remember Palette | Off | Opens the palette you last used for this item |
| [Experimental] Auto Palette | Off | Adds the brush icon that finds blocks by color |
| Show Lists As Palette | Off | Shows tools, food and other lists as a palette |
| Sort with All Palettes | Off | When you put items away, more kinds of items count as similar |

</details>

<details>
<summary><b>Blacklist and Whitelist tabs</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Blacklist | empty | Servers where you said no. The mod stays off there. *Remove* deletes an entry. |
| Whitelist | empty | Servers where you said yes. After *Remove*, the mod asks again the next time you join. |

</details>

<details>
<summary><b>Only in `config/itemswapper.json`</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| serverPreventModUsage | false | Set it to true to turn the mod off for everyone in worlds you host, you included |

</details>

## Differences from the Fabric mod

- Controllers, ViveCraft, Amecs and Litematica are not supported. *Controller Speed* is in the settings but does nothing.
- *Preview Mode* is in the settings but does nothing.
- Shulker boxes may not work on a Fabric server that has ItemSwapper. They work in your own worlds.
- For blocks with a moving texture, the color palette looks only at the first picture of the texture.

## Multiplayer

It moves inventory items for you. Some servers don't allow that. Check the rules first. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**I said no on a server by mistake. What now?**  
Open the *Blacklist* tab in the settings, remove the server, then join it again. Pressing Escape on the question counts as no too.

**Why are some items red?**  
You don't carry them, and they are not in a shulker box the mod can use. Picking a red item does nothing.

**Clear Slot does nothing. Why?**  
It only puts items into shulker boxes you carry. You need one with free space, in your own world or on a server with the mod. A shulker box can't go into another one.

**Is it allowed on servers?**  
It moves items for you, and some servers don't allow that. Ask first. The mod itself warns you before you use it on a server that doesn't have it.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-item-swapper`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-item-swapper/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of ItemSwapper belong to **tr7zw**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-item-swapper/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/itemswapper), [source code](https://github.com/tr7zw/ItemSwapper), LGPL-3.0
- TRender: by tr7zw, [MIT](https://github.com/tr7zw/TRender), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-trender](LICENSE-trender). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
