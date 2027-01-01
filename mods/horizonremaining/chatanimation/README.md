<img src="icon.png" width="96" align="right" alt="">

# ChatAnimation for Horizon

**New chat messages slide and fade in, and the chat box slides into place.**

A port of the Fabric mod [ChatAnimation](https://modrinth.com/mod/chatanimation) by **Ezzenix** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![New messages pop in without the mod and slide in with it](screenshots/compare.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.3.5-horizon.5](https://github.com/ItsTheLemon/horizon-chatanimation/releases/tag/v1.3.5-horizon.5) | [chatanimation-1.3.5-horizon.5.hmod](https://github.com/ItsTheLemon/horizon-chatanimation/releases/download/v1.3.5-horizon.5/chatanimation-1.3.5-horizon.5.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.3.5-horizon.4](https://github.com/ItsTheLemon/horizon-chatanimation/releases/tag/v1.3.5-horizon.4) | [chatanimation-1.3.5-horizon.4.hmod](https://github.com/ItsTheLemon/horizon-chatanimation/releases/download/v1.3.5-horizon.4/chatanimation-1.3.5-horizon.4.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.3.5-26.3-horizon.4](https://github.com/ItsTheLemon/horizon-chatanimation/releases/tag/v1.3.5-26.3-horizon.4) | [chatanimation-1.3.5-26.3-horizon.4.hmod](https://github.com/ItsTheLemon/horizon-chatanimation/releases/download/v1.3.5-26.3-horizon.4/chatanimation-1.3.5-26.3-horizon.4.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

In the normal game, new chat messages just appear. The whole chat jumps up a line, and it is easy to miss that something new arrived.

With ChatAnimation a new message slides up and fades in. The text box slides into place when you open the chat. It is a small change that makes the chat easier to follow, and you can tune or turn off each part.

## Features

- **Messages slide in.** New messages move up into place. You set how long it takes, from 10 to 800 ms.
- **Messages fade in.** New messages go from faint to clear. This can be turned off on its own.
- **Input box animation.** The text box slides in when you open the chat, with its own duration.
- **No indicator line.** The colored bar at the left of some messages is hidden. You can bring it back.
- **Stays still while you read.** When you have scrolled up in the chat, new messages do not slide.
- **Built in settings screen.** Switches and sliders with reset buttons. Settings are kept in `config/chatanimation.json`, the same file as the Fabric mod.

## Getting started

1. Install the mod and join a world.
2. Press **T** to open the chat and watch the text box slide in.
3. Send a message and watch it appear.
4. To change the speed, open **Options > Mods > ChatAnimation > Config**.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The text field on its way up](screenshots/open1.jpg)
*The text field on its way up*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Settings

**Messages**

| Setting | Default | What it does |
| --- | --- | --- |
| Animate Messages | Yes | Slides new messages in. |
| Duration | 150ms | How long a message takes. |
| Animate Opacity | Yes | Fades new messages in. |
| Hide Indicator Line | Yes | Hides the bar at the left of messages. |

**Input Field**

| Setting | Default | What it does |
| --- | --- | --- |
| Animate Input Field | Yes | Slides the chat box in. |
| Duration | 170ms | How long the box takes. |

## Differences from the Fabric mod

- The settings screen is part of the mod, so you need no Mod Menu and no EmLib.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Does it work on any server?**  
Yes. It only changes how chat is drawn on your screen.

**Why is the bar next to some messages gone?**  
**Hide Indicator Line** is on by default. Turn it off to see the bar again.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-chatanimation`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-chatanimation/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of ChatAnimation belong to **Ezzenix**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-chatanimation/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/chatanimation), [source code](https://github.com/Ezzenix/ChatAnimation), MIT
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- EmLib: by Ezzenix, [MIT](https://github.com/Ezzenix/emlib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth), [LICENSE-emlib](LICENSE-emlib). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
