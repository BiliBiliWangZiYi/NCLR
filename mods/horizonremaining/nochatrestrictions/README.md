<img src="icon.png" width="96" align="right" alt="">

# No Chat Restrictions for Horizon

**Lets you use chat and multiplayer even if your Microsoft account settings switch them off.**

A port of the Fabric mod [No Chat Restrictions](https://modrinth.com/mod/no-chat-restrictions) by **Aizistral** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Chat works as normal](screenshots/chat.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.4.0-horizon.2](https://github.com/ItsTheLemon/horizon-no-chat-restrictions/releases/tag/v1.4.0-horizon.2) | [nochatrestrictions-1.4.0-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-no-chat-restrictions/releases/download/v1.4.0-horizon.2/nochatrestrictions-1.4.0-horizon.2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.4.0-horizon.1](https://github.com/ItsTheLemon/horizon-no-chat-restrictions/releases/tag/v1.4.0-horizon.1) | [nochatrestrictions-1.4.0-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-no-chat-restrictions/releases/download/v1.4.0-horizon.1/nochatrestrictions-1.4.0-horizon.1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.4.0-26.3-horizon.1](https://github.com/ItsTheLemon/horizon-no-chat-restrictions/releases/tag/v1.4.0-26.3-horizon.1) | [nochatrestrictions-1.4.0-26.3-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-no-chat-restrictions/releases/download/v1.4.0-26.3-horizon.1/nochatrestrictions-1.4.0-26.3-horizon.1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

A Microsoft account can carry settings that switch off chat, limit it to friends, or grey out the Multiplayer button. This often happens with child accounts and family groups. The game checks those settings when it starts and takes the features away, even on a server you run yourself.

No Chat Restrictions makes your own game skip those checks. You join a server, press the chat key and type as usual. There is no menu, no key and nothing on the screen. You only notice it because chat and multiplayer work.

## Features

- **Chat stays open.** If the account's settings say that chat is not allowed, the game no longer hides or blocks it. You can read and send messages.
- **No friends-only chat.** If the account only allows chat with friends, that limit is lifted too. You see messages from everyone on the server.
- **Multiplayer stays open.** The Multiplayer button on the title screen can be clicked, even if the account's settings would grey it out.
- **Works from the first start.** It is on as soon as it is installed. The change is made again whenever the game reads your account's settings.
- **One switch to turn it off.** Set `enableMod` to `false` in `config/NoChatRestrictions.json` and the game follows your account's settings again.
- **Same config file.** The file has the same name and layout as in the Fabric mod, so you can copy yours over.

## Getting started

1. Install the mod and start the game.
2. Click **Multiplayer** on the title screen and join a server.
3. Press your chat key and send a message.
4. To turn the mod off, close the game, open `config/NoChatRestrictions.json`, set `enableMod` to `false` and start again.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![A message, sent](screenshots/sent.jpg)
*A message, sent*

![Chat settings](screenshots/chat_options.jpg)
*Chat settings*

## Settings

**config/NoChatRestrictions.json**

| Setting | Default | What it does |
| --- | --- | --- |
| `enableMod` | `true` | Turns the whole mod on or off. The file is read once, when the game starts. |

## Differences from the Fabric mod

- It only lifts checks in your own game. It does not get around a server's bans, mutes or rules.
- A ban notice that was already waiting can still show once.
- The Fabric mod also lifts the Realms block and the forced name change. This port only changes chat and the Multiplayer button.
- `allowTelemetry` and `allowProfanityFilter` are still in the config file, but they do nothing here. Horizon does not start Mojang's telemetry, and the port leaves the profanity filter alone.
- If the config file is broken, the Fabric mod crashes the game. This port writes an error to the log, leaves the file as it is and uses the defaults.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Does it unban me from a server?**  
No. Bans and mutes are decided by the server, and this mod only runs in your game.

**Does the server need it?**  
No. It is only for your own game.

**Where is the settings screen?**  
There is none, just like in the original. The one switch is in `config/NoChatRestrictions.json`.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-no-chat-restrictions`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-no-chat-restrictions/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of No Chat Restrictions belong to **Aizistral**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-no-chat-restrictions/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/no-chat-restrictions), [source code](https://github.com/Aizistral-Studios/No-Chat-Restrictions), WTFPL
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

WTFPL, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
