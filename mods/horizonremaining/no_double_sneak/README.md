<img src="icon.png" width="96" align="right" alt="">

# No Double Sneak for Horizon

**Fixes the sneak animation playing twice on laggy servers (MC-159163).**

A port of the Fabric mod [No Double Sneak](https://modrinth.com/mod/no-double-sneak) by **Blackilykat** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Sneaking plays once each time](screenshots/sneak.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.1.0-h1](https://github.com/ItsTheLemon/horizon-no-double-sneak/releases/tag/v1.1.0-h1) | [no_double_sneak-1.1.0-h1.hmod](https://github.com/ItsTheLemon/horizon-no-double-sneak/releases/download/v1.1.0-h1/no_double_sneak-1.1.0-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.1.0](https://github.com/ItsTheLemon/horizon-no-double-sneak/releases/tag/v1.1.0) | [no_double_sneak-1.1.0.hmod](https://github.com/ItsTheLemon/horizon-no-double-sneak/releases/download/v1.1.0/no_double_sneak-1.1.0.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.1.0-26.3](https://github.com/ItsTheLemon/horizon-no-double-sneak/releases/tag/v1.1.0-26.3) | [no_double_sneak-1.1.0-26.3.hmod](https://github.com/ItsTheLemon/horizon-no-double-sneak/releases/download/v1.1.0-26.3/no_double_sneak-1.1.0-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

On a server with some lag, sneaking can look broken. You press sneak, your player goes down, pops up again, and goes down a second time. The game changes your pose at once, but a moment later the server sends back an older pose, and the game shows that one too. This is a known Minecraft bug, MC-159163.

With this mod the game keeps the pose you already have. You sneak once and you see it once. There is nothing to press or set, and you see the difference when you look at yourself in third person.

## Features

- **One sneak, one movement.** The mod ignores the pose that the server sends back for your own player. A late answer can't make you stand up and crouch again.
- **Standing up is fixed too.** The same thing happens when you let go of sneak on a slow connection. Your player now stands up once.
- **Every pose of your own player.** The fix covers all poses the server sends back for you, not only sneaking.
- **Other players look the same as before.** Only the pose of your own player is changed. Other players and mobs still follow the server.
- **Nothing to set up.** No settings, no keys and no commands. It works as soon as it is installed.
- **Only for your game.** The server doesn't need the mod, and the mod sends nothing extra to it.

## Getting started

1. Install the mod and start the game.
2. Join a server, best one where you have some lag.
3. Press **F5** to see yourself in third person.
4. Press sneak and let go. Your player goes down once and up once.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Sneaking in third person](screenshots/still.jpg)
*Sneaking in third person*

## Differences from the Fabric mod

- On Horizon you see the bug, and the fix, only in third person. The game uses the server's pose only for the body you see from outside.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**I see no difference. Is it working?**  
Probably. With a fast connection or in singleplayer the bug hardly shows. Look in third person on a server with lag.

**Does it make sneaking faster, or remove lag?**  
No. It only changes how your own player looks to you. Your movement and your connection stay the same.

**Do other players see me sneak twice?**  
This mod doesn't change what others see. It only changes your own screen.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-no-double-sneak`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-no-double-sneak/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of No Double Sneak belong to **Blackilykat**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-no-double-sneak/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/no-double-sneak), [source code](https://github.com/Blackilykat/no_double_sneak), MIT
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
