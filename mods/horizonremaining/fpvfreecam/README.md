<img src="icon.png" width="96" align="right" alt="">

# FPV Freecam for Horizon

**Fly a simulated FPV drone as your camera, with a gamepad or a real radio controller, while your player stays where they are.**

A port of the Fabric mod [FPV Freecam](https://modrinth.com/mod/fpv-freecam) by **Kieran Beals** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same flight physics, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![A flight over the hills: two turns and a full roll](screenshots/flight.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [0.5.263-h1](https://github.com/ItsTheLemon/horizon-fpv-freecam/releases/tag/v0.5.263-h1) | [fpvfreecam-0.5.263-h1.hmod](https://github.com/ItsTheLemon/horizon-fpv-freecam/releases/download/v0.5.263-h1/fpvfreecam-0.5.263-h1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [0.5.263-26.3-h1](https://github.com/ItsTheLemon/horizon-fpv-freecam/releases/tag/v0.5.263-26.3-h1) | [fpvfreecam-0.5.263-26.3-h1.hmod](https://github.com/ItsTheLemon/horizon-fpv-freecam/releases/download/v0.5.263-26.3-h1/fpvfreecam-0.5.263-26.3-h1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 27 December 2026). The 26.3 file is for people who run their own developer build made from Nightly 2026-12-20, and it was tested on such a build. With the normal launcher, take the 26.4.1 file.

## About

FPV pilots fly small racing drones through a camera on the drone. This mod puts that into Minecraft. Press a button on your controller and the camera leaves your player and becomes a drone, with motors, weight, drag and a battery. It doesn't hold itself level: you tilt it, and it goes where you tilt it.

You need a gamepad or a radio controller. There are no keyboard flight controls, the same as in the original.

## Features

- **Real drone physics.** Motors that need time to spin up, drag, battery sag, prop wash when you drop fast, and thinner air high up.
- **Gamepads and radio controllers.** Bind each button by pressing it and each stick by moving it. The stick's range is measured for you. Every controller keeps its own bindings.
- **Betaflight-style rates.** Base rate, max rate boost and expo for roll, pitch and yaw, with a live graph of the curve.
- **Crashes.** Touch something gently and you scrape along it, hit it hard and you crash. You choose what happens next.
- **You choose what is solid.** Water, lava, leaves, glass, doors, entities, vines and grass can each be on or off.
- **3D mode.** Reverse thrust below the middle of the stick, for flying upside down.
- **Stick display and F3 lines.** See your sticks while you fly, and speed, throttle, battery sag and rates in F3.
- **Your player stays safe.** Take damage and you are back in your body at once.

## Getting started

1. Connect your controller and open **Options > Mods > FPV Freecam > Config**.
2. Click **Controller** until it shows yours. For a radio, bind the arm button and the four sticks.
3. **On a gamepad, turn on *Invert Throttle*** if pushing the left stick up lowers the power. It starts off, the same as in the original.
4. Close the menu and press the arm button (**Start** on a gamepad). The drone starts at your eyes and always faces south, as in the original.
5. Give it throttle. The left stick is throttle and turning, the right stick is tilting.
6. To stop, press **Escape** or any movement key.

It is hard at first, like a real drone. Lower the *Max Rate Boost* values and raise *Expo* for a calmer start.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Leaning into a turn, with the stick display](screenshots/banking.jpg)
*Leaning into a turn, with the stick display*

![The rate graph follows the values as you change them](screenshots/rates.gif)
*The rate graph follows the values as you change them*

![The settings screen](screenshots/config.jpg)
*The settings screen*

![Speed, throttle and rates in F3](screenshots/f3.jpg)
*Speed, throttle and rates in F3*

## Controls

| Action | Default | What it does |
| --- | --- | --- |
| Arm | `Start` | Launches the drone, or starts the motors again. |
| Disarm | `Back` | Stops the motors. The camera stays with the drone. |
| Reset | not set | Back to your player. |
| Throttle, yaw | left stick | Power, and turning left and right. |
| Pitch, roll | right stick | Tilting forward, back and to the sides. |
| Camera angle | `Up` and `Down` arrow keys | Tilts the camera while you fly. The new angle is saved. |
| Leave | `Escape` or a movement key | Back to your player. |

## Settings

