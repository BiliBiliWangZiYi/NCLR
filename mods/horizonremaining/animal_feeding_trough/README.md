# Animal Feeding Trough (Horizon)

Troughs that feed the animals around them, so they breed on their own, for [Horizon](https://playhorizon.dev).
An unofficial port of [Animal Feeding Trough](https://modrinth.com/mod/animal_feeding_trough) by Slexom.
The original author did not make this port and does not support it.

Every wood has a trough of its own too, after the idea of
[More Feeding Trough Variants](https://modrinth.com/mod/more-feeding-trough-variants) by pnku. Their look is made of
the game's own planks and stripped wood; no files of that mod are used.

- Put food in by hand or with hoppers. Hungry adults within 8 blocks (goats, frogs, camels, armadillos and axolotls: 10)
  come, eat one piece and are ready to breed.
- An axolotl eats tropical fish, and only from a trough under water.
- With no player near, the trough gathers experience. Sneak and use it with an empty hand to get it.
- Copper golems bring food to troughs that are empty or hold the same food, before they go to chests.
- A comparator reads how full it is.
- Five slabs of one wood, in the shape of a U, make that wood's trough. Any of them turns into the plain trough.
- Wooden troughs burn as fuel; crimson and warped ones don't, and survive fire and lava.
- In multiplayer, the server and every player need the same version.

## Differences from the originals

- Poplar has a trough as well. The variants are `animal_feeding_trough:<wood>_feeding_trough`, so worlds from the Java
  mods don't carry their wooden troughs over.
- Slabs of different woods don't make a trough, as with More Feeding Trough Variants.
- Copper golems put only animal food into troughs, not just any item.
- Turtles go to the trough before they go to water or home.
- An animal that cannot get to a trough gives up for a while.
- Mules don't eat, as they never have young.
- Merged experience orbs give all their points.

## How it was made

This port was vibe coded: D4ntyk directed it, and AI agents wrote the code, including
[Claude](https://github.com/claude).

## Licence

CC0-1.0, like the original's repository. See `LICENSE` and `NOTICE`.