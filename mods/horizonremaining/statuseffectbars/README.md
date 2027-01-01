# Status Effect Bars (Horizon Rust port)

Exact 1:1 Rust translation of [Status Effect Bars](https://github.com/A5b84/status-effect-bars)
(upstream Java, LGPL-3.0-or-later per fabric.mod.json; Modrinth lists LGPL-3.0-only),
master @7c00964 (2026-06-18), by A5b84.

Ported for the Horizon client by sparticle. Upstream credit: A5b84.

- The fabric client entrypoint `StatusEffectBars` maps to the carrier's
  client-init hook (`status_effect_bars::on_initialize_client`).
- The ModMenu config-screen entrypoint joins the config-screen batch later,
  as with the other ports.
- Mixins: `HudMixin`, `EffectsInInventoryMixin`, `LivingEntityMixin`,
  `MobEffectInstanceMixin` (adds the `maxDuration` attribute used for
  rendering), all carried 1:1 with host seams.

Build: `cargo test` (17 tests). Package: `ports/smooth-f5/tools/package.py`.
