<img src="icon.png" width="96" align="right" alt="">

# Do a Barrel Roll for Horizon

**Fly the elytra like a plane: the mouse rolls and pitches, and the view tilts with you.**

A port of the Fabric mod [Do a Barrel Roll](https://modrinth.com/mod/do-a-barrel-roll) by **enjarai** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Rolling in the air with an elytra](screenshots/roll.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [3.8.5-h2](https://github.com/ItsTheLemon/horizon-do-a-barrel-roll/releases/tag/v3.8.5-h2) | [do_a_barrel_roll-3.8.5-h2.hmod](https://github.com/ItsTheLemon/horizon-do-a-barrel-roll/releases/download/v3.8.5-h2/do_a_barrel_roll-3.8.5-h2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [3.8.5-h1](https://github.com/ItsTheLemon/horizon-do-a-barrel-roll/releases/tag/v3.8.5-h1) | [do_a_barrel_roll-3.8.5-h1.hmod](https://github.com/ItsTheLemon/horizon-do-a-barrel-roll/releases/download/v3.8.5-h1/do_a_barrel_roll-3.8.5-h1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [3.8.5-26.3-h1](https://github.com/ItsTheLemon/horizon-do-a-barrel-roll/releases/tag/v3.8.5-26.3-h1) | [do_a_barrel_roll-3.8.5-26.3-h1.hmod](https://github.com/ItsTheLemon/horizon-do-a-barrel-roll/releases/download/v3.8.5-26.3-h1/do_a_barrel_roll-3.8.5-26.3-h1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

In the normal game, an elytra flies like a walking player looks around: you can turn and look up or down, but you never tilt. Loops and rolls are not possible, because the view stops when you look straight up.

With this mod you fly more like a small plane. Move the mouse sideways and the whole view rolls. Pull the mouse back while you are tilted and you go through a curve. Keep pulling and you fly a loop. You steer left and right with A and D. When you land, the view levels out and everything is normal again.

## Features

- **Real rolls.** While you glide, the mouse rolls you left and right and moves your nose up and down. There is no limit, so loops and upside down flight work.
- **Every axis on keys.** A and D turn the nose left and right. You can also put pitch and roll on keys, in the game's key settings.
- **Banking.** When you tilt, you slowly turn to that side, as a plane does. You can change how strong this is or turn it off.
- **Automatic righting.** If you like, the view turns itself upright again when you are tilted by 90 degrees or less. This helps against motion sickness. It starts off.
- **Momentum mouse.** The mouse can work like a stick: the further you push it, the faster you keep turning. A line at the crosshair shows how far. It starts off.
- **Choose when it starts.** The mod can start with the elytra, need one more jump, or be switched in flight with a jump.
- **Horizon line.** A line around your crosshair shows where level is. It starts off.
- **Thrust.** An option to speed up with W without rockets. It starts off, and it only works where the server or world allows it.
- **Server rules.** Servers with the original mod can allow thrust or keep the mod switched on. The mod follows that and tells you.
- **Your own formulas.** If you like math, you can change the formulas behind banking and control strength in the *Advanced* tab.

## Getting started

1. Put the mod in your mods folder and start the game.
2. Put on an elytra, jump from a high place, and press jump again in the air.
3. Move the mouse left or right to roll, and up or down to move the nose. Use A and D to turn.
4. Press **I** to turn the mod off or on.
5. Open **Options > Mods > Do a Barrel Roll > Config** to change the sensitivity.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Halfway through a roll](screenshots/banking.jpg)
*Halfway through a roll*

![Leaning into a turn over a village](screenshots/roll1.jpg)
*Leaning into a turn over a village*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Toggle Enabled | `I` | Turns the mod on or off. |
| Yaw Left | `A` | Turns the nose to the left. |
| Yaw Right | `D` | Turns the nose to the right. |
| Pitch Up | `not set` | Moves the nose up. |
| Pitch Down | `not set` | Moves the nose down. |
| Roll Left | `not set` | Rolls to the left. |
| Roll Right | `not set` | Rolls to the right. |
| Thrust Forward | `W` | Speeds up, if thrusting is on and allowed. |
| Thrust Backward | `not set` | Thrust the other way. |
| Toggle Thrusting | `not set` | Turns thrusting on or off. |
| Open Config | `not set` | Opens the settings. |

## Settings

<details>
<summary><b>General</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Mod Enabled | on | The main switch, the same as the I key. |

</details>

