# Powah! Horizon

An unofficial port of [Powah! (Rearchitected)](https://github.com/Technici4n/Powah) to
[Horizon](https://github.com/horizon-rust/horizon), the native Rust rewrite of Minecraft: Java Edition.
The logic is rewritten in Rust from the original's 26.3 branch and keeps its numbers, ids and quirks.

**Runs on:** Minecraft 26.4.1, Horizon Nightly 2026-12-24 (`ee172b7`).

## What's in it

- **Generators:** Furnator, Magmator, Thermo Generator, Solar Panel and the Reactor (3×4×3), in seven tiers.
- **Storage and transport:** Energy Cells (and the creative one), batteries, Energy Cables, Ender Cells and Ender Gates with their channels.
- **Charging:** Energy Hopper, Energy Discharger and Player Transmitter with its Binding Cards.
- **Energizing:** the Energizing Orb and Rods, with the original's recipes.
- **The rest:** the Wrench, materials, uraninite ore generation, recipes, loot, advancements and nine translations.

## Good to know

- Don't turn it on together with the registry's `powah`. That is a different, independent port that owns the same ids.
- Moving a world from that `powah` hasn't been tested. Back the world up first.
- It is a native mod: the launcher compiles it for your instance, and its code runs with your rights.
- It makes no network requests. The Ender network is saved through Horizon's own world data API.

## Differences from the original

- The guidebook has no pages: it needs GuideME, which Horizon doesn't have. The book item does nothing.
- Blocks can't be waterlogged.
- Curios slots aren't charged.
- Heat sources and coolants are fixed in the code: data packs can't add any.
- The Energy Hopper charges any block with an item capability, not only vanilla containers.
- The Furnator has no flame particles or sound.
- A reactor is taken apart one tick after a part breaks.

Some oddities are the original's and were kept on purpose:

- Turning the reactor's Auto Mode off while it is stopped leaves it stopped.
- The reactor reads redstone only at its core: use the middle block of a side, on the bottom layer.
- "Generating" shows an estimate even while the reactor is stopped.

## Building

```sh
horizon-launcher native-build path/to/powah_horizon --server-output OUT --version nightly-2026-12-24-ee172b7
```

## Credits and licence

Powah! was created by owmii and is maintained by Technici4n, with shartte and other contributors. Its textures are by
the original's artists, among them Cyn and SammySemicolon. The original and this port are under
[LGPL-3.0-only](LICENSE); see [LICENSE-NOTICE.md](LICENSE-NOTICE.md).

This port was written with the help of an AI assistant (Claude) and tested in game by SmileZ115. It isn't made or
supported by Powah!'s authors: please report problems [here](https://github.com/SmileZ115/powah_horizon/issues), not to them.
