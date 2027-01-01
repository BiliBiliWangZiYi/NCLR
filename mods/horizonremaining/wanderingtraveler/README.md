# Wandering Traveler for Horizon

An RPG-style title when you enter a new biome or dimension, drawn as hand made 3D artwork rather
than as plain text. This is the edition for [Horizon](https://gitlab.com/horizon-rust/horizon),
written in Rust as a native mod. The Java edition is on the `main` branch.

| | |
|---|---|
| Horizon | Made for the 29 December 2026 nightly (`fbf1ec3`), which plays Minecraft 26.4.1 |
| Environment | Client only |
| Dependencies | None |
| Licence | All Rights Reserved, with a written permission for Horizon, see [Licence](#licence) |

An original mod. Not a fork or a port of any other project.

## Titles

69 hand made titles for vanilla: the Overworld, Nether and End biomes of Minecraft 26.4.1, plus the
Overworld, the Nether and the End themselves.

Five more for dimensions of other Horizon mods:

| Mod | Title |
|---|---|
| The Undergarden | The Undergarden |
| Eternal Starlight | Starlight |
| The Bumblezone | The Bumblezone |
| The Lost Cities | The Lost Cities |
| The Twilight Forest | Twilight Forest |

The four biomes of Mythic Upgrades have their artwork here too, but the Horizon version of that mod
does not generate them in the world yet (as of its version 0.2.0).

A biome or dimension without artwork is announced as plain text, with its name in the language the
game is set to, or a name made from its id when it has no translation.

A resource pack cannot add titles to this edition yet. The Java edition can do that.

## When a title shows

- A biome counts as entered three blocks in, so walking along a border does not start a title.
- After a portal, the dimension is announced first and the biome after it.
- Crossing several borders quickly shows the first title and then the place you ended up in.
- Underground, a biome that also exists at the surface stays quiet until you climb out. Cave biomes
  show.

All of this can be changed in the settings.

## Settings

27 settings in six categories, in **Options > Mods > Wandering Traveler > Config**. They cover the
size and position of titles, the colours of plain text, the timing, and when a title is shown or
skipped. A change applies at once.

Places that should never be announced go in `config/wanderingtraveler-never-show.txt`, one biome or
dimension id per line. Saving the file applies it.

## What was tested

On Windows, in single player, on Minecraft 26.4.1:

- The artwork of five vanilla titles: Plains, Desert, Ice Caves, the Nether and the End.
- The rules above for borders, portals and caves.
- The settings page: artwork, biome titles and dimension titles switched off while playing. Also the
  list of places never announced.
- The titles for other mods, with stand-in dimensions and biomes that use the same ids.

The other mods themselves had no version for Minecraft 26.4.1 on 24 December 2026. Their titles were
tested on Minecraft 26.3, with copies of the mods adapted to the build this mod used then: The
Undergarden 0.2.22, Eternal Starlight 0.2.23, The Bumblezone 0.1.8, The Lost Cities 0.1.76, and three
of the four biomes of Mythic Upgrades 0.2.0.

Multiplayer servers, Linux and macOS have not been tested.

## Building

With Horizon's mod tool, `cargo horizon-mod`:

```
cargo horizon-mod build
```

On Windows the compiled files need the Rust toolchain of the Horizon launcher
(`horizon-launcher rust install`). The unit tests run with `cargo test` once the tool has fetched the
SDK.

The images, the icon, the language file and `src/titles.rs` are generated from the Java edition and
its artwork by `tools/build.py`. They are committed, so building does not need that script.

| Path | What it holds |
|---|---|
| `src/lib.rs` | The hooks, and drawing a title |
| `src/tracker.rs` | When the player has arrived somewhere |
| `src/title_state.rs` | Fading, and the title that waits its turn |
| `src/settings.rs` | The settings page and the text file |
| `src/world.rs` | What the tracker reads from the game |

## Licence

All rights reserved, see [LICENSE](LICENSE). [GRANT.md](GRANT.md) gives the Horizon project
permission to host, review and distribute the mod, and players permission to have their launcher
compile it for their own use. Modpacks may include an unmodified package.
