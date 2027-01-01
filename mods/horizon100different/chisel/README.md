# Chisel (Chisel Reborn) for Horizon — sixty-five block families and the chisel

A Horizon port of **Chisel Reborn 2.0.1** (`chisel`, GPL-2.0-only) carrying the
**`andesite` family** (all 32 of its variants), the **`blackstone` family** (its pillar),
the **`nether_brick` family** (mosaic, pillar, slant) and the **`white_wool`**,
**`black_wool`**, **`blue_wool`**, **`brown_wool`**, **`cyan_wool`**, **`green_wool`**,
**`gray_wool`**, **`light_blue_wool`**, **`light_gray_wool`**, **`lime_wool`**,
**`magenta_wool`**, **`orange_wool`**, **`pink_wool`**, **`purple_wool`**, **`red_wool`**,
**`yellow_wool`**, **`lapis_block`**, **`diamond_block`**, **`dirt`**, **`acacia_planks`**,
**`birch_planks`**, **`crimson_planks`**, **`dark_oak_planks`**, **`emerald_block`**,
**`gold_block`**, **`jungle_planks`**, **`oak_planks`**, **`spruce_planks`**, **`iron_block`**,
**`glass`**, **`redstone_block`**, **`black_concrete`**, **`blue_concrete`**,
**`brown_concrete`**, **`bricks`**, **`cobblestone`**, **`cyan_concrete`**, **`diorite`**,
**`end_stone`**, **`glowstone`**, **`granite`**, **`gray_concrete`**, **`green_concrete`**, **`ice`**, **`light_blue_concrete`**, **`light_gray_concrete`**, **`lime_concrete`**, **`magenta_concrete`**, **`orange_concrete`**, **`pink_concrete`**, **`prismarine`**, **`purple_concrete`**, **`purpur`**, **`quartz`**, **`red_concrete`**, **`white_concrete`**, **`yellow_concrete`**, **`coal_block`**, **`stone`**, **`sandstone`**, **`red_sandstone`** and **`deepslate`** families
(legacy and llama for each wool; nine styles for lapis; twelve for diamond and for dirt;
fourteen for acacia, birch, crimson, dark oak, emerald, gold, jungle, oak and spruce; fifteen
for iron block; nineteen for glass; twenty-seven for redstone block; thirty-two for black
concrete; thirty-two for blue concrete; thirty-two for brown concrete; thirty-two for bricks;
thirty-two for cobblestone; thirty-two for cyan concrete; thirty-two for diorite; thirty-two
for end stone; thirty-two for glowstone; thirty-two for gray concrete; thirty-two for green
concrete; thirty-two for ice; thirty-two for light blue concrete; thirty-two for light gray
concrete; thirty-two for lime concrete; thirty-two for magenta concrete;
thirty-two for orange concrete; thirty-two for pink concrete; thirty-two for prismarine;
thirty-two for purple concrete; thirty-two for purpur, for quartz, for red concrete, for white concrete, for yellow concrete, thirty-three for coal block, thirty-five for stone, thirty-five for sandstone, thirty-five for red sandstone and thirty-five for deepslate), plus the chisel that
converts a placed block to the next member of its own family — or to the block it carries,
when one is put inside it. A conversion plays the mod's own `chisel:chisel_sound`.

- **Class / tier:** content / machines in the pack's row, shipped as a **data** carry plus
  the chisel's `logic` behaviour and its component-carrying inventory (the bundle the chisel
  holds its chosen block in). The custom GUI of 1.21.1 is not carried: at this pin a bundle's
  contents are edited by the game's own inventory, which is the same capability.
- **Licence:** GPL-2.0-only, rank 1 — publishable under the same licence with the complete
  corresponding source. `LICENSE` + `LICENSE-NOTICE.md` travel inside this package.
- **Format:** one flat SDK package (mod API `0.2`) built against the SDK for Horizon
  `c666da0ce8ba97d5542e9d321d40f9df10455e29` and horizon-mixins
  `4b21053b491513f3991272cca1898e39889de06c`, for Minecraft 26.3.

## The package

