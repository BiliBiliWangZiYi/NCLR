# Wayfinder

![Wayfinder icon](icon.png)

A fast native minimap, entity radar and full-screen world map that fill themselves in as you explore,
with waypoints, cave layers, chat sharing and PNG export — in one client-side Rust mod.
Builds against Horizon API 0.2 (game 26.4.1) for the client side (`capabilities = ["registries"]`).

## Features

- **Minimap**: automatic and configurable size, original procedural frame styles (beveled default,
  thick/thin coloured, circular rings), V-notched arrow with shadow passes, N/E/S/W compass letters
  with backing, coordinates, biome, light level, game time and facing angles; hides under F1/F3/screens;
  hold Z to enlarge; configurable zoom, shape mask, opacity, rotation lock, smooth lighting, radar
  dots (black-outlined circle sprites), optional rendered entity head icons for players and mobs
  (`Radar: player icons`, `Radar: mob icons` with Off / on-player-list (hold Tab) / Always modes,
  `Radar: icon scale`, optional 3D mob models), footsteps and 9×9 waypoint/deathpoint markers. Configurable radar: main entity marker (crosshair/dot/arrow), main dot
  size, modern/legacy dot style, smooth dots, per-category colours, name scale, height-based depth
  fade, invisible hiding, icon scale; compass location/scale/colour/over-everything; further zoom-out,
  enlarged and cave zoom multipliers; undiscovered-area opacity, info background colour/opacity and
  alignment; minimap anti-aliasing.
- **World map** (`M`): 3 px/block default zoom with linear texture filtering when zoomed in and
  4-sample mipmap smoothing when zoomed out, zoom range 50–1/16 px/block (optional unlimited), drag,
  wheel zoom, rotation, chunk grid, slime-chunk overlay with seed editor, light-level overlay, vanilla
  and accurate block colours, cave mode (auto ceiling detection with hysteresis, per-Y cave layers
  grouped in 16-block storage layers, full cave mode), Nether/End dimensions, slide-out Waypoints
  and Players jump drawers, and live far-terrain LOD caching. HUD shows hovered coordinates/biome at
  top centre, zoom and cave top Y at bottom centre, vanilla Minecraft widget buttons and procedural
  icon sprites on the edges, red arrowhead with shadows, opening zoom animation, right-click
  distances, radar entity icons/dots (incl. height fade and per-category colours), tracked-player
  and minimap-radar toggles, waypoint opacity/kilometre precision and minimum zoom for local
  waypoints.
- **Terrain capture**: client chunks are scanned into 512×512 block regions with averaged block-texture
  colours, biome tints, accurate water depth tinting, day/night/ambient brightness
  (`max(local light, global brightness)`), depth and 4-mode slope shading, glowing blocks and
  multi-layer fluid/ice/glass overlays (`.wfd` v4, backward-compatible with v3). Tiles are cached,
  debounced-written with LZ4 and kept per server/save and dimension.
- **Waypoints**: create/edit/delete, name/initials/coordinates/yaw/color/visibility/disabled/rotate,
  sets, search/filter, chat sharing (`wayfinder-wp:...` in both directions), teleport, deathpoints
  (including old deathpoints and delayed removal), temporary waypoints, in-world markers and edge
  arrows, map markers and local distance.
- **World maps panel**: multiple maps per dimension (`Single`, `Manual`, `WorldSpawn`), new/delete,
  map switching, PNG export to `screenshots/`.
- **Settings**: registered under Options → Mods, English and Polish translations.

- **Performance**: terrain tiles are baked once per region revision and settings (block colours,
  biome tints, shading, fluid overlays, slime and light overlays) into persistent GPU region
  textures with multi-level LOD mipmaps; chunk updates upload only modified 16×16 sub-regions;
  region files are cached with a bounded, view-pinned LRU and loaded progressively; chunk scanning
  reuses caches and only invalidates the regions its writes cover.

## Controls

| Input | Action |
|---|---|
| `Z` | Enlarge minimap |
| `M` | Open / close the world map |
| `U` | Waypoint browser and editor |
| `B` | New waypoint at your position |
| `N` | Quick temporary waypoint |
| `Y` | Mod settings |
| `I / O` | Minimap / map zoom in / out |
| `H` | Show map controls |
| `C` | Centre map on player |
| `R` | Reset map rotation |
| `Q` / `E` | Rotate map |
| Right click | Map context menu (waypoint, share, teleport, copy coordinates) |

The map follows the game's usual WASD/arrow panning while it is open. Waypoints can be shared in
chat with the `wayfinder-wp:` format; receiving one shows a confirmation banner before it is added.

## Multiplayer

Some features (such as the entity radar, cave layers and slime-chunk overlay) may be disallowed on certain multiplayer servers. Check the server's rules before enabling or using them online.

## Files and storage

- Mod id: `wayfinder`, manifest: `horizon-mod.toml`.
- Saved data lives under the mod's `data_files()`:
  - `config.json` — slime seed, custom map item id, and teleport command templates.
  - `worlds/<source>/<dimension>/dimension.json` — per-dimension map selection and cave config.
  - `worlds/<source>/<dimension>/maps/<map>/r.x.z.wfd` — compressed surface region files
    (and `caves/<layer>/r.x.z.wfd` for cave layers).
  - `waypoints/<source>/<map>/<dimension>.json` — waypoint sets.
- Source id is `local_<save>` or `server_<host>` (or `server_shared` when address separation is off).
- Dimension folders are `overworld`, `the_nether`, `the_end` (or `<ns>__<path>` for custom dimensions).

## Building

```sh
cargo horizon-mod check
cargo horizon-mod build
cargo test
```

The local Horizon checkout provides `cargo-horizon-mod`; the build output is
`target/horizon-mod/wayfinder.hmod`.

## Inspiration & Notes

- Inspired by **Xaero's Minimap** and **Xaero's World Map**, whose feature set and UX conventions
  motivated bringing a fast, native Rust minimap and world map to Horizon.
- Licensed under the [MIT License](LICENSE).
- Text and UI strings are in `assets/wayfinder/lang/en_us.json` and `pl_pl.json`.
