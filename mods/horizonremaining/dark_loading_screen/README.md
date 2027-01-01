<img src="icon.png" width="96" align="right" alt="">

# Dark Loading Screen for Horizon

**Turns the loading screen dark and lets you pick its colors and fade times.**

A port of the Fabric mod [Dark Loading Screen](https://modrinth.com/mod/dark-loading-screen) by **A5b84** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![The default colors, then two color sets of my own](screenshots/loading.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.6.20-h4](https://github.com/ItsTheLemon/horizon-dark-loading-screen/releases/tag/v1.6.20-h4) | [dark_loading_screen-1.6.20-h4.hmod](https://github.com/ItsTheLemon/horizon-dark-loading-screen/releases/download/v1.6.20-h4/dark_loading_screen-1.6.20-h4.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.6.20-h3](https://github.com/ItsTheLemon/horizon-dark-loading-screen/releases/tag/v1.6.20-h3) | [dark_loading_screen-1.6.20-h3.hmod](https://github.com/ItsTheLemon/horizon-dark-loading-screen/releases/download/v1.6.20-h3/dark_loading_screen-1.6.20-h3.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.6.20-26.3-h3](https://github.com/ItsTheLemon/horizon-dark-loading-screen/releases/tag/v1.6.20-26.3-h3) | [dark_loading_screen-1.6.20-26.3-h3.hmod](https://github.com/ItsTheLemon/horizon-dark-loading-screen/releases/download/v1.6.20-26.3-h3/dark_loading_screen-1.6.20-26.3-h3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

The loading screen is a bright flash, and it is worse at night. Dark Loading Screen makes it dark.

It works as soon as you install it. You can also pick your own colors for the background, the bar and the logo, and change how long the screen fades in and out.

## Features

- **Dark by default.** A dark background with a red bar.
- **Your own colors.** Background, bar, bar background, bar border and logo.
- **Fade times.** Set how long the screen fades in and out, up to 5 seconds.
- **Preview.** See the loading screen with your values before you save.
- **The original's settings file.** `config/dark-loading-screen.json` is read and written.

## Getting started

1. Install the mod and start the game.
2. To change colors, open **Options > Mods > Dark Loading Screen > Config**.
3. Press **Preview** to check, then **Save & Quit**.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The dark loading screen with the default colors](screenshots/default.jpg)
*The dark loading screen with the default colors*

![Pick your own colors in the settings](screenshots/colors.jpg)
*Pick your own colors in the settings*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Settings

**Colors are hex values**

| Setting | Default | What it does |
| --- | --- | --- |
| Background Color | 14181c | The screen behind the logo. |
| Bar Color | e22837 | The filled part of the bar. |
| Bar Background Color | 14181c | The empty part of the bar. |
| Bar Border Color | 303336 | The line around the bar. |
| Logo Color | ffffff | The color of the logo. |
| Fade In Duration | 1.0 | From 0 to 5. |
| Fade Out Duration | 2.0 | From 0 to 5. |

## Differences from the Fabric mod

- The logo is Horizon's mark, not the Mojang logo. Its violet line keeps its own color.
- A logo color other than white has not been checked.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Do I need Cloth Config or Mod Menu?**  
No. The settings screen is part of the mod.

**Can I edit the file by hand?**  
Yes. Edit `config/dark-loading-screen.json` and restart the game.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-dark-loading-screen`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-dark-loading-screen/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Dark Loading Screen belong to **A5b84**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-dark-loading-screen/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/dark-loading-screen), [source code](https://github.com/A5b84/dark-loading-screen), LGPL-3.0-or-later
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0-or-later, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
