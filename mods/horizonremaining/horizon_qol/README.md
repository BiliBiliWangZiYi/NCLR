# Horizon QoL

NCLR WASM 版不注册自定义世界生成 feature type（`horizon_qol:ore_veins`），因此矿脉自定义地形生成暂不可用（模组本身正常加载，其它功能照常注册）。


A native Rust Quality-of-Life mod for [Horizon](https://github.com/horizon-rust/horizon) built on `horizon-mod-api`.

> **Pinned Horizon build:** `fbf1ec3`, Minecraft 26.4.1, 2026-12-29 ([SDK release](https://github.com/horizon-rust/horizon/releases/tag/sdk-fbf1ec3bd1fa6b7749fb4e9c66f58f94a2e6c5b6)).

## Features

- **Tree Felling**
  - Breaks connected same-species logs/stems upward from the chopped block (`dy >= 0`, so buried roots and wooden floors are untouched).
  - Supports all vanilla logs (oak, spruce, birch, jungle, acacia, dark oak, mangrove, cherry, pale oak) plus Nether crimson and warped stems.
  - Uses `PlayerRef::destroy_block`, preserving vanilla tool durability, enchantments, loot tables, statistics, exhaustion, and spawn protection.
  - Optional axe requirement (stops cleanly if your axe breaks mid-tree).
  - Optional natural canopy check (matching non-persistent leaves or Nether wart blocks) so log cabins are not accidentally felled.
  - Merges drops and XP at the chopped base block.
  - Configurable sneak mode: hold Sneak to single-chop, hold Sneak to fell, or always fell (default).
- **Fast Leaf Decay**
  - Queues broken log positions (both from full tree felling and single-log chops).
  - After a short configurable delay, flood-fills unsupported non-persistent leaves (`persistent = false`, `distance = 7`) within a configurable radius and per-tick budget.
  - Preserves player-placed leaves and re-checks each leaf before breaking it.
- **Vein Mining Enchantment**
  - Data-driven non-treasure enchantment (`horizon_qol:vein_mining`, Levels I–V) for pickaxes only (`#minecraft:pickaxes`), available from the enchanting table, villagers, and loot chests.
  - Compatible with Efficiency, Unbreaking, Mending, Fortune, and Silk Touch.
  - Breaks connected same-family ore blocks only (`#c:ores`, `#forge:ores`, vanilla ore tags, `#horizon_qol:vein_mineable_ores`, optional `_ore` suffix fallback; excludes `#horizon_qol:vein_mining_blacklist`).
  - Level caps (including the mined origin block): **I: 8, II: 16, III: 32, IV: 48, V: 64**.
  - Strictly enforces pickaxe mining level on both the origin and every candidate ore (e.g. a wooden pickaxe will not vein-mine diamond ore).
  - Uses `PlayerRef::destroy_block`, preserving durability, enchantments, loot tables, XP, statistics, and spawn protection. Stops cleanly if the pickaxe breaks mid-vein.
  - No sneak toggle and no 1-durability safety stop; managing durability is part of survival balance.
- **Realistic Ore Veins**
  - Native worldgen feature (`horizon_qol:ore_veins`) running in `underground_decoration` (immediately after `underground_ores`) across every biome via `BiomeSelector::everywhere()`.
  - Automatically discovers and reshapes both vanilla and modded ores (`#c:ores`, `#forge:ores`, vanilla ore tags, `#horizon_qol:vein_mineable_ores`, optional `_ore` suffix fallback; excludes `#horizon_qol:vein_mining_blacklist`).
  - Preserves original spawning Y-levels, biome restrictions, dimensions, and rarity, clamping each vein to `[seed.min_y - max_y_drift, seed.max_y + max_y_drift]`.
  - Produces sinuous, pinch-and-swell, branching veins aligned to a deterministic world-space 3D geological fracture field while writing strictly inside each chunk.
  - Slightly richer net (default richness `1.75`) while thinning redundant tiny blobs when 3+ clusters of the same ore share a Y-band (rare 1–2 cluster ores are never dissolved).
  - Braids nearby distinct ore families along shared fracture corridors, skips vanilla `OreVeinifier` mega-veins, swaps stone/deepslate variants across Y=0, never overwrites caves/fluids/bedrock/structures, and keeps `minecraft:ancient_debris` strictly buried.
  - Applies only to newly generated chunks; existing chunks remain untouched.
- **In-Game Settings**
  - All options are registered under **Options > Mods > Horizon QoL > Config** with English translations in `assets/horizon_qol/lang/en_us.json`.

## Development

### Prerequisites

1. [Rust](https://rustup.rs) (`cargo`) and `wasm32-unknown-unknown` target.
2. Install `cargo-horizon-mod` from the pinned Horizon commit:

```sh
cargo install --locked --git https://github.com/horizon-rust/horizon --rev fbf1ec3bd1fa6b7749fb4e9c66f58f94a2e6c5b6 cargo-horizon-mod
```

### Build, test, and check

```sh
rustup target add wasm32-unknown-unknown

# Fetch and verify the signed SDK into .horizon/sdk/
cargo horizon-mod check

# Lint and run unit tests
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test

# Pack and verify target/horizon-mod/horizon_qol.hmod
cargo horizon-mod build
cargo horizon-mod check target/horizon-mod/horizon_qol.hmod
```

### Updating to a newer Horizon Nightly

```sh
python3 tools/update_pin.py            # current Nightly
python3 tools/update_pin.py <commit>   # or a specific SDK commit
python3 tools/update_pin.py --check    # verify pins match .horizon/sdk/sdk.json
```

## Testing in the Horizon Launcher

From source:
```sh
horizon-launcher native-build . --instance "My Instance" --trust-native-code
```

Or add the GitHub repository URL via the launcher's **Add from source** option (with native code trust enabled).

## Publishing to `horizon-mods`

1. Run `cargo horizon-mod check target/horizon-mod/horizon_qol.hmod`.
2. Attach `horizon_qol-<version>.hmod` to a GitHub Release on this repository.
3. Open a pull request on [horizon-rust/horizon-mods](https://github.com/horizon-rust/horizon-mods) adding `mods/horizon_qol.toml` with the version, filename, and SHA-256 hash.

## License

[MIT](LICENSE)