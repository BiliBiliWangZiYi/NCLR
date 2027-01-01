//! show-me-what-you-got (Horizon Rust port), the mod API entry.
//!
//! 1:1 port of apace100's show-me-what-you-got (MIT,
//! https://github.com/apace100/show-me-what-you-got at commit 0ee8852,
//! port by sparticle): the full mod core - the SmwygItemMatch model, the
//! per-sender MessageItemList, the [[smwyg:...]] tag regex + SNBT
//! extraction and chat decoration, the share-item packet with the server
//! receiver, the shared text-field insertion state machine, the chat
//! screen send flow, and the client tick share gate. All in `runtime`.
//!
//! This root carries the mod API wiring on the pinned SDK (Horizon
//! f00125f61f, mixins e59da909, mod api 0.2): the launcher-facing entry.
//! It registers nothing and hooks nothing yet: the client tick hook (for
//! the left-ctrl + chat key share gate), the chat hook (for the send flow
//! and text-field insertion) and the packet registration (for the share
//! packet and the server receiver) have no surfaces in the client mod API
//! yet, so no item is shared in game. The three seams stay recorded in
//! the README and get wired the day those surfaces land. Until then the
//! logic runs its tests and nothing renders or sends it. Upstream
//! licence: MIT, carried verbatim in LICENSE.md. Source:
//! https://github.com/Sparticle62ops/horizon-show-me-what-you-got

pub mod runtime;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {}
