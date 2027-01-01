# Wynncraft All in One (unofficial)

One mod for [Wynncraft](https://wynncraft.com) on Horizon, the Minecraft client written in Rust, in place of a folder full of them. It brings the features of these mods together:

| Mod | What is here | How |
|---|---|---|
| [Wynntils](https://github.com/Wynntils/Wynntils) | Map, minimap, waypoints, quests, party, inventory, tooltips, overlays, chat, lists over Wynncraft's menus | ported to Rust (LGPL-3.0) |
| [WynnExtras](https://github.com/JulianH06/WynnExtras) | Raid times, bank memory, wars, look up, item guide, crafter, build planner, ability trees, mount feeding | ported to Rust (GPL-3.0) |
| [Voices of Wynn](https://github.com/Team-VoW/WynncraftVoiceProject) | Spoken dialogue, heard from the NPC | its list of recordings (AGPL-3.0); the sound comes from its own server |
| [WynnVista](https://github.com/bob10234/WynnVista) | Mist, smoke and glow far away | its places (MIT), drawn anew |
| [Wynntils Static-Storage](https://github.com/Wynntils/Static-Storage) | Map pictures and places | its data (MIT) |
| WynnAnimated | Weapon and body moves for attacks and spells | same idea, written anew |
| WynnHandScale | Size and place of the weapon in your hand | same idea, written anew |
| Wynnventory | Trade market prices, seen by you and other players of this mod, when hovering an item; loot pools | same idea, written anew |
| Weather Changer, ItemPhysic Lite | The time and weather you see, dropped items lying flat | same idea, written anew |

"Written anew" means that none of that mod's code or pictures are in here. Not every feature of each mod is included; [PORT.md](PORT.md) says what was left out and why. **This mod is not made or supported by any of these teams**, so please bring its bugs here and not to them.

## What it looks like

| | |
|---|---|
| ![What to do next, the quest marker and the minimap](docs/tracker.jpg) What to do next, the quest marker and the minimap | ![The content book](docs/content-book.jpg) The content book as a list you can search |
| ![The trade market](docs/market.jpg) The trade market | ![The Seaskipper](docs/seaskipper.jpg) The Seaskipper with a map |
| ![Quests, nearest first](docs/quests.jpg) Quests, nearest first | ![The daily objective](docs/objectives.jpg) The daily objective, bottom left |

![The Assassin's four spells](docs/spells.jpg)
The Assassin's four spells, in a test world

## Install

You need a Microsoft account that owns Minecraft: Java Edition, and the Horizon launcher. The mod is made for the Horizon nightly `0342a42` (25 December 2026) and carries over to later ones as long as the parts of Horizon it uses stay the same.

The quick way:

1. Make an instance: `horizon-launcher instance create Wynncraft`
2. Install the mod: `horizon-launcher mods add-github https://github.com/Csanad213/wynncraft-all-in-one-horizon --instance Wynncraft --trust-native-code`
3. Build it: `horizon-launcher native-build --instance Wynncraft --trust-native-code`. The first time takes about ten minutes, since the launcher compiles the mod on your computer.
4. Play: `horizon-launcher play --instance Wynncraft`, then join `play.wynncraft.com`. **M** opens the map and the settings.

By hand:

1. Download `wynncraft_all_in_one.hmod` from the [latest release](https://github.com/Csanad213/wynncraft-all-in-one-horizon/releases/latest).
2. Make an instance: `horizon-launcher instance create Wynncraft`
3. Find its folder: `horizon-launcher instance list`
4. Make a folder `horizon-native-mods` in it and put the file there. In a text file `horizon-mods.txt` beside that folder, add the line `mod.wynncraft_all_in_one:true`.
5. Build it: `horizon-launcher native-build --instance Wynncraft --trust-native-code`. The first time takes about ten minutes.
6. Play: `horizon-launcher play --instance Wynncraft`, then join `play.wynncraft.com`. **M** opens the map and the settings.

`--trust-native-code` lets the mod run without a sandbox, so read the source first if you like: it is in this repository and in the `.hmod` itself, which is a zip file. To update, run `horizon-launcher mods update-github` or replace the file, and build again.

## Minecraft versions

The mod runs in Horizon, which is made for Minecraft 26.4.1, and works on servers from **1.21.11 to 26.4.1**: Horizon translates what an older server sends before the mod reads it. Checked on Wynncraft as 26.4.1 and as 1.21.11; the versions between use the same translation and have not been tried one by one. It is not a Fabric or Forge mod, so it can't be put into Minecraft: Java Edition itself.

## On servers

Some features may not be allowed on every server or may trigger an anticheat, so check a server's rules first. Everything that changes your input is off until you turn it on (**M**, Settings): walking while the map is open ("Walk while the map is open"), the one-press spell keys (with them on, holding a key also casts that spell again; it has its own switch), continuing dialogue when its voice is done, holding back healing potions at high health, the click guard in guild raids, holding back a sale with something valuable in it, swapping attack and use, and turning bank pages with the wheel.

## Features

- Map and minimap with quests, services, caves, gathering nodes and guild territories; towns show the level they are for, and a click on the name marks them
- Waypoints: editor whose map keeps the new waypoint in its middle, manager, markers in the world, waypoints for loot chests; placing one plays the experience sound
- Follows the quest Wynncraft tracks in the sidebar
- Party menu; the party at the left with health bars, and mana for those who have this mod too, a yellow beacon on each member, a blue one on guild members on your world
- Health and mana bars, effect timers
- Overlays: class bars, war tower, totem, bomb and stopwatch timers, combat XP, red edge at low health
- Chat: coordinates you can click, your name highlighted, short notices, death coordinates, prices such as `2stx 5le`
- Chat tabs (all, global, local, guild, party, private, shout) as buttons in Wynncraft's colors above the chat box, with a dot for new lines; what you type under guild, party or private goes there (private answers your last one)
- Real names behind nicknames (off by default); Wynnic and Gavellian read as English, and written with `[[words]]` and `<<words>>`
- Circles for the reach of Taunt, Saviour's Sacrifice, Altruism and Guardian; token collectors near you; a blue edge when a spell costs mana
- Chests opened between two mythics
- Six keys for commands of your own
- The large name of the place you enter, the server's speed, durability of worn gear, a warning when your totem runs out, a horn when a war is queued, damage and kill numbers hidden if you like, no crosshair in cutscenes
- Trackers: summons, shaman mask, damage nearby, lootrun missions, rerolls and results, wars in the last 7 days
- Healing potions are held back while your health is high (off by default)
- Item rolls: percentages, ranges, reroll chances, the item's average; decimals and colours to choose; what unidentified items can be
- Stats in Wynntils', Wynncraft's or the old order, in groups; what each stat counts by Wynnpool's weights
- What to do next for the tracked activity at the top right, in place of its part of the sidebar
- Daily objective and the guild's weekly one at the bottom left, with how far you are
- Compare items side by side
- Item guide and shopping list with Wynncraft's own item pictures
- Your weapon and body move with attacks, walking and standing, each weapon type in its own way, and with each of the 20 class spells, cast by key or by hand
- Wynncraft's floating icon and light beam of the tracked activity give way to the mod's marker; the maps show no quests, the selected ones, or also those you can start
- Voices of Wynn, heard from where the speaker stands (from voicesofwynn.com, can be switched off)
- Dialogue that waits for a key can go on by itself once the voice is done (off by default; it presses sneak for you, once per line, and never answers a question)
- Sorted ingredient pouch, tooltips shrunk to fit the screen
- Inventory: tiers, charges and uses on icons, locked slots, favourites, emerald count, durability and pouch bars, a key that looks an item up in the trade market, search box in banks and lists
- One-press spell keys, one spell per press; holding the key casts that same spell again once it is done, never a different one (the spell keys are off by default). It does not stop when your mana is gone: with abilities that then take health, let go in time
- Walking while the map is open (off by default); the map key opens the map from every tab
- Scenery far away: smoke over Mount Wynn, mist over the woods, glow over the Roots of Corruption, the void under the Sky Islands
- Weapon size and place in your hand, the time and weather you see, dropped items lying flat, hidden armour (off by default)
- Weather by region, boxes at the gathering nodes your held tool is for (not through walls), your own name in third person, hidden name tags, a farther camera and a jump bar on a mount (all off by default but the jump bar)
- Paths you walk, recorded and shown again, such as a lootrun
- Items shared in chat the way Wynntils does (**F5** on an item): others' codes read as the item with its stats; a real Wynntils user can read yours
- Speech bubbles, a click that copies a message, lines joined that Wynncraft broke, older chat at a key, a bomb told to party or guild at a key
- Named bank pages, keys for the emerald pouch, ingredient pouch and guild bank, marks for valuable items at sellers and for ingredients at crafting tables, an item copied as text
- Territories with the guild that holds them and for how long; the territory you are in under the minimap (off by default)
- Raid and lootrun rewards opened since a mythic, lootrun trials and failed challenges
- The name and price of a cast spell, the held item's cooldown, no swap animation, streamer mode (off by default); warnings stand above the spell clicks, at a height you choose; class bars such as Corrupted look as in Wynntils and stand left of the hotbar, the experience bar right of it
- A wheel of your six commands (hold its key, point with the mouse, let go), a zoom key, reminders and a calculator that knows `le` and `stx`
- A to-do list on the screen, the nearest service of a kind marked on the map, your place written in chat at a key, a search in the last messages, a summary of your session
- A warning when mana is low (off by default); the wheel changes how far the zoom key zooms
- Clock, your speed and the emeralds you carry on the screen, and a warning when your inventory is almost full (all off by default)
- Items to remember with their rolls, builds of the planner saved by name, the beacons chosen in a lootrun
- A search box for the settings
- From WynnExtras: raid times, records and history, large raid alerts, a searchable memory of every bank page you have opened, war start and curse timers, warnings for ending effects and low durability, `/chat a`, `/chat p` and `/chat g` to pick where your chat goes, crafting preview, totals of your trades, profession XP an hour, Blood Sorrow timer, your own alert words, hidden words and hidden players, a Look up tab for players, guilds, rankings and loot pools, item weights, a Tools tab (item guide, shopping list, crafter, build planner, ability trees, Tetris), a mount feeding helper, voiced dialogue, the price you last saw in the trade market, tower pace and aura countdown

[PORT.md](PORT.md) lists what has been checked on Wynncraft and what is still assumed.

## Keys

| Key | Does |
|---|---|
| M | Map and menu |
| N | New waypoint where you stand |
| K | Party menu |
| Z X V R | Spells 1 to 4 |
| H | In a menu: lock the slot under the mouse, so its item can't be dropped |
| J | In a menu: mark the item under the mouse as a favourite |
| C | On an item, held: compare it with what you wear |
| V | On an item: pick it for comparing |
| Left Shift | In a menu, held: stat ranges and, with weights on, what each stat counts; emerald totals |
| Left Ctrl | In a menu, held: chances of the best, a better and a worse reroll; item levels |
| Left Shift + Left Ctrl | On an item, held: hidden rolls, what each stat's roll earned |
| Right Shift | On an item, held: the tooltip as the game wrote it |
| Enter | In the search box: next page |
| F5 | In a menu: share the item under the mouse in chat |
| none yet | Next chat tab, look up in the trade market, command 1 to 6, command wheel, zoom, your place in chat, older chat, bomb to party or guild, copy an item as text, emerald pouch, ingredient pouch, guild bank |

All of them can be changed under Settings in the menu.

## Commands

| Command | Does |
|---|---|
| `/chat a`, `/chat p`, `/chat g` | Talk to all, party or guild |
| `/pv [name]`, `/gv <guild>` | Look up a player or guild |
| `/rankings [name]`, `/lootpools` | Rankings, loot pools |
| `/wynntils want 12 <item>` | Put on the shopping list |
| `/wynntils alert <words> \| <shown>` | Large alert when a message has these words |
| `/wynntils hide <words>` | Hide messages with these words |
| `/wynntils hideplayer <name>` | Hide a player |
| `/wynntils emeralds <sum>` | Converts emeralds, such as `5000` or `2stx 5le` |
| `/wynntils count` | How many of the held item you carry |
| `/wynntils path record`, `save <name>`, `show <name>`, `hide`, `delete <name>` | Records the way you walk and shows it again |
| `/wynntils page <name>` | Names the open bank page |
| `/wynntils lastseen <player>`, `/wynntils online <guild>` | When a player was last on, who of a guild is on |
| `/wynntils build save <name>`, `load <name>`, `delete <name>` | Saves the build in the planner and brings it back |
| `/wynntils keep [name]`, `kept`, `unkeep <name>` | Remembers the held item with its rolls; lists them; forgets one |
| `/wynntils remind 10m <words>` | Tells you later; `remind clear` drops them all |
| `/wynntils calc (3 + 4) * 2le` | Works out a sum |
| `/wynntils todo add <words>`, `done <number>`, `remove <number>`, `clear` | Your list, shown on the screen |
| `/wynntils near <service>` | Marks the nearest one, such as `blacksmith`, `market` or `identifier` |
| `/wynntils find <words>` | The last messages with these words |
| `/wynntils session` | Time played, kills, XP and emeralds since the game started |
| `/wynntils lists` | Show the three lists |
| `/wynntils tab <name>` | Open a chat tab, such as `guild` or `all` |
| `/wynntils key <1-6> /<command>` | What a command key sends; without a command it does nothing again |

Say one of the `/wynntils` lists again to take it back.

## Screens over Wynncraft's menus

The seaskipper (map and prices), the guild log, the trade market's results and the content book open as lists you can search. **Original** in the corner shows Wynncraft's menu, and each screen has its own switch in the settings. In the content book, a right click on an entry offers its page on the [Wynncraft Wiki](https://wynncraft.wiki.gg); the game asks before it opens your browser. One press or wheel notch is one click in the menu. The mod never turns pages by itself, so search in the trade market and guild log covers the pages you have turned to.

## Network

The mod asks `api.wynncraft.com` when you look something up, and every two minutes which guild holds each territory if you turn that on (off by default). While you play on Wynncraft it also asks there every 15 seconds where the party and guild members are who share their place with you; Wynncraft knows you by your address. Turn off the party and guild beacons and the party bars (Settings, Overlays) and it stops.

In a party it also sends your mana to a small server of this mod, `wynn-party.wynn-all-in-one.workers.dev` (its code is in [server](server)), and asks for that of the other members, every 3 to 15 seconds. It sends no names, but a code made of your name and theirs, which someone who knows both names could work out. The server keeps a value in memory for 15 seconds and writes nothing down; like every server it sees your address. This is on by default: **Share mana with party members who have this mod** in Settings, Overlays, turns it off.

Market prices are shared the same way. When you look through the trade market, the mod sends the names and prices of the items listed there to that server, at most once a minute, and once an hour it fetches the list of what everyone saw, to show when you hover an item. It doesn't send your name or what you carry, and leaves out items that players name themselves. The server keeps a price for two weeks, with a code made of your address and a secret, so that one sender counts once per item; it shows the middle one of the latest seven. This is on by default: **Share seen market prices with players of this mod** in Settings turns off both the sending and the list.

It asks `api.wynnpool.com` for item weights if you turn those on (off by default). With **Voices** on (Settings, Chat; on by default since 0.18.0) it fetches each line of dialogue's recording from `audio.voicesofwynn.com` as an NPC says it, so that server sees your address and which lines you hear. It sends nothing else. For this it is a native mod: it is compiled on your computer and runs without a sandbox.

## Support

The mod is free and stays free, with nothing locked. If you like it, you can [buy its maker a coffee on Ko-fi](https://ko-fi.com/csanad213_wynncraft_all_in_one). The button in the main menu can be turned off in Settings, Overlays.

## Build

Needs `cargo-horizon-mod` and Horizon build `0342a42`.

```sh
cargo test
cargo horizon-mod build
```

Copy `target/horizon-mod/wynncraft_all_in_one.hmod` into the `horizon-native-mods` folder of your Horizon instance, then build the instance's mods in the launcher, or with `horizon-launcher native-build --instance <name>`.

## Licence

The mod as a whole is GPL-3.0-only since 0.8.0, see [LICENSE-GPL-3.0](LICENSE-GPL-3.0); the raid and bank features are ported from WynnExtras (GPL-3.0). The map, waypoints, party menu, inventory and tooltip features are ported from Wynntils ([LGPL-3.0](LICENSE-LGPL-3.0)); the voices part (`src/voice.rs`, `src/table_voices.rs`) is [AGPL-3.0](LICENSE-AGPL-3.0); map data comes from [Static-Storage](https://github.com/Wynntils/Static-Storage) ([MIT](LICENSE-Static-Storage-MIT)). Details are in [notice.txt](assets/wynncraft_all_in_one/notice.txt).
