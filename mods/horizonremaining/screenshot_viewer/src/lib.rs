//! screenshot-viewer (Horizon Rust port), slice 1: the gallery model.
//!
//! 1:1 port of the upstream logic core (MIT,
//! https://github.com/LGatodu47/ScreenshotViewer, port by sparticle):
//! screenshots are listed from the screenshot folder newest-first by
//! modification time, paged through a fixed-size grid, and the selected
//! cell carries the gallery actions. The model holds the delete action
//! (the selected entry leaves the list); the screen that shows the grid,
//! the disk delete and the clipboard write are the platform seams and
//! land in the next slice.
//!
//! This root carries the mod API wiring on the pinned SDK (Horizon
//! f00125f61f, mixins e59da909, mod api 0.2): the launcher-facing entry.
//! Slice 1 registers nothing and hooks nothing yet - the original's
//! screen keybind and its open/close lifecycle need game-side hook
//! surfaces the mod API does not expose yet; they stay recorded as the
//! seams above and get wired when those surfaces land. Upstream licence:
//! MIT, carried verbatim in LICENSE. Source:
//! https://github.com/Sparticle62ops/horizon-screenshot-viewer

pub mod gallery;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {}