<details>
<summary><b>Controller: Controller Selection</b> (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Controller | none | Select the gamepad or radio controller to use for FPV flight. |

</details>

<details>
<summary><b>Controller: Flight Buttons</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Arm Drone | Start | Starts the motors and lets throttle control the drone. |
| Disarm Drone | Back | Stops the motors but keeps camera detached. |
| Reset | not set | Exit to the player camera. Also used for post-crash reset when configured. |

</details>

<details>
<summary><b>Controller: Flight Sticks</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Throttle | left stick, up and down | Controls climb and motor power. Move the throttle stick through its full range to bind and calibrate it. |
| Yaw | left stick, sideways | Turns the drone left or right. Move the yaw stick through its full range to bind and calibrate it. |
| Pitch | right stick, up and down | Tilts the camera nose down or up for forward and backward movement. Move the pitch stick through its full range to bind and calibrate it. |
| Roll | right stick, sideways | Tilts the drone left or right. Move the roll stick through its full range to bind and calibrate it. |

</details>

<details>
<summary><b>Controller: Stick Direction</b> (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Invert Throttle | no | Flip throttle if pushing the stick up lowers power instead of raising it. |
| Invert Yaw | no | Flip yaw if left and right turns feel backward. |
| Invert Pitch | no | Flip pitch if pushing forward tilts the drone the wrong way. |
| Invert Roll | no | Flip roll if left and right tilt feel backward. |
| Stick Deadzone | 0 | Ignores small stick movement near center to stop drift. Raise it if the drone moves when sticks are centered. |
| In-flight Camera Angle Adjust | yes | Lets controller input change camera angle while flying. |

</details>

<details>
<summary><b>Drone Feel: Camera and Throttle</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Camera Angle | 30 deg | Tilts the FPV camera upward. Higher angles are better for fast forward flight; lower angles are easier for slow flying. |
| Hover Throttle Point | 0.34 | Sets where the throttle stick feels centered around hover. Lower values put hover lower on the stick. |
| Throttle Expo | 0.22 | Softens throttle around the hover point for smoother height control. |
| 3D Mode | no | Centers throttle at zero thrust. Above center climbs; below center produces reverse thrust downward. |

</details>

<details>
<summary><b>Drone Feel: Power and Weight</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Power | 8 | Controls how much thrust the drone has compared with its weight. Higher values climb faster and recover from dives sooner. |
| Gravity | 9.81 m/s2 | How fast the drone falls, independent of thrust. Raise it to cut the floaty feel and drop faster; lower it for moon-like flight. Higher gravity also pushes the hover point higher on the stick. (Earth = 9.81) |
| Weight | 0.72 kg | Changes how heavy the drone feels. Heavier drones carry momentum longer and need more room to stop. |
| Motor Spool Up Time | 0.025 s | How long motors take to reach higher power. Lower values make throttle punchier. |
| Motor Spool Down Time | 0.04 s | How long motors take to reduce power. Higher values make drops and throttle cuts feel softer. |

</details>

<details>
<summary><b>Drone Feel: Rotation Response</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Roll Response Time | 0.044 s | How quickly the drone reaches the requested roll rate. Lower values feel sharper. |
| Pitch Response Time | 0.047 s | How quickly the drone reaches the requested pitch rate. Lower values feel sharper. |
| Yaw Response Time | 0.07 s | How quickly the drone reaches the requested yaw rate. Lower values feel sharper. |

</details>

<details>
<summary><b>Drone Feel: Drag</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Forward Drag | 0.018 | Air resistance while moving forward or backward. Higher values slow forward flight more quickly. |
| Side Drag | 0.055 | Air resistance while sliding sideways. Higher values make side movement bleed off faster. |
| Vertical Drag | 0.03 | Air resistance while climbing or falling. Higher values make vertical speed settle faster. |

</details>

<details>
<summary><b>Realism and Crashes: Realism</b> (7)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Battery Sag Strength | 0.55 | Reduces available power during hard throttle, like a real battery under load. |
| Maximum Sag Power Loss | 0.12 | Caps how much power battery sag can remove. Lower values keep the drone more consistent. |
| Sag Recovery Time | 1.8 s | How long power takes to recover after heavy throttle use. |
| Prop Wash on Descent | 0.35 | Adds wobble when dropping through disturbed air. Raise it for more real FPV turbulence. |
| Motor Load Imperfection | 0.3 | Adds small unevenness under throttle so the drone feels less perfectly digital. |
| Thinner Air at Altitude | yes | The higher you climb, the more throttle you need to keep climbing. |
| Max Thrust Loss at Altitude | 0.2 | How much thrust thin air can remove at extreme height (around 3x the build limit). Lower is more forgiving. |

</details>

<details>
<summary><b>Realism and Crashes: Crashes</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Glancing Hit Speed | 3 m/s | Impacts below this speed are treated as light bumps instead of full crashes. |
| Hard Crash Speed | 8.5 m/s | Impacts above this speed can trigger a hard crash even if the hit is brief. |
| Hard Crash Energy | 40 | Impact force needed for a hard crash. Raise it if crashes feel too sensitive. |
| Crash Reset Mode | Exit To Player | What happens after a crash: back to the player, *Quick Rearm* on the spot, *Checkpoint Respawn*, or *No Collision*. |
| Exit FPV When Player Takes Damage | yes | Returns to the player immediately if your Minecraft character takes damage while flying. |

</details>

<details>
<summary><b>Collisions: Collision Materials</b> (8)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Water | yes | Crash when the drone enters water. |
| Lava | yes | Crash when the drone enters lava. |
| Leaves | yes | Collide with leaf blocks. |
| Glass | no | Collide with glass blocks and panes. |
| Doors | yes | Collide with closed doors. |
| Entities | yes | Collide with players, mobs, and other entities. |
| Vines | yes | Collide with vines instead of flying through them. |
| Grass | yes | Collide with grass, tall grass, ferns, bushes, flowers, and similar plants. |

</details>

<details>
<summary><b>Rates</b> (9)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Roll Base Rate | 1.15 | Sets how quickly the drone rolls near the center of the stick. Higher values feel more sensitive. |
| Roll Max Rate Boost | 0.72 | Adds extra roll speed near full stick. Raise it for faster flips and rolls. |
| Roll Expo | 0.15 | Softens roll around stick center while keeping full-stick speed. |
| Pitch Base Rate | 1.1 | Sets how quickly the drone pitches near the center of the stick. Higher values feel more sensitive. |
| Pitch Max Rate Boost | 0.7 | Adds extra pitch speed near full stick. Raise it for faster flips. |
| Pitch Expo | 0.15 | Softens pitch around stick center while keeping full-stick speed. |
| Yaw Base Rate | 0.95 | Sets how quickly the drone turns left or right near the center of the stick. |
| Yaw Max Rate Boost | 0.62 | Adds extra turn speed near full stick. Raise it for quicker spins. |
| Yaw Expo | 0.1 | Softens yaw around stick center while keeping full-stick turn speed. |

</details>

They are saved in `config/fpv-freecam.json`, in the same format as the original. You can copy your file over from Fabric.

## Differences from the Fabric mod

- Controllers are read by another library (gilrs instead of GLFW or SDL). A radio may number its axes and buttons differently, so bind them again if you copied your config from Fabric.
- Horizon has controller support of its own. While the drone flies, or while you bind something, your controller belongs to this mod and does nothing else.
- The settings screen is built in. You do not need to install YACL or Mod Menu.
- The F3 lines stand in Horizon's own F3 layout. Opening the F3 options stores the mod's entry there, so the list counts as customized.
- It was tested in game with Horizon's virtual controller, **not yet with a real gamepad or radio**. If yours acts up, please [report it](https://github.com/ItsTheLemon/horizon-fpv-freecam/issues) with its name.

## Multiplayer

It works on your side only and sends nothing extra to the server. Your player stands still while you fly, and only the chunks around your player are loaded. Many servers don't allow a free camera, because it lets you look around where your player isn't. Check the rules first.

## Questions

**Nothing happens when I press Start.**  
Open the settings and check that *Controller* shows your controller. It starts at *None*.

**The motors start at full power, or stick up means down.**  
Turn on *Invert Throttle*.

**The drone drifts with the sticks let go.**  
Raise *Stick Deadzone* a little. A drone also keeps any tilt you gave it: that is how they fly.

**Does the drone load new chunks?**  
No. Past your render distance there is nothing to see, and the drone stops at the edge of the loaded world.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-fpv-freecam`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-fpv-freecam/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of FPV Freecam belong to **Kieran Beals**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-fpv-freecam/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/fpv-freecam), [source code](https://git.kieranbeals.com/kieran/fpv-freecam), MPL-2.0
- YetAnotherConfigLib: by isXander, [LGPL-3.0](https://github.com/isXander/YetAnotherConfigLib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MPL-2.0, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-yacl](LICENSE-yacl). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
