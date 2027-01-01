<img src="icon.png" width="96" align="right" alt="">

# JeremySeq's Damage Indicators for Horizon

**Damage numbers, a hit marker, and an arrow that shows where the damage came from.**

A port of the Fabric mod [JeremySeq's Damage Indicators](https://github.com/JeremySeq/DamageIndicators) by **JeremySeq** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Every hit shows its damage](screenshots/damage.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [2.3.1-h1](https://github.com/ItsTheLemon/horizon-damage-indicators/releases/tag/v2.3.1-h1) | [jeremyseqsdamageindicators-2.3.1-h1.hmod](https://github.com/ItsTheLemon/horizon-damage-indicators/releases/download/v2.3.1-h1/jeremyseqsdamageindicators-2.3.1-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [2.3.1](https://github.com/ItsTheLemon/horizon-damage-indicators/releases/tag/v2.3.1) | [jeremyseqsdamageindicators-2.3.1.hmod](https://github.com/ItsTheLemon/horizon-damage-indicators/releases/download/v2.3.1/jeremyseqsdamageindicators-2.3.1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [2.3.1-26.3](https://github.com/ItsTheLemon/horizon-damage-indicators/releases/tag/v2.3.1-26.3) | [jeremyseqsdamageindicators-2.3.1-26.3.hmod](https://github.com/ItsTheLemon/horizon-damage-indicators/releases/download/v2.3.1-26.3/jeremyseqsdamageindicators-2.3.1-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

In a fight Minecraft tells you very little. Something hits you from behind and you have to turn around to find it. You hit a mob and don't know if that was a weak hit or a strong one, or if your arrow landed at all.

This mod answers those questions on your screen. A red arrow around the crosshair points to where the damage came from. A small X shows when your hit lands. Numbers rise from whatever got hurt. You can also turn on a health readout over mobs and a red edge around the screen when you are hit. Every part can be switched off or changed.

## Features

- **Damage direction arrow.** When you lose health, an arrow around the crosshair points to where the hit came from, and it turns as you turn. It fades out in a little over a second. You can change its picture, color, opacity, distance and time.
- **Hit marker.** A short X at the crosshair when something loses health because of you. It is white for a normal hit, yellow for a critical hit and red for a kill. Size, thickness, gap, time and all three colors can be changed.
- **Damage numbers.** A number rises from anything alive within 50 blocks that loses health, also when you didn't cause it. It fades after one second and doesn't show through walls.
- **Colors by damage.** The number is yellow up to 7 damage, orange above 7, red above 10 and black above 15.
- **Health over mobs.** Shows health as text over the head, for example 8 / 20, up to 20 blocks away with a clear view. It starts off. When you turn it on, it shows only for the creature you look at, or for all nearby ones if you choose that.
- **Blood overlay.** A red edge around the screen that fades after you are hit. It starts off. It works only while the direction arrow is also on.
- **Changes work at once.** The mod checks its settings file every second. Save the file while the game runs and you see the change right away.
- **Out of the way when you want.** The arrow, hit marker and blood overlay are hidden when you hide the HUD with F1, and in the third person view from the front.

## Getting started

1. Install the mod and join a world.
2. Hit a mob. You see the X at the crosshair and a number over the mob.
3. Let a mob hit you from the side. The red arrow points to it.
4. To change something, open `jeremyseqsdamageindicators.toml` in the `config` folder of the game with a text editor. Each line has an explanation above it.
5. Save the file. The game takes the new values within a second.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Damage numbers on two mobs](screenshots/numbers.jpg)
*Damage numbers on two mobs*

![The arrow shows where the hit came from](screenshots/hurt.jpg)
*The arrow shows where the hit came from*

## Settings

<details>
<summary><b>directional_indicator (the arrow)</b> (7)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| enable | true | Shows the arrow. The blood overlay also needs this on. |
| texture | "0" | Which arrow picture to use, "0" or "1" |
| distance | 0 | Moves the arrow further out from the middle of the screen |
| color | "#CE0025" | Color of the arrow as a hex code |
| alpha | 255 | Opacity, from 0 (invisible) to 255 (solid) |
| fade_out | true | The arrow gets fainter until it is gone |
| indicate_time | 25 | How long the arrow stays, in ticks. 20 ticks are one second. |

</details>

<details>
<summary><b>hitmarker (the X)</b> (8)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| enable | true | Shows the hit marker |
| duration | 5 | How long it stays, in ticks |
| size | 10 | Length of the lines |
| thickness | 1.75 | Thickness of the lines |
| gap | 3 | Empty space in the middle of the X |
| color | "#FFFFFF" | Color for a normal hit |
| crit_color | "#FFFF00" | Color for a critical hit |
| kill_color | "#FF0000" | Color when the hit kills |

</details>

<details>
<summary><b>damage_text (the numbers)</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| enable | true | Shows damage numbers |

</details>

<details>
<summary><b>health_bar (health over mobs)</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| enable | false | Shows health as text over creatures |
| only_show_target | true | Only for the creature you look at. Set it to false for all nearby ones. |

</details>

<details>
<summary><b>blood_overlay (red screen edge)</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| enable | false | Shows a red edge when you are hit. Needs the arrow to be on. |

</details>

## Differences from the Fabric mod

- Horizon's own server doesn't say who hit you. The arrow then points to where the knockback came from. A hit without knockback, such as from `/damage` or one blocked by a shield, shows no arrow.
- In the same case, a hit from exactly due east shows no arrow.
- For other players, the second number of the health text is always 20.

## Multiplayer

It shows other creatures' damage and health, which some servers don't allow. Check the rules of a server before you use it there. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Where is the settings screen?**  
There is none, the same as in the Fabric mod. All settings are in `config/jeremyseqsdamageindicators.toml`. You can edit it while you play.

**Why do I see no health over mobs?**  
That part starts off. Set `enable` to `true` under `[health_bar]`, then look at a mob within 20 blocks.

**The blood overlay is on but nothing shows.**  
It only works while `enable` under `[directional_indicator]` is `true`, and only for hits where the direction is known.

**Is it allowed on servers?**  
It shows the damage and health of other creatures, and some servers don't allow that. Check the rules before you use it there.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-damage-indicators`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-damage-indicators/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of JeremySeq's Damage Indicators belong to **JeremySeq**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-damage-indicators/issues) and not to them.

- Original mod: [source code](https://github.com/JeremySeq/DamageIndicators), MIT
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
