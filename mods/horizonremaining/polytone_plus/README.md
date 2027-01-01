# Polytone Plus

A clean-room, MIT-licensed native client mod for [Horizon](https://github.com/horizon-rust/horizon) (Minecraft 26.4.1 in Rust) that extends Horizon's built-in `horizon-polytone` resource-pack support so advanced Polytone resource packs—including **Visual Effects+**—work seamlessly.

## What it adds

Horizon already includes native support for many Polytone resource-pack features (`colors.json`, `biome_modifiers`, `dimension_modifiers`, `colormaps`, `config_entries`, `custom_particles`, `post_chains`, etc.). **Polytone Plus** bridges the remaining gaps purely in memory when resource packs are composed or reloaded:

- **`color_modifier` & inline colormaps**: Synthesizes real RGBA8 PNG strips + `biome_id` definitions in pure Rust for `color_modifier.color` biome-index colormaps, extracts inline colormap objects from `colors.json`, `block_modifiers`, `fluid_modifiers`, `custom_particles`, and `particle_modifiers`, and rewrites `x_axis`/`y_axis` expressions on PNG colormaps.
- **Expression-only colormaps & legacy dimension colormaps**: Resolves string-expression `polytone/colormaps/**.json` definitions (with no `.png` backing image, such as dynamic day/night/rain biome sky, fog, and cloud colors) directly into `biome_modifiers`, `dimension_modifiers`, and `fluid_modifiers`, expanding `o.biomeIndex(...)` via `biome_id_mappers` and forwarding legacy `fog_colormap` / `sky_colormap` fields.
- **Polytone `lightmaps` & OptiFine `color.properties`**: Mirrors `polytone/lightmaps/**.png` (`overworld`/`world0`, `the_nether`/`world-1`, `the_end`/`world1`) into Horizon's native `optifine/lightmap/world{0,-1,1}.png` slots, and bridges `optifine/color.properties` into `polytone/color.properties` when absent.
- **Custom particle `force_spawn`, weather emitters, GPU rain & wind sprites**: Honors Polytone's `"force_spawn": true` flag, invisible emitters, and pack custom particles within 64 blocks via `ParticleEngine::add_with`, maps object-form `rotation_mode` cleanly, replaces unsupported procedural shader marker squares with drawn sprites, and provides CPU fallback physics/visibility for custom-shader GPU rain.
- **`polytone/post_shaders/**.json` support**: Mirrors modern Polytone `post_shaders` definitions (such as biome screen effects like desert/mud storms) into Horizon's `post_chains` pipeline.
- **`polytone/global_expressions/**.json` & `g.value(...)`**: Parses pack global expressions and expands `g.value('...')` references (including multi-statement globals) into Horizon-compatible expressions across post chains, `shader_modifiers/core/text.json`, colormaps, modifiers, and particles.
- **`post_effect/end_of_frame.json` + `polytone/shader_modifiers/post/**.json`**: Automatically wires end-of-frame post-processing chains (such as sun/moon lens flare & glare passes) and their per-frame expression uniforms into Horizon's `PolytonePost` GPU pipeline, aliasing `core/screenquad.vsh` to 26.4's `core/screentriangle.vsh`.
- **Core shader uniform compatibility**: Converts non-vanilla Polytone uniform blocks inside `shaders/core/{sky,stars,block,entity,item,particle}.{vsh,fsh}` and their `#include`d pack headers into clean local GLSL fallbacks, neutralizing duplicate frozen celestials in sky shaders.
- **Expression compatibility**: Rewrites methods absent from Horizon's `FrameHost` (`p.canSeeSky()`, `c.skyLight()`, `c.fluid()`) and `ParticleHost` (`o.inWater()`, `o.flying()`, `c.pitch()`, `c.yaw()`, `hasBlockTag(...)`, `colormap(...)`) across `custom_particles`, `particle_modifiers`, `entity_modifiers`, `block_modifiers`, and `colors.json` `particle.*`, trims over-512-token unrolled expressions, and converts flat numeric particle `colormap` RGB integers.
- **`polytone/sound_events.csv`**: Supplements `<namespace>/sounds.json` for declared sound events whose `.ogg` assets exist in the pack.
- **`polytone/fluid_modifiers/**.json`**: Forwards non-flat `fog_colormap` IDs, inline colormaps, expression-only colormaps, and `fog_radius` expressions into Horizon-native `dimension_modifiers` environment attribute layers.
- **Block `sound_type` & `map_color` modifiers**: Reads `sound_type` and `map_color` from `polytone/block_modifiers/**.json` (respecting `targets`, `priority`, and `polytone_ignore`) and applies them via Horizon's native block-sound and map-color hooks, matching hex colors against the game's runtime `MAP_COLORS` palette.

## Security & Design

- `#![deny(unsafe_code)]` — 100% safe Rust.
- **Zero external crates.io dependencies** — depends only on `horizon-mod-api` from the pinned Horizon SDK.
- **Zero network, process, or filesystem I/O** — operates exclusively in memory on Horizon's composed `ResourceSource`.
- **Clean-room original code & art** — written completely from scratch from public documentation without copying any source code, assets, icons, or Mojang data tables.

## Building

Pinned to Horizon Nightly `fbf1ec3` (Minecraft `26.4.1`, `horizon-mixins` `4b21053`):

```sh
# Install the mod CLI matching the pinned Horizon build
cargo install --locked --git https://github.com/horizon-rust/horizon --rev fbf1ec3bd1fa6b7749fb4e9c66f58f94a2e6c5b6 cargo-horizon-mod

# Fetch and verify the signed SDK, run tests & lints
cargo horizon-mod check
cargo test
cargo clippy --all-targets -- -D warnings

# Build and verify the .hmod package
cargo horizon-mod build
cargo horizon-mod check target/horizon-mod/polytone_plus.hmod
```

To build and install directly into a Horizon Launcher instance:

```sh
horizon-launcher native-build . --instance "My Instance" --trust-native-code
```

## License

[MIT](LICENSE)