<details>
<summary><b>General: Controls</b> (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Switch Roll and Yaw | off | Moving the mouse sideways turns you instead of rolling you, which is closer to the normal game. Set roll keys if you still want to roll. |
| Invert Pitch | off | Turns mouse up and down around. |
| Use Momentum Based Mouse | off | The mouse works like a stick. |
| Momentum Mouse Deadzone | 0.2 | How far you must push before the momentum mouse turns you. |
| Activation Behaviour | Vanilla | *Vanilla* starts with the elytra. *Triple Jump* needs one more jump to glide. *Hybrid* glides as usual and turns the mod on with the next jump. *Hybrid Toggle* turns it on and off with each jump. |
| Disable When Submerged | on | Turns the mod off while you are under water. |

</details>

<details>
<summary><b>General: HUD</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Show Horizon Widget | off | Shows a horizon line around the crosshair. |
| Show Momentum Mouse Widget | on | Shows the push of the momentum mouse at the crosshair. |

</details>

<details>
<summary><b>General: Flight Options</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Enable Banking | on | Turns you to the side you tilt to. |
| Banking Strength | 20 | How strong banking is, from 0 to 100. |
| Simulate Control Surface Efficacy | off | Makes steering weaker when you fly slowly. This is an experiment of the original author. |
| Automatic Righting | off | Turns the view upright by itself. |
| Righting Strength | 50 | How strong that is, from 0 to 100. |

</details>

<details>
<summary><b>General: Thrusting Options</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Enable Thrusting | off | Lets you speed up with a key. |
| Max Thrusting Speed | 2.0 | The top speed, in blocks per tick. |
| Thrusting Acceleration | 0.1 | How fast you get there. |
| Show Thrusting Particles | on | Leaves smoke behind you. |

</details>

<details>
<summary><b>General: Miscellaneous</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Enable Easter Eggs | on | Allows a small joke. Name an elytra *Do a Barrel Roll* and roll all the way round. |

</details>

<details>
<summary><b>Sensitivity: Smoothing</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Pitch | 1.0 | How soft up and down movement is. 0 turns it off. |
| Yaw | 2.5 | The same for turning. |
| Roll | 1.0 | The same for rolling. |

</details>

<details>
<summary><b>Sensitivity: Mouse and Keyboard Sensitivity</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Pitch | 1.0 | How fast the nose moves up and down. |
| Yaw | 0.4 | How fast you turn. |
| Roll | 1.0 | How fast you roll. |

</details>

<details>
<summary><b>Advanced</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Banking X Function | `sin($roll * TO_RAD) * cos($pitch * TO_RAD) * 10 * $banking_strength` | How much banking turns you. |
| Banking Y Function | `(-1 + cos($roll * TO_RAD)) * cos($pitch * TO_RAD) * 10 * $banking_strength` | How much banking moves the nose. |
| Elevator (Pitch), Aileron (Roll), Rudder (Yaw) | `$velocity_x * $look_x + $velocity_y * $look_y + $velocity_z * $look_z` | Three fields with the same default. They say how well each control works if *Simulate Control Surface Efficacy* is on. |

</details>

<details>
<summary><b>Server (only if you may change it)</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Force Mod Enabled | off | Players can't turn the mod off. |
| Allow Thrusting | off | Lets players use thrust. |
| Kinetic Damage Type | Vanilla | Damage when you fly into a wall: Vanilla, High Speed, None or Insta-kill. |

</details>

## Differences from the Fabric mod

- It is a client mod only. On a server with the original mod it follows that server's rules.
- You do not see other players roll, even on a server with the original mod. Your own roll is sent to such a server.
- Controllers are not supported. The *Controller Sensitivity* options are in the settings but do nothing.
- *Force Mod Installed* and *Installed Check Timeout* do nothing in your own world. They only matter on a server that runs the original mod.
- The settings screen is built in. You do not need to install YACL or Mod Menu.
- If rolling with the mouse feels off, please report it.

## Multiplayer

It changes how the elytra is steered. Some servers don't allow that. Check the rules first. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Thrusting does not work. Why?**  
The server must allow it. In your own world, turn on cheats or *Allow Thrusting*. Then turn on *Enable Thrusting*.

**Can I fly almost like in the normal game?**  
Yes. Turn on *Switch Roll and Yaw* and *Automatic Righting*. You can still do loops, and roll with keys you set yourself.

**I get motion sick. What helps?**  
Turn on *Automatic Righting* and lower the *Roll* sensitivity.

**Is it allowed on servers?**  
Some servers don't allow it, because it changes how the elytra is steered. Loops can look like odd camera moves to anti-cheat. Check the rules first.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-do-a-barrel-roll`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-do-a-barrel-roll/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Do a Barrel Roll belong to **enjarai**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-do-a-barrel-roll/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/do-a-barrel-roll), [source code](https://codeberg.org/enjarai/do-a-barrel-roll), GPL-3.0-only
- YetAnotherConfigLib: by isXander, [LGPL-3.0](https://github.com/isXander/YetAnotherConfigLib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

GPL-3.0-only, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-yacl](LICENSE-yacl). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
