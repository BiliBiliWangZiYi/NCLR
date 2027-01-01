// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// PaperDollClient.java

use mod_api::{GuiLayer, GuiLayerPlacement};

use crate::paper_doll;

/// `GuiLayersContext.SLEEP_OVERLAY`.
const SLEEP_OVERLAY: &str = "minecraft:sleep_overlay";

// `onConstructMod` / `registerEventHandlers`: `ClientTickEvents.END.register(PaperDollHandler::onEndClientTick)`
// is the `client_tick_post` hook in `fabric::paper_doll_fabric`.

/// `onRegisterGuiLayers`: `registerGuiLayer(id("paper_doll"), SLEEP_OVERLAY, extractPaperDoll)`, the new
/// layer's id first, so it is drawn right before (below) the sleep overlay.
pub fn on_register_gui_layers(layers: &mut Vec<GuiLayer>) {
    layers.push(GuiLayer {
        id: paper_doll::id("paper_doll"),
        placement: GuiLayerPlacement::Below(SLEEP_OVERLAY.to_owned()),
    });
}
