<img src="icon.png" width="96" align="right" alt="">

# Extreme Sound Muffler for Horizon

**Mute or lower almost any single sound, everywhere or only around a place.**

A port of the Fabric mod [Extreme Sound Muffler](https://modrinth.com/mod/extreme_sound_muffler) by **LeoBeliik** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Open the list from your inventory and mute single sounds](screenshots/mute.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [4.6.0-horizon.5](https://github.com/ItsTheLemon/horizon-extreme-sound-muffler/releases/tag/v4.6.0-horizon.5) | [extremesoundmuffler-4.6.0-horizon.5.hmod](https://github.com/ItsTheLemon/horizon-extreme-sound-muffler/releases/download/v4.6.0-horizon.5/extremesoundmuffler-4.6.0-horizon.5.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [4.6.0-horizon.4](https://github.com/ItsTheLemon/horizon-extreme-sound-muffler/releases/tag/v4.6.0-horizon.4) | [extremesoundmuffler-4.6.0-horizon.4.hmod](https://github.com/ItsTheLemon/horizon-extreme-sound-muffler/releases/download/v4.6.0-horizon.4/extremesoundmuffler-4.6.0-horizon.4.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [4.6.0-26.3-horizon.4](https://github.com/ItsTheLemon/horizon-extreme-sound-muffler/releases/tag/v4.6.0-26.3-horizon.4) | [extremesoundmuffler-4.6.0-26.3-horizon.4.hmod](https://github.com/ItsTheLemon/horizon-extreme-sound-muffler/releases/download/v4.6.0-26.3-horizon.4/extremesoundmuffler-4.6.0-26.3-horizon.4.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

Some sounds in Minecraft are fine once and terrible after an hour. The villagers in your trading hall, the pistons of a farm, the rain on the roof. The game only has sliders for whole groups, so to quiet one noisy mob you would lose others you need to hear.

With this mod you pick single sounds. When something annoys you, open the list of recent sounds. The culprit is near the top. Mute it or turn it down, and everything else stays as loud as it was. If a sound only bothers you in one place, set an anchor there and it is quiet only around that spot.

## Features

- **Recent sounds.** The first list you see holds what you just heard, newest on top. You don't need to know the name of a sound to find it.
- **Volume for each sound.** Click the muffle button to mute a sound, then click or drag on its row to set a volume from 0% to 90%. Click the button again to give the sound back its full volume.
- **Listen before you muffle.** The play button next to a sound plays it once at normal volume, so you can check that it is the right one.
- **Five lists and a search.** *Recent*, *All*, *Muffled*, *Mods* and *Blocks*. Type in the search box to filter the list you are in. Right-click the box to clear it.
- **Muffle a whole block.** In *Blocks* one click covers the break, fall, hit, place and step sound of a block. Other blocks that use the same sounds get quiet too.
- **Muffle a whole mod.** In *Mods* one click covers all sounds of a mod, or of Minecraft itself. This works when the shown name, in small letters, is also the id of the mod. To set a volume other than the default, change it in *Muffled*.
- **Anchors.** An anchor is a spot with a range of 1 to 32 blocks, and its sounds are muffled only when they come from inside that range. You can make many, name them, move them and delete them. Each singleplayer world has its own.
- **Mute a place completely.** In the *ANCHORS* tab the *Recent* list has an extra row called *EVERYTHING*. It muffles every sound inside that anchor.
- **Pause it.** One button stops all muffling and starts it again without losing your lists. It is always on again when you join a world.
- **A button in the inventory.** A small button in the survival inventory and in the Creative inventory tab opens the mod. Hold the right mouse button on it to drag it somewhere else, or switch it off in the settings file.
- **Light or dark.** The screen has a light and a dark look, and its buttons can sit on the left instead of the right.

## Getting started

1. Install the mod and join a world.
2. Wait until you hear a sound you don't like.
3. Open your inventory and click the small speaker button.
4. Find the sound in *Recent*. Use the play button to check it, then click the muffle button next to it.
5. To make it quieter instead of silent, click or drag on the row of the sound.
6. For one place only, open the *ANCHORS* tab, make a new anchor, press *Set Anchor* to use where you stand, give it a name, accept, and muffle sounds there.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![The sounds you just heard](screenshots/sounds.jpg)
*The sounds you just heard*

![The button in the inventory](screenshots/inventory.jpg)
*The button in the inventory*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Open sound muffler screen | `not set` | Opens the mod without the inventory. Pressing it again closes the screen. |

## Settings

<details>
<summary><b>General settings (in `config/extremesoundmuffler.json5`, restart the game after a change)</b> (8)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| forbiddenSounds | "ui.", "music.", "ambient." | Sounds with one of these texts in their name are left out of *Recent* |
| forbiddenMods | "fabricloader", "neoforge", "java", "mixinextras", "fiber", "extremesoundmuffler" | Mods that are left out of the *Mods* list |
| useGlobalMuffledSounds | false | Keeps the muffled sounds in one folder that several game folders can share. There is a button for it on the screen. |
| lawfulAllList | false | Set it to true to also leave the forbidden sounds out of the *All* list |
| defaultMuteVolume | 0 | The volume a sound gets when you click muffle, from 0 (silent) to 0.9 |
| leftButtons | false | Puts the muffle and play buttons on the left side |
| showTip | true | Shows a small tip to support the original author when 10 or more sounds are muffled. *Never* on the tip turns it off. |
| useDarkTheme | false | Uses the dark look |

</details>

<details>
<summary><b>Inventory button settings (same file)</b> (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| disableInventoryButton | false | Removes the button from the survival inventory |
| invButtonHorizontal | 75 | Place of that button from the left. Dragging it in the game sets this. |
| invButtonVertical | 7 | Place of that button from the top |
| disableCreativeInventoryButton | false | Removes the button from the Creative inventory |
| creativeInvButtonHorizontal | 2 | Place of the Creative button from the left |
| creativeInvButtonVertical | 2 | Place of the Creative button from the top |

</details>

<details>
<summary><b>Anchor settings (same file)</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| disableAnchors | false | Turns anchors off and hides their tab |
| maxAnchorRange | 32 | The biggest range an anchor can have, in blocks. Very high values can slow the game down. |

</details>

## Differences from the Fabric mod

- A muffled sound can't get louder than it would be without the mod at the volume you set for its category. In the Fabric mod it can.
- The shared folder for muffled sounds is the right one on macOS only. On Windows and Linux it is not the folder the Fabric mod uses, so lists are not shared with it. The normal lists work everywhere.
- The *Mods* list shows your Horizon mods and Minecraft.
- In *Blocks*, wall versions such as wall torches are not listed on their own. They are covered by the standing block.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Why is 50% much quieter than half?**  
The mod lowers both the sound and its category, so 50% ends up near a quarter of the normal loudness. The Fabric mod does the same. Pick a higher value if it is too quiet.

**I deleted my last anchor and it came back. Why?**  
An empty anchor list is not saved, also in the Fabric mod. Remove the sounds from the anchor instead. Or close the game and delete `anchors.dat` in the folder named after your world, inside `ESM` in the game folder.

**Are my muffled sounds separate for each world?**  
No. The general list is one for the whole game folder. Anchors are saved for each singleplayer world. All servers share one set of anchors.

**What does the trash button delete?**  
In *Recent* it empties the list of recent sounds. In the other lists it removes all your general muffled sounds, also when the *ANCHORS* tab is open. The Fabric mod does the same.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-extreme-sound-muffler`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-extreme-sound-muffler/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Extreme Sound Muffler belong to **LeoBeliik**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-extreme-sound-muffler/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/extreme_sound_muffler), [source code](https://github.com/LeoBeliik/ExtremeSoundMuffler), LGPL-3.0
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

LGPL-3.0, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
