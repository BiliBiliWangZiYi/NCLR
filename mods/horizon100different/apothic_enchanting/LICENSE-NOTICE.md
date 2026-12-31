# Licence notice — Apothic Enchanting port

## The port's code

The Rust in this directory is a clean-room rewrite written from Apothic
Enchanting's observed behaviour, its data files and its public documentation.
It is offered under the MIT licence reproduced in `LICENSE`, the same licence
the original mod's code declares (`META-INF/neoforge.mods.toml`,
`license = "MIT License"`; upstream `LICENSE`, © 2024-2025 Stormraven Studios,
LLC).

## The assets this port carries

`content/assets/apothic_enchanting/{blockstates,models,textures,lang}` are the
original mod's assets, read from
`ApothicEnchanting-1.21.1-1.6.4.jar`. Upstream's `LICENSE_ASSETS` at the same
commit (`3df39de4a564941b5b8856745467682ae8974e16`) reserves them:

> Copyright (c) 2024-2025 Stormraven Studios, LLC
> All Rights Reserved.

Because a content carry **is** the assets, this port is **rank 4: local-only
forever** (`ARCHITECTURE.md` §8, ruling 2026-11-10). It is not published, not
uploaded to any registry, and no permission to redistribute its assets is
claimed here.

## Provenance

- Jar: `ApothicEnchanting-1.21.1-1.6.4.jar`, 5,422,885 B, SHA-256
  `aff9837f45c1c981d47a9e60b780c37a151ef881937faf5f72092895104c8bbb`
  (kept at `../../_shared/licence-cache/` as evidence).
- Upstream source read for behaviour: `Shadows-of-Fire/Apothic-Enchanting`,
  branch `1.21`, commit `3df39de4a564941b5b8856745467682ae8974e16`.
- Minecraft is a trademark of Mojang; no Mojang files are in this directory.
