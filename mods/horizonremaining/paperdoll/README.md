<img src="icon.png" width="96" align="right" alt="">

# Paper Doll for Horizon

**A small live model of your player on the HUD while you sprint, swim, crawl, crouch, fly or glide.**

A port of the Fabric mod [Paper Doll](https://modrinth.com/mod/paper-doll) by **Fuzss** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Your character appears in the corner when you sneak or run](screenshots/doll.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [26.3.0-horizon.3](https://github.com/ItsTheLemon/horizon-paper-doll/releases/tag/v26.3.0-horizon.3) | [paperdoll-26.3.0-horizon.3.hmod](https://github.com/ItsTheLemon/horizon-paper-doll/releases/download/v26.3.0-horizon.3/paperdoll-26.3.0-horizon.3.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [26.3.0-horizon.2](https://github.com/ItsTheLemon/horizon-paper-doll/releases/tag/v26.3.0-horizon.2) | [paperdoll-26.3.0-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-paper-doll/releases/download/v26.3.0-horizon.2/paperdoll-26.3.0-horizon.2.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [26.3.0-26.3-horizon.2](https://github.com/ItsTheLemon/horizon-paper-doll/releases/tag/v26.3.0-26.3-horizon.2) | [paperdoll-26.3.0-26.3-horizon.2.hmod](https://github.com/ItsTheLemon/horizon-paper-doll/releases/download/v26.3.0-26.3-horizon.2/paperdoll-26.3.0-26.3-horizon.2.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

In first person you never see your own player. You can't check your armor, your cape or what your pose looks like without switching the camera. The game also gives you little sign that you are still sprinting or crouching.

Paper Doll puts a small live model of you in a corner of the screen. Start to sprint, crouch, swim or glide and the doll shows up, doing the same thing. Stop, and it goes away again less than a second later. Its head turns a little as you look around.

## Features

- **Live model of your player.** The doll wears your skin, armor, head item, cape and elytra, and holds what you hold. Parrots on your shoulders and fire show up on it too.
- **Shows only when you do something.** Creative flight, sprinting, swimming, gliding, crouching and crawling bring it up. Each one can be switched off on its own.
- **Three more actions.** Riding, using an item and the spin attack of a riptide trident can bring up the doll as well. These three start off.
- **Stays as long as you like.** The doll stays for 15 ticks after the action ends, which is under a second. Make it longer, or set **Display Time** to 0 to keep the doll on screen all the time.
- **Nine places on the screen.** Pick a corner, the middle of an edge or the center. Then move the doll with **Offset X** and **Offset Y** so it doesn't cover other parts of the HUD.
- **Size and transparency.** **Scale** goes from 1 to 24. **Model Transparency** makes the doll see-through.
- **Head follows your view.** The head turns when you look around and then slowly eases back. Choose sideways, up and down, or both, and set how far it may turn.
- **Knows when to hide.** The doll is hidden with the rest of the HUD (F1), in spectator mode and while you are invisible. It also stays hidden in third person unless you change that.

## Getting started

1. Join a world and sprint. The doll appears at the top left.
2. Crouch, swim or glide to see it change pose.
3. Open **Options > Mods > Paper Doll > Config** to move it, resize it or choose which actions show it.
4. To have it on screen all the time, set **Display Time** to 0.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The doll in the corner while running](screenshots/running.jpg)
*The doll in the corner while running*

![And while gliding](screenshots/glide.jpg)
*And while gliding*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Settings

<details>
<summary><b>General</b> (7)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| First Person Only | ON | Shows the doll in first person only. Turn it off to see it in third person too. |
| Scale | 4 | Size of the doll, from 1 to 24. The game's GUI Scale changes it as well. |
| Anchor Point | Top Left | Where the doll sits: top, center or bottom, and left, center or right. |
| Offset X | 0 | Moves the doll sideways from its anchor point. |
| Offset Y | 0 | Moves the doll up or down from its anchor point. |
| Display Time | 15 | How many ticks the doll stays after the action ends. 20 ticks are one second. 0 shows it always. |
| Model Transparency | 1.0 | 1.0 is solid. Lower values, down to 0.05, make the doll more see-through. |

</details>

<details>
<summary><b>Head Movement</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Rotation Axis | Yaw | Which way the head follows your view: Yaw (sideways), Pitch (up and down) or Both. |
| Default Rotation | 15 | How far the doll is turned toward the middle of the screen, in degrees, from 0 to 45. |
| Max Rotation Yaw | 30 | How far the head may turn sideways, from 0 to 90 degrees. |
| Max Rotation Pitch | 30 | How far the head may tilt up and down, from 0 to 90 degrees. |

</details>

<details>
<summary><b>Display Actions</b> (9)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Flying | ON | Shows the doll during creative flight. |
| Sprinting | ON | Shows the doll while you sprint on land. |
| Swimming | ON | Shows the doll while you swim. |
| Gliding | ON | Shows the doll while you fly with an elytra. |
| Crouching | ON | Shows the doll while you crouch. |
| Crawling | ON | Shows the doll while you crawl through a low gap. |
| Spin Attacking | OFF | Shows the doll during a riptide spin. |
| Using Item | OFF | Shows the doll while you use an item, such as eating or drawing a bow. |
| Riding | OFF | Shows the doll while you ride something. |

</details>

## Differences from the Fabric mod

- Transparency below 100% may blend a little differently from the original.
- The settings open from **Options > Mods**, so you need no extra menu mod.
- The config file has the same name, options and defaults as the Fabric mod: `config/paperdoll-client.toml`.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Can the doll stay on screen all the time?**  
Yes. Set **Display Time** to 0.

**Why can't I see it?**  
Check that the HUD isn't hidden with F1, that you are in first person, and that the action you are doing is on under **Display Actions**. The doll also hides while you are invisible or in spectator mode.

**It covers something else on my screen. What can I do?**  
Pick another **Anchor Point**, or move it with **Offset X** and **Offset Y**. A smaller **Scale** helps too.

**Can I use my Fabric config?**  
Yes. Copy `config/paperdoll-client.toml` over.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-paper-doll`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-paper-doll/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Paper Doll belong to **Fuzss**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-paper-doll/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/paper-doll), [source code](https://github.com/Fuzss/paperdoll), MPL-2.0
- Puzzles Lib and Forge Config API Port: by Fuzss, [MPL-2.0](https://github.com/Fuzss/puzzleslib), ported along with it
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MPL-2.0, the same as the original: [LICENSE.md](LICENSE.md). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth), [LICENSE-configscreen](LICENSE-configscreen), [LICENSE-forge](LICENSE-forge), [LICENSE-night-config](LICENSE-night-config). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
