# Licence provenance

- Mod: **Inventory Tweaks - ReFoxed 1.21.1-1.4.0** (the installed jar is named
  `invtweaks-1.21.1-1.3.2.jar`; its `META-INF/neoforge.mods.toml` declares 1.4.0) by
  LobsterJonn (current maintainer), with credit to MutantGumdrop, Yuitakaa, StanleyMines,
  Landmaster (original author), JimeoWan and Kobata —
  <https://github.com/JDKDigital/InvTweaksRefoxed>
- Upstream licence: **Apache-2.0**, read from the jar's own `META-INF/neoforge.mods.toml`
  (`license="Apache License, Version 2.0"`, cached at
  `ports/_shared/licence-cache/invtweaks-1.21.1-1.3.2.jar`) and from the repository.
  Licence rank 0 (permissive).
- This port is a **clean-room Rust rewrite** from the upstream repository's behaviour: no Java
  source, no asset and no data file of the upstream mod is copied into this package. The upstream
  tree (`ports/_shared/upstream/invtweaks/`, commit `e441747c289b46376980f03f3858a5269c1397ad`)
  was read as an analysis aid only; the behaviours extracted and the differences are in `notes.md`.
- The port's own source is the `src/` tree of this package and is **Apache-2.0**: `LICENSE` is the
  Apache License 2.0 text, `Cargo.toml` and `horizon-mod.toml` both declare `Apache-2.0`, so the
  package, its source and the registry entry agree. Copyright © 2026 the Horizon porting campaign.
