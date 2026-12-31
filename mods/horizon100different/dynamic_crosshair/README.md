# Dynamic Crosshair for Horizon

The crosshair disappears when there is nothing to do, and changes its shape with what a click
would do.

This is a port to Horizon of [Dynamic Crosshair](https://modrinth.com/mod/dynamiccrosshair) by
[Crendgrim](https://github.com/Crendgrim/DynamicCrosshair), from its source at version 9.10
(commit `79cfff6`). The rules are translated from Java to Rust and simplified, and the crosshair
shapes are the original's.

Client side only: the server and other players don't need it.

## What it does

| You are | Crosshair |
|---|---|
| Looking at the sky, hands empty | hidden |
| Aiming at a block | open cross |
| Aiming at a mob or a player | diagonal cross |
| Aiming at a chest, a door, a villager | cross in square brackets |
| Holding a tool | square |
| Mining with the right tool / the wrong one | square with a green dot / a red cross |
| Holding a block, aiming where it can go | diamond |
| Holding a bow | diagonal cross |
| Holding something to throw | cross in a circle |
| Holding food while hungry, a potion | cross in round brackets |
| Holding a shield | cross with brackets below |

The attack indicator stays as the game draws it.

## Settings

In **Options > Mods > Dynamic Crosshair**, with a slider for the crosshair's size (1x to 4x).
English and Russian.

## Differences from the original

- The rules for items, blocks and mobs are shorter lists, made for vanilla content. Modded items
  are recognised by their names (`*_pickaxe`, `*_sword` and so on) or show nothing special.
- No crosshair editor, custom colors or third-person crosshair.
- The mod takes vanilla's crosshair away by inverting it a second time. A resource pack with a
  crosshair that isn't pure white, or Horizon's own custom crosshair, will not mix well with it.

## Licence

[LGPL-3.0-only](LICENSE), as the original's. Dynamic Crosshair is by Crendgrim. The icon is the
original mod's, from the same repository and under the same licence.
