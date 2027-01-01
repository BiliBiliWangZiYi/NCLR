// SPDX-License-Identifier: MIT
fn hud_health(inputs: &mod_api::client::hud_layout::HealthInputs) {
    crate::game::options::gui_tween_hud::health(inputs);
}
