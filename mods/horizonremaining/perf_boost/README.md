# Performance Boost

A client mod for [Horizon](https://github.com/horizon-rust/horizon) (Minecraft 26.3) that
trades visual extras for a higher frame rate:

1. **Switches the costly settings to fast values** at the level you pick, and never makes one
   costlier than you had it.
2. **Puts your settings back** when you turn it off (`/boost off`, or the mod off in
   Options > Mods). A setting you change yourself while boosted stays yours.
3. **Dynamic resolution**: renders the world at a lower resolution only while the GPU is what
   keeps the frame rate under your target, and goes back up to your own resolution once there
   is headroom or the CPU becomes the limit (where fewer pixels gain nothing). The HUD and
   menus stay sharp. Your Resolution Scale setting is never changed.

| Setting | Balanced | Max (default) |
| --- | --- | --- |
| Render distance | at most 16 | at most 12 |
| Simulation distance | at most 8 | at most 6 |
| Entity distance | at most 75% | at most 50% |
| Particles | Decreased | Minimal |
| Clouds | Fast | Off |
| Biome blend | at most 3×3 | Off |
| Weather radius | at most 5 | at most 3 |
| Entity shadows, improved transparency | off | off |
| Entity culling | on | on |
| Leaf culling | Solid | Solid Aggressive |
| FXAA / TAA | yours | off (TAA kept when upscaling is on) |
| Translucent batching | on (at the next start) | on (at the next start) |

Turn the distance cap off (`/boost cap off`) to keep your render and simulation distance and
boost everything else. Animated textures, mipmaps, smooth lighting, sky and fog are left alone.

How much it helps depends on your computer, your settings and the scene. Compare with
`/boost status`, or F3, at each level.

## Use

- **`/boost`** or `/boost status`: the level, FPS and 1% low, the world resolution and how busy
  the GPU is against the CPU.
- **`/boost off|balanced|max`**: the level.
- **`/boost cap [on|off]`**: whether it may lower the render and simulation distance.
- **`/boost dynres [on|off]`**, **`/boost target <fps>`** (default 120, from 10 to 1000),
  **`/boost min <percent>`** (the lowest world resolution, default 60, from 25 to 100).
- **Options > Mods > Performance Boost > Config**: the same settings.

Each change lists what it changed in chat (`render distance 32 → 12, …`).

Dynamic resolution needs a GPU that reports its timings; without them the resolution stays
yours. It also steps aside while Horizon's own Dynamic Resolution is on, and while a recording
is exported.

## Your settings are kept

Before anything changes, your own values are written to
`horizon-mods/.horizon-mod-data/perf_boost/snapshot` in the game folder. They stay there until
the game has saved them back, so a crash while boosted loses nothing: start the game and turn
the boost off as usual.

**Before you remove the mod, run `/boost off`.** Removing it while boosted leaves the fast
values in your options, as nothing is left to put yours back. Your own are still in `snapshot`:
install the mod again and run `/boost off`, or set them by hand from that file.

Settings and snapshots from version 1 are read as they are.

## Install

Install it from the launcher's **Mods** page, or add the `.hmod` file of a
[release](https://github.com/Nirokx/horizon-perf-boost/releases) there.

It is a native mod: the launcher compiles it on your computer for the Horizon build named in
`horizon-mod.toml`, and it runs with your rights, as every native mod does. It changes one game
function (a mixin at the start of `Game::extras_frame`, once a frame), because the mod API can't
set most of the settings above, read the GPU's timings or set the world's resolution. A newer
Horizon build may therefore need a new version of the mod.

## What it reads, writes and sends

- Reads the video settings in the table, the frame rate and the GPU and CPU frame times.
- Writes those video settings (`options.txt` and `horizon-graphics.txt`, through the game) and
  its own files in `horizon-mods/.horizon-mod-data/perf_boost/`.
- Sends nothing itself. As when you change it in the menu, the game tells the server about a new
  render distance or particle setting.

## Multiplayer

Everything happens on your own client, and `/boost` is not sent to the server. It lowers what
your game draws and gives no information the game hides. Some servers may still disallow client
mods: check the server's rules first.

## Build

With `cargo horizon-mod` installed:

```sh
cargo horizon-mod build   # target/horizon-mod/perf_boost.hmod
cargo test                # the levels, the restore logic, the config and dynamic resolution
```

`src/` holds the logic, and `src/mixins/frame.rs` the part that runs inside the game.

## Tested

On Linux x64: the unit tests pass (levels, restoring settings, config, dynamic resolution) and the launcher
builds it. In game on Horizon `fe2aeab`, the Max level applied when a world opened, and Off gave back the
settings version 1 had recorded. Dynamic resolution has not been tried in game, and no frame rate gain was measured.

## License

MIT, see [LICENSE](LICENSE).
