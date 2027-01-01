<img src="icon.png" width="96" align="right" alt="">

# ChatNotify for Horizon

**Plays a sound and highlights the message when your name or a word you pick comes up in chat.**

A port of the Fabric mod [ChatNotify](https://modrinth.com/mod/chatnotify) by **TerminalMC** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Your name lights up in chat and plays a sound](screenshots/mention.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [3.104.2-horizon.2](https://github.com/ItsTheLemon/horizon-chat-notify/releases/tag/v3.104.2-horizon.2) | [chatnotify-3.104.2-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-chat-notify/releases/download/v3.104.2-horizon.2/chatnotify-3.104.2-horizon.2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [3.104.2-horizon.1](https://github.com/ItsTheLemon/horizon-chat-notify/releases/tag/v3.104.2-horizon.1) | [chatnotify-3.104.2-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-chat-notify/releases/download/v3.104.2-horizon.1/chatnotify-3.104.2-horizon.1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [3.104.2-26.3-horizon.1](https://github.com/ItsTheLemon/horizon-chat-notify/releases/tag/v3.104.2-26.3-horizon.1) | [chatnotify-3.104.2-26.3-horizon.1.hmod](https://github.com/ItsTheLemon/horizon-chat-notify/releases/download/v3.104.2-26.3-horizon.1/chatnotify-3.104.2-26.3-horizon.1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

On a busy server, chat moves fast. Someone says your name and it is gone before you look. The game has no way to tell you.

ChatNotify watches chat for you. When your name comes up, it turns yellow in the message and a bell plays. That works from the start. After that you can add your own words, such as a friend's name or an item you want to trade, and give each one its own color, sound and rules.

## Features

- **Your name is watched.** The first notification already holds your profile name and your display name. Both are updated by themselves. You can add nicknames to it.
- **Your own words.** A normal trigger matches a whole word and ignores capital letters. Add as many triggers and notifications as you like.
- **Patterns and message types.** A regex trigger matches a pattern. A translation key trigger matches a kind of game message, such as players joining, deaths, advancements or private messages. Pick the kind from a list.
- **Trigger editor.** Shows your recent chat messages and which of them your trigger would match. Use it to see if a trigger works before you save it.
- **Color and style.** The matched word gets the color you choose. Bold, italic, underline, strikethrough and obfuscate can be set too. A style target lets you color a different part of the message.
- **Any sound.** Pick from sorted lists of note blocks, explosions and more, or search all sounds in the game. Volume and pitch are set for each notification, with a button to test them.
- **Rules for when it stays quiet.** With **Inclusion**, all the extra triggers must match as well. With **Exclusion**, one match is enough to stop the notification.
- **Show it somewhere else.** A notification can write above the hotbar, show a title or a toast, copy text to your clipboard, or put text in your chat box without sending it. It can also replace the message or hide it.
- **Automatic replies.** A notification can send chat messages or commands after a delay you set. None are set up at the start.
- **Cooldown.** Set a wait time so that one notification doesn't go off again and again.
- **Your own messages.** Choose if lines you send yourself may trigger a notification, for all notifications or for each one. Your own name in your own message doesn't count.
- **More than chat.** Titles, subtitles and the text above the hotbar can be watched too. These start off.

## Getting started

1. Join a world. Your name is watched already.
2. Type `/chatnotify`, or open **Options > Mods > ChatNotify > Config**.
3. Add a notification on the **Notifications** tab and type a word as its trigger.
4. Click the color and sound buttons next to it to change them. Right-click them to turn color or sound on or off.
5. Press **Done** to save. **Cancel** drops your changes.
6. The next message with that word is colored and plays the sound.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![A message with your name in it](screenshots/name.jpg)
*A message with your name in it*

![The notifications list](screenshots/options.jpg)
*The notifications list*

## Commands

| Command | What it does |
| --- | --- |
| `/chatnotify` | Opens the settings. |
| `/chatnotify debug format <pattern>` | Shows a text with `$` format codes in chat, so you can check how it looks. |
| `/chatnotify debug parse string <string>` | Shows a message written as JSON text in chat. |
| `/chatnotify debug parse file <path>` | Does the same with the text from a file. |

## Settings

<details>
<summary><b>Controls</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Activate | Single Sound | What happens when several notifications match. Single Sound runs all of them but plays one sound, All plays every sound, Single runs only the first. |
| Restyle | All Instances | Which matches are colored. Single takes the first one. See the notes below for All Instances. |
| Send Mode | Packet | How automatic replies are sent. Try Screen if they don't arrive. |
| Debug Mode | None | Writes extra details to the log. |

</details>

<details>
<summary><b>Defaults (for new notifications)</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Default Color | `#FFC400` (yellow) | Text color of a new notification. |
| Default Sound | `block.note_block.bell` | Sound of a new notification. |
| Volume | 1.0 | From 0 to 1. |
| Pitch | 1.0 | From 0.5 to 2. Higher numbers sound higher. |
| Sound Source | Players | Which volume slider of the game controls the sounds. Counts for all notifications. |

</details>

<details>
<summary><b>Detection</b> (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Chat Detection | HUD (Tags) | Where chat is read. Try HUD or Packet if some messages are missed. |
| Action Bar Detection | None | Also watches the text above the hotbar. |
| Title Detection | None | Also watches titles. |
| Subtitle Detection | None | Also watches subtitles. |
| Self Notify | ON | Lets your own messages trigger notifications. |
| Message Modifier Prefixes | `/shout`, `/say`, `/me`, `!` | Things you type before a message on some servers. They help the mod to know your own messages. |

</details>

<details>
<summary><b>Each notification: Format and Sound</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Text Color | ON | Colors the matched text. |
| Bold, Italic, Underline, Strikethrough, Obfuscate | unchanged | Each can be forced on, forced off, or left as it is in the message. |
| Sound | ON | Plays the sound of this notification, with its own volume and pitch. |

</details>

<details>
<summary><b>Each notification: Inclusion, Exclusion and Responses</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Inclusion | ON, empty list | All triggers in the list must match too. |
| Exclusion | ON, empty list | If any trigger in the list matches, nothing happens. |
| Responses | ON, empty list | Messages or commands to send. Each has its own delay, 0 ticks at first. |

</details>

<details>
<summary><b>Each notification: Misc. Message timing and the reset button are further down on the same tab in the game</b> (11)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Self Notify | Defer | Uses the setting from Detection, or overrides it with on or off. |
| Notification cooldown | 0 | Ticks before this notification can go off again. 20 ticks are one second. |
| Restart cooldown on trigger attempt | OFF | A match during the cooldown starts the wait again. |
| Replacement message | OFF | Shows your text instead of the message. Leave the text empty to hide the message. |
| Status bar message | OFF | Shows text above the hotbar. |
| Title message | OFF | Shows a large title. |
| Subtitle message | OFF | Shows a line under the title. It needs Title message on. |
| Toast message | OFF | Shows a small pop-up at the top right. |
| Typed message | OFF | Opens chat with your text typed in, but doesn't send it. |
| Clipboard message | OFF | Copies text to your clipboard. |
| Message delay | 0 | Ticks to wait before the custom messages appear. |

</details>

## Differences from the Fabric mod

- Chat height can't go above 100%. The original lets you make the chat taller.
- Messages for the CommandKeys mod aren't sent. That response type is on the screen but does nothing.
- **Sender Detection** on the Detection tab does nothing. The port always knows your own messages by comparing them with what you sent in the last few seconds.
- With **Restyle** on All Instances, a word that appears more than once in a message is colored only where it appears last. A style target colors every place it is found.
- The config file has the same name and format as the Fabric mod: `config/chatnotify.json`. Older versions of it are converted.

## Multiplayer

Automatic replies send chat messages for you. Some servers don't allow that. None are set up at the start. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Are automatic replies allowed on servers?**  
Some servers don't allow them, because they send chat messages for you. Check the rules first. None are set up at the start.

**Can I hide messages I don't want to see?**  
Yes. Make a notification for them, turn on **Replacement message** and leave its text empty.

**Why can't I delete the first notification?**  
It holds your own name and always stays first. You can turn it off instead.

**Some messages don't trigger anything. What can I try?**  
Open the **Detection** tab and change **Chat Detection**. For titles or text above the hotbar, turn on their own options there.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-chat-notify`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-chat-notify/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of ChatNotify belong to **TerminalMC**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-chat-notify/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/chatnotify), [source code](https://github.com/TerminalMC/ChatNotify), Apache-2.0
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

Apache-2.0, the same as the original: [LICENSE.txt](LICENSE.txt). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
