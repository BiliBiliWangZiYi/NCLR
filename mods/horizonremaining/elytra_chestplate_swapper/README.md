<img src="icon.png" width="96" align="right" alt="">

# Elytra Chestplate Swapper for Horizon

**Swap between your elytra and chestplate with one key.**

A port of the Fabric mod [Elytra Chestplate Swapper](https://modrinth.com/mod/elytra-chestplate-swapper) by **Saphjyr** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![One key swaps chestplate and elytra](screenshots/swap.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [2.1.0-h1](https://github.com/ItsTheLemon/horizon-elytra-chestplate-swapper/releases/tag/v2.1.0-h1) | [elytra_chestplate_swapper-2.1.0-h1.hmod](https://github.com/ItsTheLemon/horizon-elytra-chestplate-swapper/releases/download/v2.1.0-h1/elytra_chestplate_swapper-2.1.0-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [2.1.0](https://github.com/ItsTheLemon/horizon-elytra-chestplate-swapper/releases/tag/v2.1.0) | [elytra_chestplate_swapper-2.1.0.hmod](https://github.com/ItsTheLemon/horizon-elytra-chestplate-swapper/releases/download/v2.1.0/elytra_chestplate_swapper-2.1.0.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [2.1.0-26.3](https://github.com/ItsTheLemon/horizon-elytra-chestplate-swapper/releases/tag/v2.1.0-26.3) | [elytra_chestplate_swapper-2.1.0-26.3.hmod](https://github.com/ItsTheLemon/horizon-elytra-chestplate-swapper/releases/download/v2.1.0-26.3/elytra_chestplate_swapper-2.1.0-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

An elytra and a chestplate use the same armor slot. So every flight starts and ends in the inventory: open it, find the other item, put it on, put the old one away. That is slow, and it is dangerous when you land next to a fight.

This mod does the whole change with one key. Press it before you jump and the elytra is on. Press it again after you land and the chestplate is back on. The item you took off goes into the slot the other one came from, so your inventory stays in order.

## Features

- **One key, both ways.** If you wear a chestplate, the key puts on your elytra. If you wear an elytra, it puts on your chestplate. With nothing in the chest slot, it puts on the elytra.
- **The two items trade places.** What you take off goes into the exact slot the new item came from. Nothing is dropped and nothing moves to a random slot.
- **Works in the world and in the inventory.** Press the key while you play, in your survival inventory, or in the Inventory tab of the Creative menu. Chat, chests, the pause menu and the other Creative tabs ignore it.
- **A fixed search order.** If you carry more than one, the mod takes the first it finds. It looks through the main inventory from the top left, then the off hand, then the hotbar. Put your best one furthest to the top left.
- **The off hand counts too.** An elytra or chestplate in your off hand can be put on. The old item then goes to your off hand.
- **Leaves other items alone.** If you wear something in the chest slot that is not an elytra or a chestplate, the key does nothing. It also does nothing when you don't carry the other item.
- **Items from other mods.** Any item that lets you glide counts as an elytra. Any chest armor with "chestplate" in its item id counts as a chestplate.

## Getting started

1. Install the mod and join a world.
2. Put an elytra in your inventory and wear a chestplate.
3. Press the grave key (the one left of 1 on a US keyboard). The elytra goes on and the chestplate takes its old slot.
4. Press the key again to change back.
5. If that key is hard to reach on your keyboard, open **Options > Controls > Key Binds**, find *Elytra Chestplate Swapper* and change *Swap elytra*.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Chestplate on](screenshots/chestplate.jpg)
*Chestplate on*

![One press later: elytra on](screenshots/elytra.jpg)
*One press later: elytra on*

![It works in the inventory too](screenshots/before.jpg)
*It works in the inventory too*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Swap elytra | Grave key (left of 1) | Swaps the elytra and the chestplate |

## Differences from the Fabric mod

- There are no known differences in what it does. The default key, the search order and the places where it works are the same as in the Fabric mod.

## Multiplayer

It moves inventory items for you when you press the key. Some servers don't allow that. Check the rules first. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Where are the settings?**  
There are none. The only thing to change is the key, under **Options > Controls > Key Binds**.

**It took the wrong elytra. How do I choose?**  
Move the one you want closer to the top left of your main inventory. The hotbar is searched last.

**It changed twice. Why?**  
While you play, a held key repeats, and each repeat swaps again. Tap the key instead of holding it.

**Can I use it on a server?**  
It works with any server, because it only does the inventory clicks you would do by hand. But it moves items for you, and some servers don't allow that. Check the rules first.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-elytra-chestplate-swapper`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-elytra-chestplate-swapper/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Elytra Chestplate Swapper belong to **Saphjyr**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-elytra-chestplate-swapper/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/elytra-chestplate-swapper), [source code](https://github.com/Saphjyr/ElytraChestplateSwapper2), CC0-1.0
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

CC0-1.0, the same as the original: [LICENSE](LICENSE). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
