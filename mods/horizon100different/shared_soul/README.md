<p align="center"><img src="icon.png" width="160" alt="A pixel heart wrapped in a chain"></p>

<h1 align="center">Shared Soul</h1>

<p align="center"><b>Multiple bodies. One soul.</b></p>

Shared Soul is a co-op survival mod for [Horizon](https://github.com/horizon-rust/horizon), the Rust version of
Minecraft: Java Edition. Everyone in the world shares one life. If your friend falls into a ravine, you feel it. If
they eat your last steak, you're both full. And if one of you dies, nobody walks away.

Only the server or the person hosting the world installs it. Everyone else just joins.

## What is shared

| Shared by everyone | Still your own |
| --- | --- |
| Health and absorption | Position and movement |
| Hunger, saturation and exhaustion | Camera, sneaking, sprinting |
| Inventory, hotbar, armor and off hand | Selected hotbar slot |
| Item durability, names and enchantments | The item on your cursor and your crafting grid |
| Experience points and levels | Respawn point |
| Status effects | Game mode |
| Ender Chest | Dimension |
| Death and respawning | |

## How it plays

- Hits, heals and food add up across all players. Two people hurt at the same moment both count.
- One stack is one stack. When two players go for the last apple together, only one of them eats it.
- When someone dies, everyone dies. The shared inventory drops **once**, where the first player fell. As soon as
  anybody respawns, everybody does.
- A Totem of Undying in the off hand protects the whole group, and is used up for the whole group.
- Poison, regeneration and natural healing count once, however many of you there are. Being together is not a
  penalty, and it's not free healing either.
- The first player to join after installing gives the soul its starting inventory, health and levels. New players add
  what they were carrying; whatever doesn't fit lands at their feet.
- Leave and come back whenever you like. You return to the soul as it is now.
- `keep_inventory` works as usual. Creative players share too. Spectators are left out until they switch back.

## Installing

You need Horizon for Minecraft **26.4.1** (Nightly 2026-12-29 or newer).

**From the launcher.** Once the mod is listed, open the launcher's **Mods** tab, search for *Shared Soul*, install it
and press Play.

**From a file.** Download `shared_soul-1.0.0.hmod` from
[Releases](https://github.com/fenomp12/shared-soul/releases) and add it to your instance in the **Mods** tab.

The launcher compiles the mod for your game the first time and asks if you trust it, as it does for every native mod.
It may also mention that the mod can add blocks and items. Horizon shows that line for every native mod; this one adds
nothing to your world.

Then host as you normally would: open your world to LAN and let your friends join. They don't need the mod.

**On a dedicated server**, put the `.hmod` project in a folder and build a server engine with it:

```sh
horizon-launcher native-build FOLDER --server-output DIR --version TAG --trust-native-code
horizon-server --dir SERVER config set engine.path=/absolute/path/to/DIR/horizon-engine
horizon-server --dir SERVER restart
```

On Windows the engine is `horizon-engine.exe`. Horizon's
[server export guide](https://github.com/horizon-rust/horizon/blob/main/docs/modding/src/how-to/native-mods/12-standalone-server-export.md)
has the details.

> **Back up your world first.** Joining merges everyone's inventories, and that can't be undone.

## Performance

The mod listens for things that change instead of comparing every inventory every tick. Walking and looking around
never touch it, and only the slots that changed are written. A light check every half second catches what the game
doesn't announce, such as exhaustion.

Time spent in the sharing logic per tick, out of the 50,000 µs a tick has:

| Players | Nobody doing anything | Everyone moving items every single tick |
| ---: | ---: | ---: |
| 2 | 0.1 µs | 1 µs |
| 10 | 0.3 µs | 9 µs |
| 50 | 2 µs | 61 µs |

Measured on a desktop PC with `cargo test --release -- --ignored --nocapture tick_cost`. It leaves out the game's own
work of reading and writing players.

## Good to know

- The total score shown on the death screen isn't shared. Horizon has no way for a mod to set it. Levels and points
  are.
- Items on your cursor or in the 2×2 crafting grid belong to you until you put them back.
- Uninstalling leaves every player with a copy of the shared inventory. Reinstalling brings back the soul as it was
  when you removed the mod.
- Horizon's optional duplicate tracking (`[antidupe]` in `server.toml`, off by default) expects each item to have one
  owner. Leave it off with this mod.
- Mods that manage player inventories themselves, such as per-world inventories, will fight over them with this one.

Found a bug? [Open an issue](https://github.com/fenomp12/shared-soul/issues) with your Horizon version and what each
player was doing at the time.

## Building

You need Rust and Horizon's mod tool:

```sh
cargo install --locked --git https://github.com/horizon-rust/horizon --rev fbf1ec3bd1fa6b7749fb4e9c66f58f94a2e6c5b6 cargo-horizon-mod
cargo horizon-mod check
cargo test
python tools/release.py
```

The last command builds the package and everything a release needs into `dist/`. [RELEASING.md](RELEASING.md) covers
the rest.

| Path | What's in it |
| --- | --- |
| `src/lib.rs` | The game events the mod listens to |
| `src/core/` | The sharing rules, with no game code in them, and their tests |
| `src/world.rs` | Reading and writing players through Horizon's API |
| `src/save.rs` | Keeping the soul in the world save |

## License

[MIT](LICENSE). Not affiliated with Mojang, Microsoft or the Horizon project.
