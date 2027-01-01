# Mo' Creatures for Horizon

NCLR WASM 版不注册自定义 chunk generator（`mocreatures_horizon:wyvern_islands`）与 biome source（`mocreatures_horizon:wyvern_island_biomes`），自定义维度 `mocreatures_horizon:wyvern_lair` 也不注册，因此该维度的特殊岛屿地形/群系生成暂不可用（模组本身正常加载）。


An unofficial native Horizon port of DrZhark's Mo' Creatures, based in part on Mo' Creatures Extended. Encounter wildlife, aquatic creatures, fantasy mounts and classic monsters. The port registers 289 living mob and form IDs, including variants and alternate forms, not 289 distinct species.

## Install

Use the Horizon launcher and its native-mod support for Minecraft 26.3, Horizon revision 7ec3f5b46c2cd06bff377e8080bffef3e7edff19. This .hmod is a native source package: Horizon builds it with the matching signed SDK. It is not a Forge, Fabric or NeoForge JAR. Native code runs with your permissions; install only from a source you trust.

Standalone uses the port's default spawn weights. The All The Vibes pack can configure different spawn weights; it is not required.

## What was verified

The native source compiled against the exact December 13 Nightly SDK. In Windows standalone offline developer testing, 32 distinct mob and variant IDs appeared across two fresh worlds without summon commands. Boar, anchovy and blue bird survived save/reload in a separate command-spawn test; natural boar and blue bird spawns remain unverified. Full-pack, signed-runtime gameplay and Linux play have not been verified for this release.

The Wild Turkey differs from Extended: 6 rather than 8 health, movement speed 0.29 rather than 0.25, and stock chicken sound events.

## Upstream and licenses

- DrZhark’s Mo’ Creatures: https://www.curseforge.com/minecraft/mc-mods/mo-creatures
- Mo’ Creatures Extended: https://github.com/Elite-Modding-Team/MoCreaturesExtended/tree/d98aa8773c25026e404421168d5e53280aef2ba6
- The port source is covered by GPLv3; separately licensed assets keep their own licenses.
- Legacy team: DrZhark, BlockDaddy, Bloodshot.
- Extended team and collaborators: ACGaming, IcarussOne, Tomanex, DemonLexe (Alexis Kaufman), xJon.
- Other upstream credits: Dockter, Daveyx0 (see Filch below), MCThe_Paragon (Malcolm Riley), crazyspacekid, Rozmir_Rohi, Foreck, Deino, Paulu2015. Upstream translators: nocturni, magiczocker10, ACGaming, ESTEBAN1303YT. See pinned upstream’s README for their specific roles.
- The in-game raw venison icon, assets/mocreatures_horizon/textures/item/raw_venison.png, has the same visible pixels as Malcolm Riley (MCThe_Paragon)'s [food_slab_beef_raw.png](https://github.com/malcolmriley/unused-textures/blob/8b85ad732023174d9a9da74e6bf2272d6c0bef17/items/food_slab_beef_raw.png), reused under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The port renamed and repackaged the PNG as a raw venison icon; visible pixels were not changed. This asset remains under its own license; see NOTICE-CC-BY-4.0.txt.
- Filch Lizard concept and behavior lineage: Daveyx0’s [Primitive Mobs](https://www.curseforge.com/minecraft/mc-mods/primitive-mobs/license), as included in Mo’ Creatures Extended. The Horizon port uses a native Rust implementation for the four variants (Badlands, Desert, Savanna and Wyvern). This credit does not relicense upstream work.