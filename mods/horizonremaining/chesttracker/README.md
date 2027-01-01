<img src="icon.png" width="96" align="right" alt="">

# Chest Tracker for Horizon

**Remembers what is in your containers and shows you where an item is.**

A port of the Fabric mod [Chest Tracker](https://modrinth.com/mod/chest-tracker) by **JackFred** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Everything from the chests you opened, in one list you can search](screenshots/search.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [2.8.4-h1](https://github.com/ItsTheLemon/horizon-chest-tracker/releases/tag/v2.8.4-h1) | [chesttracker-2.8.4-h1.hmod](https://github.com/ItsTheLemon/horizon-chest-tracker/releases/download/v2.8.4-h1/chesttracker-2.8.4-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [2.8.4](https://github.com/ItsTheLemon/horizon-chest-tracker/releases/tag/v2.8.4) | [chesttracker-2.8.4.hmod](https://github.com/ItsTheLemon/horizon-chest-tracker/releases/download/v2.8.4/chesttracker-2.8.4.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [2.8.4-26.3](https://github.com/ItsTheLemon/horizon-chest-tracker/releases/tag/v2.8.4-26.3) | [chesttracker-2.8.4-26.3.hmod](https://github.com/ItsTheLemon/horizon-chest-tracker/releases/download/v2.8.4-26.3/chesttracker-2.8.4-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

You have a wall of chests and you know the iron is in one of them. Or you left a shulker box somewhere and cannot remember where.

Chest Tracker remembers what was in each container you open. Press the grave key to see everything you have seen, in one searchable list. Click an item and the containers that hold it light up in the world, with their names above them. It includes Where Is It, so you can also point at an item and press Y to find it.

## Features

- **Remembers your containers.** What you see in chests, barrels, shulker boxes, ender chests, furnaces and more is saved as you play. It stays between visits, per world and server.
- **One searchable item list.** Open the list with the grave key. Search by name, sort by count or name, and filter by container type.
- **Find an item in the world.** Press Y over an item, or click it in the list. Matching containers and slots light up and fade after a while.
- **Names on containers.** Give a chest your own name from a button in its screen. The name shows above it in the world.
- **Control what is remembered.** Forget a container, turn on manual mode, or only remember named ones. Old memories expire after 12 hours of play by default.
- **Memory banks.** Keep separate sets of memories, rename them, or delete memories near or far from you.
- **Looks inside boxes.** Items inside shulker boxes and bundles are found too.
- **Works with other mods.** With Jade, remembered items show when you look at a container. It also links to Shulker Box Tooltip for ender chests, JEI for searching, and Litematica's material counts.
- **Your Fabric data.** The settings files and the `chesttracker` folder from Fabric work. Copy them over.

## Getting started

1. Install the mod and join a world.
2. Open a few chests so the mod sees them.
3. Close them and press the grave key, under Esc.
4. Click an item. The chests that hold it light up.
5. Or point at an item in your inventory and press **Y**.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![All items from three containers](screenshots/list.jpg)
*All items from three containers*

![Searching for golden](screenshots/found.jpg)
*Searching for golden*

![A barrel with Chest Tracker's buttons](screenshots/barrel.jpg)
*A barrel with Chest Tracker's buttons*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Open Chest Tracker GUI | ``` ` ``` (grave accent) | Opens the item list. |
| Search for item | `Y` | Finds the item under your mouse. |

## Commands

| Command | What it does |
| --- | --- |
| `/whereis item <id>` | Highlights containers holding that item. Works in your own singleplayer world. You can also search with `tag`, `name`, `fluid`, `enchantment` or `potion`. |

## Settings

<details>
<summary><b>Chest Tracker: Gui</b> (8)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Auto-focus Search Bar | No | Start typing as soon as the list opens. |
| Show Autocomplete for Search Bar | Yes | Suggests names while you type. |
| Grid Width | 9 slots | From 9 to 18. |
| Grid Height | 6 slots | From 6 to 12. |
| Show Inventory Button | Yes | The button in container screens. |
| Show Extra Buttons | Yes | More buttons when you hover it, such as rename and forget. |
| Show Container Names | Yes | Names above containers in the world. |
| Name Render Range | 12 blocks | From 4 to 24. |

</details>

<details>
<summary><b>Memory bank</b> (7)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Manual Mode | No | Only remember containers you add yourself. |
| Only Named | No | Only remember named containers. |
| Ender Chests | Yes | Remembers your ender chest in its own tab. |
| Memory Lifetime | 12 hours | When an old memory is removed. Can be set to never. |
| Block Break | Yes | Forgets a container you break. |
| Search Range | 256 blocks | How far away containers are searched. |
| Storage Backend | NBT | NBT, JSON or memory only. |

</details>

<details>
<summary><b>Where Is It</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Random Colour Scheme | Yes | A new highlight color set for each search. |
| Slot Highlights | Yes | Marks matching slots. |
| Search Range | 8 blocks | For the search around you, from 4 to 24. |
| Fade Out Time | 15 seconds | How long highlights stay. |
| Close GUI On Found Results | Yes | Closes the screen so you can see the result. |

</details>

## Differences from the Fabric mod

- *Add Search Buttons to Material List* is in the settings but does nothing. Litematica's material list gets no new buttons.
- The WTHIT, REI and EMI options have no effect, because those mods are not on Horizon here.
- The Config button is in **Options > Mods**, so you need no Mod Menu.

## Multiplayer

It remembers what was in containers you opened and marks them in the world. Some servers don't allow that. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Does it know what is in a chest I never opened?**  
No. It only remembers what you have seen.

**Does it work on servers?**  
Yes, the memory is on your side. It shows what was there when you last looked, so it can be out of date if someone else used the chest.

**Where is my data?**  
In the `chesttracker` folder in your game folder. Copy it to keep a backup.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-chest-tracker`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-chest-tracker/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Chest Tracker belong to **JackFred**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-chest-tracker/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/chest-tracker), [source code](https://github.com/JackFred2/ChestTracker), LGPL-3.0-only
- Where Is It: by JackFred, [LGPL-3.0](https://github.com/JackFred2/WhereIsIt), ported along with it
- JackFredLib: by JackFred, [LGPL-3.0](https://github.com/JackFred2/JackFredLib), ported along with it
- Searchables: by jaredlll08, [MIT](https://github.com/jaredlll08/searchables), ported along with it
- YetAnotherConfigLib: by isXander, [LGPL-3.0](https://github.com/isXander/YetAnotherConfigLib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0-only, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-jackfredlib](LICENSE-jackfredlib), [LICENSE-searchables](LICENSE-searchables), [LICENSE-whereisit](LICENSE-whereisit), [LICENSE-yacl](LICENSE-yacl). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