`chisel.hmod` — one file: `horizon-mod.toml`, `Cargo.toml`, `src/lib.rs` (the one
`impl mod_api::Hooks`), `src/runtime.rs` (the pure family tables, the lock rule and their
tests), the carried `assets/` + `data/` and the licence. 11321 content files: 1293 blockstates,
2394 block models, 1294 item models and 26.3 item definitions, 2446 block textures (plus the
chisel's item texture), 1293 loot tables, the
lang files (`en_us` and the jar's one translation, `es_mx`), the chisel item, its recipe, the creative tab, the jar's six tool tags
(`mineable/pickaxe`, `mineable/axe`, `mineable/shovel`, `needs_stone_tool`, `needs_iron_tool`
and `c:glass_blocks`) and the mod's sound event (`sounds.json` + `chisel_sound.ogg`).

## What it does in game

A **dig** (left click) on a block with the chisel in hand does not mine it: the block is
replaced by the next member of **its own** family, in the order the mod registers it —

```
andesite:  minecraft:andesite → minecraft:polished_andesite → chisel:array/andesite
           → chisel:braid/andesite → … → chisel:zag/andesite → minecraft:andesite

blackstone: minecraft:blackstone → minecraft:polished_blackstone
           → minecraft:chiseled_polished_blackstone
           → minecraft:polished_blackstone_bricks
           → minecraft:cracked_polished_blackstone_bricks
           → chisel:pillar/blackstone → minecraft:blackstone

dirt:      minecraft:dirt → chisel:bricks/dirt → chisel:bricks2/dirt
           → … → chisel:vertical/dirt → minecraft:dirt

acacia_planks: minecraft:acacia_planks → chisel:braid/acacia_planks
           → … → chisel:vertical/acacia_planks → minecraft:acacia_planks

birch_planks:  minecraft:birch_planks → chisel:braid/birch_planks
           → … → chisel:vertical/birch_planks → minecraft:birch_planks

crimson_planks: minecraft:crimson_planks → chisel:braid/crimson_planks
           → … → chisel:vertical/crimson_planks → minecraft:crimson_planks

dark_oak_planks: minecraft:dark_oak_planks → chisel:braid/dark_oak_planks
           → … → chisel:vertical/dark_oak_planks → minecraft:dark_oak_planks

emerald_block: minecraft:emerald_block → chisel:bismuth/emerald_block
           → … → chisel:zelda/emerald_block → minecraft:emerald_block

gold_block: minecraft:gold_block → chisel:brick/gold_block
           → chisel:cart/gold_block → … → chisel:star/gold_block
           → minecraft:gold_block

jungle_planks: minecraft:jungle_planks → chisel:braid/jungle_planks
           → … → chisel:vertical/jungle_planks → minecraft:jungle_planks

oak_planks:    minecraft:oak_planks → chisel:braid/oak_planks
           → … → chisel:vertical/oak_planks → minecraft:oak_planks

spruce_planks: minecraft:spruce_planks → chisel:braid/spruce_planks
           → … → chisel:vertical/spruce_planks → minecraft:spruce_planks

iron_block:    minecraft:iron_block → chisel:brick/iron_block
           → chisel:coin_heads/iron_block → … → chisel:vents/iron_block
           → minecraft:iron_block

glass:     minecraft:glass → chisel:bubble/glass → … → chisel:thin/glass
           → minecraft:glass

redstone_block: minecraft:redstone_block → chisel:array/redstone_block
           → … → chisel:twist/redstone_block → minecraft:redstone_block

black_concrete: minecraft:black_concrete → chisel:array/black_concrete
           → … → chisel:zag/black_concrete → minecraft:black_concrete

blue_concrete:  minecraft:blue_concrete → chisel:array/blue_concrete
           → … → chisel:zag/blue_concrete → minecraft:blue_concrete

brown_concrete: minecraft:brown_concrete → chisel:array/brown_concrete
           → … → chisel:zag/brown_concrete → minecraft:brown_concrete

bricks:    minecraft:bricks → chisel:array/bricks
           → … → chisel:zag/bricks → minecraft:bricks

cobblestone: minecraft:cobblestone → chisel:array/cobblestone
           → … → chisel:zag/cobblestone → minecraft:cobblestone

cyan_concrete: minecraft:cyan_concrete → chisel:array/cyan_concrete
           → … → chisel:zag/cyan_concrete → minecraft:cyan_concrete

diorite:   minecraft:diorite → minecraft:polished_diorite
           → chisel:array/diorite → … → chisel:zag/diorite → minecraft:diorite

end_stone: minecraft:end_stone → minecraft:end_stone_bricks
           → chisel:array/end_stone → … → chisel:zag/end_stone → minecraft:end_stone

glowstone: minecraft:glowstone → chisel:array/glowstone
           → … → chisel:twist/glowstone → minecraft:glowstone

gray_concrete: minecraft:gray_concrete → chisel:array/gray_concrete
           → … → chisel:zag/gray_concrete → minecraft:gray_concrete

green_concrete: minecraft:green_concrete → chisel:array/green_concrete
           → … → chisel:zag/green_concrete → minecraft:green_concrete

ice:       minecraft:ice → chisel:array/ice → … → chisel:zag/ice → minecraft:ice

light_blue_concrete: minecraft:light_blue_concrete → chisel:array/light_blue_concrete
           → … → chisel:zag/light_blue_concrete → minecraft:light_blue_concrete

light_gray_concrete: minecraft:light_gray_concrete → chisel:array/light_gray_concrete
           → … → chisel:zag/light_gray_concrete → minecraft:light_gray_concrete

magenta_concrete: minecraft:magenta_concrete → chisel:array/magenta_concrete
           → … → chisel:zag/magenta_concrete → minecraft:magenta_concrete

orange_concrete: minecraft:orange_concrete → chisel:array/orange_concrete
           → … → chisel:zag/orange_concrete → minecraft:orange_concrete

pink_concrete: minecraft:pink_concrete → chisel:array/pink_concrete
           → … → chisel:zag/pink_concrete → minecraft:pink_concrete

prismarine: minecraft:prismarine → chisel:array/prismarine
           → … → chisel:zag/prismarine → minecraft:prismarine

red_concrete: minecraft:red_concrete → chisel:array/red_concrete
           → … → chisel:zag/red_concrete → minecraft:red_concrete

white_concrete: minecraft:white_concrete → chisel:array/white_concrete
           → … → chisel:zag/white_concrete → minecraft:white_concrete

stone:     minecraft:stone → minecraft:smooth_stone → minecraft:stone_bricks
           → minecraft:chiseled_stone_bricks → minecraft:cracked_stone_bricks
           → minecraft:mossy_stone_bricks → chisel:array/stone → … → chisel:zag/stone
           → minecraft:stone

sandstone: minecraft:sandstone → minecraft:chiseled_sandstone
           → minecraft:cut_sandstone → minecraft:smooth_sandstone
           → chisel:array/sandstone → … → chisel:zag/sandstone → minecraft:sandstone

red_sandstone: minecraft:red_sandstone → minecraft:chiseled_red_sandstone
           → minecraft:cut_red_sandstone → minecraft:smooth_red_sandstone
           → chisel:array/red_sandstone → … → chisel:zag/red_sandstone
           → minecraft:red_sandstone

deepslate: minecraft:deepslate → minecraft:polished_deepslate
           → minecraft:deepslate_bricks → minecraft:cracked_deepslate_bricks
           → minecraft:deepslate_tiles → minecraft:cracked_deepslate_tiles
           → minecraft:chiseled_deepslate → chisel:array/deepslate → …
           → chisel:zag/deepslate → minecraft:deepslate
```

A block outside every carried family is left alone (and, as upstream, not mined either), and a
member of one family never steps into another. The target is always written as its **default
state**, so a conversion into `pillar`/`twist` lands on `axis=y`.

**Choose the variant.** The chisel is a bundle: put a block in it in your inventory (pick the
block up and click it onto the chisel) and the chisel stops walking the family — every block of
that block's material becomes **the block you put in**. A chisel carrying `chisel:panel/andesite`
turns any andesite block into the panel; a chisel carrying a blackstone block leaves andesite
alone and changes nothing. The carried block stays in the chisel, so the lock lasts; put another
block in and the newest one becomes the lock.

The chisel itself is crafted from an iron ingot and a stick (`" I"` / `"S "`).

## Working on it

The slice pipeline is hosted (GitHub Actions, `test/github-actions-chisel` in the author
repo): the workflow runs fmt, clippy, the unit tests, the package build twice (byte-identical),
`cargo horizon-mod check` and `fits`, then the full in-game e2e with its inverted SELFTEST leg.
Local cargo/build/test/e2e runs are not part of the workflow (owner ruling 2026-12-17); a
fallback leg needs an owner-licensed exception.

The content is carried from the jar and must stay unchanged; `tools/gen_content.py` rebuilds
it from the jar (it fails loudly on a missing input, and `--check` proves every input exists).
The ladder, the in-game legs and the measured harness facts: [`VALIDATION.md`](VALIDATION.md).
The creative-catalog readback `/chisel creativetabs` prints the tab list, the chisel tab's
head/second/tail and the Search list's chisel membership to chat; the harness asserts those
parsed lines (phase 79).
The jar inventory, the conversion table's provenance and the upstream defects:
[`FINDINGS.md`](FINDINGS.md). Scope, gaps, the coverage table and deviations:
[`notes.md`](notes.md).
