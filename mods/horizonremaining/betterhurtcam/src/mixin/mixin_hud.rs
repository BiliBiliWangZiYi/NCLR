//! `fabric/mixin/MixinHud.java`: `@ModifyArg` on `extractHearts`' blinking argument in
//! `Hud.extractPlayerHealth`. Horizon's `heart_blink` hook is that argument.

use crate::better_hurt_cam;
use mod_api::ClientHost;

pub fn render_hearts(host: &dyn ClientHost, blinking: bool) -> bool {
    blinking && better_hurt_cam::config(host).is_heart_blink()
}
