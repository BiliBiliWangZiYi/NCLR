<img src="icon.png" width="96" align="right" alt="">

# BetterHurtCam for Horizon

**Tones down, changes or turns off the camera tilt when you get hurt.**

A port of the Fabric mod [BetterHurtCam](https://modrinth.com/mod/betterhurtcam) by **uku3lig** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![The same hits without and with the mod](screenshots/compare.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.15.0-h1](https://github.com/ItsTheLemon/horizon-better-hurt-cam/releases/tag/v1.15.0-h1) | [betterhurtcam-1.15.0-h1.hmod](https://github.com/ItsTheLemon/horizon-better-hurt-cam/releases/download/v1.15.0-h1/betterhurtcam-1.15.0-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.15.0](https://github.com/ItsTheLemon/horizon-better-hurt-cam/releases/tag/v1.15.0) | [betterhurtcam-1.15.0.hmod](https://github.com/ItsTheLemon/horizon-better-hurt-cam/releases/download/v1.15.0/betterhurtcam-1.15.0.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.15.0-26.3](https://github.com/ItsTheLemon/horizon-better-hurt-cam/releases/tag/v1.15.0-26.3) | [betterhurtcam-1.15.0-26.3.hmod](https://github.com/ItsTheLemon/horizon-better-hurt-cam/releases/download/v1.15.0-26.3/betterhurtcam-1.15.0-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Every time you take damage, the camera jerks to the side. In a fight with many small hits this makes it hard to aim, and some players feel sick from it. The game gives you no key to change it while you play.

BetterHurtCam softens the tilt to about a third as soon as you install it. You can set any strength, turn it off, or bring back the tilt from older versions. Keys let you change it in the middle of a fight.

## Features

- **Set the strength.** The multiplier starts at 0.30, so the tilt is 30% of the normal strength. 1 is the normal tilt, 0 is none, and more than 1 is stronger.
- **Turn it off.** Switch the tilt off in the settings or with a key. The camera then stays still when you are hit.
- **Two kinds of tilt.** **Yaw-based** leans according to where the damage came from. **Old** always leans the same way, as in 1.19.3 and earlier.
- **No blinking hearts.** The health bar flashes when you lose or gain health. You can stop that.
- **Change it while you play.** Three keys turn the tilt on or off and make it stronger or weaker by 0.1. The new value shows above your hotbar.
- **Covers the death tilt.** When you die, the camera falls over to the side. The same strength counts for that, and turning the mod's tilt off removes it.

## Getting started

1. Take some damage, for example from a short fall. The tilt is already softer.
2. Press **F7** or **F6** to make it stronger or weaker, and **F8** to turn it on or off.
3. For an exact number and the other options, open **Options > Mods > BetterHurtCam > Config**.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The screen at the moment of a hit: tilted without the mod, almost still with it](screenshots/compare.jpg)
*The screen at the moment of a hit: tilted without the mod, almost still with it*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Toggle HurtCam | `F8` | Turns the tilt on or off and says so on screen. |
| Increase HurtCam Strength | `F7` | Adds 0.1 to the multiplier. |
| Decrease HurtCam Strength | `F6` | Takes 0.1 off the multiplier. |

## Settings

**BetterHurtCam Config**

| Setting | Default | What it does |
| --- | --- | --- |
| Hurtcam Enabled | ON | Turns the camera tilt on or off. |
| Hurtcam Multiplier | 0.30 | Strength of the tilt. 1 is normal, 0 is none. Below 0 it leans the other way. |
| Health Bar Blinking | ON | Lets the hearts blink when your health changes. |
| Hurtcam Type | Yaw-based | Yaw-based follows the direction of the damage. Old always leans the same way. |

## Differences from the Fabric mod

- The `/ukulib` menu isn't included. Use the Mods page instead.
- The config file has the same name and options as the Fabric mod: `config/betterhurtcam.toml`.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**How do I remove the tilt completely?**  
Press **F8**, or turn **Hurtcam Enabled** off in the settings.

**Why did F8 not last after a restart?**  
F8 alone doesn't write the config file. Turn **Hurtcam Enabled** off in the settings screen to keep it.

**What happens if I type something that isn't a number?**  
The value isn't saved. Type a valid number, or press **Reset To Default**.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-better-hurt-cam`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-better-hurt-cam/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of BetterHurtCam belong to **uku3lig**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-better-hurt-cam/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/betterhurtcam), [source code](https://github.com/uku3lig/betterhurtcam), MIT
- ukulib: by uku3lig, [MPL-2.0](https://github.com/uku3lig/ukulib), ported along with it
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth), [LICENSE-ukulib](LICENSE-ukulib). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
