<img src="icon.png" width="96" align="right" alt="">

# ChatShot for Horizon

**Copy a chat message as text, or as a picture that looks just like the chat.**

A port of the Fabric mod [ChatShot](https://modrinth.com/mod/chatshot) by **DeDiamondPro** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Point at a message to copy it, or take a picture of the whole chat](screenshots/copy.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.0.11-h1](https://github.com/ItsTheLemon/horizon-chatshot/releases/tag/v1.0.11-h1) | [chatshot-1.0.11-h1.hmod](https://github.com/ItsTheLemon/horizon-chatshot/releases/download/v1.0.11-h1/chatshot-1.0.11-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.0.11](https://github.com/ItsTheLemon/horizon-chatshot/releases/tag/v1.0.11) | [chatshot-1.0.11.hmod](https://github.com/ItsTheLemon/horizon-chatshot/releases/download/v1.0.11/chatshot-1.0.11.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.0.11-26.3](https://github.com/ItsTheLemon/horizon-chatshot/releases/tag/v1.0.11-26.3) | [chatshot-1.0.11-26.3.hmod](https://github.com/ItsTheLemon/horizon-chatshot/releases/download/v1.0.11-26.3/chatshot-1.0.11-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Sharing something from chat usually means a screenshot of the whole game that you then have to crop. Copying the text by hand is slow, and the colors get lost.

With ChatShot you open chat, point at a message and a small copy button shows up beside it. One click copies the message as text. Shift-click makes a clean picture of it, with the game's font and colors and a see-through background. Another button in the corner makes a picture of all the chat you can see.

## Features

- **Copy button on each message.** Open chat and point at a line. The button appears to the right of the chat. It works on older messages when you scroll up too.
- **Copy as text.** The message goes to your clipboard as plain text, without color codes. You can paste it anywhere.
- **Copy as picture.** The message is drawn as a PNG in the game's font and colors. Only the text is in it, on a see-through background.
- **Whole message.** A long message that takes up several lines is copied as one, even if some of its lines are scrolled out of view.
- **Picture of the visible chat.** The button at the bottom right makes one picture of all chat lines on show. This is always a picture, never text.
- **Saved for you.** Pictures are saved in `screenshots/chat` in your game folder, named by date and time on macOS and Linux. You can turn this off.
- **Choose what a click does.** Click copies text and shift-click makes a picture. You can swap them or give both the same job.
- **Picture size and shadow.** **Text Scale** makes the text in pictures larger. **Text Shadow** adds the shadow that chat text has in the game.

## Getting started

1. Press **T** to open chat.
2. Point at a message. A copy button appears to the right of the chat.
3. Click it to copy the text, or hold Shift and click to make a picture.
4. Paste the result, or look in the `screenshots/chat` folder for the picture.
5. To change what the clicks do, open **Options > Mods > ChatShot > Config**.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The copy button and what it does](screenshots/button.jpg)
*The copy button and what it does*

![The button for the whole chat at the bottom right](screenshots/chat.jpg)
*The button for the whole chat at the bottom right*

## Settings

**ChatShot config**

| Setting | Default | What it does |
| --- | --- | --- |
| Show Tooltip | ON | Shows what click and shift-click do when you point at the copy button. |
| Save Image | ON | Saves each picture in `screenshots/chat`. |
| Send Confirmation Message | ON | Writes a line in your chat when something was copied. Only you see it. |
| Click Action | Copy as Text | What a normal click does: Copy as Text or Copy as Image. |
| Shift+Click Action | Copy as Image | What a click with Shift held does. |
| Text Shadow | OFF | Draws a shadow behind the text in pictures. |
| Text Scale | 2 | Size of the text in pictures, from 1 to 10. |

## Differences from the Fabric mod

- Copying a picture to the clipboard works on macOS only for now. On Windows and Linux, use the saved file instead. **Save Image** is on by default.
- On Windows and Linux the chat says "Failed to copy image to clipboard." after each picture. That is only about the clipboard. The file is still saved.
- On Windows, saved pictures are named `chat.png`, `chat_2.png` and so on. The date and time are missing from the name.
- The settings open from **Options > Mods**. The config file has the same name and options as the Fabric mod: `config/chatshot.json`.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Where are my pictures?**  
In `screenshots/chat` in your game folder, as long as **Save Image** is on.

**Why does it say it failed to copy the image?**  
On Windows and Linux, pictures can't go to the clipboard yet. Open the saved file instead. Copying text works.

**Do others see that I copied a message?**  
No. The confirmation line is only in your own chat.

**Why does it say "The chat is empty"?**  
There was nothing to draw, or the picture would be too large. Lower **Text Scale** and try again.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-chatshot`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-chatshot/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of ChatShot belong to **DeDiamondPro**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-chatshot/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/chatshot), [source code](https://github.com/DeDiamondPro/ChatShot), LGPL-3.0
- YetAnotherConfigLib: by isXander, [LGPL-3.0](https://github.com/isXander/YetAnotherConfigLib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-yacl](LICENSE-yacl), [LICENSE.LESSER](LICENSE.LESSER). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
