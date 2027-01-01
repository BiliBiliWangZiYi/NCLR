<img src="icon.png" width="96" align="right" alt="">

# Bobby for Horizon

**See farther than the server allows: chunks you have visited are saved and shown again beyond its view distance.**

A port of the Fabric mod [Bobby](https://modrinth.com/mod/bobby) by **Johni0702** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![The same spot on a view distance of 5: fog without the mod, the land you already visited with it](screenshots/compare.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [5.2.17-h1](https://github.com/ItsTheLemon/horizon-bobby/releases/tag/v5.2.17-h1) | [bobby-5.2.17-h1.hmod](https://github.com/ItsTheLemon/horizon-bobby/releases/download/v5.2.17-h1/bobby-5.2.17-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [5.2.17](https://github.com/ItsTheLemon/horizon-bobby/releases/tag/v5.2.17) | [bobby-5.2.17.hmod](https://github.com/ItsTheLemon/horizon-bobby/releases/download/v5.2.17/bobby-5.2.17.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [5.2.17-26.3](https://github.com/ItsTheLemon/horizon-bobby/releases/tag/v5.2.17-26.3) | [bobby-5.2.17-26.3.hmod](https://github.com/ItsTheLemon/horizon-bobby/releases/download/v5.2.17-26.3/bobby-5.2.17-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

A server decides how much land it sends you. Many send only 5 to 10 chunks, so the world ends in fog close by, even if your computer could show far more.

Bobby remembers. Every chunk you leave behind is saved on your computer and stays on the screen, out to your own render distance. The more you travel, the more you see: your base stays on the horizon, and the road you came along does not vanish behind you. When you come back another day, the land is still there.

## Features

- **See past the server's limit.** Your own Render Distance setting decides how far you see. The server's limit no longer cuts it off. Land you have not visited stays empty.
- **Saved between visits.** Chunks are stored in the `.bobby` folder in your game folder, sorted by server and dimension. They load again, nearest first, when you come back.
- **Singleplayer too.** Set **Singleplayer Server View Distance** to a low number. The game then only works on the land close to you, and Bobby shows the rest from its store.
- **Real chunks take over.** As soon as the server sends a chunk again, the saved copy is replaced with the real one.
- **Several worlds on one server.** Some servers have many worlds with the same name, such as lobbies and minigames. **Dynamic World Management** keeps them apart and joins two stores when they turn out to be the same world.
- **Tell saved land apart.** **Taint Fake Chunks** changes the light in saved chunks so you can see which ones they are.
- **Clean up by itself.** Set a number of days, and saved areas you have not been near for that long are deleted.
- **Update old land.** After a game update, `/bobby upgrade` brings your saved chunks to the new version. A chat message tells you when it is needed.
- **Use a world as a map.** Put a world in your saves folder under the folder name `bobby-fallback`. Where you have no saved chunk, Bobby shows that world's land.
- **The original's settings file.** `config/bobby.conf` from Fabric works. If you edit it while you play, the change is picked up within about a second.

## Getting started

1. Install the mod. It is on for servers right away.
2. Open the video settings and raise **Render Distance** above what the server sends, for example to 20.
3. Join the server and travel some way in one direction.
4. Turn around. The land you crossed is still there.
5. For singleplayer, open **Options > Mods > Bobby > Config**, set **Singleplayer Server View Distance** to for example 5, save, then leave the world and join it again.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![View distance 5 without and with the mod](screenshots/compare.jpg)
*View distance 5 without and with the mod*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Commands

| Command | What it does |
| --- | --- |
| `/bobby upgrade` | Updates saved chunks from an older game version. It can take a few minutes and shows its progress in chat. |
| `/bobby worlds` | Lists the stored worlds of this server. This and the next three need Dynamic World Management. |
| `/bobby worlds full` | The same list, but reads all stored areas first for exact numbers. |
| `/bobby worlds merge <source> <target>` | Joins one stored world into another, by their numbers from the list. |
| `/bobby worlds create` | Starts a new, empty store and switches to it. |

## Settings

**Bobby Config**

| Setting | Default | What it does |
| --- | --- | --- |
| Enabled | Yes | Turns the whole mod on or off. |
| Dynamic World Management | No | Keeps worlds with the same name apart. You may have to walk around a little before saved land shows up. Run `/bobby upgrade` once if you turn it on with land already saved. |
| Disable Block Entites | Yes | Leaves chests, signs and similar blocks out of saved chunks, which saves work. (The name is spelled this way in the game.) |
| Taint Fake Chunks | No | Changes the light in saved chunks so they stand out. |
| Chunk Unload Delay (Seconds) | 60 | How long land stays loaded after it is out of your render distance. |
| Cleanup Unused Regions (Days) | -1 | Deletes saved areas not used for this many days. -1 never deletes. 0 deletes everything each time you leave. |
| Singleplayer Server View Distance | 0 | How many chunks your own world sends you, from 0 to 32. 0 means Bobby is off in singleplayer. Rejoin the world after switching it on or off. |

## Differences from the Fabric mod

- Saved chunks show how the land looked when you last saw it. Mobs and players are not saved.
- A chunk is saved when it leaves the server's view. Land that is still close to you when you quit is not saved by that visit.
- *Max Render Distance* is in the settings but does nothing. In the original it needs the Sodium mod.
- The Config button is in **Options > Mods**, so you need no extra menu mod.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Does it show land I have never been to?**  
No. It only knows what the server has sent you, unless you add a `bobby-fallback` world.

**Is it cheating or extra load for the server?**  
The server sends nothing extra. Bobby only keeps what you were already given. If a server has its own rules about such mods, follow them.

**How do I know it works?**  
Open the F3 screen and look for the line that starts with `Bobby F:`. The number after F is how many saved chunks are shown.

**How do I start over?**  
Close the game and delete the server's folder inside `.bobby`.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-bobby`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-bobby/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Bobby belong to **Johni0702**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-bobby/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/bobby), [source code](https://github.com/Johni0702/bobby), LGPL-3.0-or-later
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0-or-later, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
