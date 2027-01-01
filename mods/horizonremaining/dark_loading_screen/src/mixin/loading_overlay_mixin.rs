// Dark Loading Screen for Horizon: a port of A5b84's Dark Loading Screen (LGPL-3.0-or-later).
// Translated from `io/github/a5b84/darkloadingscreen/mixin/LoadingOverlayMixin.java` (v1.6.20).
//
// The Java mixins edit `LoadingOverlay`. Horizon draws its loading overlay from a
// `LoadingOverlayStyle` that the `loading_overlay_style` hook may change, so each injection
// becomes the matching field of that style:
//
// | Java injection                                   | Horizon                                   |
// | ------------------------------------------------ | ----------------------------------------- |
// | `<clinit>` RETURN: `BRAND_BACKGROUND`             | `style.background`                        |
// | `extractProgressBar` `white` after `ARGB.color`   | `style.bar_fill`, plus `bar_background`   |
// |   (and its `graphics.fill` of the bar interior)   |   for the interior fill                   |
// | `extractProgressBar` `white` after first `fill`   | `style.bar_border`                        |
// | `extractRenderState` `blit` of the logo, wrapped  | `style.logo = ChannelDeltas { .. }`: the  |
// |   into a shadows pass and a highlights pass       |   same two passes, drawn by Horizon       |
// | `extractRenderState` `Gui.setOverlay`             | the preview's end (Horizon restores it)   |
// | `fadeInAnim` / `fadeOutAnim` STORE                | `reload_fade.rs`, `../fade.rs`              |

use mod_api::{LoadingOverlayLogo, LoadingOverlayStyle};

use crate::config::config::{FADE_IN_TIME, FADE_OUT_TIME};
use crate::config::Config;

/// `modifyBackgroundColor`: `BRAND_BACKGROUND = () -> config.backgroundColor`. Vanilla then
/// draws it opaque (`ARGB.color(alpha, BRAND_BACKGROUND.getAsInt() & 0xFFFFFF)`); Horizon
/// applies the overlay's fade alpha to the style's straight alpha.
pub fn modify_background_color(style: &mut LoadingOverlayStyle, config: &Config) {
    style.background = 0xff00_0000 | (config.background_color as u32 & 0x00ff_ffff);
}

/// `modifyBarColorAndFillBackground`: the bar's interior is filled with
/// `barBackgroundColor | alpha`, and the progress uses `barColor | alpha`. The `alpha` is the
/// fade's, which Horizon multiplies in itself.
pub fn modify_bar_color_and_fill_background(style: &mut LoadingOverlayStyle, config: &Config) {
    style.bar_background = Some(0xff00_0000 | (config.bar_background_color as u32 & 0x00ff_ffff));
    style.bar_fill = 0xff00_0000 | (config.bar_color as u32 & 0x00ff_ffff);
}

/// `modifyBarBorderColor`: `barBorderColor | white & 0xff000000`.
pub fn modify_bar_border_color(style: &mut LoadingOverlayStyle, config: &Config) {
    style.bar_border = 0xff00_0000 | (config.bar_border_color as u32 & 0x00ff_ffff);
}

/// `onBlitLogo`: the logo is drawn twice, once with `MOJANG_LOGO_SHADOWS` (reverse subtract)
/// for the channels darker than the background, once with the original pipeline (additive)
/// for those brighter. Each pass is skipped when none of its channels is above 0
/// (`BlitLambda`). Horizon's `ChannelDeltas` draws exactly these two passes; an alpha of 0
/// skips a pass, and the blit colour's own alpha is the fade's.
pub fn on_blit_logo(style: &mut LoadingOverlayStyle, config: &Config) {
    let blit = |r: f32, g: f32, b: f32| -> u32 {
        if r > 0.0 || g > 0.0 || b > 0.0 {
            let alpha = 0xffu32;
            (alpha << 24)
                | (as_8bit_channel(r.max(0.0)) << 16)
                | (as_8bit_channel(g.max(0.0)) << 8)
                | as_8bit_channel(b.max(0.0))
        } else {
            0
        }
    };

    let darken = blit(
        config.background_red - config.logo_red,
        config.background_green - config.logo_green,
        config.background_blue - config.logo_blue,
    );

    let lighten = blit(
        config.logo_red - config.background_red,
        config.logo_green - config.background_green,
        config.logo_blue - config.background_blue,
    );

    style.logo = LoadingOverlayLogo::ChannelDeltas { darken, lighten };
}

/// `ARGB.as8BitChannel`: `Mth.floor(value * 255.0F)`.
fn as_8bit_channel(value: f32) -> u32 {
    (value * 255.0).floor() as i32 as u32 & 0xff
}

/// `modifyFadeAnim`.
pub fn modify_fade_anim(value: f32, vanilla_value: f32, new_value: f32) -> f32 {
    if value >= 0.0 { value * vanilla_value / new_value } else { value }
}

pub fn modify_fade_in_anim(fade_in_anim: f32, config: &Config) -> f32 {
    modify_fade_anim(fade_in_anim, FADE_IN_TIME, config.fade_in_millis)
}

pub fn modify_fade_out_anim(fade_out_anim: f32, config: &Config) -> f32 {
    modify_fade_anim(fade_out_anim, FADE_OUT_TIME, config.fade_out_millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_logo_only_lightens() {
        let mut style = LoadingOverlayStyle::new(0);
        on_blit_logo(&mut style, &Config::default_config());
        let LoadingOverlayLogo::ChannelDeltas { darken, lighten } = style.logo else { panic!() };
        // White logo on #14181c: no channel is darker than the background.
        assert_eq!(darken, 0);
        assert_eq!(lighten, 0xff00_0000 | (0xeb << 16) | (0xe7 << 8) | 0xe3);
    }

    #[test]
    fn default_fades_are_vanilla() {
        let c = Config::default_config();
        assert_eq!(modify_fade_in_anim(0.4, &c), 0.4);
        assert_eq!(modify_fade_out_anim(0.7, &c), 0.7);
    }
}
