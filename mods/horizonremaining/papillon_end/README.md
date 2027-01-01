# Papillon End Update

NCLR WASM 版不注册自定义世界生成 feature type（`ground`、`giant_chorus`、`crystal_spike`、`spire`）与 biome mapper（`outer_islands`），对应特殊地表/地物装饰与末地外岛群系映射暂不可用（模组本身正常加载）。


A Horizon mod (native) that wakes the End up: seven lands with their own rock, plants and monsters, the Builders'
cities, relics, six bosses and a second world, the Dawn. It is the Horizon version of End Awakening, a Java mod by the
same author, rewritten in Rust.

## What is in it

- **Seven End biomes**: giant chorus forest, crystal fields, void marsh, obsidian desert, star glacier, amber grove and
  ember wastes.
- **Structures**: builder cities and great cities, Wanderer hamlets, villages and giant towns (nine islands joined by bridges), relic ruins, and
  six giant dungeons, one around each boss: a fortress over catacombs, a pyramid with a maze, a crystal tower, a volcano,
  a colosseum and a flying cathedral.
- **Six bosses**, each with its own model, sounds and boss bar: the Void Worm, the Shulker Queen, the Void Guardian, and
  the aurora, void and obsidian dragons. The Ender Dragon has a second phase below half its health.
- **Gear above netherite**: voidite, then dragon scale. **Relics** with powers, one in each kind of ruin.
- **Wanderers**: traders who flee from you until the dragon is dead. Ender shards are their money.
- **The Dawn**: a dimension with four biomes, reached through the gates of the End.
- **The Codex**, given to you when you enter the End, is a guide in twelve steps: where to go, in which order, and how to beat each boss. English and French.

## Before you play

- **The new End biomes need a new world** made with the world type **Papillon End Update** (Create World, More; on a server,
  `level-type=papillon_end:papillon_end`). In another world you still get the cities, ruins, ores and the Dawn, in End
  chunks nobody has visited yet.
- Players and the server need the same version of the mod.
- Two game rules: `papillon_end:kept_items_percent` (40 by default) is the share of your stacks you keep when you die;
  `papillon_end:dragon_respawn` (off by default) lets End Crystals call the Ender Dragon back.

## What differs from End Awakening

- Fixed: a boss with nobody left to fight heals and starts over; the altar takes its key only if the Guardian comes; the
  Void Blade no longer goes through low walls or into the void; the Void Amulet never puts you back on an unsafe block;
  crystal endermen attack on sight, as the Codex says; only the Queen's own crystals protect her.
- New: the Builders' Colossus is a creature of its own, each kind of Wanderer has its spawn egg, and the two game rules.
- Every creature but the bosses has a new model and skin, and every block and item a new texture.
- The Codex is a set of dialogs with a guide of its own, without the story, drawings and recipes of the Java book.
- Balance: dragon scales only come from dragons, their nests and the great city; the draconic template can be copied;
  the last boss' key takes 4 scales; ancient dragons, the Worm and the Queen have less health, the Guardian more.
- Dawn sprites do not fetch items. The Ender Dragon's bar changes its name when it is enraged, not its colour.
- The shader is a separate project and is not included.

## Build

```sh
python3 tools/convert.py <end-awakening checkout>   # data, texts, sounds
python3 tools/textures.py                           # blocks and items
python3 tools/models.py <end-awakening checkout>    # creatures
cargo test
cargo horizon-mod build                             # target/horizon-mod/papillon_end.hmod
```

`data/`, `assets/` and `src/models.rs` are written by those scripts: change the scripts, not the files.

MIT, see [LICENSE](LICENSE).