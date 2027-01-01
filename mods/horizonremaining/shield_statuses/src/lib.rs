//! shield-statuses (Horizon Rust port), the mod API entry.
//!
//! 1:1 port of Walksy's Shield Statuses (MIT,
//! https://github.com/Walksy/ShieldStatus, port by sparticle): the mod
//! tints players' shields by whether the shield is disabled. The state
//! logic (config, per-player shield-cooldown tracker, tint and
//! interpolation math, shown-players gating) is in `runtime`.
//!
//! This root carries the mod API wiring on the pinned SDK (Horizon
//! f00125f61f, mixins e59da909, mod api 0.2): the launcher-facing entry.
//! It registers nothing and hooks nothing yet - the two surfaces the mod
//! needs do not exist in the client mod API yet: the client packet feed
//! that would hear the shield cooldown reports (the packet hook exists
//! but is not registered here until the render surface can show them)
//! and the held-item render redirect that would paint the tint on the
//! shield model (native_mob_submit covers mobs, native_render_item_in_frame
//! covers item frames only). Both stay recorded as the seams in the
//! README and get wired the day those surfaces land. Until then the
//! tint is not visible in game: the tracker runs its tests, nothing
//! renders it. Upstream licence: MIT, carried verbatim in LICENSE.
//! Source: https://github.com/Sparticle62ops/horizon-shield-statuses

pub mod runtime;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {}
