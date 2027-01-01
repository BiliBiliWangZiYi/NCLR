// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// SubmitNodeCollectionMixin.java. The two `@ModifyVariable`s on `SubmitNodeCollection.submitModel` read
// the state's `MODEL_ALPHA_KEY`. Horizon draws each face of a GUI entity with `HudBatch::quad_3d` in
// `emit_gui_geometry`; the `submit_model_tint` mixin (`src/mixins/submit_model_tint.rs`) calls
// [`submit_model`] on each face's colour.

use crate::client::util::paper_doll_renderer::MODEL_ALPHA_KEY;

/// `submitModel(int tintedColor, S state)` (ordinal 2): `ARGB.color(alpha, tintedColor)` when the state
/// carries an alpha. The colour is the face's packed colour, alpha in the top byte as in `ARGB`.
///
/// `submitModel(RenderType renderType, S state)` (`entityTranslucent` for a render type without
/// blending): Horizon's GUI entity faces have one draw pass (`Blend::DepthScene`), which blends by the
/// colour's alpha.
pub fn submit_model(tinted_color: u32) -> u32 {
    match *MODEL_ALPHA_KEY.lock().unwrap() {
        Some(alpha) => ((alpha as u32 & 0xFF) << 24) | (tinted_color & 0x00FF_FFFF),
        None => tinted_color,
    }
}
